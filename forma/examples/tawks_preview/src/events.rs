//! Live WebSocket `/events` client (`ws://127.0.0.1:20620` or `TAWKS_EVENTS_URL`).
//! Authenticates with `{"type":"init","auth_code":"<jwt>"}`, sends periodic heartbeats,
//! auto-reconnects on disconnect, and posts every incoming push event onto Forma's UI thread
//! via `forma_core::post_ui_task(...)` so workflows, chat, typing, reactions, and presence
//! update in real time with zero polling lag.

use forma_workflow::WorkflowResource;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tungstenite::{connect, Message};

#[derive(Clone, Debug)]
pub enum LiveWorkflowEvent {
    Updated(WorkflowResource),
    TileUpdate {
        workflow_id: String,
        #[allow(dead_code)]
        node_id: String,
        updates: HashMap<String, Value>,
    },
}

#[derive(Clone, Debug)]
pub enum LiveChatEvent {
    Message {
        chat_id: String,
        message: Value,
    },
    Typing {
        chat_id: String,
        user_id: String,
    },
    Reaction {
        chat_id: String,
        message_id: String,
        user_id: String,
        emoji: String,
        added: bool,
    },
    Pin {
        chat_id: String,
        message_id: String,
        pinned: bool,
    },
}

type WorkflowListener = Arc<dyn Fn(LiveWorkflowEvent) + Send + Sync + 'static>;
type ChatListener = Arc<dyn Fn(LiveChatEvent) + Send + Sync + 'static>;
type StatusListener = Arc<dyn Fn(bool) + Send + Sync + 'static>;

static STARTED: AtomicBool = AtomicBool::new(false);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static ACTIVE_LOCATION: OnceLock<Mutex<(Option<String>, Option<String>)>> = OnceLock::new();
static LOCATION_DIRTY: AtomicBool = AtomicBool::new(false);
static WF_LISTENER: OnceLock<Mutex<Option<WorkflowListener>>> = OnceLock::new();
static CHAT_LISTENER: OnceLock<Mutex<Option<ChatListener>>> = OnceLock::new();
static STATUS_LISTENER: OnceLock<Mutex<Option<StatusListener>>> = OnceLock::new();

pub fn is_connected() -> bool {
    CONNECTED.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn connection_status_label() -> String {
    if is_connected() {
        "WebSocket /events · Connected".into()
    } else if crate::stack::events_ws_url().is_some() {
        "WebSocket /events · Reconnecting".into()
    } else {
        "Offline Preview Mode".into()
    }
}

pub fn set_active_location(niche_id: Option<String>, channel_id: Option<String>) {
    if let Ok(mut g) = ACTIVE_LOCATION.get_or_init(|| Mutex::new((None, None))).lock() {
        *g = (niche_id, channel_id);
        LOCATION_DIRTY.store(true, Ordering::Relaxed);
    }
}

pub fn set_workflow_listener(cb: impl Fn(LiveWorkflowEvent) + Send + Sync + 'static) {
    if let Ok(mut g) = WF_LISTENER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Arc::new(cb));
    }
}

pub fn set_chat_listener(cb: impl Fn(LiveChatEvent) + Send + Sync + 'static) {
    if let Ok(mut g) = CHAT_LISTENER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Arc::new(cb));
    }
}

#[allow(dead_code)]
pub fn set_status_listener(cb: impl Fn(bool) + Send + Sync + 'static) {
    if let Ok(mut g) = STATUS_LISTENER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Arc::new(cb));
    }
}

fn notify_status(connected: bool) {
    CONNECTED.store(connected, Ordering::Relaxed);
    if let Some(cb) = STATUS_LISTENER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
    {
        forma_core::post_ui_task(move || cb(connected));
    }
}

fn dispatch_incoming_json(text: &str) {
    let Ok(val) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(ev_type) = val.get("type").and_then(|v| v.as_str()) else {
        return;
    };

    match ev_type {
        "workflow_updated" | "workflow_created" => {
            if let Some(wf_val) = val.get("workflow").cloned() {
                if let Ok(wf) = serde_json::from_value::<WorkflowResource>(wf_val) {
                    let wf_for_embed = wf.clone();
                    forma_core::post_ui_task(move || {
                        crate::workflows::dispatch_embedded_ws_event(&LiveWorkflowEvent::Updated(wf_for_embed));
                    });
                    if let Some(cb) = WF_LISTENER
                        .get_or_init(|| Mutex::new(None))
                        .lock()
                        .ok()
                        .and_then(|g| g.clone())
                    {
                        forma_core::post_ui_task(move || cb(LiveWorkflowEvent::Updated(wf)));
                    }
                }
            }
        }
        "tile_update" => {
            let wf_id = val
                .get("workflow_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let node_id = val
                .get("node_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let updates: HashMap<String, Value> = val
                .get("updates")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            if !wf_id.is_empty() {
                let ev_embed = LiveWorkflowEvent::TileUpdate {
                    workflow_id: wf_id.clone(),
                    node_id: node_id.clone(),
                    updates: updates.clone(),
                };
                forma_core::post_ui_task(move || {
                    crate::workflows::dispatch_embedded_ws_event(&ev_embed);
                });
                if let Some(cb) = WF_LISTENER
                    .get_or_init(|| Mutex::new(None))
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                {
                    forma_core::post_ui_task(move || {
                        cb(LiveWorkflowEvent::TileUpdate {
                            workflow_id: wf_id,
                            node_id,
                            updates,
                        })
                    });
                }
            }
        }
        "chat_message" => {
            let chat_id = val
                .get("chat_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(message) = val.get("message").cloned() {
                let is_deleted = message
                    .get("deleted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let is_edit = message
                    .get("edited_timestamp")
                    .is_some_and(|v| !v.is_null())
                    || message.get("revision").and_then(|v| v.as_i64()).unwrap_or(1) > 1;
                let author_id = message
                    .pointer("/user/id")
                    .or_else(|| message.pointer("/author/id"))
                    .or_else(|| message.get("user_id"))
                    .or_else(|| message.get("author_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let is_call_event = message
                    .get("call_event")
                    .is_some_and(|v| !v.is_null());
                if !is_deleted
                    && !is_edit
                    && !is_call_event
                    && !author_id.is_empty()
                    && author_id != crate::seed_current_user().id
                {
                    let author_name = message
                        .pointer("/user/display_name")
                        .or_else(|| message.pointer("/user/username"))
                        .or_else(|| message.pointer("/author/username"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Someone")
                        .to_string();
                    let avatar_url = message
                        .pointer("/user/avatar_url")
                        .or_else(|| message.pointer("/user/avatar"))
                        .or_else(|| message.pointer("/author/avatar_url"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string());
                    let body_txt = message
                        .pointer("/contents/text")
                        .or_else(|| message.get("body"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let cid = chat_id.clone();
                    let msg_id = message
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    forma_core::post_ui_task(move || {
                        crate::handle_incoming_chat_notification(
                            &cid,
                            &msg_id,
                            &author_name,
                            avatar_url,
                            &body_txt,
                        );
                    });
                }
                if let Some(cb) = CHAT_LISTENER
                    .get_or_init(|| Mutex::new(None))
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                {
                    forma_core::post_ui_task(move || {
                        cb(LiveChatEvent::Message { chat_id, message })
                    });
                }
            }
        }
        "chat_poll" => {
            if let Some(mid) = val.get("message_id").and_then(|v| v.as_str()) {
                let message_id = mid.to_string();
                forma_core::post_ui_task(move || {
                    crate::chat_rich::notify_poll_updated(&message_id);
                });
            }
        }
        "chat_typing" => {
            let chat_id = val
                .get("chat_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let user_id = val
                .get("user_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(cb) = CHAT_LISTENER
                .get_or_init(|| Mutex::new(None))
                .lock()
                .ok()
                .and_then(|g| g.clone())
            {
                forma_core::post_ui_task(move || cb(LiveChatEvent::Typing { chat_id, user_id }));
            }
        }
        "chat_reaction" => {
            let chat_id = val
                .get("chat_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let message_id = val
                .get("message_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let user_id = val
                .get("user_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let emoji = val
                .get("emoji")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let added = val.get("added").and_then(|v| v.as_bool()).unwrap_or(true);
            if let Some(cb) = CHAT_LISTENER
                .get_or_init(|| Mutex::new(None))
                .lock()
                .ok()
                .and_then(|g| g.clone())
            {
                forma_core::post_ui_task(move || {
                    cb(LiveChatEvent::Reaction {
                        chat_id,
                        message_id,
                        user_id,
                        emoji,
                        added,
                    })
                });
            }
        }
        "chat_pin" => {
            let chat_id = val
                .get("chat_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let message_id = val
                .get("message_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let pinned = val.get("pinned").and_then(|v| v.as_bool()).unwrap_or(true);
            if let Some(cb) = CHAT_LISTENER
                .get_or_init(|| Mutex::new(None))
                .lock()
                .ok()
                .and_then(|g| g.clone())
            {
                forma_core::post_ui_task(move || {
                    cb(LiveChatEvent::Pin {
                        chat_id,
                        message_id,
                        pinned,
                    })
                });
            }
        }
        "notification" => {
            let title = val
                .pointer("/notification/title")
                .or_else(|| val.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("Notification")
                .to_string();
            let body = val
                .pointer("/notification/body")
                .or_else(|| val.get("body"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let url = val
                .pointer("/notification/url")
                .or_else(|| val.get("url"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let key = val
                .pointer("/notification/id")
                .or_else(|| val.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("notice")
                .to_string();
            forma_core::post_ui_task(move || {
                crate::popouts::show_popout(
                    key,
                    crate::popouts::PopoutSource::Notice,
                    "NOTIFICATION",
                    title,
                    body,
                    "now",
                    None,
                    None,
                    url,
                );
            });
        }
        "sidebar_layout" => {
            if let Some(layout) = val.get("layout") {
                crate::sidebar_layout::apply_server_layout(layout);
            }
        }
        _ => {}
    }
}

/// Start the background WebSocket `/events` loop once (skipped in headless screenshot & offline modes).
pub fn start_events_client() {
    if cfg!(test)
        || std::env::var("FORMA_SCREENSHOT").is_ok()
        || std::env::var("TAWKS_OFFLINE").ok().as_deref() == Some("1")
    {
        return;
    }
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    forma_core::spawn_bg(|| {
        let mut backoff_ms = 1000u64;
        loop {
            let Some(ws_url) = crate::stack::events_ws_url() else {
                std::thread::sleep(Duration::from_secs(3));
                continue;
            };
            let Some(token) = crate::stack::access_token() else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };

            let connected_token = token.clone();
            let full_ws_url = if ws_url.contains('?') {
                format!("{ws_url}&token={token}")
            } else {
                format!("{ws_url}?token={token}")
            };
            match connect(&full_ws_url) {
                Ok((mut socket, _resp)) => {
                    backoff_ms = 1000;
                    let connected_at = Instant::now();
                    // Send initial heartbeat right away (matches `libs/js-sdk/src/client.ts`)
                    tawks_net::ws::set_read_timeout(
                        socket.get_ref(),
                        Some(Duration::from_millis(250)),
                    );
                    notify_status(true);

                    let mut last_hb = Instant::now() - Duration::from_secs(30);
                    let mut token_switched = false;
                    loop {
                        if crate::stack::access_token().as_deref()
                            != Some(connected_token.as_str())
                        {
                            let _ = socket.close(None);
                            token_switched = true;
                            break;
                        }
                        let send_hb = LOCATION_DIRTY.swap(false, Ordering::Relaxed)
                            || last_hb.elapsed() >= Duration::from_secs(20);
                        if send_hb {
                            let (niche_id, channel_id) = ACTIVE_LOCATION
                                .get_or_init(|| Mutex::new((None, None)))
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or((None, None));
                            let hb = json!({
                                "type": "heartbeat",
                                "niche_id": niche_id,
                                "channel_id": channel_id,
                            });
                            if socket.send(Message::Text(hb.to_string().into())).is_err() {
                                break;
                            }
                            last_hb = Instant::now();
                        }

                        match socket.read() {
                            Ok(Message::Text(txt)) => {
                                if is_ws_ping_frame(&txt) {
                                    let _ = socket.send(Message::Text(
                                        json!({ "type": "pong" }).to_string().into(),
                                    ));
                                } else {
                                    dispatch_incoming_json(&txt);
                                }
                            }
                            Ok(Message::Ping(bytes)) => {
                                let _ = socket.send(Message::Pong(bytes));
                            }
                            Ok(Message::Close(_)) => break,
                            Ok(_) => {}
                            Err(ref e) if tawks_net::ws::is_would_block(e) => {
                                continue;
                            }
                            Err(_) => break,
                        }
                    }
                    notify_status(false);
                    if token_switched {
                        continue;
                    }
                    if connected_at.elapsed() < Duration::from_secs(5) {
                        let _ = crate::stack::force_refresh_access_token(Some(&token));
                    }
                }
                Err(_) => {
                    notify_status(false);
                    let _ = crate::stack::force_refresh_access_token(Some(&token));
                }
            }
            std::thread::sleep(Duration::from_millis(backoff_ms));
            backoff_ms = (backoff_ms * 2).min(6000);
        }
    });
}

/// Returns `true` iff `txt` is a JSON heartbeat ping frame (`{"type":"ping"}`).
/// Avoids false positives when chat messages or payloads contain the substring `"ping"`.
pub(crate) fn is_ws_ping_frame(txt: &str) -> bool {
    serde_json::from_str::<Value>(txt)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(|s| s == "ping"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::is_ws_ping_frame;

    #[test]
    fn ping_detector_only_matches_heartbeat_ping_type() {
        assert!(is_ws_ping_frame(r#"{"type":"ping"}"#));
        assert!(is_ws_ping_frame(r#"{"type":"ping","ts":12345}"#));
        assert!(!is_ws_ping_frame(
            r#"{"type":"chat_message","message":{"body":"please \"ping\" me"}}"#
        ));
        assert!(!is_ws_ping_frame("not json \"ping\""));
    }
}
