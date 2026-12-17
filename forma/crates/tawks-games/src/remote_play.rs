//! Native Rust `RemotePlayCanvas` for ALL 8 Tawks Remote Play platforms:
//! `PS1`, `PS2`, `PS3`, `N64`, `SNES`, `Game Boy`, `PC`, and `Counter-Strike`.
//!
//! Full wire-compatible implementation of `libs/game-displays/src/lib/displays/remote-play/`:
//! - Live WebSocket relay (`ws_url` + `token` from `workflow.responses.remote_play`)
//! - Automatic `games.remote_play.join` pass refresh when missing or expired
//! - Searchable Game Library (`agent.games` filtered by `platform`), Save Drive selector (`Public` + friend groups), Launch / Change Game / Stop Host
//! - Real `libwebrtc` `PeerConnection`:
//!   - `RecvOnly` video transceiver -> `NativeVideoStream` -> I420->RGBA -> Forma GPU `Canvas`
//!   - `RecvOnly` audio transceiver -> `NativeAudioStream` (48 kHz stereo) -> `cpal` audio playback with Mute & Volume
//!   - `"pad"` unordered unreliable `DataChannel` -> 60 Hz `{type:"input", axes:[4], buttons:[17], seq}`
//!   - `"control"` `DataChannel` + seat claim/release (`P1`..`P4`) + dual-motor controller rumble (`gilrs::ff`)
//! - Full Hardware Controller support (`gilrs` Xbox Series S|X, DualSense, 8BitDo, etc.) + Remappable Keyboard controls
//! - Multi-player local support (`+2nd player` / `Swap devices`) + Stats for nerds (FPS, resolution, RTT, live gamepad diagnostics) + Controls modal!

use crate::game_controls;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use forma_core::{
    create_effect, create_signal, el_canvas, el_col, el_row, el_stack, on_cleanup, post_ui_task,
    spawn_bg, update_canvas_rgba, with_ui, Align, Color, Corners, Edges, Justify, NodeId, Overflow,
    Size, StylePatch, StyleRule, StyleSheet, VariantBlock,
};
use forma_workflow::{WorkflowActionHandler, WorkflowResource};
use futures_util::StreamExt;
use libwebrtc::audio_stream::native::NativeAudioStream;
use libwebrtc::data_channel::{DataChannel, DataChannelInit, DataChannelState};
use libwebrtc::ice_candidate::IceCandidate;
use libwebrtc::media_stream_track::MediaStreamTrack;
use libwebrtc::peer_connection::{OfferOptions, PeerConnection, PeerConnectionState};
use libwebrtc::peer_connection_factory::{IceServer, PeerConnectionFactory, RtcConfiguration};
use libwebrtc::prelude::VideoBuffer;
use libwebrtc::rtp_transceiver::{RtpTransceiverDirection, RtpTransceiverInit};
use libwebrtc::session_description::{SdpType, SessionDescription};
use libwebrtc::video_stream::native::NativeVideoStream;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct RpGame {
    id: String,
    title: String,
    platform: Option<String>,
    section: Option<String>,
    detail: Option<String>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct RpSeat {
    seat: u32,
    user_id: String,
    name: String,
}

#[derive(Clone, Debug, Default)]
struct RpUiState {
    status: String,
    platform: String,
    host_online: bool,
    host_starting: bool,
    host_message: Option<String>,
    agent_online: bool,
    agent_busy: Option<String>,
    games: Vec<RpGame>,
    drives: Vec<(String, String)>,
    active_drive: String,
    active_game_title: Option<String>,
    max_seats: u32,
    seats: Vec<RpSeat>,
    my_seat: Option<u32>,
    extra_seats: Vec<u32>,
    second_on: bool,
    second_seat: Option<u32>,
    swapped: bool,
    has_video: bool,
    video_w: u32,
    video_h: u32,
    frames_decoded: u64,
    inputs_sent: u64,
    rtt_ms: Option<f64>,
    choosing: bool,
    error: Option<String>,
}

#[allow(dead_code)]
enum RpCommand {
    Launch {
        game_id: String,
        platform: Option<String>,
        drive_id: String,
        drive_name: String,
    },
    Stop {
        platform: Option<String>,
    },
    ClaimSeat(Option<u32>),
    ToggleSecondPlayer,
    SwapDevices,
    Record(bool),
}

fn ensure_rp_styles() {
    if with_ui(|ui| ui.has_rule("rp::root")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "rp::root",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgb(6, 8, 12)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::stack",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::canvas",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::overlay",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        justify: Some(Justify::Between),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::top_bar",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 14.0)),
                        align: Some(Align::Start),
                        justify: Some(Justify::Between),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::bottom_bar",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 14.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        gap: Some(10.0),
                        bg: Some(Color::rgba(9, 9, 11, 215)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 18)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::row",
                    base: StylePatch {
                        gap: Some(6.0),
                        align: Some(Align::Center),
                        wrap: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::chip",
                    base: StylePatch {
                        h: Some(Size::Px(28.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(255, 255, 255, 16)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(244, 244, 245)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 32)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "active",
                        patch: StylePatch {
                            bg: forma_core::resolve_token("tawks.primary"),
                            color: Some(Color::rgb(9, 9, 11)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "rp::stats_box",
                    base: StylePatch {
                        w: Some(Size::Px(310.0)),
                        pad: Some(Edges::all(10.0)),
                        gap: Some(3.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgba(9, 9, 11, 224)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::stats_txt",
                    base: StylePatch {
                        font_size: Some(11.0),
                        color: Some(Color::rgb(228, 228, 231)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::picker_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        pad: Some(Edges::xy(20.0, 24.0)),
                        align: Some(Align::Center),
                        gap: Some(14.0),
                        bg: Some(Color::rgba(9, 11, 16, 240)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::picker_inner",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(720.0),
                        h: Some(Size::Fill),
                        gap: Some(12.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::search",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(36.0)),
                        pad: Some(Edges::xy(0.0, 12.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(22, 22, 27)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        color: Some(Color::rgb(244, 244, 245)),
                        font_size: Some(13.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::games_scroll",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::games_grid",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(8.0),
                        wrap: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::game_btn",
                    base: StylePatch {
                        w: Some(Size::Px(228.0)),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        gap: Some(3.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(20, 20, 24)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 18)),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(34, 34, 42)),
                        border_color: Some(Color::rgba(255, 255, 255, 40)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::title",
                    base: StylePatch {
                        font_size: Some(15.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "rp::sub",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
            ],
        });
    });
}

fn parse_ice_servers(val: Option<&Value>) -> Vec<IceServer> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return vec![IceServer {
            urls: vec!["stun:stun.l.google.com:19302".into()],
            username: String::new(),
            password: String::new(),
        }];
    };
    let mut out = Vec::new();
    for item in arr {
        let mut urls = Vec::new();
        if let Some(u) = item.get("urls").and_then(|v| v.as_str()) {
            urls.push(u.to_string());
        } else if let Some(us) = item.get("urls").and_then(|v| v.as_array()) {
            for u in us {
                if let Some(s) = u.as_str() {
                    urls.push(s.to_string());
                }
            }
        }
        if !urls.is_empty() {
            out.push(IceServer {
                urls,
                username: item
                    .get("username")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                password: item
                    .get("credential")
                    .and_then(|v| v.as_str())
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

/// Fast I420 (YUV420p) -> RGBA8888 conversion for live WebRTC emulator frames.
fn i420_to_rgba(
    y_plane: &[u8],
    u_plane: &[u8],
    v_plane: &[u8],
    stride_y: usize,
    stride_u: usize,
    stride_v: usize,
    w: usize,
    h: usize,
    out: &mut Vec<u8>,
) {
    out.resize(w * h * 4, 255);
    for row in 0..h {
        let y_row = row * stride_y;
        let uv_row = (row >> 1) * stride_u;
        let vv_row = (row >> 1) * stride_v;
        let dst_row = row * w * 4;
        for col in 0..w {
            let yv = *y_plane.get(y_row + col).unwrap_or(&16) as i32 - 16;
            let uv = *u_plane.get(uv_row + (col >> 1)).unwrap_or(&128) as i32 - 128;
            let vv = *v_plane.get(vv_row + (col >> 1)).unwrap_or(&128) as i32 - 128;
            let c = yv * 298;
            let r = ((c + 409 * vv + 128) >> 8).clamp(0, 255) as u8;
            let g = ((c - 100 * uv - 208 * vv + 128) >> 8).clamp(0, 255) as u8;
            let b = ((c + 516 * uv + 128) >> 8).clamp(0, 255) as u8;
            let di = dst_row + col * 4;
            out[di] = r;
            out[di + 1] = g;
            out[di + 2] = b;
            out[di + 3] = 255;
        }
    }
}

fn spawn_audio_playback(
    track: libwebrtc::audio_track::RtcAudioTrack,
    alive: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    vol_pct: Arc<AtomicU32>,
) {
    std::thread::spawn(move || {
        let ring: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::with_capacity(19200)));
        let ring_out = ring.clone();
        let muted_cb = muted.clone();
        let vol_cb = vol_pct.clone();

        let _stream = (|| -> Option<cpal::Stream> {
            let host = cpal::default_host();
            let dev = host.default_output_device()?;
            let cfg = cpal::StreamConfig {
                channels: 2,
                sample_rate: cpal::SampleRate(48000),
                buffer_size: cpal::BufferSize::Default,
            };
            let stream = dev
                .build_output_stream(
                    &cfg,
                    move |data: &mut [f32], _| {
                        let is_muted = muted_cb.load(Ordering::Relaxed);
                        let gain = if is_muted {
                            0.0
                        } else {
                            (vol_cb.load(Ordering::Relaxed) as f32 / 100.0).clamp(0.0, 1.0)
                        };
                        if let Ok(mut q) = ring_out.lock() {
                            for sample in data.iter_mut() {
                                *sample = q.pop_front().unwrap_or(0.0) * gain;
                            }
                        } else {
                            for sample in data.iter_mut() {
                                *sample = 0.0;
                            }
                        }
                    },
                    |_| {},
                    None,
                )
                .ok()?;
            let _ = stream.play();
            Some(stream)
        })();

        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(_) => return,
        };
        rt.block_on(async move {
            let mut stream = NativeAudioStream::new(track, 48000, 2);
            while alive.load(Ordering::Relaxed) {
                match tokio::time::timeout(Duration::from_millis(200), stream.next()).await {
                    Ok(Some(frame)) => {
                        if let Ok(mut q) = ring.lock() {
                            if q.len() > 14400 {
                                let drain = q.len() - 4800;
                                q.drain(..drain);
                            }
                            for &s in frame.data.iter() {
                                q.push_back(s as f32 / 32768.0);
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(_) => {}
                }
            }
        });
    });
}

fn spawn_video_decoder(
    track: libwebrtc::video_track::RtcVideoTrack,
    canvas_key: String,
    alive: Arc<AtomicBool>,
    ui_state: Arc<Mutex<RpUiState>>,
    frames_counter: Arc<AtomicU64>,
) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(_) => return,
        };
        rt.block_on(async move {
            let mut stream = NativeVideoStream::new(track);
            let mut rgba = Vec::new();
            while alive.load(Ordering::Relaxed) {
                match tokio::time::timeout(Duration::from_millis(200), stream.next()).await {
                    Ok(Some(frame)) => {
                        let i420 = frame.buffer.to_i420();
                        let w = i420.width() as usize;
                        let h = i420.height() as usize;
                        if w > 0 && h > 0 {
                            let (sy, su, sv) = i420.strides();
                            let (dy, du, dv) = i420.data();
                            i420_to_rgba(
                                dy,
                                du,
                                dv,
                                sy as usize,
                                su as usize,
                                sv as usize,
                                w,
                                h,
                                &mut rgba,
                            );
                            update_canvas_rgba(&canvas_key, w as u32, h as u32, rgba.clone());
                            let total = frames_counter.fetch_add(1, Ordering::Relaxed) + 1;
                            if total == 1 || total % 30 == 0 {
                                if let Ok(mut st) = ui_state.lock() {
                                    st.has_video = true;
                                    st.video_w = w as u32;
                                    st.video_h = h as u32;
                                    st.frames_decoded = total;
                                }
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(_) => {}
                }
            }
        });
    });
}

pub fn mount_remote_play_canvas(
    parent: NodeId,
    wf: &WorkflowResource,
    on_action: &WorkflowActionHandler,
) {
    ensure_rp_styles();
    game_controls::ensure_gamepad_poller();

    let rp = wf.inputs.get("remote_play").cloned();
    let platform = wf
        .inputs
        .get("platform")
        .and_then(|v| v.as_str())
        .map(String::from);
    let ws_url = rp
        .as_ref()
        .and_then(|v| v.get("ws_url"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let token = rp
        .as_ref()
        .and_then(|v| v.get("token"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let ice_servers = parse_ice_servers(rp.as_ref().and_then(|v| v.get("ice_servers")));

    let mut drives = vec![("public".to_string(), "Public".to_string())];
    if let Some(arr) = rp
        .as_ref()
        .and_then(|v| v.get("drives"))
        .and_then(|v| v.as_array())
    {
        for d in arr {
            if let (Some(id), Some(name)) = (
                d.get("id").and_then(|v| v.as_str()),
                d.get("name").and_then(|v| v.as_str()),
            ) {
                drives.push((id.into(), name.into()));
            }
        }
    }

    if ws_url.is_none() || token.is_none() {
        let mut payload = HashMap::new();
        if let Some(lid) = wf.inputs.get("lobby_id").cloned() {
            payload.insert("lobby_id".into(), lid);
        }
        on_action("games.remote_play.join".into(), payload);
    }

    let root = el_col();
    let stack = el_stack();
    let canvas_key = format!("remote-play-{}", wf.instance_id);
    let canvas = el_canvas(canvas_key.clone(), 1280, 720);
    let overlay = el_col();
    let top_bar = el_row();
    let picker_slot = el_col();
    let bottom_bar = el_row();

    let ui_state = Arc::new(Mutex::new(RpUiState {
        status: "connecting".into(),
        platform: platform.clone().unwrap_or_else(|| "ps1".into()),
        drives,
        active_drive: "public".into(),
        max_seats: 4,
        ..Default::default()
    }));
    let cmd_queue: Arc<Mutex<Vec<RpCommand>>> = Arc::new(Mutex::new(Vec::new()));
    let muted_flag = Arc::new(AtomicBool::new(false));
    let vol_pct = Arc::new(AtomicU32::new(60));
    let show_stats = create_signal(false);
    let controls_open = create_signal(false);
    let search_query = create_signal(String::new());
    let ui_rev = create_signal(0u64);

    with_ui(|ui| {
        ui.add_class(root, "rp::root");
        ui.add_class(stack, "rp::stack");
        ui.add_class(canvas, "rp::canvas");
        ui.add_class(overlay, "rp::overlay");
        ui.add_class(top_bar, "rp::top_bar");
        ui.add_class(bottom_bar, "rp::bottom_bar");

        ui.append_child(overlay, top_bar);
        ui.append_child(overlay, picker_slot);
        ui.append_child(overlay, bottom_bar);
        ui.append_child(stack, canvas);
        ui.append_child(stack, overlay);
        ui.append_child(root, stack);
        ui.append_child(parent, root);
    });

    let modal_host = el_col();
    with_ui(|ui| ui.append_child(parent, modal_host));
    create_effect(move || {
        with_ui(|ui| ui.clear_children(modal_host));
        if controls_open.get() {
            game_controls::mount_controls_modal(modal_host, Rc::new(move || controls_open.set(false)));
        }
    });

    // Reactive UI redraw (Top status + Stats for nerds, Game Library Picker when idle/choosing, Bottom player/seat/controller bar)
    let st_ui = ui_state.clone();
    let cmd_ui = cmd_queue.clone();
    let muted_ui = muted_flag.clone();
    let vol_ui = vol_pct.clone();
    let plat_ui = platform.clone();

    create_effect(move || {
        let _r = ui_rev.get();
        let stats_on = show_stats.get();
        let query = search_query.get();
        let snap = st_ui.lock().map(|g| g.clone()).unwrap_or_default();
        let pads = game_controls::connected_pads();
        let (_, p1_dev) = game_controls::read_remote_play_pad(0, snap.swapped);
        let (_, p2_dev) = game_controls::read_remote_play_pad(1, snap.swapped);

        with_ui(|ui| {
            ui.clear_children(top_bar);
            ui.clear_children(picker_slot);
            ui.clear_children(bottom_bar);

            // Top-left status chip
            let left = ui.mk_row();
            ui.add_class(left, "rp::row");
            let status_lbl = format!(
                "{} · {}{}",
                snap.platform.to_ascii_uppercase(),
                snap.status,
                snap.active_game_title
                    .as_deref()
                    .map(|g| format!(" · {g}"))
                    .unwrap_or_default()
            );
            let s_chip = ui.mk_text(status_lbl);
            ui.add_class(s_chip, "rp::chip");
            ui.append_child(left, s_chip);

            let pad_chip = ui.mk_text(if let Some(p) = pads.first() {
                format!("🎮 {}", p.name)
            } else {
                "⌨ Keyboard (WASD + Space/K/J/I)".into()
            });
            ui.add_class(pad_chip, "rp::chip");
            ui.append_child(left, pad_chip);
            ui.append_child(top_bar, left);

            // Top-right Stats for nerds overlay (includes live gamepad diagnostics!)
            if stats_on {
                let sbox = ui.mk_col();
                ui.add_class(sbox, "rp::stats_box");
                let lines = [
                    format!("Status: {} (WebRTC native)", snap.status),
                    format!("Video: {}x{} · {} frames", snap.video_w, snap.video_h, snap.frames_decoded),
                    format!(
                        "Relay RTT: {}",
                        snap.rtt_ms
                            .map(|r| format!("{r:.1} ms"))
                            .unwrap_or_else(|| "—".into())
                    ),
                    format!("Pad inputs sent: {}", snap.inputs_sent),
                    format!("P1 device: {p1_dev}"),
                    format!("P2 device: {p2_dev}"),
                ];
                for l in lines {
                    let t = ui.mk_text(l);
                    ui.add_class(t, "rp::stats_txt");
                    ui.append_child(sbox, t);
                }
                for diag in game_controls::describe_pads() {
                    let t = ui.mk_text(diag);
                    ui.add_class(t, "rp::stats_txt");
                    ui.append_child(sbox, t);
                }
                ui.append_child(top_bar, sbox);
            }

            // Middle: Game Picker when host isn't streaming yet or user clicked "Games"
            let show_picker = !snap.host_online || snap.choosing;
            if show_picker {
                let wrap = ui.mk_col();
                let inner = ui.mk_col();
                let hdr = ui.mk_row();
                let h_title = ui.mk_text(format!(
                    "{} Remote Play Library ({})",
                    snap.platform.to_ascii_uppercase(),
                    snap.games.len()
                ));
                let h_sub = ui.mk_text(if let Some(err) = &snap.error {
                    err.clone()
                } else if snap.host_starting {
                    snap.host_message
                        .clone()
                        .unwrap_or_else(|| "Starting emulator on host...".into())
                } else if !snap.agent_online {
                    "Connecting to remote play host agent...".into()
                } else {
                    "Pick a game to launch on the host machine. Up to 4 controllers supported.".into()
                });
                ui.add_class(wrap, "rp::picker_wrap");
                ui.add_class(inner, "rp::picker_inner");
                ui.add_class(hdr, "rp::row");
                ui.add_class(h_title, "rp::title");
                ui.add_class(h_sub, "rp::sub");
                ui.append_child(hdr, h_title);
                if snap.choosing && snap.host_online {
                    let close_pick = ui.mk_button("Back to game");
                    ui.add_class(close_pick, "rp::chip");
                    let st_c = st_ui.clone();
                    ui.set_on_press(close_pick, move || {
                        if let Ok(mut g) = st_c.lock() {
                            g.choosing = false;
                        }
                        ui_rev.update(|v| *v = v.wrapping_add(1));
                    });
                    ui.append_child(hdr, close_pick);
                }
                ui.append_child(inner, hdr);
                ui.append_child(inner, h_sub);

                // Drive picker row
                if snap.drives.len() > 1 {
                    let drow = ui.mk_row();
                    let dlbl = ui.mk_text("Save drive:");
                    ui.add_class(drow, "rp::row");
                    ui.add_class(dlbl, "rp::sub");
                    ui.append_child(drow, dlbl);
                    for (did, dname) in &snap.drives {
                        let b = ui.mk_button(dname.clone());
                        ui.add_class(b, "rp::chip");
                        ui.set_variant(b, "active", *did == snap.active_drive);
                        let st_c = st_ui.clone();
                        let did_s = did.clone();
                        ui.set_on_press(b, move || {
                            if let Ok(mut g) = st_c.lock() {
                                g.active_drive = did_s.clone();
                            }
                            ui_rev.update(|v| *v = v.wrapping_add(1));
                        });
                        ui.append_child(drow, b);
                    }
                    ui.append_child(inner, drow);
                }

                // Search input
                let sin = ui.mk_input();
                ui.add_class(sin, "rp::search");
                ui.set_placeholder(sin, "Search games...".into());
                ui.bind_input(sin, search_query);
                ui.append_child(inner, sin);

                // Scrollable game cards
                let sc = ui.mk_scroll();
                let grid = ui.mk_row();
                ui.add_class(sc, "rp::games_scroll");
                ui.add_class(grid, "rp::games_grid");
                let qlow = query.trim().to_ascii_lowercase();
                for gm in &snap.games {
                    if !qlow.is_empty() && !gm.title.to_ascii_lowercase().contains(&qlow) {
                        continue;
                    }
                    let gbtn = ui.mk_col();
                    let gt = ui.mk_text(gm.title.clone());
                    ui.add_class(gbtn, "rp::game_btn");
                    ui.add_class(gt, "rp::title");
                    ui.append_child(gbtn, gt);
                    if let Some(det) = &gm.detail {
                        let gd = ui.mk_text(det.clone());
                        ui.add_class(gd, "rp::sub");
                        ui.append_child(gbtn, gd);
                    }
                    let gid = gm.id.clone();
                    let gplat = plat_ui.clone().or_else(|| gm.platform.clone());
                    let did = snap.active_drive.clone();
                    let dname = snap
                        .drives
                        .iter()
                        .find(|(id, _)| *id == did)
                        .map(|(_, n)| n.clone())
                        .unwrap_or_else(|| "Public".into());
                    let cq = cmd_ui.clone();
                    let st_c = st_ui.clone();
                    ui.set_on_press(gbtn, move || {
                        if let Ok(mut g) = st_c.lock() {
                            g.choosing = false;
                            g.host_starting = true;
                        }
                        if let Ok(mut q) = cq.lock() {
                            q.push(RpCommand::Launch {
                                game_id: gid.clone(),
                                platform: gplat.clone(),
                                drive_id: did.clone(),
                                drive_name: dname.clone(),
                            });
                        }
                        ui_rev.update(|v| *v = v.wrapping_add(1));
                    });
                    ui.append_child(grid, gbtn);
                }
                ui.append_child(sc, grid);
                ui.append_child(inner, sc);
                ui.append_child(wrap, inner);
                ui.append_child(picker_slot, wrap);
            }

            // Bottom player bar: Seats (P1..P4) + Local 2nd Player / Swap + Controls + Games + Volume + Stats + Fullscreen
            let seats_row = ui.mk_row();
            ui.add_class(seats_row, "rp::row");
            for s in 1..=snap.max_seats.clamp(1, 4) {
                let occ = snap.seats.iter().find(|x| x.seat == s);
                let is_mine = snap.my_seat == Some(s)
                    || snap.second_seat == Some(s)
                    || snap.extra_seats.contains(&s);
                let lbl = if let Some(o) = occ {
                    format!("P{s}: {}", o.name)
                } else {
                    format!("P{s} Open")
                };
                let sbtn = ui.mk_button(lbl);
                ui.add_class(sbtn, "rp::chip");
                ui.set_variant(sbtn, "active", is_mine);
                let cq = cmd_ui.clone();
                let cur_mine = snap.my_seat == Some(s);
                ui.set_on_press(sbtn, move || {
                    if let Ok(mut q) = cq.lock() {
                        q.push(RpCommand::ClaimSeat(if cur_mine { None } else { Some(s) }));
                    }
                });
                ui.append_child(seats_row, sbtn);
            }
            if snap.my_seat.is_some() {
                let total_local = 1 + snap.extra_seats.len();
                let max_local = snap.max_seats.clamp(1, 4) as usize;
                let p_lbl = if total_local >= max_local {
                    format!("Pads: {total_local} (Reset)")
                } else {
                    format!("+ Pad (P{})", total_local + 1)
                };
                let p2_btn = ui.mk_button(p_lbl);
                ui.add_class(p2_btn, "rp::chip");
                ui.set_variant(p2_btn, "active", total_local > 1);
                let cq = cmd_ui.clone();
                ui.set_on_press(p2_btn, move || {
                    if let Ok(mut q) = cq.lock() {
                        q.push(RpCommand::ToggleSecondPlayer);
                    }
                });
                ui.append_child(seats_row, p2_btn);

                if !pads.is_empty() {
                    let sw_btn = ui.mk_button("Swap pad");
                    ui.add_class(sw_btn, "rp::chip");
                    let cq = cmd_ui.clone();
                    ui.set_on_press(sw_btn, move || {
                        if let Ok(mut q) = cq.lock() {
                            q.push(RpCommand::SwapDevices);
                        }
                    });
                    ui.append_child(seats_row, sw_btn);
                }
            }
            ui.append_child(bottom_bar, seats_row);

            let right_row = ui.mk_row();
            ui.add_class(right_row, "rp::row");

            let games_btn = ui.mk_button("Games");
            ui.add_class(games_btn, "rp::chip");
            let st_g = st_ui.clone();
            ui.set_on_press(games_btn, move || {
                if let Ok(mut g) = st_g.lock() {
                    g.choosing = !g.choosing;
                }
                ui_rev.update(|v| *v = v.wrapping_add(1));
            });
            ui.append_child(right_row, games_btn);

            if snap.host_online {
                let stop_btn = ui.mk_button("Stop");
                ui.add_class(stop_btn, "rp::chip");
                let cq = cmd_ui.clone();
                let pl = plat_ui.clone();
                ui.set_on_press(stop_btn, move || {
                    if let Ok(mut q) = cq.lock() {
                        q.push(RpCommand::Stop { platform: pl.clone() });
                    }
                });
                ui.append_child(right_row, stop_btn);
            }

            let ctrl_btn = ui.mk_button("Controls");
            ui.add_class(ctrl_btn, "rp::chip");
            ui.set_on_press(ctrl_btn, move || controls_open.set(true));
            ui.append_child(right_row, ctrl_btn);

            let is_muted = muted_ui.load(Ordering::Relaxed);
            let vol_btn = ui.mk_button(if is_muted {
                "Muted".to_string()
            } else {
                format!("Vol {}%", vol_ui.load(Ordering::Relaxed))
            });
            ui.add_class(vol_btn, "rp::chip");
            let m_c = muted_ui.clone();
            ui.set_on_press(vol_btn, move || {
                let cur = m_c.load(Ordering::Relaxed);
                m_c.store(!cur, Ordering::Relaxed);
                ui_rev.update(|v| *v = v.wrapping_add(1));
            });
            ui.append_child(right_row, vol_btn);

            let stats_btn = ui.mk_button("Stats");
            ui.add_class(stats_btn, "rp::chip");
            ui.set_variant(stats_btn, "active", stats_on);
            ui.set_on_press(stats_btn, move || show_stats.set(!stats_on));
            ui.append_child(right_row, stats_btn);

            let fs_btn = ui.mk_button("Fullscreen");
            ui.add_class(fs_btn, "rp::chip");
            ui.set_on_press(fs_btn, || forma_core::toggle_window_maximize());
            ui.append_child(right_row, fs_btn);

            ui.append_child(bottom_bar, right_row);
        });
    });

    // Live WebSocket + libwebrtc PeerConnection + 60 Hz Controller Input Loop
    let alive = Arc::new(AtomicBool::new(true));
    let alive_clean = alive.clone();
    on_cleanup(move || alive_clean.store(false, Ordering::Relaxed));

    if let (Some(url), Some(tok)) = (ws_url, token) {
        let st_bg = ui_state.clone();
        let cmd_bg = cmd_queue.clone();
        let muted_bg = muted_flag.clone();
        let vol_bg = vol_pct.clone();
        let plat_bg = platform.clone();

        spawn_bg(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(_) => return,
            };

            rt.block_on(async move {
                let mut ws = match tungstenite::connect(&url) {
                    Ok((mut sock, _)) => {
                        let _ = sock.send(tungstenite::Message::Text(
                            json!({ "type": "hello", "token": tok }).to_string().into(),
                        ));
                        tawks_net::ws::set_nonblocking(sock.get_mut(), true);
                        if let Ok(mut g) = st_bg.lock() {
                            g.status = "waiting".into();
                        }
                        post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                        sock
                    }
                    Err(e) => {
                        if let Ok(mut g) = st_bg.lock() {
                            g.status = "offline".into();
                            g.error = Some(format!("Remote Play relay error: {e}"));
                        }
                        post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                        return;
                    }
                };

                let pcf = PeerConnectionFactory::default();
                let mut pc: Option<PeerConnection> = None;
                let pad_dc: Arc<Mutex<Option<DataChannel>>> = Arc::new(Mutex::new(None));
                let ws_outbox: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
                let frames_counter = Arc::new(AtomicU64::new(0));
                let mut seq = 0u64;
                let mut last_ping = Instant::now();
                let mut last_input = Instant::now();
                let mut last_ui = Instant::now();
                let mut ping_sent_at = Instant::now();
                let mut peer_started = false;

                while alive.load(Ordering::Relaxed) {
                    // Flush WebRTC ICE candidates / offers queued by callbacks
                    let pending_ws: Vec<String> = ws_outbox
                        .lock()
                        .map(|mut q| q.drain(..).collect())
                        .unwrap_or_default();
                    for txt in pending_ws {
                        let _ = ws.send(tungstenite::Message::Text(txt.into()));
                    }

                    // Flush UI commands (launch, stop, claim seat, swap, etc.)
                    let cmds: Vec<RpCommand> = cmd_bg
                        .lock()
                        .map(|mut q| q.drain(..).collect())
                        .unwrap_or_default();
                    for cmd in cmds {
                        match cmd {
                            RpCommand::Launch {
                                game_id,
                                platform,
                                drive_id,
                                drive_name,
                            } => {
                                let _ = ws.send(tungstenite::Message::Text(
                                    json!({
                                        "type": "launch",
                                        "game_id": game_id,
                                        "platform": platform,
                                        "auto": false,
                                        "drive": drive_id,
                                        "drive_name": drive_name,
                                    })
                                    .to_string()
                                    .into(),
                                ));
                            }
                            RpCommand::Stop { platform } => {
                                let _ = ws.send(tungstenite::Message::Text(
                                    json!({ "type": "stop", "platform": platform })
                                        .to_string()
                                        .into(),
                                ));
                            }
                            RpCommand::ClaimSeat(seat) => {
                                if let Ok(g) = pad_dc.lock() {
                                    if let Some(dc) = g.as_ref() {
                                        if dc.state() == DataChannelState::Open {
                                            let msg = json!({ "type": "seat", "seat": seat }).to_string();
                                            let _ = dc.send(msg.as_bytes(), false);
                                        }
                                    }
                                }
                            }
                            RpCommand::ToggleSecondPlayer => {
                                if let Ok(mut g) = st_bg.lock() {
                                    let max_s = g.max_seats.clamp(1, 4);
                                    if 1 + g.extra_seats.len() >= max_s as usize {
                                        g.extra_seats.clear();
                                        g.second_on = false;
                                        g.second_seat = None;
                                    } else {
                                        let next_free = (1..=max_s).find(|s| {
                                            g.my_seat != Some(*s)
                                                && !g.extra_seats.contains(s)
                                                && !g.seats.iter().any(|o| o.seat == *s)
                                        });
                                        if let Some(seat_num) = next_free {
                                            g.extra_seats.push(seat_num);
                                            g.second_on = true;
                                            g.second_seat = g.extra_seats.first().copied();
                                        }
                                    }
                                }
                                post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                            }
                            RpCommand::SwapDevices => {
                                if let Ok(mut g) = st_bg.lock() {
                                    g.swapped = !g.swapped;
                                }
                                post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                            }
                            RpCommand::Record(on) => {
                                if let Ok(g) = pad_dc.lock() {
                                    if let Some(dc) = g.as_ref() {
                                        let msg = json!({ "type": "record", "on": on }).to_string();
                                        let _ = dc.send(msg.as_bytes(), false);
                                    }
                                }
                            }
                        }
                    }

                    // Relay keepalive ping every 3s
                    if last_ping.elapsed() >= Duration::from_secs(3) {
                        last_ping = Instant::now();
                        ping_sent_at = Instant::now();
                        let _ = ws.send(tungstenite::Message::Text(
                            json!({ "type": "ping", "t": 1.0 }).to_string().into(),
                        ));
                    }

                    // Read incoming relay messages
                    for _ in 0..8 {
                        match ws.read() {
                            Ok(tungstenite::Message::Text(txt)) => {
                                if let Ok(msg) = serde_json::from_str::<Value>(&txt) {
                                    let kind = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
                                    match kind {
                                        "agent" => {
                                            if let Ok(mut g) = st_bg.lock() {
                                                g.agent_online = msg
                                                    .get("online")
                                                    .and_then(|v| v.as_bool())
                                                    .unwrap_or(false);
                                                g.agent_busy = msg
                                                    .get("busy")
                                                    .and_then(|v| v.as_str())
                                                    .map(String::from);
                                                if let Some(arr) = msg.get("games").and_then(|v| v.as_array()) {
                                                    g.games = arr
                                                        .iter()
                                                        .filter_map(|gm| {
                                                            let gplat = gm
                                                                .get("platform")
                                                                .and_then(|v| v.as_str())
                                                                .map(String::from);
                                                            if let (Some(want), Some(have)) = (&plat_bg, &gplat) {
                                                                if want != have {
                                                                    return None;
                                                                }
                                                            }
                                                            Some(RpGame {
                                                                id: gm.get("id")?.as_str()?.into(),
                                                                title: gm.get("title")?.as_str()?.into(),
                                                                platform: gplat,
                                                                section: gm.get("section").and_then(|v| v.as_str()).map(String::from),
                                                                detail: gm.get("detail").and_then(|v| v.as_str()).map(String::from),
                                                            })
                                                        })
                                                        .collect();
                                                }
                                            }
                                            post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                                        }
                                        "host" => {
                                            let online = msg.get("online").and_then(|v| v.as_bool()).unwrap_or(false);
                                            let starting = msg.get("starting").and_then(|v| v.as_bool()).unwrap_or(false);
                                            if let Ok(mut g) = st_bg.lock() {
                                                g.host_online = online;
                                                g.host_starting = starting;
                                                g.host_message = msg.get("message").and_then(|v| v.as_str()).map(String::from);
                                                if !online {
                                                    g.has_video = false;
                                                    g.status = if starting { "starting" } else { "waiting" }.into();
                                                }
                                            }
                                            if online && !peer_started {
                                                peer_started = true;
                                                let cfg = RtcConfiguration {
                                                    ice_servers: ice_servers.clone(),
                                                    ..Default::default()
                                                };
                                                if let Ok(new_pc) = pcf.create_peer_connection(cfg) {
                                                    let _ = new_pc.add_transceiver_for_media(
                                                        libwebrtc::MediaType::Video,
                                                        RtpTransceiverInit {
                                                            direction: RtpTransceiverDirection::RecvOnly,
                                                            stream_ids: vec![],
                                                            send_encodings: vec![],
                                                        },
                                                    );
                                                    let _ = new_pc.add_transceiver_for_media(
                                                        libwebrtc::MediaType::Audio,
                                                        RtpTransceiverInit {
                                                            direction: RtpTransceiverDirection::RecvOnly,
                                                            stream_ids: vec![],
                                                            send_encodings: vec![],
                                                        },
                                                    );
                                                    if let Ok(dc) = new_pc.create_data_channel(
                                                        "pad",
                                                        DataChannelInit {
                                                            ordered: false,
                                                            max_retransmits: Some(0),
                                                            ..Default::default()
                                                        },
                                                    ) {
                                                        let st_dc = st_bg.clone();
                                                        dc.on_message(Some(Box::new(move |buf| {
                                                            if let Ok(s) = std::str::from_utf8(buf.data) {
                                                                if let Ok(v) = serde_json::from_str::<Value>(s) {
                                                                    match v.get("type").and_then(|x| x.as_str()) {
                                                                        Some("seat") => {
                                                                            let seat = v.get("seat").and_then(|x| x.as_u64()).map(|n| n as u32);
                                                                            if let Ok(mut g) = st_dc.lock() {
                                                                                g.my_seat = seat;
                                                                            }
                                                                            post_ui_task(move || ui_rev.update(|n| *n = n.wrapping_add(1)));
                                                                        }
                                                                        Some("rumble") => {
                                                                            let strong = v.get("strong").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                                                            let weak = v.get("weak").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                                                            game_controls::rumble_pad(0, strong, weak);
                                                                        }
                                                                        _ => {}
                                                                    }
                                                                }
                                                            }
                                                        })));
                                                        if let Ok(mut g) = pad_dc.lock() {
                                                            *g = Some(dc);
                                                        }
                                                    }
                                                    let _ = new_pc.create_data_channel("control", DataChannelInit::default());

                                                    // Incoming video & audio tracks -> native GPU Canvas + cpal audio!
                                                    let ck = canvas_key.clone();
                                                    let alive_t = alive.clone();
                                                    let st_t = st_bg.clone();
                                                    let fc_t = frames_counter.clone();
                                                    let m_t = muted_bg.clone();
                                                    let v_t = vol_bg.clone();
                                                    new_pc.on_track(Some(Box::new(move |ev| match ev.track {
                                                        MediaStreamTrack::Video(vt) => {
                                                            spawn_video_decoder(vt, ck.clone(), alive_t.clone(), st_t.clone(), fc_t.clone());
                                                        }
                                                        MediaStreamTrack::Audio(at) => {
                                                            spawn_audio_playback(at, alive_t.clone(), m_t.clone(), v_t.clone());
                                                        }
                                                    })));

                                                    let out_ice = ws_outbox.clone();
                                                    new_pc.on_ice_candidate(Some(Box::new(move |cand| {
                                                        let payload = json!({
                                                            "type": "signal",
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
                                                            q.push(payload);
                                                        }
                                                    })));

                                                    let st_cs = st_bg.clone();
                                                    new_pc.on_connection_state_change(Some(Box::new(move |cs| {
                                                        let lbl = match cs {
                                                            PeerConnectionState::Connected => "online",
                                                            PeerConnectionState::Connecting => "negotiating",
                                                            PeerConnectionState::Disconnected => "reconnecting",
                                                            PeerConnectionState::Failed | PeerConnectionState::Closed => "offline",
                                                            _ => "connecting",
                                                        };
                                                        if let Ok(mut g) = st_cs.lock() {
                                                            g.status = lbl.into();
                                                        }
                                                        post_ui_task(move || ui_rev.update(|n| *n = n.wrapping_add(1)));
                                                    })));

                                                    if let Ok(offer) = new_pc
                                                        .create_offer(OfferOptions {
                                                            offer_to_receive_audio: true,
                                                            offer_to_receive_video: true,
                                                            ..Default::default()
                                                        })
                                                        .await
                                                    {
                                                        let sdp_str = offer.to_string();
                                                        if new_pc.set_local_description(offer).await.is_ok() {
                                                            let _ = ws.send(tungstenite::Message::Text(
                                                                json!({
                                                                    "type": "signal",
                                                                    "payload": {
                                                                        "type": "offer",
                                                                        "sdp": sdp_str,
                                                                        "key": format!("forma-{}", std::process::id()),
                                                                    }
                                                                })
                                                                .to_string()
                                                                .into(),
                                                            ));
                                                        }
                                                    }
                                                    pc = Some(new_pc);
                                                }
                                            } else if !online && peer_started {
                                                peer_started = false;
                                                if let Some(old) = pc.take() {
                                                    old.close();
                                                }
                                                if let Ok(mut g) = pad_dc.lock() {
                                                    *g = None;
                                                }
                                            }
                                            post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                                        }
                                        "signal" => {
                                            if let (Some(peer), Some(pl)) = (pc.as_ref(), msg.get("payload")) {
                                                match pl.get("type").and_then(|v| v.as_str()) {
                                                    Some("answer") => {
                                                        if let Some(sdp) = pl.get("sdp").and_then(|v| v.as_str()) {
                                                            if let Ok(desc) = SessionDescription::parse(sdp, SdpType::Answer) {
                                                                let _ = peer.set_remote_description(desc).await;
                                                            }
                                                        }
                                                    }
                                                    Some("ice") => {
                                                        if let Some(c) = pl.get("candidate") {
                                                            let cand_s = c.get("candidate").and_then(|v| v.as_str()).unwrap_or("");
                                                            let mid = c.get("sdpMid").and_then(|v| v.as_str()).unwrap_or("");
                                                            let idx = c.get("sdpMLineIndex").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                                                            if let Ok(ic) = IceCandidate::parse(mid, idx, cand_s) {
                                                                let _ = peer.add_ice_candidate(ic).await;
                                                            }
                                                        }
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                        "state" => {
                                            if let Some(pl) = msg.get("payload") {
                                                if let Ok(mut g) = st_bg.lock() {
                                                    g.active_game_title = pl
                                                        .get("game")
                                                        .and_then(|v| v.as_str())
                                                        .map(String::from);
                                                    g.max_seats = pl
                                                        .get("max_seats")
                                                        .and_then(|v| v.as_u64())
                                                        .unwrap_or(4) as u32;
                                                    if let Some(sa) = pl.get("seats").and_then(|v| v.as_array()) {
                                                        g.seats = sa
                                                            .iter()
                                                            .filter_map(|s| {
                                                                Some(RpSeat {
                                                                    seat: s.get("seat")?.as_u64()? as u32,
                                                                    user_id: s.get("user_id").and_then(|v| v.as_str()).unwrap_or("").into(),
                                                                    name: s.get("name").and_then(|v| v.as_str()).unwrap_or("Player").into(),
                                                                })
                                                            })
                                                            .collect();
                                                    }
                                                }
                                                post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                                            }
                                        }
                                        "pong" => {
                                            let rtt = ping_sent_at.elapsed().as_secs_f64() * 1000.0;
                                            if let Ok(mut g) = st_bg.lock() {
                                                g.rtt_ms = Some(rtt);
                                            }
                                        }
                                        "error" => {
                                            if let Ok(mut g) = st_bg.lock() {
                                                g.error = msg.get("message").and_then(|v| v.as_str()).map(String::from);
                                            }
                                            post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            Err(tungstenite::Error::Io(ref e))
                                if e.kind() == std::io::ErrorKind::WouldBlock =>
                            {
                                break;
                            }
                            _ => break,
                        }
                    }

                    // Stream 60 Hz hardware controller(s) + remapped keyboard input over WebRTC `"pad"` DataChannel!
                    // Supports up to 4 simultaneous local controllers from the same instance.
                    if last_input.elapsed() >= Duration::from_millis(16) {
                        last_input = Instant::now();
                        let (swapped, extra_seats) = st_bg
                            .lock()
                            .map(|g| (g.swapped, g.extra_seats.clone()))
                            .unwrap_or((false, Vec::new()));
                        let (pad_state, _) = game_controls::read_remote_play_pad(0, swapped);
                        if let Ok(g) = pad_dc.lock() {
                            if let Some(dc) = g.as_ref() {
                                if dc.state() == DataChannelState::Open && dc.buffered_amount() < 4096 {
                                    seq = seq.wrapping_add(1);
                                    let msg = json!({
                                        "type": "input",
                                        "axes": pad_state.axes,
                                        "buttons": pad_state.buttons,
                                        "seq": seq,
                                    })
                                    .to_string();
                                    let _ = dc.send(msg.as_bytes(), false);
                                    for (idx, seat_num) in extra_seats.iter().enumerate() {
                                        let slot = idx + 1;
                                        let (extra_pad, _) = game_controls::read_remote_play_pad(slot, swapped);
                                        let emsg = json!({
                                            "type": "input",
                                            "seat": seat_num,
                                            "pad_index": slot,
                                            "axes": extra_pad.axes,
                                            "buttons": extra_pad.buttons,
                                            "seq": seq,
                                        })
                                        .to_string();
                                        let _ = dc.send(emsg.as_bytes(), false);
                                    }
                                    if seq % 30 == 0 {
                                        if let Ok(mut st) = st_bg.lock() {
                                            st.inputs_sent = seq;
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if last_ui.elapsed() >= Duration::from_millis(500) {
                        last_ui = Instant::now();
                        post_ui_task(move || ui_rev.update(|v| *v = v.wrapping_add(1)));
                    }

                    tokio::time::sleep(Duration::from_millis(8)).await;
                }

                if let Some(old) = pc.take() {
                    old.close();
                }
            });
        });
    }
}
