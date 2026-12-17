//! WebRTC DataChannel NAT-Traversal Bridge (`EmuRtcBridge`) for `tawks-emu`.
//!
//! Connects to Byron's `games` bot signaling socket (`/party/emu/ws?room=...&role=host|peer`),
//! negotiates P2P SDP Offer/Answer + ICE candidates via `libwebrtc`, and opens an
//! **unreliable, unordered `DataChannel("emu-netplay", max_retransmits: Some(0))`** piped
//! directly into `tawks_emu::netplay::ChannelNetTransport`!
//!
//! Result: Friends play 60fps GGPO rollback netplay & zero-video spectator replay across any
//! home router/NAT with zero port forwarding!

use libwebrtc::data_channel::{DataChannel, DataChannelInit, DataChannelState};
use libwebrtc::ice_candidate::IceCandidate;
use libwebrtc::peer_connection::{AnswerOptions, OfferOptions, PeerConnection, PeerConnectionState};
use libwebrtc::peer_connection_factory::{IceServer, PeerConnectionFactory, RtcConfiguration};
use libwebrtc::session_description::{SdpType, SessionDescription};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tawks_emu::netplay::ChannelNetTransport;

pub struct EmuRtcHandle {
    pub stop: Arc<AtomicBool>,
    pub status: Arc<Mutex<String>>,
}

impl EmuRtcHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn status_text(&self) -> String {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "offline".into())
    }
}

fn parse_ice_servers(val: Option<&Value>) -> Vec<IceServer> {
    let mut out = Vec::new();
    if let Some(arr) = val.and_then(Value::as_array) {
        for item in arr {
            let mut urls = Vec::new();
            if let Some(s) = item.get("urls").and_then(Value::as_str) {
                urls.push(s.to_string());
            } else if let Some(uarr) = item.get("urls").and_then(Value::as_array) {
                for u in uarr {
                    if let Some(s) = u.as_str() {
                        urls.push(s.to_string());
                    }
                }
            }
            if urls.is_empty() {
                continue;
            }
            out.push(IceServer {
                urls,
                username: item
                    .get("username")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                password: item
                    .get("credential")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
    }
    if out.is_empty() {
        out.push(IceServer {
            urls: vec!["stun:stun.l.google.com:19302".into()],
            username: String::new(),
            password: String::new(),
        });
    }
    out
}

fn ws_url_for_emu(api_base: &str, room_id: &str, role: &str, spectator: bool, token: Option<&str>) -> String {
    let ws_base = api_base
        .trim_end_matches('/')
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let mut url = format!("{ws_base}/ws?room={room_id}&role={role}&spectator={spectator}");
    if let Some(t) = token.filter(|s| !s.trim().is_empty()) {
        url.push_str(&format!("&token={t}"));
    }
    url
}

/// Spawns a live WebRTC DataChannel transport over Byron's `/party/emu/ws` signaling server
/// and returns `(ChannelNetTransport, EmuRtcHandle)` ready to plug straight into `RollbackSession`!
pub fn connect_webrtc_transport(
    api_base: &str,
    room_id: &str,
    is_host: bool,
    spectator: bool,
    token: Option<String>,
) -> (ChannelNetTransport, EmuRtcHandle) {
    // `emu_tx` -> packets from RollbackSession to send over WebRTC DataChannel(s)
    // `emu_rx` <- packets received from WebRTC DataChannel(s) for RollbackSession
    let (emu_tx, bridge_out_rx) = mpsc::channel::<Vec<u8>>();
    let (bridge_in_tx, emu_rx) = mpsc::channel::<Vec<u8>>();

    let stop = Arc::new(AtomicBool::new(false));
    let status = Arc::new(Mutex::new("WebRTC: connecting signaling...".to_string()));
    let stop_bg = stop.clone();
    let status_bg = status.clone();

    let url = ws_url_for_emu(
        api_base,
        room_id,
        if is_host { "host" } else { "peer" },
        spectator,
        token.as_deref(),
    );
    let label = format!("webrtc:{room_id}");

    std::thread::Builder::new()
        .name(format!("tawks-emu-rtc-{room_id}"))
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(_) => return,
            };
            rt.block_on(async move {
                let Ok((mut ws, _)) = tungstenite::connect(&url) else {
                    if let Ok(mut g) = status_bg.lock() {
                        *g = "WebRTC: signaling offline (using UDP fallback)".into();
                    }
                    return;
                };
                if let tungstenite::stream::MaybeTlsStream::Plain(ref s) = *ws.get_ref() {
                    let _ = s.set_nonblocking(true);
                } else if let tungstenite::stream::MaybeTlsStream::NativeTls(ref s) = *ws.get_ref()
                {
                    let _ = s.get_ref().set_nonblocking(true);
                }

                let pcf = PeerConnectionFactory::default();
                let mut ice_servers = parse_ice_servers(None);
                let ws_outbox: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
                let dcs: Arc<Mutex<HashMap<String, DataChannel>>> =
                    Arc::new(Mutex::new(HashMap::new()));
                let mut pcs: HashMap<String, PeerConnection> = HashMap::new();
                let mut peer_offer_sent = false;
                let mut last_ping = Instant::now();

                while !stop_bg.load(Ordering::Relaxed) {
                    // 1. Flush outgoing signaling JSON
                    let queued_sig: Vec<String> = ws_outbox
                        .lock()
                        .map(|mut q| std::mem::take(&mut *q))
                        .unwrap_or_default();
                    for txt in queued_sig {
                        let _ = ws.send(tungstenite::Message::Text(txt.into()));
                    }

                    // 2. Fan out outgoing `RollbackSession` binary packets to all open WebRTC DataChannels
                    while let Ok(pkt) = bridge_out_rx.try_recv() {
                        if let Ok(g) = dcs.lock() {
                            for dc in g.values() {
                                if dc.state() == DataChannelState::Open {
                                    let _ = dc.send(&pkt, true);
                                }
                            }
                        }
                    }

                    // 3. Keepalive signaling ping every 10s
                    if last_ping.elapsed() >= Duration::from_secs(10) {
                        last_ping = Instant::now();
                        let _ = ws.send(tungstenite::Message::Text(
                            json!({ "type": "ping", "t": 1.0 }).to_string().into(),
                        ));
                    }

                    // 4. Poll signaling WebSocket messages
                    for _ in 0..8 {
                        match ws.read() {
                            Ok(tungstenite::Message::Text(txt)) => {
                                let Ok(msg) = serde_json::from_str::<Value>(&txt) else {
                                    continue;
                                };
                                match msg.get("type").and_then(Value::as_str) {
                                    Some("welcome") => {
                                        ice_servers = parse_ice_servers(msg.get("ice_servers"));
                                        if let Ok(mut g) = status_bg.lock() {
                                            *g = if is_host {
                                                "WebRTC Host ready (NAT traversal active)".into()
                                            } else {
                                                "WebRTC Peer: negotiating DataChannel...".into()
                                            };
                                        }
                                        // Peer initiates Offer + unreliable unordered DataChannel("emu-netplay")
                                        if !is_host && !peer_offer_sent {
                                            peer_offer_sent = true;
                                            let cfg = RtcConfiguration {
                                                ice_servers: ice_servers.clone(),
                                                ..Default::default()
                                            };
                                            if let Ok(pc) = pcf.create_peer_connection(cfg) {
                                                if let Ok(dc) = pc.create_data_channel(
                                                    "emu-netplay",
                                                    DataChannelInit {
                                                        ordered: false,
                                                        max_retransmits: Some(0),
                                                        ..Default::default()
                                                    },
                                                ) {
                                                    let in_tx = bridge_in_tx.clone();
                                                    dc.on_message(Some(Box::new(move |buf| {
                                                        let _ = in_tx.send(buf.data.to_vec());
                                                    })));
                                                    if let Ok(mut g) = dcs.lock() {
                                                        g.insert("host".into(), dc);
                                                    }
                                                }
                                                let out_ice = ws_outbox.clone();
                                                pc.on_ice_candidate(Some(Box::new(move |cand| {
                                                    let s = json!({
                                                        "type": "signal",
                                                        "to": "host",
                                                        "payload": {
                                                            "type": "ice",
                                                            "candidate": {
                                                                "candidate": cand.candidate(),
                                                                "sdpMid": cand.sdp_mid(),
                                                                "sdpMLineIndex": cand.sdp_mline_index(),
                                                            }
                                                        }
                                                    })
                                                    .to_string();
                                                    if let Ok(mut q) = out_ice.lock() {
                                                        q.push(s);
                                                    }
                                                })));
                                                let st_cs = status_bg.clone();
                                                pc.on_connection_state_change(Some(Box::new(
                                                    move |cs| {
                                                        let lbl = match cs {
                                                            PeerConnectionState::Connected => {
                                                                "WebRTC P2P Connected!"
                                                            }
                                                            PeerConnectionState::Connecting => {
                                                                "WebRTC: connecting P2P..."
                                                            }
                                                            PeerConnectionState::Failed => {
                                                                "WebRTC: ICE failed"
                                                            }
                                                            _ => "WebRTC: idle",
                                                        };
                                                        if let Ok(mut g) = st_cs.lock() {
                                                            *g = lbl.into();
                                                        }
                                                    },
                                                )));
                                                if let Ok(offer) =
                                                    pc.create_offer(OfferOptions::default()).await
                                                {
                                                    let sdp = offer.to_string();
                                                    if pc.set_local_description(offer).await.is_ok()
                                                    {
                                                        let _ = ws.send(tungstenite::Message::Text(
                                                            json!({
                                                                "type": "signal",
                                                                "to": "host",
                                                                "payload": { "type": "offer", "sdp": sdp }
                                                            })
                                                            .to_string()
                                                            .into(),
                                                        ));
                                                    }
                                                }
                                                pcs.insert("host".into(), pc);
                                            }
                                        }
                                    }
                                    Some("signal") => {
                                        let from = msg
                                            .get("from")
                                            .and_then(Value::as_str)
                                            .unwrap_or("host")
                                            .to_string();
                                        let Some(pl) = msg.get("payload") else {
                                            continue;
                                        };
                                        match pl.get("type").and_then(Value::as_str) {
                                            Some("offer") if is_host => {
                                                let Some(sdp) =
                                                    pl.get("sdp").and_then(Value::as_str)
                                                else {
                                                    continue;
                                                };
                                                let cfg = RtcConfiguration {
                                                    ice_servers: ice_servers.clone(),
                                                    ..Default::default()
                                                };
                                                if let Ok(pc) = pcf.create_peer_connection(cfg) {
                                                    let dcs_c = dcs.clone();
                                                    let in_tx = bridge_in_tx.clone();
                                                    let from_dc = from.clone();
                                                    let st_dc = status_bg.clone();
                                                    pc.on_data_channel(Some(Box::new(move |dc| {
                                                        let tx = in_tx.clone();
                                                        dc.on_message(Some(Box::new(move |buf| {
                                                            let _ = tx.send(buf.data.to_vec());
                                                        })));
                                                        if let Ok(mut g) = dcs_c.lock() {
                                                            g.insert(from_dc.clone(), dc);
                                                        }
                                                        if let Ok(mut g) = st_dc.lock() {
                                                            *g = format!(
                                                                "WebRTC P2P Connected ({from_dc})!"
                                                            );
                                                        }
                                                    })));
                                                    let out_ice = ws_outbox.clone();
                                                    let from_ice = from.clone();
                                                    pc.on_ice_candidate(Some(Box::new(
                                                        move |cand| {
                                                            let s = json!({
                                                                "type": "signal",
                                                                "to": from_ice,
                                                                "payload": {
                                                                    "type": "ice",
                                                                    "candidate": {
                                                                        "candidate": cand.candidate(),
                                                                        "sdpMid": cand.sdp_mid(),
                                                                        "sdpMLineIndex": cand.sdp_mline_index(),
                                                                    }
                                                                }
                                                            })
                                                            .to_string();
                                                            if let Ok(mut q) = out_ice.lock() {
                                                                q.push(s);
                                                            }
                                                        },
                                                    )));
                                                    if let Ok(desc) = SessionDescription::parse(
                                                        sdp,
                                                        SdpType::Offer,
                                                    ) {
                                                        if pc
                                                            .set_remote_description(desc)
                                                            .await
                                                            .is_ok()
                                                        {
                                                            if let Ok(ans) = pc
                                                                .create_answer(
                                                                    AnswerOptions::default(),
                                                                )
                                                                .await
                                                            {
                                                                let ans_sdp = ans.to_string();
                                                                if pc
                                                                    .set_local_description(ans)
                                                                    .await
                                                                    .is_ok()
                                                                {
                                                                    let _ = ws.send(
                                                                        tungstenite::Message::Text(
                                                                            json!({
                                                                                "type": "signal",
                                                                                "to": from,
                                                                                "payload": {
                                                                                    "type": "answer",
                                                                                    "sdp": ans_sdp
                                                                                }
                                                                            })
                                                                            .to_string()
                                                                            .into(),
                                                                        ),
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    }
                                                    pcs.insert(from, pc);
                                                }
                                            }
                                            Some("answer") if !is_host => {
                                                if let (Some(pc), Some(sdp)) = (
                                                    pcs.get("host"),
                                                    pl.get("sdp").and_then(Value::as_str),
                                                ) {
                                                    if let Ok(desc) = SessionDescription::parse(
                                                        sdp,
                                                        SdpType::Answer,
                                                    ) {
                                                        let _ =
                                                            pc.set_remote_description(desc).await;
                                                    }
                                                }
                                            }
                                            Some("ice") => {
                                                if let (Some(pc), Some(c)) =
                                                    (pcs.get(&from), pl.get("candidate"))
                                                {
                                                    let cand_s = c
                                                        .get("candidate")
                                                        .and_then(Value::as_str)
                                                        .unwrap_or("");
                                                    let mid = c
                                                        .get("sdpMid")
                                                        .and_then(Value::as_str)
                                                        .unwrap_or("");
                                                    let idx = c
                                                        .get("sdpMLineIndex")
                                                        .and_then(Value::as_i64)
                                                        .unwrap_or(0)
                                                        as i32;
                                                    if let Ok(ic) =
                                                        IceCandidate::parse(mid, idx, cand_s)
                                                    {
                                                        let _ = pc.add_ice_candidate(ic).await;
                                                    }
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                    Some("peer_left") => {
                                        if let Some(pid) = msg.get("peer_id").and_then(Value::as_str)
                                        {
                                            if let Some(pc) = pcs.remove(pid) {
                                                pc.close();
                                            }
                                            if let Ok(mut g) = dcs.lock() {
                                                g.remove(pid);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            Ok(_) => {}
                            Err(tungstenite::Error::Io(e))
                                if e.kind() == std::io::ErrorKind::WouldBlock =>
                            {
                                break;
                            }
                            Err(_) => break,
                        }
                    }

                    tokio::time::sleep(Duration::from_millis(4)).await;
                }

                for (_, pc) in pcs {
                    pc.close();
                }
                let _ = ws.close(None);
            });
        })
        .ok();

    (
        ChannelNetTransport::from_channels(emu_tx, emu_rx, label),
        EmuRtcHandle { stop, status },
    )
}
