//! One game's connection: answered by us, or relayed to the real Discord.

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::io::{split, AsyncRead, AsyncWrite};

use crate::{
    codec::{read_frame, write_frame, Frame, Opcode},
    first_party::OFFLINE_RESULT,
    hub::{Hub, Source},
    mapping::{from_discord, from_first_party},
    schema::OfflineResult,
};

const CLOSE_INVALID_CLIENT: u32 = 4000;
const CLOSE_INVALID_VERSION: u32 = 4004;
const CLOSE_PROTOCOL: u32 = 1003;

fn ready() -> Value {
    json!({
        "cmd": "DISPATCH",
        "evt": "READY",
        "nonce": null,
        "data": {
            "v": 1,
            "config": {
                "cdn_host": "cdn.discordapp.com",
                "api_endpoint": "//discord.com/api",
                "environment": "production"
            },
            "user": {
                "id": "0",
                "username": "tawks",
                "global_name": "Tawks",
                "discriminator": "0",
                "avatar": null,
                "bot": false,
                "flags": 0,
                "premium_type": 0
            }
        }
    })
}

fn close(code: u32, message: &str) -> Frame {
    Frame::new(Opcode::Close, &json!({ "code": code, "message": message }))
}

/// Discord application ids are snowflakes.
pub fn is_discord_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && id.bytes().all(|b| b.is_ascii_digit())
}

fn handshake_client(frame: &Frame) -> Result<String, Frame> {
    let body = frame.json().unwrap_or(Value::Null);
    let version = match body.get("v") {
        None => 1,
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        Some(_) => 0,
    };
    if version != 1 {
        return Err(close(CLOSE_INVALID_VERSION, "Invalid version"));
    }
    match body.get("client_id").and_then(Value::as_str) {
        Some(id) if !id.is_empty() => Ok(id.to_string()),
        _ => Err(close(CLOSE_INVALID_CLIENT, "Invalid client ID")),
    }
}

fn map(source: Source, activity: &Value) -> Option<crate::schema::RichActivity> {
    match source {
        Source::FirstParty => from_first_party(activity),
        _ => from_discord(activity),
    }
}

fn reply(message: &Value) -> Value {
    let cmd = message.get("cmd").cloned().unwrap_or(Value::Null);
    let nonce = message.get("nonce").cloned().unwrap_or(Value::Null);
    match cmd.as_str() {
        Some("SET_ACTIVITY") => json!({
            "cmd": cmd,
            "evt": null,
            "nonce": nonce,
            "data": message.pointer("/args/activity").cloned().unwrap_or(Value::Null),
        }),
        Some("SUBSCRIBE") | Some("UNSUBSCRIBE") => json!({
            "cmd": cmd,
            "evt": null,
            "nonce": nonce,
            "data": { "evt": message.get("evt").cloned().unwrap_or(Value::Null) },
        }),
        _ => json!({
            "cmd": cmd,
            "evt": "ERROR",
            "nonce": nonce,
            "data": { "code": 1000, "message": "Not supported by Tawks" },
        }),
    }
}

fn offline_result(hub: &Hub, game_id: &str, message: &Value) -> Value {
    let nonce = message.get("nonce").cloned().unwrap_or(Value::Null);
    let result = message
        .pointer("/args/result")
        .cloned()
        .and_then(|value| serde_json::from_value::<OfflineResult>(value).ok())
        .ok_or("Unreadable result")
        .and_then(OfflineResult::sanitized);
    match result {
        Ok(result) => {
            hub.offline_result(game_id, result);
            json!({ "cmd": OFFLINE_RESULT, "evt": null, "nonce": nonce, "data": { "accepted": true } })
        }
        Err(reason) => json!({
            "cmd": OFFLINE_RESULT,
            "evt": "ERROR",
            "nonce": nonce,
            "data": { "code": 1001, "message": reason },
        }),
    }
}

/// Answers the game ourselves, the way Discord would, and reports what it
/// sets. `accept` decides which client ids this endpoint takes.
pub async fn serve_local<S>(
    stream: S,
    hub: Arc<Hub>,
    key: String,
    source: Source,
    accept: fn(&str) -> bool,
) -> std::io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut reader, mut writer) = split(stream);
    let mut client: Option<String> = None;
    let result = async {
        while let Some(frame) = read_frame(&mut reader).await? {
            match frame.op {
                // Answered before a handshake too: other servers probe a pipe this way.
                Opcode::Ping => {
                    write_frame(
                        &mut writer,
                        &Frame {
                            op: Opcode::Pong,
                            body: frame.body,
                        },
                    )
                    .await?
                }
                Opcode::Pong => {}
                Opcode::Close => break,
                Opcode::Handshake if client.is_some() => {
                    write_frame(&mut writer, &close(CLOSE_PROTOCOL, "Already connected")).await?;
                    break;
                }
                Opcode::Handshake => match handshake_client(&frame) {
                    Ok(id) if accept(&id) => {
                        client = Some(id);
                        write_frame(&mut writer, &Frame::new(Opcode::Frame, &ready())).await?;
                    }
                    Ok(_) => {
                        write_frame(
                            &mut writer,
                            &close(CLOSE_INVALID_CLIENT, "Invalid client ID"),
                        )
                        .await?;
                        break;
                    }
                    Err(refusal) => {
                        write_frame(&mut writer, &refusal).await?;
                        break;
                    }
                },
                Opcode::Frame => {
                    let Some(id) = client.as_deref() else {
                        write_frame(&mut writer, &close(CLOSE_PROTOCOL, "Handshake first")).await?;
                        break;
                    };
                    let Some(message) = frame.json() else {
                        continue;
                    };
                    let cmd = message.get("cmd").and_then(Value::as_str);
                    if cmd == Some("SET_ACTIVITY") {
                        let activity = message.pointer("/args/activity").unwrap_or(&Value::Null);
                        hub.set(&key, source, id, map(source, activity));
                    }
                    let answer = if cmd == Some(OFFLINE_RESULT) && source == Source::FirstParty {
                        offline_result(&hub, id, &message)
                    } else {
                        reply(&message)
                    };
                    write_frame(&mut writer, &Frame::new(Opcode::Frame, &answer)).await?;
                }
            }
        }
        Ok(())
    }
    .await;
    hub.remove(&key);
    result
}

/// Relays every frame both ways between a game and the real Discord, and
/// reports the activities the game sets on the way through. When either side
/// goes, both are closed, so a game whose Discord quit reconnects to us.
pub async fn proxy<D, U>(down: D, up: U, hub: Arc<Hub>, key: String) -> std::io::Result<()>
where
    D: AsyncRead + AsyncWrite + Unpin,
    U: AsyncRead + AsyncWrite + Unpin,
{
    let (mut game_in, mut game_out) = split(down);
    let (mut discord_in, mut discord_out) = split(up);
    let to_discord = async {
        let mut client: Option<String> = None;
        while let Some(frame) = read_frame(&mut game_in).await? {
            match frame.op {
                Opcode::Handshake => {
                    client = handshake_client(&frame).ok().filter(|id| is_discord_id(id))
                }
                Opcode::Frame => {
                    if let (Some(id), Some(message)) = (client.as_deref(), frame.json()) {
                        if message.get("cmd").and_then(Value::as_str) == Some("SET_ACTIVITY") {
                            let activity =
                                message.pointer("/args/activity").unwrap_or(&Value::Null);
                            hub.set(&key, Source::Discord, id, from_discord(activity));
                        }
                    }
                }
                _ => {}
            }
            write_frame(&mut discord_out, &frame).await?;
            if frame.op == Opcode::Close {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    };
    let to_game = async {
        while let Some(frame) = read_frame(&mut discord_in).await? {
            write_frame(&mut game_out, &frame).await?;
        }
        Ok::<_, std::io::Error>(())
    };
    let result = tokio::select! {
        r = to_discord => r,
        r = to_game => r,
    };
    hub.remove(&key);
    result
}
