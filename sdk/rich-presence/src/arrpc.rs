//! arRPC, the open source Discord RPC server Vesktop and others use, runs a
//! WebSocket bridge on loopback that sends `{socketId, pid, activity}` each
//! time a game sets or clears its activity, and repeats the live ones to a
//! client that connects. When it is running we read that instead of
//! competing with it for the pipe.

use std::{sync::Arc, time::Duration};

use futures::StreamExt;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

use crate::{
    hub::{Hub, Source},
    mapping::from_discord,
    session::is_discord_id,
};

pub const DEFAULT_PORT: u16 = 1337;

pub type Bridge = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// arRPC's own override for the port, as it reads it.
pub fn port() -> u16 {
    std::env::var("ARRPC_BRIDGE_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

pub async fn connect(port: u16) -> Option<Bridge> {
    let url = format!("ws://127.0.0.1:{port}");
    match tokio::time::timeout(Duration::from_secs(2), connect_async(url)).await {
        Ok(Ok((bridge, _))) => Some(bridge),
        _ => None,
    }
}

/// Applies one bridge message to the hub.
pub fn apply(hub: &Hub, text: &str) {
    let Ok(message) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let socket = match message.get("socketId") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return,
    };
    let key = format!("arrpc:{socket}");
    let activity = message.get("activity").unwrap_or(&Value::Null);
    let app = activity
        .get("application_id")
        .and_then(Value::as_str)
        .filter(|id| is_discord_id(id));
    match app {
        Some(app) => hub.set(&key, Source::ArRpc, app, from_discord(activity)),
        None => hub.remove(&key),
    }
}

/// Follows the bridge until arRPC goes away.
pub async fn follow(mut bridge: Bridge, hub: Arc<Hub>) {
    while let Some(Ok(message)) = bridge.next().await {
        if let Message::Text(text) = message {
            apply(&hub, text.as_str());
        }
    }
    hub.remove_source(Source::ArRpc);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_and_clears_by_socket() {
        let hub = Hub::new();
        apply(
            &hub,
            r#"{"socketId":"3","pid":42,"activity":{"application_id":"356875570916753438","type":0,"details":"Ranked","timestamps":{"start":1700000000000}}}"#,
        );
        let shown = hub.current().unwrap();
        assert_eq!(shown.game_id, "356875570916753438");
        assert_eq!(shown.activity.details.as_deref(), Some("Ranked"));
        apply(&hub, r#"{"socketId":"3","pid":42,"activity":null}"#);
        assert!(hub.current().is_none());
        apply(
            &hub,
            r#"{"socketId":4,"activity":{"application_id":"not-a-snowflake"}}"#,
        );
        assert!(hub.current().is_none());
    }
}
