//! Voice companions over real sockets: who they are, what they are sent and
//! everything they cannot do.

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

use crate::server::{PartyConfig, PartyServer};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
const MATCH: &str = "voice-lobby";

async fn server(offset: u16) -> (PartyServer, u16) {
    let port = 19600 + offset + (std::process::id() % 300) as u16;
    let server = PartyServer::start(PartyConfig {
        bind: format!("127.0.0.1:{port}").parse().unwrap(),
        public_url: format!("ws://127.0.0.1:{port}/party/ws"),
    })
    .await
    .unwrap();
    (server, port)
}

async fn open(port: u16, hello: Value) -> Socket {
    let (mut socket, _) = connect_async(format!("ws://127.0.0.1:{port}/party/ws"))
        .await
        .unwrap();
    socket
        .send(Message::Text(hello.to_string().into()))
        .await
        .unwrap();
    socket
}

async fn player(server: &PartyServer, port: u16, user: &str) -> Socket {
    let token = server.issue_token(MATCH, user, user, "");
    open(port, json!({"type": "hello", "token": token})).await
}

async fn companion(server: &PartyServer, port: u16, user: &str) -> Socket {
    let token = server.issue_token(MATCH, user, user, "");
    open(
        port,
        json!({"type": "hello", "token": token, "voice": true}),
    )
    .await
}

/// The next message of a kind, skipping others.
async fn next(socket: &mut Socket, kind: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
    while tokio::time::Instant::now() < deadline {
        let Ok(Some(Ok(Message::Text(text)))) =
            timeout(Duration::from_millis(500), socket.next()).await
        else {
            continue;
        };
        let msg: Value = serde_json::from_str(&text).unwrap();
        if msg["type"] == kind {
            return msg;
        }
    }
    panic!("no {kind} message arrived");
}

async fn room_where(socket: &mut Socket, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..200 {
        let msg = next(socket, "room").await;
        if done(&msg["room"]) {
            return msg["room"].clone();
        }
    }
    panic!("the room never showed {what}");
}

async fn mix_where(socket: &mut Socket, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..200 {
        let msg = next(socket, "voice_mix").await;
        if done(&msg) {
            return msg;
        }
    }
    panic!("the mix never showed {what}");
}

async fn send(socket: &mut Socket, msg: Value) {
    socket
        .send(Message::Text(msg.to_string().into()))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_companion_is_never_a_player_and_cannot_act_as_one() {
    let (server, port) = server(0).await;
    let mut host = player(&server, port, "host").await;
    room_where(&mut host, "the host seated", |room| {
        room["members"].as_array().is_some_and(|m| m.len() == 1)
    })
    .await;
    // Someone who has not joined the game opens only a companion.
    let mut voice = companion(&server, port, "listener").await;
    let first = next(&mut voice, "voice_mix").await;
    assert_eq!(
        first,
        json!({"type": "voice_mix", "active": false, "gains": []})
    );
    let room = room_where(&mut host, "the link", |room| {
        room["voice_linked"] == json!(["listener"])
    })
    .await;
    assert_eq!(
        room["members"].as_array().unwrap().len(),
        1,
        "a companion takes no seat"
    );
    // Everything a player could send is ignored on this socket.
    for msg in [
        json!({"type": "add_bot"}),
        json!({"type": "choose_city", "police": 1, "jobs": 3}),
        json!({"type": "start_city"}),
        json!({"type": "input", "x": 1.0, "z": 1.0, "yaw": 0.0}),
        json!({"type": "city_rule", "rule": "proximity_voice", "on": true}),
        json!({"type": "hello", "token": "x"}),
    ] {
        send(&mut voice, msg).await;
    }
    send(&mut host, json!({"type": "ping", "t": 1.0})).await;
    next(&mut host, "pong").await;
    let room = room_where(&mut host, "a settled room", |_| true).await;
    assert_eq!(room["members"].as_array().unwrap().len(), 1);
    assert_eq!(room["phase"]["name"], "lobby");
    assert_eq!(room["city_mode"], false);
    assert_eq!(room["city_config"]["proximity_voice"], false);
    // It is never sent the room or the game.
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(700);
    while let Some(rem) = deadline.checked_duration_since(tokio::time::Instant::now()) {
        match timeout(rem, voice.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let msg: Value = serde_json::from_str(&text).unwrap();
                seen.push(msg["type"].as_str().unwrap_or("").to_string());
            }
            _ => break,
        }
    }
    assert!(seen.iter().all(|kind| kind == "voice_mix"), "{seen:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn identity_comes_from_the_pass_and_a_new_companion_replaces_the_old() {
    let (server, port) = server(1).await;
    let mut host = player(&server, port, "host").await;
    room_where(&mut host, "the host seated", |room| {
        room["members"].is_array()
    })
    .await;
    // A claimed user id in the hello is not a field the server reads.
    let token = server.issue_token(MATCH, "mallory", "mallory", "");
    let mut forged = open(
        port,
        json!({"type": "hello", "token": token, "voice": true, "user_id": "host"}),
    )
    .await;
    next(&mut forged, "voice_mix").await;
    room_where(&mut host, "the pass's user linked", |room| {
        room["voice_linked"] == json!(["mallory"])
    })
    .await;
    // A bad pass gets nothing and links nobody.
    let mut bad = open(
        port,
        json!({"type": "hello", "token": "not-a-pass", "voice": true}),
    )
    .await;
    assert!(
        matches!(timeout(Duration::from_secs(3), bad.next()).await, Ok(Some(Ok(Message::Text(text)))) if text.contains("\"error\""))
    );
    // A game ticket cannot be spent on a companion.
    let mut native = open(
        port,
        json!({"type": "hello", "token": "native-abc", "voice": true}),
    )
    .await;
    assert!(!matches!(
        timeout(Duration::from_secs(2), native.next()).await,
        Ok(Some(Ok(Message::Text(_))))
    ));
    // A second companion for the same user closes the first.
    let mut second = companion(&server, port, "mallory").await;
    next(&mut second, "voice_mix").await;
    let mut closed = false;
    for _ in 0..40 {
        match timeout(Duration::from_millis(500), forged.next()).await {
            Ok(None) | Ok(Some(Err(_))) | Ok(Some(Ok(Message::Close(_)))) => {
                closed = true;
                break;
            }
            _ => {}
        }
    }
    assert!(closed, "the replaced companion is closed");
    next(&mut second, "voice_mix").await;
    let room = room_where(&mut host, "one link", |room| {
        room["voice_linked"].is_array()
    })
    .await;
    assert_eq!(room["voice_linked"], json!(["mallory"]));
    drop(second);
    room_where(&mut host, "no links", |room| {
        room["voice_linked"] == json!([])
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_night_sends_each_player_a_mix_of_seated_people_and_nothing_else() {
    let (server, port) = server(2).await;
    let mut host = player(&server, port, "host").await;
    room_where(&mut host, "the host seated", |room| {
        room["members"].is_array()
    })
    .await;
    let mut guest = player(&server, port, "guest").await;
    room_where(&mut host, "two seated", |room| {
        room["members"].as_array().is_some_and(|m| m.len() == 2)
    })
    .await;
    let mut host_voice = companion(&server, port, "host").await;
    let mut guest_voice = companion(&server, port, "guest").await;
    let mut watcher_voice = companion(&server, port, "watcher").await;
    send(
        &mut host,
        json!({"type": "choose_city", "police": 1, "jobs": 1, "host_police": true}),
    )
    .await;
    send(
        &mut host,
        json!({"type": "city_rule", "rule": "proximity_voice", "on": true}),
    )
    .await;
    send(&mut host, json!({"type": "add_bot"})).await;
    room_where(&mut host, "the rule on", |room| {
        room["city_config"]["proximity_voice"] == true
            && room["members"].as_array().is_some_and(|m| m.len() == 3)
    })
    .await;
    assert_eq!(
        next(&mut host_voice, "voice_mix").await["active"],
        false,
        "full voice in the lobby"
    );
    send(&mut host, json!({"type": "start_city"})).await;
    room_where(&mut guest, "city started", |room| {
        room["phase"]["name"] == "city_heist"
    })
    .await;
    for socket in [&mut host, &mut guest] {
        send(socket, json!({"type": "city_ready"})).await;
    }
    let mix = mix_where(&mut host_voice, "an active mix", |mix| {
        mix["active"] == true
    })
    .await;
    let gains = mix["gains"].as_array().unwrap();
    assert_eq!(
        gains.len(),
        1,
        "the other player only: no self, no bot: {mix}"
    );
    assert_eq!(gains[0]["user_id"], "guest");
    let keys: Vec<&String> = gains[0].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        ["gain", "pan", "user_id"],
        "a gain and a pan, never a position"
    );
    let gain = gains[0]["gain"].as_f64().unwrap();
    assert!(
        (gain * 16. - (gain * 16.).round()).abs() < 1e-4,
        "in sixteen steps: {gain}"
    );
    assert!(
        gain < 0.1,
        "an officer hears nothing of a robber across town at the start: {gain}"
    );
    let crew = mix_where(&mut guest_voice, "an active mix", |mix| {
        mix["active"] == true
    })
    .await;
    assert_eq!(crew["gains"][0]["user_id"], "host");
    // Someone linked but not playing is left alone, and is in nobody's mix.
    assert_eq!(
        next(&mut watcher_voice, "voice_mix").await,
        json!({"type": "voice_mix", "active": false, "gains": []})
    );
    // Speaking reaches the game, from the pass's user only.
    send(
        &mut guest_voice,
        json!({"type": "voice_state", "speaking": true, "user_id": "host"}),
    )
    .await;
    send(
        &mut watcher_voice,
        json!({"type": "voice_state", "speaking": true}),
    )
    .await;
    let crew_room = room_where(&mut guest, "the night", |room| {
        room["city"]["voice"] == true
    })
    .await;
    assert_eq!(
        crew_room["city"]["ripples"],
        json!([]),
        "the officer is far away"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_companion_is_rate_limited_and_long_messages_are_dropped() {
    let (server, port) = server(3).await;
    let mut host = player(&server, port, "host").await;
    room_where(&mut host, "the host seated", |room| {
        room["members"].is_array()
    })
    .await;
    let mut voice = companion(&server, port, "host").await;
    next(&mut voice, "voice_mix").await;
    let long = json!({"type": "voice_state", "speaking": true, "pad": "x".repeat(400)});
    for _ in 0..200 {
        send(&mut voice, json!({"type": "voice_state", "speaking": true})).await;
        send(&mut voice, long.clone()).await;
    }
    // The room and the companion both carry on.
    send(&mut host, json!({"type": "ping", "t": 2.0})).await;
    next(&mut host, "pong").await;
    next(&mut voice, "voice_mix").await;
}

#[test]
fn the_limiter_reads_ten_short_messages_a_second() {
    let mut limiter = crate::server::VoiceLimiter::default();
    let read = (0..50)
        .filter(|i| limiter.allow(f64::from(*i) * 0.01, 40))
        .count();
    assert_eq!(read, 10, "fifty in half a second: ten are read");
    assert!(!limiter.allow(0.9, 40), "still the same second");
    assert!(
        limiter.allow(1.0, 40),
        "a new second starts a new allowance"
    );
    assert!(!limiter.allow(1.1, 257), "a long message is dropped");
    assert!(limiter.allow(1.2, 256));
}
