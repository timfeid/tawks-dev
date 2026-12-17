//! Fake games and a fake Discord against the real receivers, over real Unix
//! sockets and loopback TCP. Windows named pipes are not exercised here.
#![cfg(all(unix, feature = "receiver"))]

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use futures::SinkExt;
use serde_json::{json, Value};
use tawks_rich_presence::{
    codec::{read_frame, write_frame, Frame, Opcode},
    hub::{Hub, Reported},
    ipc, run,
};
use tokio::{
    net::{TcpStream, UnixListener, UnixStream},
    sync::{mpsc, watch},
};
use tokio_util::sync::CancellationToken;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tawks-rp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn send<S: tokio::io::AsyncWrite + Unpin>(stream: &mut S, op: Opcode, body: Value) {
    write_frame(stream, &Frame::new(op, &body)).await.unwrap();
}

async fn recv<S: tokio::io::AsyncRead + Unpin>(stream: &mut S) -> Option<(Opcode, Value)> {
    let frame = tokio::time::timeout(Duration::from_secs(5), read_frame(stream))
        .await
        .expect("timed out")
        .ok()??;
    Some((frame.op, frame.json().unwrap_or(Value::Null)))
}

async fn shown(hub: &Hub, want: impl Fn(&Option<Reported>) -> bool) -> Option<Reported> {
    let mut seen = hub.subscribe();
    let wait = seen.wait_for(|r| want(r));
    let reported = tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("hub never reached the expected state")
        .unwrap()
        .clone();
    reported
}

fn set_activity(details: &str) -> Value {
    json!({
        "cmd": "SET_ACTIVITY",
        "nonce": "n1",
        "args": { "pid": 4242, "activity": {
            "details": details,
            "state": "In a match",
            "party": { "id": "p", "size": [1, 4] },
            "timestamps": { "start": 1_700_000_000 }
        }}
    })
}

/// A stand-in Discord on `discord-ipc-1` that answers like the real one and
/// passes on every SET_ACTIVITY it receives.
async fn fake_discord(
    dir: &Path,
    got: mpsc::UnboundedSender<Value>,
) -> tokio::task::JoinHandle<()> {
    let listener = UnixListener::bind(ipc::path(dir, 1)).unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        while let Some((op, body)) = recv(&mut stream).await {
            match op {
                Opcode::Handshake => {
                    send(
                        &mut stream,
                        Opcode::Frame,
                        json!({
                            "cmd": "DISPATCH", "evt": "READY", "nonce": null,
                            "data": { "v": 1, "user": { "id": "1", "username": "real-discord" } }
                        }),
                    )
                    .await
                }
                Opcode::Frame => {
                    let _ = got.send(body.clone());
                    send(&mut stream, Opcode::Frame, json!({
                        "cmd": body["cmd"], "evt": null, "nonce": body["nonce"], "data": body["args"]["activity"]
                    }))
                    .await
                }
                _ => {}
            }
        }
    })
}

#[tokio::test]
async fn answers_a_game_itself_when_discord_is_absent() {
    let dir = temp_dir("local");
    let hub = Hub::new();
    let stop = CancellationToken::new();
    let listener = ipc::claim_in(&dir).await.unwrap().expect("pipe 0 is free");
    let upstream_dir = dir.clone();
    tokio::spawn(run::serve_pipe(
        listener,
        hub.clone(),
        stop.clone(),
        move || ipc::upstream_in(upstream_dir.clone()),
    ));

    let mut game = UnixStream::connect(ipc::path(&dir, 0)).await.unwrap();
    send(
        &mut game,
        Opcode::Handshake,
        json!({ "v": 1, "client_id": "356875570916753438" }),
    )
    .await;
    let (_, ready) = recv(&mut game).await.unwrap();
    assert_eq!(ready["evt"], "READY");
    assert_eq!(ready["data"]["user"]["username"], "tawks");

    send(&mut game, Opcode::Frame, set_activity("Ranked")).await;
    let (_, ack) = recv(&mut game).await.unwrap();
    assert_eq!(ack["cmd"], "SET_ACTIVITY");
    assert_eq!(ack["nonce"], "n1");

    let reported = shown(&hub, |r| r.is_some()).await.unwrap();
    assert_eq!(reported.game_id, "356875570916753438");
    assert_eq!(reported.activity.details.as_deref(), Some("Ranked"));
    assert_eq!(reported.activity.party.as_ref().unwrap().max, 4);
    assert_eq!(
        reported.activity.timestamps.unwrap().start,
        Some(1_700_000_000_000)
    );

    send(&mut game, Opcode::Ping, json!({ "x": 1 })).await;
    assert_eq!(
        recv(&mut game).await.unwrap(),
        (Opcode::Pong, json!({ "x": 1 }))
    );

    drop(game);
    shown(&hub, |r| r.is_none()).await;
    stop.cancel();
}

#[tokio::test]
async fn relays_to_discord_on_the_next_pipe_and_reports_too() {
    let dir = temp_dir("proxy");
    let hub = Hub::new();
    let stop = CancellationToken::new();
    let (got_tx, mut got) = mpsc::unbounded_channel();
    let discord = fake_discord(&dir, got_tx).await;
    let listener = ipc::claim_in(&dir).await.unwrap().unwrap();
    let upstream_dir = dir.clone();
    tokio::spawn(run::serve_pipe(
        listener,
        hub.clone(),
        stop.clone(),
        move || ipc::upstream_in(upstream_dir.clone()),
    ));

    let mut game = UnixStream::connect(ipc::path(&dir, 0)).await.unwrap();
    send(
        &mut game,
        Opcode::Handshake,
        json!({ "v": 1, "client_id": "356875570916753438" }),
    )
    .await;
    let (_, ready) = recv(&mut game).await.unwrap();
    assert_eq!(ready["data"]["user"]["username"], "real-discord");

    send(&mut game, Opcode::Frame, set_activity("Casual")).await;
    let (_, ack) = recv(&mut game).await.unwrap();
    assert_eq!(ack["data"]["details"], "Casual");
    let forwarded = got.recv().await.unwrap();
    assert_eq!(forwarded["args"]["activity"]["details"], "Casual");
    let reported = shown(&hub, |r| r.is_some()).await.unwrap();
    assert_eq!(reported.activity.details.as_deref(), Some("Casual"));

    // Discord quitting closes the game's connection so it reconnects to us.
    discord.abort();
    let _ = discord.await;
    assert!(recv(&mut game).await.is_none());
    shown(&hub, |r| r.is_none()).await;
    stop.cancel();
}

#[tokio::test]
async fn leaves_a_live_pipe_alone_and_replaces_a_stale_one() {
    let dir = temp_dir("claim");
    let path = ipc::path(&dir, 0);
    let live = UnixListener::bind(&path).unwrap();
    assert!(ipc::claim_in(&dir).await.unwrap().is_none());
    drop(live);
    assert!(
        path.exists(),
        "a dropped listener leaves its socket file behind"
    );
    let ours = ipc::claim_in(&dir)
        .await
        .unwrap()
        .expect("a stale socket is replaced");
    drop(ours);
    assert!(!path.exists(), "we remove our socket when we let go");
}

#[tokio::test]
async fn first_party_port_takes_only_first_party_games() {
    let hub = Hub::new();
    let stop = CancellationToken::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(run::first_party(listener, hub.clone(), stop.clone()));

    let mut stranger = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    send(
        &mut stranger,
        Opcode::Handshake,
        json!({ "v": 1, "client_id": "356875570916753438" }),
    )
    .await;
    let (op, refusal) = recv(&mut stranger).await.unwrap();
    assert_eq!((op, refusal["code"].clone()), (Opcode::Close, json!(4000)));

    let mut pucklab = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    send(
        &mut pucklab,
        Opcode::Handshake,
        json!({ "v": 1, "client_id": "tawks:pucklab" }),
    )
    .await;
    assert_eq!(recv(&mut pucklab).await.unwrap().1["evt"], "READY");
    send(&mut pucklab, Opcode::Frame, json!({
        "cmd": "SET_ACTIVITY", "nonce": "1",
        "args": { "activity": {
            "details": "Lab club · Lab Rivals",
            "scoreboard": { "home": { "abbr": "ASH", "score": 1, "mine": true },
                            "away": { "abbr": "LBC", "score": 0 }, "period": "1st", "clock": "12:00", "phase": "live" },
            "join": { "policy": "ask" }
        }}
    }))
    .await;
    recv(&mut pucklab).await.unwrap();
    let mut results = hub.subscribe_results();
    send(&mut pucklab, Opcode::Frame, json!({
        "cmd": "TAWKS_OFFLINE_RESULT", "nonce": "2",
        "args": { "result": { "kind": "game", "id": "g-1", "mode": "play_now", "difficulty": "superstar",
                              "user_score": 4, "cpu_score": 0, "trailed_by": 0 } }
    }))
    .await;
    assert_eq!(
        recv(&mut pucklab).await.unwrap().1["data"]["accepted"],
        true
    );
    let report = tokio::time::timeout(Duration::from_secs(5), results.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(report.game_id, "tawks:pucklab");
    assert_eq!(report.result.id(), "g-1");
    send(&mut pucklab, Opcode::Frame, json!({
        "cmd": "TAWKS_OFFLINE_RESULT", "nonce": "3",
        "args": { "result": { "kind": "game", "id": "g-2", "mode": "play_now", "difficulty": "pro",
                              "user_score": 400, "cpu_score": 0 } }
    }))
    .await;
    assert_eq!(recv(&mut pucklab).await.unwrap().1["evt"], "ERROR");
    assert!(
        results.try_recv().is_err(),
        "a refused result is not passed on"
    );
    let reported = shown(&hub, |r| r.is_some()).await.unwrap();
    assert_eq!(reported.game_id, "tawks:pucklab");
    assert_eq!(reported.activity.scoreboard.unwrap().home.abbr, "ASH");

    send(&mut pucklab, Opcode::Close, json!({})).await;
    shown(&hub, |r| r.is_none()).await;

    let mut tawkathon = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    send(
        &mut tawkathon,
        Opcode::Handshake,
        json!({ "v": 1, "client_id": "tawks:tawkathon" }),
    )
    .await;
    assert_eq!(recv(&mut tawkathon).await.unwrap().1["evt"], "READY");
    send(&mut tawkathon, Opcode::Frame, json!({
        "cmd": "SET_ACTIVITY", "nonce": "t1",
        "args": { "activity": {
            "details": "Snowdrift · 7 - 4",
            "state": "Bramble · 2/1/3",
            "timestamps": { "start": 1_750_000_000 },
            "scoreboard": {
                "away": { "abbr": "BLUE", "score": 7, "colors": { "fill": "#2B7DE9", "text": "#FFFFFF" }, "mine": true },
                "home": { "abbr": "RED", "score": 4, "colors": { "fill": "#D94444", "text": "#FFFFFF" }, "mine": false },
                "clock": "12:25",
                "phase": "live"
            }
        }}
    }))
    .await;
    recv(&mut tawkathon).await.unwrap();
    let reported = shown(&hub, |r| r.is_some()).await.unwrap();
    assert_eq!(reported.game_id, "tawks:tawkathon");
    let sanitized = reported
        .activity
        .sanitized(tawks_rich_presence::Allow {
            scoreboard: true,
            join: false,
            logos: &[],
        })
        .expect("tawkathon activity sanitizes cleanly");
    let board = sanitized.scoreboard.expect("scoreboard kept");
    assert_eq!(board.away.abbr, "BLUE");
    assert_eq!(board.home.abbr, "RED");
    assert_eq!(board.clock.as_deref(), Some("12:25"));
    send(&mut tawkathon, Opcode::Close, json!({})).await;
    shown(&hub, |r| r.is_none()).await;
    stop.cancel();
}

#[tokio::test]
async fn follows_the_arrpc_bridge() {
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = server.local_addr().unwrap().port();
    let (close_tx, mut close_rx) = watch::channel(false);
    tokio::spawn(async move {
        let (tcp, _) = server.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
        ws.send(tokio_tungstenite::tungstenite::Message::Text(
            r#"{"socketId":"0","pid":7,"activity":{"application_id":"356875570916753438","type":0,"state":"Lobby"}}"#.into(),
        ))
        .await
        .unwrap();
        let _ = close_rx.wait_for(|c| *c).await;
    });
    let hub = Hub::new();
    let bridge = tawks_rich_presence::arrpc::connect(port)
        .await
        .expect("bridge reachable");
    let follow = tokio::spawn(tawks_rich_presence::arrpc::follow(bridge, hub.clone()));
    let reported = shown(&hub, |r| r.is_some()).await.unwrap();
    assert_eq!(reported.activity.state.as_deref(), Some("Lobby"));
    close_tx.send(true).unwrap();
    follow.await.unwrap();
    assert!(hub.current().is_none());
}
