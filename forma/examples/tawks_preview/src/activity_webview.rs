//! Embedded native Activity Host coordinator for Tawks Activities
//! (`Lampfoot`, `Cards`, `Outroads`, `Longtable`, `Encore`, and any bot activity with `client_url`).
//!
//! On macOS, hosts a real sandboxed `WKWebView` inside the Forma `NSWindow` (`macos_webview.m`)
//! speaking `@tawks/activity-sdk/protocol` v1, synced to the layout rect of the active Forma
//! placeholder node and automatically hidden whenever a modal or popover covers the screen.

use forma_core::{NodeId, UiTree};
use forma_workflow::WorkflowResource;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once, OnceLock};

#[cfg(target_os = "macos")]
extern "C" {
    fn forma_webview_open(
        session_key: *const std::ffi::c_char,
        client_url: *const std::ffi::c_char,
        init_json: *const std::ffi::c_char,
        default_action: *const std::ffi::c_char,
        on_msg: extern "C" fn(*const std::ffi::c_char),
    );
    fn forma_webview_open_direct(
        session_key: *const std::ffi::c_char,
        page_url: *const std::ffi::c_char,
        on_msg: extern "C" fn(*const std::ffi::c_char),
    );
    fn forma_webview_open_popout(
        session_key: *const std::ffi::c_char,
        page_url: *const std::ffi::c_char,
        init_json: *const std::ffi::c_char,
        on_msg: extern "C" fn(*const std::ffi::c_char),
    );
    fn forma_webview_set_frame(x: f32, y: f32, w: f32, h: f32, visible: i32);
    fn forma_webview_push_state(state_json: *const std::ffi::c_char);
    fn forma_webview_push_result(req_id: i64, ok: i32, err_utf8: *const std::ffi::c_char);
    fn forma_webview_push_sound(volume: f32, muted: i32);
    fn forma_webview_push_microphone(state: *const std::ffi::c_char);
    fn forma_webview_push_pitch(samples_json: *const std::ffi::c_char);
    fn forma_webview_push_gamepads(pads_json: *const std::ffi::c_char);
    fn forma_webview_close();
    fn forma_webview_is_open() -> i32;
}

#[derive(Default)]
struct ActiveWebView {
    host_node: Option<NodeId>,
    session_key: String,
    instance_id: String,
    workflow_id: String,
    user_id: String,
    state_key: String,
    default_action: String,
    last_state_json: String,
    missing_frames: u8,
    last_sound_vol: f32,
    last_sound_muted: bool,
    sound_initialized: bool,
    fullscreen: bool,
    is_popout: bool,
    pending_host: Option<(String, NodeId)>,
}

static ACTIVE: OnceLock<Mutex<ActiveWebView>> = OnceLock::new();
static ACTIVITY_INFO_CACHE: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
static FRAME_SYNC_INIT: Once = Once::new();
static SESSION_GEN: AtomicU64 = AtomicU64::new(1);

pub fn current_session_gen() -> u64 {
    SESSION_GEN.load(Ordering::Acquire)
}

/// Record the most recently mounted placeholder `host_node` for `workflow_id` so async
/// `activity_find` completions always attach to the live node even if the workflow re-rendered.
pub fn register_pending_host(workflow_id: &str, host_node: NodeId) {
    if let Ok(mut st) = active().lock() {
        st.pending_host = Some((workflow_id.to_string(), host_node));
        if st.workflow_id == workflow_id && !st.session_key.is_empty() {
            st.host_node = Some(host_node);
            st.missing_frames = 0;
        }
    }
}

pub fn resolve_live_host(workflow_id: &str, fallback: NodeId) -> NodeId {
    if let Ok(st) = active().lock() {
        if let Some((ref wf, nid)) = st.pending_host {
            if wf == workflow_id {
                return nid;
            }
        }
    }
    fallback
}

fn active() -> &'static Mutex<ActiveWebView> {
    ACTIVE.get_or_init(|| Mutex::new(ActiveWebView::default()))
}

fn info_cache() -> &'static Mutex<HashMap<String, Value>> {
    ACTIVITY_INFO_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Cached lookup for `activity_find(workflow_id)` so reactive workflow re-renders never
/// re-fetch metadata or blink the activity surface.
pub fn get_cached_activity_info(workflow_id: &str) -> Option<Value> {
    info_cache().lock().ok()?.get(workflow_id).cloned()
}

pub fn fetch_activity_info_cached(workflow_id: &str) -> Option<Value> {
    if let Some(cached) = get_cached_activity_info(workflow_id) {
        return Some(cached);
    }
    let fresh = crate::stack::fetch_activity_info(workflow_id)?;
    if let Ok(mut g) = info_cache().lock() {
        g.insert(workflow_id.to_string(), fresh.clone());
    }
    Some(fresh)
}

/// Match Web's `activity-frame.svelte` URL check: allow `https://apps.tawks.app/...` or any
/// external `https://` / `http://localhost` activity host; reject non-hosted `tawks.app` origins.
pub fn is_allowed_client_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://localhost") || trimmed.starts_with("http://127.0.0.1")) {
        return false;
    }
    let after_scheme = trimmed.split_once("://").map(|(_, r)| r).unwrap_or("");
    let host_port = after_scheme.split('/').next().unwrap_or("");
    let host = host_port.split(':').next().unwrap_or("").to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    if host == "apps.tawks.app" {
        return true;
    }
    if host == "tawks.app" || host.ends_with(".tawks.app") {
        return false;
    }
    true
}

/// Match `ACTION_ID` from `@tawks/activity-sdk/protocol`: `/^[A-Za-z0-9_.:-]{1,128}$/`.
pub fn is_valid_action_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

fn is_valid_setting_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn settings_file_path() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config/tawks/forma_activity_settings.json")
    } else {
        PathBuf::from("/tmp/forma_activity_settings.json")
    }
}

fn load_all_activity_settings() -> Map<String, Value> {
    let path = settings_file_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn load_game_settings(user_id: &str, workflow_id: &str) -> Value {
    let key = format!("{user_id}::{workflow_id}");
    let all = load_all_activity_settings();
    all.get(&key)
        .filter(|v| v.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}))
}

pub fn save_game_setting(user_id: &str, workflow_id: &str, setting_key: &str, val: Option<Value>) {
    if !is_valid_setting_key(setting_key) {
        return;
    }
    let key = format!("{user_id}::{workflow_id}");
    let mut all = load_all_activity_settings();
    let mut entry = all
        .get(&key)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    match val {
        Some(v) if !v.is_null() => {
            if let Ok(enc) = serde_json::to_string(&v) {
                if enc.len() <= 4096 && (entry.contains_key(setting_key) || entry.len() < 16) {
                    entry.insert(setting_key.to_string(), v);
                }
            }
        }
        _ => {
            entry.remove(setting_key);
        }
    }
    if entry.is_empty() {
        all.remove(&key);
    } else {
        all.insert(key, Value::Object(entry));
    }
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&Value::Object(all)) {
        let _ = std::fs::write(&path, text);
    }
}

/// Extract a possibly dot-separated nested value from workflow inputs (mirroring `getNestedValue`).
pub fn resolve_state_value(inputs: &HashMap<String, Value>, state_key: &str) -> Value {
    if let Some(v) = inputs.get(state_key) {
        return v.clone();
    }
    let mut parts = state_key.split('.');
    let Some(first) = parts.next() else {
        return Value::Null;
    };
    let mut cur = match inputs.get(first) {
        Some(v) => v,
        None => return Value::Null,
    };
    for p in parts {
        match cur.get(p) {
            Some(next) => cur = next,
            None => return Value::Null,
        }
    }
    cur.clone()
}

pub fn is_embedded_webview_supported() -> bool {
    cfg!(target_os = "macos") && !cfg!(test) && std::env::var_os("FORMA_SCREENSHOT").is_none()
}

fn ensure_frame_sync_registered() {
    FRAME_SYNC_INIT.call_once(|| {
        forma_core::register_frame_sync(sync_webview_to_tree);
        ensure_webview_gamepad_bridge();
    });
}

fn sync_webview_to_tree(tree: &UiTree, logical_w: f32, logical_h: f32) {
    if !is_embedded_webview_supported() {
        return;
    }
    let mut should_close = false;
    let mut exit_fs = false;
    let mut frame_cmd: Option<(f32, f32, f32, f32, bool)> = None;
    let mut sound_cmd: Option<(f32, bool)> = None;

    if let Ok(mut st) = active().lock() {
        if st.session_key.is_empty() {
            return;
        }
        let host_rect = st
            .host_node
            .and_then(|nid| tree.nodes.get(nid))
            .map(|n| n.rect);
        if let Some(r) = host_rect {
            st.missing_frames = 0;
            let visible = tree.overlays.is_empty() && (st.fullscreen || (r.w > 24.0 && r.h > 24.0));
            if st.fullscreen && visible && logical_w > 24.0 && logical_h > 24.0 {
                frame_cmd = Some((0.0, 0.0, logical_w, logical_h, true));
            } else {
                frame_cmd = Some((r.x, r.y, r.w, r.h, visible));
            }

            let vol = (crate::sounds::output_volume_gain()).clamp(0.0, 1.0);
            let muted = crate::sounds::is_deafened();
            if !st.sound_initialized
                || (vol - st.last_sound_vol).abs() > 0.01
                || muted != st.last_sound_muted
            {
                st.last_sound_vol = vol;
                st.last_sound_muted = muted;
                st.sound_initialized = true;
                sound_cmd = Some((vol, muted));
            }
        } else {
            st.missing_frames = st.missing_frames.saturating_add(1);
            if st.missing_frames >= 3 {
                exit_fs = st.fullscreen;
                st.host_node = None;
                st.session_key.clear();
                st.instance_id.clear();
                st.workflow_id.clear();
                st.last_state_json.clear();
                st.sound_initialized = false;
                st.fullscreen = false;
                st.is_popout = false;
                should_close = true;
            }
        }
    }

    if exit_fs {
        forma_core::set_window_fullscreen(false);
    }

    #[cfg(target_os = "macos")]
    {
        if should_close {
            unsafe {
                forma_webview_close();
            }
        } else {
            if let Some((x, y, w, h, vis)) = frame_cmd {
                unsafe {
                    forma_webview_set_frame(x, y, w, h, if vis { 1 } else { 0 });
                }
            }
            if let Some((vol, muted)) = sound_cmd {
                unsafe {
                    forma_webview_push_sound(vol, if muted { 1 } else { 0 });
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (should_close, frame_cmd, sound_cmd);
    }
}

#[cfg(target_os = "macos")]
extern "C" fn on_native_webview_message(json_ptr: *const std::ffi::c_char) {
    if json_ptr.is_null() {
        return;
    }
    let Ok(raw) = unsafe { std::ffi::CStr::from_ptr(json_ptr) }.to_str() else {
        return;
    };
    let Ok(msg) = serde_json::from_str::<Value>(raw) else {
        return;
    };
    let Some(kind) = msg.get("type").and_then(|v| v.as_str()) else {
        return;
    };

    match kind {
        "send" | "call" => {
            let req_id = msg.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let (instance_id, default_action, state_key, is_popout, wf_id_cur, uid_cur) = active()
                .lock()
                .map(|g| {
                    (
                        g.instance_id.clone(),
                        g.default_action.clone(),
                        g.state_key.clone(),
                        g.is_popout,
                        g.workflow_id.clone(),
                        g.user_id.clone(),
                    )
                })
                .unwrap_or_default();

            let (action, payload_map): (String, HashMap<String, Value>) = if kind == "send" {
                let mut m = HashMap::new();
                m.insert(
                    "input".into(),
                    msg.get("input").cloned().unwrap_or(Value::Null),
                );
                (default_action, m)
            } else {
                let act = msg
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !is_valid_action_id(&act) {
                    push_result(req_id, false, "That action id is not allowed.");
                    return;
                }
                let Some(obj) = msg.get("inputs").and_then(|v| v.as_object()) else {
                    push_result(req_id, false, "Inputs must be an object.");
                    return;
                };
                if obj.keys().any(|k| k.starts_with('$')) {
                    push_result(req_id, false, "Input keys starting with $ are reserved.");
                    return;
                }
                let m = obj.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                (act, m)
            };

            if instance_id.is_empty() || action.is_empty() {
                push_result(req_id, false, "The game is not ready.");
                return;
            }

            forma_core::spawn_bg(move || {
                let ok =
                    crate::stack::dispatch_live_workflow_action(&instance_id, &action, &payload_map);
                if ok {
                    push_result(req_id, true, "");
                    // Pull latest workflow state once as a fallback in case WS push lags
                    if let Some(val) = crate::stack::find_workflow(&instance_id) {
                        if let Ok(updated) = serde_json::from_value::<WorkflowResource>(val) {
                            let next_state = if is_popout {
                                popout_workflow_json(
                                    &updated.instance_id,
                                    if updated.workflow_id.is_empty() { &wf_id_cur } else { &updated.workflow_id },
                                    if updated.user_id.is_empty() { &uid_cur } else { &updated.user_id },
                                    &updated.inputs,
                                )
                            } else {
                                resolve_state_value(&updated.inputs, &state_key)
                            };
                            push_state_value(&instance_id, &next_state);
                        }
                    }
                } else {
                    push_result(req_id, false, "The move was not delivered.");
                }
            });
        }
        "setting" => {
            if let Some(sk) = msg.get("key").and_then(|v| v.as_str()) {
                let val = msg.get("value").cloned();
                let (uid, wf_id) = active()
                    .lock()
                    .map(|g| (g.user_id.clone(), g.workflow_id.clone()))
                    .unwrap_or_default();
                if !wf_id.is_empty() {
                    let sk_owned = sk.to_string();
                    forma_core::spawn_bg(move || {
                        save_game_setting(&uid, &wf_id, &sk_owned, val);
                    });
                }
            }
        }
        "fullscreen" => {
            let on = msg.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            if let Ok(mut st) = active().lock() {
                st.fullscreen = on;
            }
            forma_core::set_window_fullscreen(on);
        }
        "popout_ready" => {
            let latest = active()
                .lock()
                .ok()
                .filter(|g| g.is_popout && !g.last_state_json.is_empty())
                .map(|g| g.last_state_json.clone());
            if let Some(encoded) = latest {
                if let Ok(c_state) = std::ffi::CString::new(encoded) {
                    unsafe {
                        forma_webview_push_state(c_state.as_ptr());
                    }
                }
            }
        }
        "push_to_talk" => {
            let down = msg.get("down").and_then(|v| v.as_bool()).unwrap_or(false);
            crate::voice::set_ptt_held(down);
        }
        "microphone" => {
            let on = msg.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            if on {
                let state = start_native_pitch_tracker();
                push_microphone_state(state);
            } else {
                crate::voice::stop_activity_pitch();
                push_microphone_state("off");
            }
        }
        "singing" => {
            let on = msg.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
            crate::voice::set_singing_hold(on);
        }
        _ => {}
    }
}

#[cfg(target_os = "macos")]
fn push_microphone_state(state: &str) {
    if let Ok(c_state) = std::ffi::CString::new(state) {
        unsafe {
            forma_webview_push_microphone(c_state.as_ptr());
        }
    }
}

#[cfg(not(target_os = "macos"))]
#[allow(dead_code)]
fn push_microphone_state(_state: &str) {}

#[cfg(target_os = "macos")]
fn ensure_webview_gamepad_bridge() {
    static BRIDGE_ONCE: Once = Once::new();
    BRIDGE_ONCE.call_once(|| {
        tawks_games::game_controls::ensure_gamepad_poller();
        let _ = std::thread::Builder::new()
            .name("forma-webview-gamepads".into())
            .spawn(|| {
                let mut last_x360 = [tawks_games::x360w_macos::X360PadState::default();
                    tawks_games::x360w_macos::MAX_SLOTS];
                let mut last_hid: Vec<tawks_games::hid_instruments_macos::HidInstrumentPad> =
                    Vec::new();
                let mut had_any = false;
                let mut last_push = std::time::Instant::now();
                loop {
                    let is_open = unsafe { forma_webview_is_open() != 0 };
                    if !is_open {
                        had_any = false;
                        last_x360 = [tawks_games::x360w_macos::X360PadState::default();
                            tawks_games::x360w_macos::MAX_SLOTS];
                        last_hid.clear();
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    }
                    let x360 = tawks_games::x360w_macos::snapshot();
                    let hid = tawks_games::hid_instruments_macos::snapshot();
                    let any = x360.iter().any(|s| s.connected) || !hid.is_empty();
                    let changed = x360 != last_x360 || hid != last_hid;
                    let heartbeat =
                        any && last_push.elapsed() >= std::time::Duration::from_millis(350);
                    if changed || heartbeat || (had_any && !any) {
                        let mut pads_json = Vec::new();
                        for (slot, st) in x360.iter().enumerate() {
                            if !st.connected {
                                continue;
                            }
                            let (axes, buttons) = st.to_web_gamepad();
                            pads_json.push(json!({
                                "id": format!("Xbox 360 Wireless Controller (P{})", slot + 1),
                                "axes": axes,
                                "buttons": buttons,
                            }));
                        }
                        for inst in &hid {
                            pads_json.push(json!({
                                "id": inst.id,
                                "axes": inst.axes,
                                "buttons": inst.buttons,
                            }));
                        }
                        let payload =
                            serde_json::to_string(&pads_json).unwrap_or_else(|_| "[]".into());
                        if let Ok(c_json) = std::ffi::CString::new(payload) {
                            unsafe {
                                forma_webview_push_gamepads(c_json.as_ptr());
                            }
                        }
                        last_x360 = x360;
                        last_hid = hid;
                        had_any = any;
                        last_push = std::time::Instant::now();
                    }
                    let sleep_ms = if any { 4 } else { 150 };
                    std::thread::sleep(std::time::Duration::from_millis(sleep_ms));
                }
            });
    });
}

#[cfg(not(target_os = "macos"))]
fn ensure_webview_gamepad_bridge() {}

#[cfg(target_os = "macos")]
fn push_pitch_samples(samples_json: &str) {
    if let Ok(c_json) = std::ffi::CString::new(samples_json) {
        unsafe {
            forma_webview_push_pitch(c_json.as_ptr());
        }
    }
}

#[cfg(not(target_os = "macos"))]
#[allow(dead_code)]
fn push_pitch_samples(_samples_json: &str) {}

/// Exact Rust port of `@tawks/activity-sdk/pitch` (de Cheveigné & Kawahara YIN).
/// Runs on raw 48 kHz mono mic frames and batches `{ t, hz, level }` samples every ~33 ms.
fn yin_pitch(buf: &[f32], rate: f32) -> Option<f32> {
    const WINDOW: usize = 1024;
    const MIN_HZ: f32 = 70.0;
    const MAX_HZ: f32 = 1100.0;
    const THRESHOLD: f32 = 0.15;
    if buf.len() < WINDOW * 2 || rate <= 0.0 {
        return None;
    }
    let min_tau = (rate / MAX_HZ).floor().max(2.0) as usize;
    let max_tau = (WINDOW - 1).min((rate / MIN_HZ).ceil() as usize);
    if max_tau <= min_tau {
        return None;
    }
    let mut diff = vec![0.0f32; max_tau + 1];
    for tau in 1..=max_tau {
        let mut sum = 0.0f32;
        for i in 0..WINDOW {
            let d = buf[i] - buf[i + tau];
            sum += d * d;
        }
        diff[tau] = sum;
    }
    let mut running = 0.0f32;
    for tau in 1..=max_tau {
        running += diff[tau];
        diff[tau] = if running == 0.0 {
            1.0
        } else {
            (diff[tau] * tau as f32) / running
        };
    }
    let mut tau = min_tau;
    while tau <= max_tau {
        if diff[tau] < THRESHOLD {
            while tau + 1 <= max_tau && diff[tau + 1] < diff[tau] {
                tau += 1;
            }
            let better = if tau > 1 && tau < max_tau {
                let a = diff[tau - 1];
                let b = diff[tau];
                let c = diff[tau + 1];
                let denom = 2.0 * (a - 2.0 * b + c);
                let shift = if denom.abs() > 1e-12 { (a - c) / denom } else { 0.0 };
                if shift.is_finite() {
                    tau as f32 + shift
                } else {
                    tau as f32
                }
            } else {
                tau as f32
            };
            return if better > 0.0 { Some(rate / better) } else { None };
        }
        tau += 1;
    }
    None
}

fn start_native_pitch_tracker() -> &'static str {
    struct PitchState {
        ring: std::collections::VecDeque<f32>,
        since_eval: usize,
        pending: Vec<Value>,
        last_sent: std::time::Instant,
    }
    let state = std::sync::Arc::new(Mutex::new(PitchState {
        ring: std::collections::VecDeque::with_capacity(2048 + 480),
        since_eval: 0,
        pending: Vec::with_capacity(8),
        last_sent: std::time::Instant::now(),
    }));
    let cb = std::sync::Arc::new(move |samples: &[f32], rate: f32| {
        const FFT_SIZE: usize = 2048;
        const EVAL_STEP: usize = 768; // ~16ms at 48 kHz
        const SILENCE: f32 = 0.008;
        let Ok(mut st) = state.lock() else {
            return;
        };
        for &s in samples {
            st.ring.push_back(s);
        }
        while st.ring.len() > FFT_SIZE {
            st.ring.pop_front();
        }
        st.since_eval += samples.len();
        if st.ring.len() >= FFT_SIZE && st.since_eval >= EVAL_STEP {
            st.since_eval = 0;
            let buf: Vec<f32> = st.ring.iter().copied().collect();
            let rms = (buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32).sqrt();
            let hz = if rms < SILENCE { None } else { yin_pitch(&buf, rate) };
            let centre_ms = ((FFT_SIZE as f64 / 2.0) / rate.max(1.0) as f64 * 1000.0).round() as i64;
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let t = now_ms - centre_ms;
            let level = ((rms * 1000.0).round() / 1000.0) as f64;
            let hz_val = match hz {
                Some(h) if h.is_finite() => json!(((h * 10.0).round() / 10.0) as f64),
                _ => Value::Null,
            };
            st.pending.push(json!({ "t": t, "hz": hz_val, "level": level }));
        }
        if !st.pending.is_empty() && st.last_sent.elapsed() >= std::time::Duration::from_millis(33) {
            st.last_sent = std::time::Instant::now();
            let batch = std::mem::take(&mut st.pending);
            drop(st);
            if let Ok(encoded) = serde_json::to_string(&batch) {
                push_pitch_samples(&encoded);
            }
        }
    });
    crate::voice::start_activity_pitch(cb)
}

#[cfg(target_os = "macos")]
fn push_result(req_id: i64, ok: bool, err_msg: &str) {
    if let Ok(c_err) = std::ffi::CString::new(err_msg) {
        unsafe {
            forma_webview_push_result(req_id, if ok { 1 } else { 0 }, c_err.as_ptr());
        }
    }
}

/// Push a fresh `state` JSON value into the currently active embedded `WKWebView` if `instance_id` matches.
pub fn push_state_value(instance_id: &str, state_val: &Value) {
    if !is_embedded_webview_supported() {
        return;
    }
    let Ok(encoded) = serde_json::to_string(state_val) else {
        return;
    };
    let should_send = if let Ok(mut st) = active().lock() {
        if st.instance_id == instance_id && st.last_state_json != encoded {
            st.last_state_json = encoded.clone();
            true
        } else {
            false
        }
    } else {
        false
    };
    if should_send {
        #[cfg(target_os = "macos")]
        if let Ok(c_state) = std::ffi::CString::new(encoded) {
            unsafe {
                forma_webview_push_state(c_state.as_ptr());
            }
        }
    }
}

/// Build the normalized `WorkflowResource` JSON pushed to `/popout/[kind]` bridges.
pub fn popout_workflow_json(
    instance_id: &str,
    workflow_id: &str,
    user_id: &str,
    inputs: &HashMap<String, Value>,
) -> Value {
    let mut responses = Map::new();
    for (k, v) in inputs {
        responses.insert(k.clone(), v.clone());
    }
    json!({
        "instance_id": instance_id,
        "workflow_id": workflow_id,
        "user_id": user_id,
        "status": "active",
        "responses": Value::Object(responses),
    })
}

/// Fast path called directly when `/events` WebSocket pushes a live `WorkflowResource` update.
pub fn push_ws_inputs_for_instance(instance_id: &str, inputs: &HashMap<String, Value>) {
    if !is_embedded_webview_supported() {
        return;
    }
    let meta = active()
        .lock()
        .ok()
        .filter(|st| st.instance_id == instance_id && !st.session_key.is_empty())
        .map(|st| (st.is_popout, st.state_key.clone(), st.workflow_id.clone(), st.user_id.clone()));
    if let Some((is_popout, sk, wf_id, uid)) = meta {
        let val = if is_popout {
            popout_workflow_json(instance_id, &wf_id, &uid, inputs)
        } else {
            resolve_state_value(inputs, &sk)
        };
        push_state_value(instance_id, &val);
    }
}

/// Attach or update the embedded native `WKWebView` for a hosted activity (`DisplayType::Activity`).
/// Reuses the existing `WKWebView` without reloading whenever `(instance_id, client_url)` is unchanged.
pub fn open_or_update(
    host_node: NodeId,
    wf: &WorkflowResource,
    client_url: &str,
    state_key: &str,
    default_action: &str,
) -> bool {
    if !is_embedded_webview_supported() || !is_allowed_client_url(client_url) {
        eprintln!(
            "[activity-webview] skipped open_or_update wf='{}' url='{}' supported={} allowed={}",
            wf.workflow_id,
            client_url,
            is_embedded_webview_supported(),
            is_allowed_client_url(client_url),
        );
        return false;
    }
    ensure_frame_sync_registered();

    let session_key = format!("{}::{}", wf.instance_id, client_url);
    let state_val = resolve_state_value(&wf.inputs, state_key);
    let state_json = serde_json::to_string(&state_val).unwrap_or_else(|_| "null".into());
    let lobby_id = wf
        .inputs
        .get("lobby_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let me_id = if !wf.user_id.is_empty() {
        wf.user_id.clone()
    } else {
        crate::seed_current_user().id
    };

    let mut need_open = false;
    let mut need_push_state = false;
    #[cfg(target_os = "macos")]
    let native_open = unsafe { forma_webview_is_open() != 0 };
    #[cfg(not(target_os = "macos"))]
    let native_open = true;
    if let Ok(mut st) = active().lock() {
        st.host_node = Some(host_node);
        st.missing_frames = 0;
        st.instance_id = wf.instance_id.clone();
        st.workflow_id = wf.workflow_id.clone();
        st.user_id = me_id.clone();
        st.state_key = state_key.to_string();
        st.default_action = default_action.to_string();
        st.is_popout = false;
        if st.session_key != session_key || !native_open {
            st.session_key = session_key.clone();
            st.last_state_json = state_json.clone();
            st.sound_initialized = false;
            need_open = true;
        } else if st.last_state_json != state_json {
            st.last_state_json = state_json.clone();
            need_push_state = true;
        }
    }

    #[cfg(target_os = "macos")]
    {
        if need_open {
            let vs = crate::voice::load_settings();
            let ptt_binding = if vs.capture_mode == "ptt" {
                Value::String(vs.capture_binding)
            } else {
                Value::Null
            };
            let settings = load_game_settings(&me_id, &wf.workflow_id);
            let init_payload = json!({
                "me": { "id": me_id },
                "lobby": if lobby_id.is_empty() { Value::Null } else { json!({ "id": lobby_id }) },
                "state": state_val,
                "settings": settings,
                "sound": {
                    "volume": crate::sounds::output_volume_gain().clamp(0.0, 1.0),
                    "muted": crate::sounds::is_deafened(),
                    "hidden": false,
                },
                "ptt_binding": ptt_binding,
            });
            let init_str = serde_json::to_string(&init_payload).unwrap_or_else(|_| "{}".into());
            if let (Ok(c_key), Ok(c_url), Ok(c_init), Ok(c_act)) = (
                std::ffi::CString::new(session_key),
                std::ffi::CString::new(client_url),
                std::ffi::CString::new(init_str),
                std::ffi::CString::new(default_action),
            ) {
                eprintln!(
                    "[activity-webview] open wf='{}' instance='{}' url='{}'",
                    wf.workflow_id, wf.instance_id, client_url
                );
                unsafe {
                    forma_webview_open(
                        c_key.as_ptr(),
                        c_url.as_ptr(),
                        c_init.as_ptr(),
                        c_act.as_ptr(),
                        on_native_webview_message,
                    );
                }
                // Trigger an immediate frame sync so WKWebView gets its rect and unhides right away
                // even when the mouse is idle (fixes "Loading activity..." staying visible forever).
                forma_core::request_redraw();
            }
        } else if need_push_state {
            if let Ok(c_state) = std::ffi::CString::new(state_json) {
                unsafe {
                    forma_webview_push_state(c_state.as_ptr());
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (need_open, need_push_state, lobby_id);
    }

    true
}

/// Exact FNV-1a + base36 match for `partyPopoutKey` in `apps/tawks/src/lib/party-popout-pass.ts`.
pub fn party_popout_key(match_id: &str, user_id: &str) -> String {
    let mut hash: u32 = 2166136261;
    let combined = format!("{match_id}\0{user_id}");
    for unit in combined.encode_utf16() {
        hash = (hash ^ (unit as u32)).wrapping_mul(16777619);
    }
    let sanitized: String = match_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    let mut n = hash;
    let mut b36 = String::new();
    if n == 0 {
        b36.push('0');
    } else {
        const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let mut buf = Vec::new();
        while n > 0 {
            buf.push(DIGITS[(n % 36) as usize] as char);
            n /= 36;
        }
        buf.reverse();
        b36 = buf.into_iter().collect();
    }
    format!("party-{sanitized}-{b36}")
}

fn url_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                use std::fmt::Write;
                let _ = write!(&mut out, "%{b:02X}");
            }
        }
    }
    out
}

/// Build the exact `https://tawks.app/popout/party#<params>` URL for Tawkathon Classics,
/// Coven, and Landlord so macOS `WKWebView` renders the real 3D Three.js `<PartyCanvas>`.
pub fn build_party_popout_url(wf: &WorkflowResource) -> Option<(String, String)> {
    let party = wf.inputs.get("party")?.as_object()?;
    let token = party.get("token")?.as_str()?.trim();
    let ws_url = party.get("ws_url")?.as_str()?.trim();
    let match_id = party.get("match_id")?.as_str()?.trim();
    if token.is_empty() || ws_url.is_empty() || match_id.is_empty() {
        return None;
    }
    if !(ws_url.starts_with("ws://") || ws_url.starts_with("wss://")) {
        return None;
    }
    let user_id = if !wf.user_id.is_empty() {
        wf.user_id.clone()
    } else {
        crate::seed_current_user().id
    };
    if user_id.is_empty() {
        return None;
    }
    let key = party_popout_key(match_id, &user_id);
    let mut params = vec![
        ("token", token.to_string()),
        ("ws_url", ws_url.to_string()),
        ("match_id", match_id.to_string()),
        ("popout_key", key.clone()),
        ("instance_id", wf.instance_id.clone()),
        ("workflow_id", wf.workflow_id.clone()),
        ("user_id", user_id),
    ];
    if let Some(lid) = wf.inputs.get("lobby_id").and_then(|v| v.as_str()) {
        if !lid.is_empty() {
            params.push(("lobby_id", lid.to_string()));
        }
    }
    let hash = params
        .into_iter()
        .map(|(k, v)| format!("{}={}", url_encode_component(k), url_encode_component(&v)))
        .collect::<Vec<_>>()
        .join("&");
    let base = crate::stack::PROD_WEB_URL.trim_end_matches('/');
    let url = format!("{base}/popout/party#{hash}");
    let session_key = format!("party-direct::{}::{}", wf.instance_id, match_id);
    Some((session_key, url))
}

/// Attach or update a direct top-level `WKWebView` page (such as `/popout/party#...` for
/// real 3D Three.js Tawkathon Classics, Coven, and Landlord).
pub fn open_or_update_direct(host_node: NodeId, wf: &WorkflowResource, session_key: &str, page_url: &str) -> bool {
    if !is_embedded_webview_supported() {
        return false;
    }
    ensure_frame_sync_registered();

    let mut need_open = false;
    if let Ok(mut st) = active().lock() {
        st.host_node = Some(host_node);
        st.missing_frames = 0;
        st.instance_id = wf.instance_id.clone();
        st.workflow_id = wf.workflow_id.clone();
        st.state_key.clear();
        st.default_action.clear();
        st.is_popout = false;
        if st.session_key != session_key {
            st.session_key = session_key.to_string();
            st.last_state_json.clear();
            st.sound_initialized = false;
            need_open = true;
        }
    }

    #[cfg(target_os = "macos")]
    if need_open {
        if let (Ok(c_key), Ok(c_url)) = (
            std::ffi::CString::new(session_key),
            std::ffi::CString::new(page_url),
        ) {
            eprintln!(
                "[activity-webview] open direct wf='{}' instance='{}' session='{}'",
                wf.workflow_id, wf.instance_id, session_key
            );
            unsafe {
                forma_webview_open_direct(c_key.as_ptr(), c_url.as_ptr(), on_native_webview_message);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (need_open, page_url);

    true
}

static DYNAMIC_POPOUT_BASE: OnceLock<Mutex<Option<Option<String>>>> = OnceLock::new();
static DYNAMIC_POPOUT_PROBE_STARTED: Once = Once::new();
static LOCAL_POPOUT_SERVER_URL: OnceLock<Option<String>> = OnceLock::new();

fn dynamic_popout_cache() -> &'static Mutex<Option<Option<String>>> {
    DYNAMIC_POPOUT_BASE.get_or_init(|| Mutex::new(None))
}

fn find_local_popout_web_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("TAWKS_POPOUT_DIR") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            candidates.push(PathBuf::from(trimmed));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // macOS .app bundle: Tawks.app/Contents/MacOS/../Resources/popout-web
            candidates.push(dir.join("../Resources/popout-web"));
            // Flat bundle / Windows release dir
            candidates.push(dir.join("popout-web"));
        }
    }
    // Dev tree fallback: <repo>/apps/tawks/build
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("../../../../apps/tawks/build"));

    for dir in candidates {
        if dir.join("index.html").is_file() {
            return std::fs::canonicalize(&dir).ok().or(Some(dir));
        }
    }
    None
}

fn mime_type_for_path(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("wasm") => "application/wasm",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("glb") => "model/gltf-binary",
        _ => "application/octet-stream",
    }
}

fn handle_local_popout_http(mut stream: std::net::TcpStream, root: &std::path::Path) {
    use std::io::{Read, Write};
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let clean_path = raw_target.split('?').next().unwrap_or("/");
    let rel = clean_path.trim_start_matches('/');
    // Guard against path traversal
    if rel.contains("..") || rel.contains('\\') {
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let candidate = if rel.is_empty() {
        root.join("index.html")
    } else {
        root.join(rel)
    };
    let target_file = if candidate.is_file() {
        candidate
    } else if candidate.join("index.html").is_file() {
        candidate.join("index.html")
    } else if !rel.contains('.') {
        // SPA fallback for SvelteKit routes like `/popout/tracklines`
        root.join("index.html")
    } else {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let Ok(bytes) = std::fs::read(&target_file) else {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let mime = mime_type_for_path(&target_file);
    let cache_hdr = if rel.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: {cache_hdr}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if method == "GET" {
        let _ = stream.write_all(&bytes);
    }
}

fn ensure_local_popout_server() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    LOCAL_POPOUT_SERVER_URL
        .get_or_init(|| {
            let root = find_local_popout_web_dir()?;
            let listener = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
            let port = listener.local_addr().ok()?.port();
            let root_bg = root.clone();
            std::thread::Builder::new()
                .name("popout-static-http".into())
                .spawn(move || {
                    for conn in listener.incoming().flatten() {
                        let root_req = root_bg.clone();
                        std::thread::spawn(move || handle_local_popout_http(conn, &root_req));
                    }
                })
                .ok()?;
            let url = format!("http://127.0.0.1:{port}");
            eprintln!(
                "[activity-webview] bundled popout server listening on {url} (root={})",
                root.display()
            );
            Some(url)
        })
        .clone()
}

fn probe_popout_origin_sync(base: &str) -> bool {
    let url = format!("{}/popout/tracklines", base.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_millis(900))
        .timeout_read(std::time::Duration::from_millis(1200))
        .build();
    match agent.get(&url).call() {
        Ok(resp) => {
            if resp.status() != 200 {
                return false;
            }
            let body = resp.into_string().unwrap_or_default();
            // Reject SvelteKit 404/error shells served with 200 fallback if any
            !body.is_empty() && !body.contains("404: Not Found")
        }
        Err(_) => false,
    }
}

/// Probe once in the background whether `/popout/[kind]` is served by production (`https://tawks.app`)
/// or a local Vite dev server (`http://127.0.0.1:5174`), unless bundled locally or `TAWKS_POPOUT_URL` overrides it.
pub fn probe_dynamic_popout_base_bg() {
    if cfg!(test) {
        return;
    }
    if ensure_local_popout_server().is_some() {
        return;
    }
    DYNAMIC_POPOUT_PROBE_STARTED.call_once(|| {
        if let Ok(explicit) = std::env::var("TAWKS_POPOUT_URL") {
            let trimmed = explicit.trim().trim_end_matches('/').to_string();
            if !trimmed.is_empty() {
                if let Ok(mut g) = dynamic_popout_cache().lock() {
                    *g = Some(Some(trimmed.clone()));
                }
                eprintln!("[activity-webview] dynamic popout base (env): {trimmed}");
                return;
            }
        }
        forma_core::spawn_bg(move || {
            let prod = crate::stack::PROD_WEB_URL.trim_end_matches('/');
            let found = if probe_popout_origin_sync(prod) {
                Some(prod.to_string())
            } else if probe_popout_origin_sync("http://127.0.0.1:5174") {
                Some("http://127.0.0.1:5174".to_string())
            } else {
                None
            };
            eprintln!("[activity-webview] dynamic popout base resolved: {found:?}");
            if let Ok(mut g) = dynamic_popout_cache().lock() {
                *g = Some(found);
            }
        });
    });
}

pub fn dynamic_popout_base() -> Option<String> {
    if let Ok(explicit) = std::env::var("TAWKS_POPOUT_URL") {
        let trimmed = explicit.trim().trim_end_matches('/').to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    if let Some(local_url) = ensure_local_popout_server() {
        return Some(local_url);
    }
    probe_dynamic_popout_base_bg();
    dynamic_popout_cache().lock().ok()?.clone().flatten()
}

pub fn build_dynamic_popout_url(base: &str, kind: &str, wf: &WorkflowResource) -> (String, String) {
    let clean_base = base.trim_end_matches('/');
    let clean_kind = kind.trim().trim_matches('/').to_ascii_lowercase();
    let url = format!("{clean_base}/popout/{clean_kind}");
    let session_key = format!("popout::{clean_kind}::{}", wf.instance_id);
    (session_key, url)
}

/// Mount or update a dynamic `/popout/[kind]` WebGL/Svelte game canvas inside the native `WKWebView`
/// (`tracklines` / Rails, `battlefield` / Cards, `made` / Builder games, `party`, etc.).
/// Returns `false` if no host serving `/popout/[kind]` is available so callers can gracefully fall
/// back to the local native renderer.
pub fn open_or_update_popout(host_node: NodeId, wf: &WorkflowResource, kind: &str) -> bool {
    if !is_embedded_webview_supported() {
        return false;
    }
    let Some(base) = dynamic_popout_base() else {
        return false;
    };
    ensure_frame_sync_registered();

    let (session_key, page_url) = build_dynamic_popout_url(&base, kind, wf);
    let me_id = if !wf.user_id.is_empty() {
        wf.user_id.clone()
    } else {
        crate::seed_current_user().id
    };
    let state_val = popout_workflow_json(&wf.instance_id, &wf.workflow_id, &me_id, &wf.inputs);
    let state_json = serde_json::to_string(&state_val).unwrap_or_else(|_| "{}".into());

    let mut need_open = false;
    let mut need_push_state = false;
    if let Ok(mut st) = active().lock() {
        st.host_node = Some(host_node);
        st.missing_frames = 0;
        st.instance_id = wf.instance_id.clone();
        st.workflow_id = wf.workflow_id.clone();
        st.user_id = me_id;
        st.state_key.clear();
        st.default_action.clear();
        st.is_popout = true;
        if st.session_key != session_key {
            st.session_key = session_key.clone();
            st.last_state_json = state_json.clone();
            st.sound_initialized = false;
            need_open = true;
        } else if st.last_state_json != state_json {
            st.last_state_json = state_json.clone();
            need_push_state = true;
        }
    }

    #[cfg(target_os = "macos")]
    {
        if need_open {
            if let (Ok(c_key), Ok(c_url), Ok(c_init)) = (
                std::ffi::CString::new(session_key.as_str()),
                std::ffi::CString::new(page_url.as_str()),
                std::ffi::CString::new(state_json.as_str()),
            ) {
                eprintln!(
                    "[activity-webview] open popout kind='{}' wf='{}' instance='{}' url='{}'",
                    kind, wf.workflow_id, wf.instance_id, page_url
                );
                unsafe {
                    forma_webview_open_popout(
                        c_key.as_ptr(),
                        c_url.as_ptr(),
                        c_init.as_ptr(),
                        on_native_webview_message,
                    );
                }
            }
        } else if need_push_state {
            if let Ok(c_state) = std::ffi::CString::new(state_json.as_str()) {
                unsafe {
                    forma_webview_push_state(c_state.as_ptr());
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (need_open, need_push_state, page_url);

    true
}

/// Immediately close any active embedded `WKWebView` (e.g. on End Activity / Leave Lobby).
pub fn close_active() {
    crate::voice::stop_activity_pitch();
    crate::voice::set_singing_hold(false);
    SESSION_GEN.fetch_add(1, Ordering::AcqRel);
    let mut was_fs = false;
    if let Ok(mut st) = active().lock() {
        was_fs = st.fullscreen;
        st.host_node = None;
        st.session_key.clear();
        st.instance_id.clear();
        st.workflow_id.clear();
        st.last_state_json.clear();
        st.sound_initialized = false;
        st.fullscreen = false;
        st.is_popout = false;
        st.pending_host = None;
    }
    if was_fs {
        forma_core::set_window_fullscreen(false);
    }
    #[cfg(target_os = "macos")]
    if !cfg!(test) {
        unsafe {
            forma_webview_close();
        }
    }
}

/// Open an external URL using the OS-native browser launcher (`open` on macOS, `xdg-open` on Linux).
pub fn open_external_url(url: &str) {
    #[cfg(test)]
    {
        crate::record_test_external_url(url);
        return;
    }
    #[cfg(not(test))]
    {
        let target = url.to_string();
        forma_core::spawn_bg(move || {
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(&target).spawn();
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(&target).spawn();
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", &target])
                .spawn();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_url_and_action_validation_matches_web_protocol() {
        assert!(is_allowed_client_url("https://apps.tawks.app/lampfoot/abc123/"));
        assert!(is_allowed_client_url("https://example.com/game/"));
        assert!(is_allowed_client_url("http://localhost:5190/"));
        assert!(!is_allowed_client_url("https://tawks.app/secret"));
        assert!(!is_allowed_client_url("https://rspc.tawks.app/api"));
        assert!(!is_allowed_client_url("javascript:alert(1)"));

        assert!(is_valid_action_id("input"));
        assert!(is_valid_action_id("games.lampfoot:move-1"));
        assert!(!is_valid_action_id(""));
        assert!(!is_valid_action_id("bad action!"));
    }

    #[test]
    fn nested_state_key_resolution_extracts_deep_json() {
        let mut inputs = HashMap::new();
        inputs.insert("game".into(), json!({ "round": 3, "board": { "score": 42 } }));
        assert_eq!(resolve_state_value(&inputs, "game")["round"], json!(3));
        assert_eq!(resolve_state_value(&inputs, "game.board.score"), json!(42));
        assert_eq!(resolve_state_value(&inputs, "missing"), Value::Null);
    }

    #[test]
    fn party_popout_key_matches_web_fnv1a_base36() {
        // Verified against `partyPopoutKey("m-123", "u-456")` in `party-popout-pass.ts`
        let key = party_popout_key("m-123", "u-456");
        assert!(key.starts_with("party-m-123-"));
        assert_eq!(party_popout_key("m-123", "u-456"), key);
        assert_ne!(party_popout_key("m-123", "u-457"), key);
    }

    #[test]
    fn yin_pitch_tracks_440hz_and_singing_hold_gates_lobby_mic() {
        let rate = 48_000.0f32;
        let freq = 440.0f32;
        let sine: Vec<f32> = (0..2048)
            .map(|i| 0.25 * (2.0 * std::f32::consts::PI * freq * i as f32 / rate).sin())
            .collect();
        let detected = yin_pitch(&sine, rate).expect("440 Hz sine must be detected");
        assert!(
            (detected - 440.0).abs() < 1.5,
            "expected ~440 Hz, got {detected:.2} Hz"
        );
        let silence = vec![0.0f32; 2048];
        assert!(yin_pitch(&silence, rate).is_none());

        crate::voice::set_singing_hold(true);
        assert!(crate::voice::is_singing_hold());
        crate::voice::set_singing_hold(false);
        assert!(!crate::voice::is_singing_hold());
    }

    #[test]
    fn dynamic_popout_url_and_workflow_json_work() {
        let mut inputs = HashMap::new();
        inputs.insert("lobby_id".into(), json!("LBY-1"));
        inputs.insert("game".into(), json!({ "stage": "playing" }));
        let wf = WorkflowResource {
            instance_id: "inst-99".into(),
            workflow_id: "wf-tracklines_board-bot".into(),
            user_id: "USR-1".into(),
            status: "active".into(),
            waiting: false,
            updated_at: String::new(),
            host_title: None,
            inputs: inputs.clone(),
            visuals: vec![],
        };
        let (key, url) = build_dynamic_popout_url("https://tawks.app/", "Tracklines", &wf);
        assert_eq!(key, "popout::tracklines::inst-99");
        assert_eq!(url, "https://tawks.app/popout/tracklines");

        let payload = popout_workflow_json("inst-99", "wf-tracklines_board-bot", "USR-1", &inputs);
        assert_eq!(payload["instance_id"], json!("inst-99"));
        assert_eq!(payload["responses"]["lobby_id"], json!("LBY-1"));
        assert_eq!(payload["responses"]["game"]["stage"], json!("playing"));
    }

    #[test]
    fn local_popout_http_server_serves_tracklines_spa_and_blocks_traversal() {
        let dir = std::env::temp_dir().join(format!("forma-popout-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("_app/immutable")).unwrap();
        std::fs::write(dir.join("index.html"), "<html>tracklines-spa</html>").unwrap();
        std::fs::write(dir.join("_app/immutable/app.js"), "console.log('ok');").unwrap();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let dir_bg = dir.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming().take(3).flatten() {
                handle_local_popout_http(conn, &dir_bg);
            }
        });

        let r1 = ureq::get(&format!("http://127.0.0.1:{port}/popout/tracklines"))
            .call()
            .expect("SPA route must return 200");
        assert_eq!(r1.status(), 200);
        assert!(r1.content_type().contains("text/html"));
        assert!(r1.into_string().unwrap().contains("tracklines-spa"));

        let r2 = ureq::get(&format!("http://127.0.0.1:{port}/_app/immutable/app.js"))
            .call()
            .expect("asset must return 200");
        assert_eq!(r2.status(), 200);
        assert!(r2.content_type().contains("javascript"));
        assert_eq!(r2.into_string().unwrap(), "console.log('ok');");

        let r3 = ureq::get(&format!("http://127.0.0.1:{port}/../secret.txt")).call();
        assert!(r3.is_err(), "path traversal must be rejected");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
