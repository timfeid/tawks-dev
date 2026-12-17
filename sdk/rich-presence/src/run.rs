//! The long-running receivers the desktop app starts and stops.
//!
//! First-party games connect to a loopback TCP port (the first free one in
//! [`first_party::PORTS`]) and speak the same framing as Discord's pipes.
//!
//! For games that speak Discord's protocol, in order of preference:
//! 1. arRPC's bridge, when arRPC is running. We only read; arRPC keeps the pipe.
//! 2. `discord-ipc-0`, when nothing answers on it. Each game that connects is
//!    relayed to the real Discord on the lowest pipe from 1 to 9 that answers
//!    (Discord takes the next free pipe when it starts after us), or answered
//!    by us when there is none.
//! 3. Otherwise someone else, usually Discord, owns `discord-ipc-0`. We leave it
//!    alone, process detection still shows the game, and we look again every
//!    [`RETRY`] in case it was freed.

use std::{future::Future, sync::Arc, time::Duration};

use tokio::{net::TcpListener, sync::watch};
pub use tokio_util::sync::CancellationToken;

use crate::{
    arrpc, first_party,
    hub::{Hub, Source},
    ipc,
    session::{is_discord_id, proxy, serve_local},
};

pub const RETRY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscordRelay {
    Off,
    /// Reading arRPC's bridge.
    ArRpc,
    /// We own `discord-ipc-0`.
    Pipe,
    /// Something else owns `discord-ipc-0`.
    Busy,
}

async fn until(stop: CancellationToken, work: impl Future) {
    tokio::select! {
        _ = stop.cancelled() => {}
        _ = work => {}
    }
}

pub async fn bind_first_party() -> Option<TcpListener> {
    for port in first_party::PORTS {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)).await {
            return Some(listener);
        }
    }
    None
}

pub async fn first_party(listener: TcpListener, hub: Arc<Hub>, stop: CancellationToken) {
    let mut count = 0u64;
    loop {
        let accepted = tokio::select! {
            _ = stop.cancelled() => break,
            accepted = listener.accept() => accepted,
        };
        let Ok((stream, peer)) = accepted else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        count += 1;
        let key = format!("first-party:{count}");
        tokio::spawn(until(
            stop.clone(),
            serve_local(
                stream,
                hub.clone(),
                key,
                Source::FirstParty,
                first_party::is_first_party,
            ),
        ));
    }
    hub.remove_source(Source::FirstParty);
}

/// Takes games on our pipe and relays each to whatever `upstream` finds.
pub async fn serve_pipe<F, Fut, U>(
    mut listener: ipc::Listener,
    hub: Arc<Hub>,
    stop: CancellationToken,
    upstream: F,
) where
    F: Fn() -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Option<U>> + Send,
    U: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let upstream = Arc::new(upstream);
    let mut count = 0u64;
    loop {
        let accepted = tokio::select! {
            _ = stop.cancelled() => break,
            accepted = listener.accept() => accepted,
        };
        let Ok(game) = accepted else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        count += 1;
        let key = format!("discord:{count}");
        let hub = hub.clone();
        let upstream = upstream.clone();
        tokio::spawn(until(stop.clone(), async move {
            let _ = match upstream().await {
                Some(discord) => proxy(game, discord, hub, key).await,
                None => serve_local(game, hub, key, Source::Discord, is_discord_id).await,
            };
        }));
    }
    hub.remove_source(Source::Discord);
}

pub async fn discord(hub: Arc<Hub>, stop: CancellationToken, status: watch::Sender<DiscordRelay>) {
    while !stop.is_cancelled() {
        if let Some(bridge) = arrpc::connect(arrpc::port()).await {
            status.send_replace(DiscordRelay::ArRpc);
            until(stop.clone(), arrpc::follow(bridge, hub.clone())).await;
            hub.remove_source(Source::ArRpc);
        } else if let Ok(Some(listener)) = ipc::claim().await {
            status.send_replace(DiscordRelay::Pipe);
            serve_pipe(listener, hub.clone(), stop.clone(), ipc::upstream).await;
        } else {
            status.send_replace(DiscordRelay::Busy);
        }
        tokio::select! {
            _ = stop.cancelled() => break,
            _ = tokio::time::sleep(RETRY) => {}
        }
    }
    status.send_replace(DiscordRelay::Off);
}
