//! Real native Lobby RTC subsystem organized into focused submodules:
//! - `video`: libyuv SIMD 1080p I420 <-> RGBA conversions & compositor
//! - `capture`: Linux PipeWire/X11 screen & V4L2 camera capture
//! - `livekit_room`: LiveKit WebRTC room, mic/video publish, remote audio/video subscribe
//! - `soundhouse`: persistent Soundhouse WebSocket bridge & TV/lobby state sync
//! - `studio`: Stream Studio scenes, sources, and output presets

mod capture;
mod livekit_room;
mod nhl;
mod soundhouse;
mod studio;
mod video;

#[cfg(test)]
#[allow(dead_code, unused_imports)]
pub use livekit_room::e2e_watch_livekit_for_video_frame;
pub use livekit_room::feed_mic_pcm_f32;
#[allow(unused_imports)]
pub use nhl::{
    active_nhl_opposite_side, build_tv_start_nhl_payload, eastern_today_ymd,
    eastern_ymd_from_unix_secs, fetch_nhl_streams_bg, merge_onhockey, merge_tv_nhl_games,
    merged_nhl_games_for_state, is_valid_onhockey_flavor, parse_nhl_stream_games,
    tv_start_merged_nhl_default, tv_start_nhl_feed, tv_start_nhl_option, MergedNhlGame,
    NhlBroadcastOption, NhlFeedEntry, NhlStreamGameEntry,
};
pub use soundhouse::{reconnect_for_new_session, start_soundhouse_bridge};
pub use studio::{
    studio_add_scene, studio_add_source, studio_bitrate_label, studio_cycle_fps,
    studio_cycle_quality, studio_cycle_res, studio_delete_scene, studio_duplicate_scene,
    studio_remove_selected_source, studio_select_scene, studio_select_source,
    studio_toggle_capture, studio_toggle_mic_in_stream, studio_toggle_mic_mute,
    studio_toggle_source_locked, studio_toggle_source_visible, studio_toggle_transition,
};
#[allow(unused_imports)]
pub use video::{i420_to_rgba_native, i420_to_rgba_scaled, render_outgoing_video_frame, rgba_to_i420};

use capture::{
    desired_screen_dims, start_os_camera_capture, start_os_screen_capture,
    stop_os_camera_capture, stop_os_screen_capture,
};
use livekit_room::send_rtc;
use soundhouse::send_sh;
use studio::default_studio_scenes;

use crate::sounds::{self, SoundName};
use crate::stack;
use crate::voice::{self, LobbyEntry, VoiceParticipant};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::UnboundedSender;

pub const STAGE_W: u32 = 640;
pub const STAGE_H: u32 = 360;

#[derive(Clone, Debug, PartialEq)]
pub struct TvChannelEntry {
    pub key: String,
    pub name: String,
    pub number: String,
    pub sports: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TvGameEntry {
    pub id: String,
    pub league: String,
    pub title: String,
    pub short: String,
    pub detail: String,
    pub live: bool,
    pub channel_key: String,
    pub prime: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LobbyActivity {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub description: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioSourceItem {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub include_audio: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudioSceneItem {
    pub id: String,
    pub name: String,
    pub hotkey: String,
    pub sources: Vec<StudioSourceItem>,
}


#[derive(Clone, Debug, PartialEq)]
pub struct MusicTrackItem {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album_art: String,
    pub duration_secs: u64,
    pub kind: String,
    pub requested_by: String,
}

impl MusicTrackItem {
    pub fn to_soundhouse_json(&self) -> Value {
        let mut obj = serde_json::json!({
            "video_id": self.video_id,
            "title": self.title,
            "artist": self.artist,
            "album_art": if self.album_art.is_empty() { Value::Null } else { Value::String(self.album_art.clone()) },
            "duration_secs": if self.duration_secs > 0 { Value::from(self.duration_secs) } else { Value::Null },
        });
        if !self.kind.is_empty() {
            obj["kind"] = Value::String(self.kind.clone());
        }
        obj
    }

    pub fn format_duration(&self) -> String {
        if self.duration_secs == 0 {
            return String::new();
        }
        let m = self.duration_secs / 60;
        let s = self.duration_secs % 60;
        format!("{m}:{s:02}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LobbyStateSnapshot {
    pub soundhouse_connected: bool,
    pub livekit_connected: bool,
    pub livekit_room: String,
    pub joined_lobby_id: String,
    pub joined_lobby_name: String,
    pub joined_lobby_owner_id: String,
    pub is_lobby_owner: bool,
    pub viewing_lobby_id: String,
    pub viewing_lobby_name: String,
    pub watching_lobby_id: String,
    pub watch_tv_active: bool,
    pub muted: bool,
    pub deafened: bool,
    pub latency_ms: u32,
    pub tv_picker_open: bool,
    pub studio_open: bool,
    pub pip_open: bool,
    pub tv_allowed: bool,
    pub tv_on: bool,
    pub tv_locally_hidden: bool,
    pub tv_label: String,
    pub tv_channel_key: String,
    pub tv_started_by: String,
    pub tv_has_remote: bool,
    pub tv_source_kind: String,
    pub lobby_tv_on: bool,
    pub lobby_tv_label: String,
    pub lobby_tv_source_kind: String,
    pub lobby_tv_has_remote: bool,
    pub hide_self_tile: bool,
    pub tv_notice: String,
    pub tv_music_now: Option<MusicTrackItem>,
    pub tv_music_position_secs: f32,
    pub tv_music_queue: Vec<MusicTrackItem>,
    pub music_on: bool,
    pub music_started_by: String,
    pub music_started_by_uid: String,
    pub music_paused: bool,
    pub music_skip_cost: u32,
    pub music_play_next_cost: u32,
    pub music_now: Option<MusicTrackItem>,
    pub music_position_secs: f32,
    pub music_queue: Vec<MusicTrackItem>,
    pub music_picker_open: bool,
    pub music_picker_to_tv: bool,
    pub music_search_loading: bool,
    pub music_search_error: String,
    pub music_search_songs: Vec<MusicTrackItem>,
    pub music_search_videos: Vec<MusicTrackItem>,
    pub music_search_videos_first: bool,
    pub music_notice: String,
    pub stage_audio_key: String,
    pub tv_channels: Vec<TvChannelEntry>,
    pub tv_games: Vec<TvGameEntry>,
    pub tv_nhl_live_games: Vec<NhlStreamGameEntry>,
    pub tv_nhl_api_games: Vec<NhlStreamGameEntry>,
    pub tv_nhl_premium: bool,
    pub tv_nhl_loading: bool,
    pub tv_nhl_resolving: bool,
    pub tv_nhl_error: String,
    pub activities: Vec<LobbyActivity>,
    pub all_activities: Vec<LobbyActivity>,
    pub active_game_id: String,
    pub active_game_label: String,
    pub active_game_host_id: String,
    pub is_activity_host: bool,
    pub has_lobby_chat: bool,
    pub screen_on: bool,
    pub camera_on: bool,
    pub go_live: bool,
    pub go_live_title: String,
    pub go_live_scene: String,
    pub go_live_elapsed_secs: u64,
    pub studio_scenes: Vec<StudioSceneItem>,
    pub studio_active_scene_idx: usize,
    pub studio_selected_source_idx: usize,
    pub studio_capturing_screen: bool,
    pub studio_capturing_camera: bool,
    pub studio_res: String,
    pub studio_fps: u32,
    pub studio_quality: String,
    pub studio_transition: String,
    pub studio_mic_in_stream: bool,
    pub studio_mic_muted: bool,
    pub studio_mic_vol: u32,
    pub video_frames_sent: u64,
    pub video_frames_recv: u64,
    pub video_recv_w: u32,
    pub video_recv_h: u32,
    pub video_recv_fps: u32,
    pub remote_video_count: usize,
    pub audio_frames_recv: u64,
    pub stage_source: String,
    pub participants: Vec<VoiceParticipant>,
    pub active_lobbies: Vec<LobbyEntry>,
    pub watchers_count: usize,
    pub last_error: String,
    pub card_lobby_id: String,
    pub card_title: String,
    pub card_host_name: String,
    pub card_avatar_url: String,
    pub card_banner_url: String,
    pub card_tagline: String,
    pub card_look: crate::shell_data::CardLookSpec,
    /// Lobby ID whose Multimedia lounge stage is currently visible on screen (mirrors web `loungeView.visibleLobbyId`).
    pub visible_lounge_lobby_id: String,
    /// Monotonic counter bumped when clicking "Return to full lounge" from the sidebar mini player.
    pub return_to_lounge_seq: u64,
}

impl LobbyStateSnapshot {
    /// Compare only UI-relevant state, ignoring high-frequency packet counters
    /// (`audio_frames_recv`, `video_frames_recv`, `video_frames_sent`, `video_recv_fps`)
    /// so receiving live audio/video never forces 4 Hz full-UI reactive rebuilds!
    pub fn eq_ui(&self, other: &Self) -> bool {
        let mut a = self.clone();
        let mut b = other.clone();
        a.audio_frames_recv = 0;
        b.audio_frames_recv = 0;
        if !self.studio_open && !other.studio_open {
            a.video_frames_sent = (a.video_frames_sent > 0) as u64;
            b.video_frames_sent = (b.video_frames_sent > 0) as u64;
            a.video_frames_recv = (a.video_frames_recv > 0) as u64;
            b.video_frames_recv = (b.video_frames_recv > 0) as u64;
            a.video_recv_fps = 0;
            b.video_recv_fps = 0;
        }
        a == b
    }
}

impl Default for LobbyStateSnapshot {
    fn default() -> Self {
        Self {
            soundhouse_connected: false,
            livekit_connected: false,
            livekit_room: String::new(),
            joined_lobby_id: String::new(),
            joined_lobby_name: String::new(),
            joined_lobby_owner_id: String::new(),
            is_lobby_owner: false,
            viewing_lobby_id: String::new(),
            viewing_lobby_name: String::new(),
            watching_lobby_id: String::new(),
            watch_tv_active: false,
            muted: false,
            deafened: false,
            latency_ms: 1,
            tv_picker_open: false,
            studio_open: false,
            pip_open: false,
            tv_allowed: cfg!(test),
            tv_on: false,
            tv_locally_hidden: false,
            tv_label: String::new(),
            tv_channel_key: String::new(),
            tv_started_by: String::new(),
            tv_has_remote: false,
            tv_source_kind: String::new(),
            lobby_tv_on: false,
            lobby_tv_label: String::new(),
            lobby_tv_source_kind: String::new(),
            lobby_tv_has_remote: false,
            hide_self_tile: false,
            tv_notice: String::new(),
            tv_music_now: None,
            tv_music_position_secs: 0.0,
            tv_music_queue: Vec::new(),
            music_on: false,
            music_started_by: String::new(),
            music_started_by_uid: String::new(),
            music_paused: false,
            music_skip_cost: 2,
            music_play_next_cost: 1,
            music_now: None,
            music_position_secs: 0.0,
            music_queue: Vec::new(),
            music_picker_open: false,
            music_picker_to_tv: false,
            music_search_loading: false,
            music_search_error: String::new(),
            music_search_songs: Vec::new(),
            music_search_videos: Vec::new(),
            music_search_videos_first: false,
            music_notice: String::new(),
            stage_audio_key: "stage".into(),
            tv_channels: Vec::new(),
            tv_games: Vec::new(),
            tv_nhl_live_games: Vec::new(),
            tv_nhl_api_games: Vec::new(),
            tv_nhl_premium: false,
            tv_nhl_loading: false,
            tv_nhl_resolving: false,
            tv_nhl_error: String::new(),
            activities: Vec::new(),
            all_activities: Vec::new(),
            active_game_id: String::new(),
            active_game_label: String::new(),
            active_game_host_id: String::new(),
            is_activity_host: false,
            has_lobby_chat: false,
            screen_on: false,
            camera_on: false,
            go_live: false,
            go_live_title: "Tawks Live Stream".into(),
            go_live_scene: "Screen".into(),
            go_live_elapsed_secs: 0,
            studio_scenes: default_studio_scenes(),
            studio_active_scene_idx: 0,
            studio_selected_source_idx: 1,
            studio_capturing_screen: false,
            studio_capturing_camera: false,
            studio_res: "1080p".into(),
            studio_fps: 30,
            studio_quality: "balanced".into(),
            studio_transition: "fade".into(),
            studio_mic_in_stream: false,
            studio_mic_muted: false,
            studio_mic_vol: 100,
            video_frames_sent: 0,
            video_frames_recv: 0,
            video_recv_w: 0,
            video_recv_h: 0,
            video_recv_fps: 0,
            remote_video_count: 0,
            audio_frames_recv: 0,
            stage_source: "Audio Stage".into(),
            participants: Vec::new(),
            active_lobbies: Vec::new(),
            watchers_count: 0,
            last_error: String::new(),
            card_lobby_id: String::new(),
            card_title: String::new(),
            card_host_name: String::new(),
            card_avatar_url: String::new(),
            card_banner_url: String::new(),
            card_tagline: String::new(),
            card_look: crate::shell_data::CardLookSpec::default(),
            visible_lounge_lobby_id: String::new(),
            return_to_lounge_seq: 0,
        }
    }
}

pub(super) enum RtcCmd {
    Connect {
        url: String,
        token: String,
        room_label: String,
        can_publish: bool,
    },
    Disconnect,
    ConnectWatch {
        url: String,
        token: String,
        room_label: String,
    },
    DisconnectWatch,
    SetMicMuted(bool),
    PublishVideo {
        is_screen: bool,
        is_studio: bool,
        title: String,
        scene: String,
        width: u32,
        height: u32,
        fps: u32,
    },
    UnpublishVideo {
        is_screen: bool,
    },
}

pub(super) static STATE: OnceLock<Mutex<LobbyStateSnapshot>> = OnceLock::new();
pub(super) static SH_TX: OnceLock<Mutex<Option<std::sync::mpsc::Sender<Value>>>> = OnceLock::new();
pub(super) static SH_STARTED: AtomicBool = AtomicBool::new(false);
pub(super) static LK_RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
pub(super) static RTC_TX: OnceLock<Mutex<Option<UnboundedSender<RtcCmd>>>> = OnceLock::new();
pub(super) static MIC_AUDIO_TX: OnceLock<Mutex<Option<UnboundedSender<Vec<i16>>>>> = OnceLock::new();
pub(super) static FRAMES_SENT: AtomicU64 = AtomicU64::new(0);
pub(super) static FRAMES_RECV: AtomicU64 = AtomicU64::new(0);
pub(super) static RECV_VIDEO_W: AtomicU32 = AtomicU32::new(0);
pub(super) static RECV_VIDEO_H: AtomicU32 = AtomicU32::new(0);
pub(super) static RECV_VIDEO_FPS: AtomicU32 = AtomicU32::new(0);
pub(super) static AUDIO_RECV: AtomicU64 = AtomicU64::new(0);
static GO_LIVE_SINCE: AtomicU64 = AtomicU64::new(0);
static UI_POLL_GEN: AtomicU64 = AtomicU64::new(1);
static TV_REQ_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) fn rt() -> &'static tokio::runtime::Runtime {
    LK_RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .thread_name("forma-livekit")
            .build()
            .expect("tokio runtime for LiveKit")
    })
}

fn state_cell() -> &'static Mutex<LobbyStateSnapshot> {
    STATE.get_or_init(|| Mutex::new(LobbyStateSnapshot::default()))
}

static STATE_WAKE: OnceLock<(Mutex<u64>, std::sync::Condvar)> = OnceLock::new();

fn state_wake() -> &'static (Mutex<u64>, std::sync::Condvar) {
    STATE_WAKE.get_or_init(|| (Mutex::new(0), std::sync::Condvar::new()))
}

pub(super) fn mutate_state(f: impl FnOnce(&mut LobbyStateSnapshot)) {
    if let Ok(mut g) = state_cell().lock() {
        f(&mut g);
    }
    let (lock, cvar) = state_wake();
    if let Ok(mut ver) = lock.lock() {
        *ver = ver.wrapping_add(1);
        cvar.notify_all();
    }
}

pub fn snapshot() -> LobbyStateSnapshot {
    if !cfg!(test)
        && std::env::var_os("FORMA_PARITY_PORT").is_some()
        && !POLL_LOOP_STARTED.swap(true, Ordering::SeqCst)
    {
        let initial = voice::load_lobbies();
        if !initial.is_empty() {
            mutate_state(|s| {
                if s.active_lobbies.is_empty() {
                    s.active_lobbies = initial;
                }
            });
        }
    }
    let mut s = state_cell()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    s.video_frames_sent = FRAMES_SENT.load(Ordering::Relaxed);
    s.video_frames_recv = FRAMES_RECV.load(Ordering::Relaxed);
    s.video_recv_w = RECV_VIDEO_W.load(Ordering::Relaxed);
    s.video_recv_h = RECV_VIDEO_H.load(Ordering::Relaxed);
    s.video_recv_fps = RECV_VIDEO_FPS.load(Ordering::Relaxed);
    s.audio_frames_recv = AUDIO_RECV.load(Ordering::Relaxed);
    s.pip_open = forma_core::is_pip_window_open();
    let since = GO_LIVE_SINCE.load(Ordering::Relaxed);
    if s.go_live && since > 0 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(since);
        s.go_live_elapsed_secs = now.saturating_sub(since);
    } else {
        s.go_live_elapsed_secs = 0;
    }
    let self_talking = !s.muted
        && !s.deafened
        && !voice::is_voice_settings_hold()
        && voice::current_gate_status().open;
    for p in &mut s.participants {
        if p.is_self {
            p.speaking = self_talking;
        }
    }
    s
}

pub fn set_deafened_flag(deafened: bool) {
    sounds::set_deafened(deafened);
}


pub(super) static SCREEN_CAPTURE_GEN: AtomicU64 = AtomicU64::new(0);
pub(super) static CAMERA_CAPTURE_GEN: AtomicU64 = AtomicU64::new(0);
static REAL_SCREEN_RGBA: OnceLock<Mutex<Option<(u32, u32, Vec<u8>)>>> = OnceLock::new();
static REAL_SCREEN_I420: OnceLock<Mutex<Option<(u32, u32, Vec<u8>)>>> = OnceLock::new();
static REAL_CAMERA_RGBA: OnceLock<Mutex<Option<(u32, u32, Vec<u8>)>>> = OnceLock::new();

pub(super) fn screen_frame_cell() -> &'static Mutex<Option<(u32, u32, Vec<u8>)>> {
    REAL_SCREEN_RGBA.get_or_init(|| Mutex::new(None))
}

pub(super) fn screen_i420_cell() -> &'static Mutex<Option<(u32, u32, Vec<u8>)>> {
    REAL_SCREEN_I420.get_or_init(|| Mutex::new(None))
}

pub(super) fn camera_frame_cell() -> &'static Mutex<Option<(u32, u32, Vec<u8>)>> {
    REAL_CAMERA_RGBA.get_or_init(|| Mutex::new(None))
}


static ACTIVE_VIDEO_TRACKS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn active_video_tracks() -> &'static Mutex<HashMap<String, String>> {
    ACTIVE_VIDEO_TRACKS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn register_remote_video_track(sid: String, identity: String) {
    let count = if let Ok(mut map) = active_video_tracks().lock() {
        map.insert(sid, identity);
        map.len()
    } else {
        1
    };
    mutate_state(|s| s.remote_video_count = count);
    notify_ui_subscribers();
}

pub(crate) fn unregister_remote_video_track(sid: &str) {
    let count = if let Ok(mut map) = active_video_tracks().lock() {
        map.remove(sid);
        map.len()
    } else {
        0
    };
    let cleared = count == 0;
    if cleared {
        FRAMES_RECV.store(0, Ordering::Relaxed);
        RECV_VIDEO_W.store(0, Ordering::Relaxed);
        RECV_VIDEO_H.store(0, Ordering::Relaxed);
        RECV_VIDEO_FPS.store(0, Ordering::Relaxed);
        forma_core::update_canvas_rgba("lobby-video-surface", 2, 2, vec![0; 16]);
    }
    mutate_state(|s| {
        s.remote_video_count = count;
        if cleared && !s.tv_on && !s.screen_on && !s.camera_on && !s.go_live {
            s.stage_source = "Audio Stage".into();
        }
    });
    notify_ui_subscribers();
}

pub(crate) fn clear_remote_video_tracks(identity_filter: Option<&str>) {
    let count = if let Ok(mut map) = active_video_tracks().lock() {
        match identity_filter {
            Some(ident) => map.retain(|_, v| v != ident),
            None => map.clear(),
        }
        map.len()
    } else {
        0
    };
    let cleared = count == 0;
    if cleared {
        FRAMES_RECV.store(0, Ordering::Relaxed);
        RECV_VIDEO_W.store(0, Ordering::Relaxed);
        RECV_VIDEO_H.store(0, Ordering::Relaxed);
        RECV_VIDEO_FPS.store(0, Ordering::Relaxed);
        forma_core::update_canvas_rgba("lobby-video-surface", 2, 2, vec![0; 16]);
    }
    mutate_state(|s| {
        s.remote_video_count = count;
        if cleared && !s.tv_on && !s.screen_on && !s.camera_on && !s.go_live {
            s.stage_source = "Audio Stage".into();
        }
    });
    notify_ui_subscribers();
}

// ── Public Lobby / Voice / TV / Streaming / Go Live Commands ──

pub fn has_stage_video(s: &LobbyStateSnapshot) -> bool {
    (s.tv_on && !s.tv_locally_hidden) || s.screen_on || s.camera_on || s.go_live || s.remote_video_count > 0
}

/// Strictly reflects the joined lobby's own media (isolated from Watch Party channel's `watch-tv` state).
pub fn has_lobby_stage_video(s: &LobbyStateSnapshot) -> bool {
    s.lobby_tv_on || s.screen_on || s.camera_on || s.go_live || s.remote_video_count > 0
}

pub fn set_hide_self_tile(hidden: bool) {
    mutate_state(|s| s.hide_self_tile = hidden);
    notify_ui_subscribers();
}

pub fn update_lobby_sharing_bg(
    lobby_id: String,
    friends: bool,
    group_ids: Vec<String>,
    hub_id: String,
    link: bool,
    on_token: impl FnOnce(String) + Send + 'static,
) {
    if lobby_id.is_empty() {
        return;
    }
    forma_core::spawn_bg(move || {
        let hub_opt = if hub_id.is_empty() { None } else { Some(hub_id.as_str()) };
        let res = stack::set_lobby_sharing(&lobby_id, friends, &group_ids, hub_opt, link);
        forma_core::post_ui_task(move || match res {
            Ok(val) => {
                let tok = val
                    .get("link_token")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                on_token(tok);
                refresh_lobby_panel_bg();
            }
            Err(e) => crate::tawks_runtime::toast_error(&e),
        });
    });
}

pub fn set_visible_lounge_lobby(lobby_id: Option<&str>) {
    let next = lobby_id.unwrap_or("").to_string();
    let mut changed = false;
    mutate_state(|s| {
        if s.visible_lounge_lobby_id != next {
            s.visible_lounge_lobby_id = next;
            changed = true;
        }
    });
    if changed {
        notify_ui_subscribers();
    }
}

pub fn request_return_to_lounge() {
    mutate_state(|s| {
        if !s.joined_lobby_id.is_empty() {
            s.viewing_lobby_id = s.joined_lobby_id.clone();
            s.viewing_lobby_name = s.joined_lobby_name.clone();
        }
        s.return_to_lounge_seq = s.return_to_lounge_seq.wrapping_add(1);
    });
    notify_ui_subscribers();
}

pub fn set_viewing_lobby(lobby_id: &str, lobby_name: &str) {
    mutate_state(|s| {
        s.viewing_lobby_id = lobby_id.to_string();
        s.viewing_lobby_name = lobby_name.to_string();
    });
    refresh_lobby_page_bg(lobby_id);
    notify_ui_subscribers();
}

pub fn is_generic_lobby_name(name: &str) -> bool {
    let t = name.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("lobby")
        || t.eq_ignore_ascii_case("voice lobby")
        || t.eq_ignore_ascii_case("voice lounge")
        || t.to_ascii_lowercase().ends_with("'s lobby")
}

/// Fetch `rspc/lobby_page` for the active/viewed lobby so `LobbyCardHeader` displays
/// the host's banner image, avatar, lobby title, host name, and tagline (web parity).
pub fn refresh_lobby_page_bg(lobby_id: &str) {
    if lobby_id.is_empty() || lobby_id.starts_with("local-") {
        return;
    }
    let lid = lobby_id.to_string();
    // Seed immediate metadata from known lobby/roster state so there is zero blank flash.
    mutate_state(|s| {
        let same = s.card_lobby_id == lid;
        s.card_lobby_id = lid.clone();
        if !same {
            s.card_banner_url.clear();
            s.card_tagline.clear();
        }
        if let Some(entry) = s.active_lobbies.iter().find(|l| l.id == lid) {
            if !entry.name.is_empty() {
                s.card_title = entry.name.clone();
            }
            if !entry.host_name.is_empty() {
                s.card_host_name = entry.host_name.clone();
            }
            if let Some(host_p) = entry
                .roster
                .iter()
                .find(|p| p.id == entry.owner_user_id)
                .or_else(|| s.participants.iter().find(|p| p.id == entry.owner_user_id))
            {
                if !host_p.avatar_url.is_empty() {
                    s.card_avatar_url = host_p.avatar_url.clone();
                }
            }
        }
        if s.card_title.is_empty() {
            s.card_title = if s.joined_lobby_id == lid && !s.joined_lobby_name.is_empty() {
                s.joined_lobby_name.clone()
            } else if !s.viewing_lobby_name.is_empty() {
                s.viewing_lobby_name.clone()
            } else {
                "Voice Lobby".into()
            };
        }
    });

    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    forma_core::spawn_bg(move || {
        let Some(data) = stack::fetch_lobby_page(&lid) else {
            return;
        };
        let host_id = data
            .get("host_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let saved_name = data
            .get("saved_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let page = data.get("page");
        let page_banner = page
            .and_then(|p| p.get("banner_url"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let profile_banner = data
            .get("profile_banner_url")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let banner_url = page_banner.or(profile_banner).unwrap_or("").to_string();
        let page_avatar = page
            .and_then(|p| p.get("avatar_url"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(String::from);
        let tagline = page
            .and_then(|p| p.get("tagline"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let own_card = page
            .and_then(|p| p.get("own_card"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let page_look_val = page.and_then(|p| p.get("look")).filter(|v| v.is_object());
        let mut card_look = if own_card {
            page_look_val
                .map(crate::shell_data::parse_card_look_json)
                .or_else(|| {
                    data.get("profile_look")
                        .map(crate::shell_data::parse_card_look_json)
                })
                .unwrap_or_default()
        } else {
            data.get("profile_look")
                .map(crate::shell_data::parse_card_look_json)
                .or_else(|| page_look_val.map(crate::shell_data::parse_card_look_json))
                .unwrap_or_default()
        };
        if card_look.accent.is_empty() && card_look.backdrop.is_empty() && !host_id.is_empty() {
            if let Some(host_look) = stack::fetch_profile_card(&host_id) {
                card_look = crate::shell_data::parse_card_look_json(&host_look);
            }
        }
        if let Some(pe) = data
            .get("profile_effect")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            card_look.effect = pe.to_string();
        }
        if card_look.effect.is_empty() && !host_id.is_empty() {
            if let Some(eff_val) = stack::fetch_effects_of(&host_id) {
                if let Some(card_eff) = eff_val
                    .get(&host_id)
                    .and_then(|u| u.get("card"))
                    .or_else(|| eff_val.get("card"))
                    .and_then(|v| v.as_str())
                {
                    card_look.effect = card_eff.to_string();
                }
            }
        }

        // Resolve host display name + avatar from profile card when not already in roster.
        let mut resolved_host_name = String::new();
        let mut resolved_avatar = page_avatar.unwrap_or_default();
        if !host_id.is_empty() {
            let snap = snapshot();
            if let Some(p) = snap.participants.iter().find(|p| p.id == host_id).or_else(|| {
                snap.active_lobbies
                    .iter()
                    .flat_map(|l| l.roster.iter())
                    .find(|p| p.id == host_id)
            }) {
                resolved_host_name = p.name.clone();
                if resolved_avatar.is_empty() {
                    resolved_avatar = p.avatar_url.clone();
                }
            }
            if resolved_host_name.is_empty() || resolved_avatar.is_empty() {
                if let Some(card) = stack::fetch_profile_card(&host_id) {
                    if resolved_host_name.is_empty() {
                        resolved_host_name = card
                            .get("display_name")
                            .or_else(|| card.get("username"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                    }
                    if resolved_avatar.is_empty() {
                        resolved_avatar = card
                            .get("avatar_url")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                    }
                }
            }
            if resolved_avatar.is_empty() {
                resolved_avatar = format!("https://cdn.tawks.app/avatars/{host_id}/avatar.webp");
            }
        }

        mutate_state(|s| {
            let in_list = s.active_lobbies.iter().any(|l| l.id == lid);
            let still_active = s.joined_lobby_id == lid
                || s.viewing_lobby_id == lid
                || s.watching_lobby_id == lid
                || s.card_lobby_id == lid;
            if !still_active && !in_list {
                return;
            }
            if !saved_name.is_empty() && !is_generic_lobby_name(&saved_name) {
                if s.joined_lobby_id == lid && is_generic_lobby_name(&s.joined_lobby_name) {
                    s.joined_lobby_name = saved_name.clone();
                    if s.stage_source.starts_with("Voice Stage") {
                        s.stage_source = format!("Voice Stage · {saved_name}");
                    }
                }
                if s.viewing_lobby_id == lid && is_generic_lobby_name(&s.viewing_lobby_name) {
                    s.viewing_lobby_name = saved_name.clone();
                }
                if let Some(entry) = s.active_lobbies.iter_mut().find(|l| l.id == lid) {
                    if is_generic_lobby_name(&entry.name) {
                        entry.name = saved_name.clone();
                    }
                }
            }
            if !still_active {
                return;
            }
            s.card_lobby_id = lid.clone();
            if !saved_name.is_empty() {
                s.card_title = saved_name.clone();
            }
            if !resolved_host_name.is_empty() {
                s.card_host_name = resolved_host_name;
            }
            if !resolved_avatar.is_empty() {
                s.card_avatar_url = resolved_avatar;
            }
            s.card_banner_url = banner_url;
            s.card_tagline = tagline;
            s.card_look = card_look;
        });
        notify_ui_subscribers();
    });
}

pub fn open_tv_picker() {
    let allow = snapshot().tv_allowed || std::env::var_os("FORMA_LOBBY_DEMO").is_some();
    if !allow {
        return;
    }
    mutate_state(|s| s.tv_picker_open = true);
    request_tv_guide();
    notify_ui_subscribers();
}

pub fn close_tv_picker() {
    mutate_state(|s| s.tv_picker_open = false);
    notify_ui_subscribers();
}

pub fn open_studio() {
    mutate_state(|s| s.studio_open = true);
    notify_ui_subscribers();
}

pub fn close_studio() {
    mutate_state(|s| s.studio_open = false);
    notify_ui_subscribers();
}

pub fn set_voice_settings_muted(active: bool) {
    let cur = snapshot();
    let eff_muted = active || cur.muted || cur.deafened;
    mutate_state(|s| {
        for p in &mut s.participants {
            if p.is_self {
                p.muted = eff_muted;
                if eff_muted {
                    p.speaking = false;
                }
            }
        }
    });
    if !cur.joined_lobby_id.is_empty() {
        send_rtc(RtcCmd::SetMicMuted(eff_muted));
        send_sh(json!({
            "type": "update_deafened",
            "deafened": cur.deafened,
            "muted": eff_muted,
        }));
    }
    notify_ui_subscribers();
}

static MUTED_BEFORE_DEAFEN: AtomicBool = AtomicBool::new(false);

pub fn toggle_mute() {
    let cur = snapshot();
    // Web parity (`presence.svelte.ts` / `voice-control-panel.svelte`): Mute is disabled while deafened.
    if cur.deafened {
        return;
    }
    let m = !cur.muted;
    let d = false;
    mutate_state(|s| {
        s.muted = m;
        s.deafened = d;
        for p in &mut s.participants {
            if p.is_self {
                p.muted = m;
                p.deafened = d;
            }
        }
    });
    sounds::set_deafened(false);
    sounds::play_named_sound(if m { SoundName::Mute } else { SoundName::Unmute });
    let eff_muted = m || d || voice::is_voice_settings_hold();
    send_rtc(RtcCmd::SetMicMuted(eff_muted));
    let st = snapshot();
    voice::set_voice_flags(eff_muted, d, st.camera_on, st.screen_on);
    notify_ui_subscribers();
}

pub fn toggle_deafen() {
    let cur = snapshot();
    let d = !cur.deafened;
    let m = if d {
        MUTED_BEFORE_DEAFEN.store(cur.muted, Ordering::Relaxed);
        true
    } else {
        MUTED_BEFORE_DEAFEN.load(Ordering::Relaxed)
    };
    mutate_state(|s| {
        s.muted = m;
        s.deafened = d;
        for p in &mut s.participants {
            if p.is_self {
                p.muted = m;
                p.deafened = d;
            }
        }
    });
    sounds::set_deafened(d);
    sounds::play_named_sound(if d { SoundName::Deafen } else { SoundName::Undeafen });
    let eff_muted = m || d || voice::is_voice_settings_hold();
    send_rtc(RtcCmd::SetMicMuted(eff_muted));
    let st = snapshot();
    voice::set_voice_flags(eff_muted, d, st.camera_on, st.screen_on);
    notify_ui_subscribers();
}

#[cfg(test)]
pub fn reset_for_test() {
    leave_lobby();
    UI_NOTIFY_PENDING.store(false, Ordering::SeqCst);
    ACTIVITIES_FETCH_IN_FLIGHT.store(false, Ordering::SeqCst);
    POLL_CBS.with(|c| c.borrow_mut().clear());
    LAST_DELIVERED_SNAP.with(|c| *c.borrow_mut() = None);
    mutate_state(|s| {
        let sh = s.soundhouse_connected;
        *s = LobbyStateSnapshot::default();
        s.soundhouse_connected = sh;
    });
}

/// Exact Web `lobbies-panel.svelte.ts` (`comeback`, `offersStart`, `passing`) sidebar logic:
/// - Never shows BOTH "Start a lobby" / "Bring back ..." AND your own lobby row at the same time.
/// - Empty own lobby becomes `comeback` ("Bring back <name>") and is hidden from the list below.
/// - While connected to your own lobby, hides the Start / Bring back row completely.
pub fn sidebar_comeback(s: &LobbyStateSnapshot) -> Option<LobbyEntry> {
    s.active_lobbies
        .iter()
        .find(|row| {
            (row.bring_back || row.mine)
                && row.id != s.joined_lobby_id
                && row.member_count == 0
        })
        .cloned()
}

pub fn sidebar_offers_start(s: &LobbyStateSnapshot) -> bool {
    if crate::stack::is_guest_session() && !cfg!(test) {
        return false;
    }
    if !s.joined_lobby_id.is_empty() {
        let in_own = s
            .active_lobbies
            .iter()
            .find(|r| r.id == s.joined_lobby_id)
            .map(|r| r.mine || r.bring_back)
            .unwrap_or(true);
        if in_own {
            return false;
        }
    }
    // Don't offer Start if your own lobby is already running with other people below
    let own_running_below = s.active_lobbies.iter().any(|row| {
        (row.bring_back || row.mine) && row.id != s.joined_lobby_id && row.member_count > 0
    });
    !own_running_below
}

pub fn sidebar_shown_lobbies(s: &LobbyStateSnapshot) -> Vec<LobbyEntry> {
    let cb_id = sidebar_comeback(s).map(|c| c.id).unwrap_or_default();
    let mut out: Vec<LobbyEntry> = s
        .active_lobbies
        .iter()
        .filter(|row| {
            row.id != cb_id
                && (row.id == s.joined_lobby_id
                    || row.member_count > 0)
        })
        .cloned()
        .collect();
    if !s.joined_lobby_id.is_empty() && !out.iter().any(|r| r.id == s.joined_lobby_id) {
        let me = crate::seed_current_user();
        out.insert(
            0,
            LobbyEntry {
                id: s.joined_lobby_id.clone(),
                name: s.joined_lobby_name.clone(),
                host_name: me.display_name,
                owner_user_id: me.id,
                member_count: s.participants.len().max(1),
                bring_back: true,
                mine: true,
                is_live: true,
                roster: s.participants.clone(),
            },
        );
    }
    out
}

/// Fetch fresh `rspc/lobby_panel` rows (including full rosters for lobbies you aren't in) and merge.
pub fn refresh_lobby_panel_bg() {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    forma_core::spawn_bg(|| {
        let fresh = voice::load_lobbies();
        if fresh.is_empty() {
            return;
        }
        mutate_state(|s| {
            let fresh_ids: HashSet<String> = fresh.iter().map(|r| r.id.clone()).collect();
            for row in fresh {
                if let Some(existing) = s.active_lobbies.iter_mut().find(|x| x.id == row.id) {
                    if !is_generic_lobby_name(&row.name) || is_generic_lobby_name(&existing.name) {
                        existing.name = row.name;
                    }
                    existing.host_name = row.host_name;
                    existing.owner_user_id = row.owner_user_id;
                    existing.member_count = row.member_count;
                    existing.bring_back = row.bring_back;
                    existing.mine = row.mine;
                    existing.is_live = row.is_live;
                    if !row.roster.is_empty() || row.member_count == 0 {
                        existing.roster = row.roster;
                    }
                } else {
                    s.active_lobbies.push(row);
                }
            }
            s.active_lobbies.retain(|x| fresh_ids.contains(&x.id) || x.id == s.joined_lobby_id);
        });
        let cur = snapshot();
        let mut to_resolve: Vec<String> = cur
            .active_lobbies
            .iter()
            .filter(|l| is_generic_lobby_name(&l.name))
            .map(|l| l.id.clone())
            .take(8)
            .collect();
        if !cur.joined_lobby_id.is_empty()
            && is_generic_lobby_name(&cur.joined_lobby_name)
            && !to_resolve.iter().any(|id| id == &cur.joined_lobby_id)
        {
            to_resolve.push(cur.joined_lobby_id.clone());
        }
        for id in to_resolve {
            refresh_lobby_page_bg(&id);
        }
        notify_ui_subscribers();
    });
}

pub fn start_new_lobby() -> LobbyEntry {
    let cur = snapshot();
    if let Some(cb) = sidebar_comeback(&cur) {
        join_lobby(&cb.id, &cb.name);
        refresh_lobby_page_bg(&cb.id);
        return cb;
    }
    // Pass empty name so the server picks the user's real saved lobby name (web parity).
    let created = voice::create_lobby("");
    join_lobby(&created.id, &created.name);
    refresh_lobby_page_bg(&created.id);
    created
}

pub fn join_lobby(lobby_id: &str, lobby_name: &str) {
    if stack::is_guest_session() && !cfg!(test) {
        crate::tawks_runtime::toast_info("Sign in to join lobbies.");
        return;
    }
    let prev = snapshot();
    let already_in = prev.joined_lobby_id == lobby_id;
    let switching = !already_in && !prev.joined_lobby_id.is_empty();
    if switching {
        stop_go_live();
        stop_screen_share();
        stop_camera();
        clear_remote_video_tracks(None);
    }
    sounds::ensure_audio_mixer();
    start_soundhouse_bridge();
    voice::start_mic_capture();
    let me = crate::seed_current_user();
    mutate_state(|s| {
        if switching {
            s.participants.clear();
            s.tv_on = false;
            s.tv_has_remote = false;
            s.tv_label.clear();
            s.tv_channel_key.clear();
            s.tv_source_kind.clear();
            s.tv_started_by.clear();
            s.active_game_id.clear();
            s.active_game_label.clear();
            s.active_game_host_id.clear();
            s.is_activity_host = false;
            s.has_lobby_chat = false;
            s.watchers_count = 0;
        }
        s.joined_lobby_id = lobby_id.to_string();
        s.joined_lobby_name = lobby_name.to_string();
        s.viewing_lobby_id = lobby_id.to_string();
        s.viewing_lobby_name = lobby_name.to_string();
        s.watching_lobby_id.clear();
        s.watch_tv_active = false;
        if let Some(existing) = s.active_lobbies.iter_mut().find(|l| l.id == lobby_id) {
            existing.member_count = existing.member_count.max(1);
            existing.is_live = true;
            s.joined_lobby_owner_id = existing.owner_user_id.clone();
            s.is_lobby_owner =
                existing.mine || (!existing.owner_user_id.is_empty() && existing.owner_user_id == me.id);
        } else {
            s.joined_lobby_owner_id = me.id.clone();
            s.is_lobby_owner = true;
            s.active_lobbies.insert(
                0,
                LobbyEntry {
                    id: lobby_id.to_string(),
                    name: lobby_name.to_string(),
                    host_name: me.display_name.clone(),
                    owner_user_id: me.id.clone(),
                    member_count: 1,
                    bring_back: true,
                    mine: true,
                    is_live: true,
                    roster: Vec::new(),
                },
            );
        }
        if !s.participants.iter().any(|p| p.is_self) {
            s.participants.push(VoiceParticipant {
                id: me.id.clone(),
                name: me.display_name.clone(),
                avatar_url: me.avatar_url.clone(),
                muted: s.muted,
                deafened: s.deafened,
                speaking: false,
                is_self: true,
            });
        }
    });
    if !already_in {
        sounds::play_join_sound();
    }
    soundhouse::note_manual_join(lobby_id, switching);
    send_rtc(RtcCmd::DisconnectWatch);
    send_sh(json!({
        "type": "join",
        "lobby_id": lobby_id,
        "resume": false,
    }));
    refresh_activities(Some(lobby_id.to_string()));
    refresh_lobby_page_bg(lobby_id);
    notify_ui_subscribers();
}

pub(super) fn clear_joined_lobby_local(play_leave_sound: bool) {
    let was_joined = !snapshot().joined_lobby_id.is_empty();
    crate::activity_webview::close_active();
    soundhouse::clear_seat_tracking();
    stop_go_live();
    stop_screen_share();
    stop_camera();
    if play_leave_sound && was_joined {
        sounds::play_named_sound(SoundName::YouLeave);
    }
    send_rtc(RtcCmd::Disconnect);
    clear_remote_video_tracks(None);
    mutate_state(|s| {
        let left_id = s.joined_lobby_id.clone();
        s.joined_lobby_id.clear();
        s.joined_lobby_name.clear();
        s.joined_lobby_owner_id.clear();
        s.is_lobby_owner = false;
        s.livekit_connected = false;
        s.livekit_room.clear();
        s.tv_on = false;
        s.tv_has_remote = false;
        s.tv_label.clear();
        s.tv_channel_key.clear();
        s.tv_source_kind.clear();
        s.tv_started_by.clear();
        s.tv_music_now = None;
        s.tv_music_position_secs = 0.0;
        s.tv_music_queue.clear();
        s.music_on = false;
        s.music_started_by.clear();
        s.music_started_by_uid.clear();
        s.music_paused = false;
        s.music_now = None;
        s.music_position_secs = 0.0;
        s.music_queue.clear();
        s.music_picker_open = false;
        s.music_search_loading = false;
        s.music_search_error.clear();
        s.music_search_songs.clear();
        s.music_search_videos.clear();
        s.tv_picker_open = false;
        s.studio_open = false;
        s.active_game_id.clear();
        s.active_game_label.clear();
        s.active_game_host_id.clear();
        s.is_activity_host = false;
        s.has_lobby_chat = false;
        s.watchers_count = 0;
        s.stage_source = "Audio Stage".into();
        s.stage_audio_key = "stage".into();
        s.participants.clear();
        if let Some(row) = s.active_lobbies.iter_mut().find(|r| r.id == left_id) {
            row.roster.retain(|p| !p.is_self);
            row.member_count = row.roster.len();
            row.is_live = row.member_count > 0;
        }
    });
    notify_ui_subscribers();
}

pub fn leave_lobby() {
    close_pip();
    send_sh(json!({ "type": "leave" }));
    clear_joined_lobby_local(true);
}

static PIP_LOCAL_PAUSED: AtomicBool = AtomicBool::new(false);
static PIP_PRE_PAUSE_VOL: AtomicU32 = AtomicU32::new(100);
static PIP_PRE_MUTE_VOL: AtomicU32 = AtomicU32::new(100);

pub fn is_pip_locally_paused() -> bool {
    PIP_LOCAL_PAUSED.load(Ordering::Relaxed)
}

fn sync_pip_controls_from_state() {
    if !forma_core::is_pip_window_open() {
        return;
    }
    let (key, _) = forma_core::pip_window_config();
    if key != "lobby-video-surface" {
        return;
    }
    let s = snapshot();
    let vol_key = if s.tv_on { "tv" } else { "stage" };
    let vol_u = get_user_volume(vol_key);
    let paused = PIP_LOCAL_PAUSED.load(Ordering::Relaxed);
    let effective_playing = if s.tv_source_kind == "music" {
        !paused && !s.music_paused
    } else {
        !paused
    };
    let can_step = s.tv_on && matches!(s.tv_source_kind.as_str(), "live" | "music");
    let source_kind = if s.tv_on {
        if s.tv_source_kind.is_empty() {
            "live".to_string()
        } else {
            s.tv_source_kind.clone()
        }
    } else {
        "stream".to_string()
    };
    let label = if s.tv_on && s.tv_source_kind == "music" {
        if let Some(ref np) = s.tv_music_now {
            if np.artist.is_empty() {
                np.title.clone()
            } else {
                format!("{} · {}", np.title, np.artist)
            }
        } else if !s.tv_label.is_empty() {
            s.tv_label.clone()
        } else {
            "Music Videos".into()
        }
    } else if !s.tv_label.is_empty() {
        s.tv_label.clone()
    } else if !s.stage_source.is_empty() {
        s.stage_source.clone()
    } else if !s.joined_lobby_name.is_empty() {
        s.joined_lobby_name.clone()
    } else {
        "Live Stream".into()
    };
    let opposite_side_label = if s.tv_on && s.tv_has_remote && s.tv_source_kind == "live" {
        active_nhl_opposite_side(&s).map(|sw| sw.0)
    } else {
        None
    };
    let sub_label = if s.tv_on && !s.tv_has_remote && !s.tv_started_by.is_empty() {
        format!("· {}", s.tv_started_by)
    } else {
        String::new()
    };
    let res_val = if s.video_recv_w > 0 && s.video_recv_h > 0 {
        format!("{}x{}", s.video_recv_w, s.video_recv_h)
    } else if s.studio_res.is_empty() {
        "1920x1080".to_string()
    } else {
        s.studio_res.clone()
    };
    let frames_val = if s.video_frames_recv > 0 {
        format!("{} recv · {} fps", s.video_frames_recv, s.video_recv_fps)
    } else {
        format!("{} sent · {} fps", s.video_frames_sent, s.studio_fps)
    };
    let stats_rows = vec![
        ("Resolution".into(), res_val),
        ("Frames".into(), frames_val),
        (
            "Bitrate".into(),
            studio_bitrate_label(&s.studio_res, s.studio_fps, &s.studio_quality),
        ),
        ("Codec".into(), "VP8 / H264".into()),
        ("Decoder".into(), "libwebrtc native".into()),
        ("Round trip".into(), format!("{} ms", s.latency_ms)),
        ("Dropped".into(), "0 frames".into()),
    ];
    forma_core::set_pip_controls_state(forma_core::PipControlsState {
        is_playing: effective_playing,
        is_muted: vol_u == 0,
        volume: (vol_u as f32 / 100.0).clamp(0.0, 1.0),
        can_step,
        label,
        source_kind,
        has_remote: s.tv_on && s.tv_has_remote,
        opposite_side_label,
        sub_label,
        seek_frac: None,
        stats_rows,
    });
}

fn restore_pip_local_pause() {
    if PIP_LOCAL_PAUSED.swap(false, Ordering::SeqCst) {
        let restore = PIP_PRE_PAUSE_VOL.load(Ordering::Relaxed).max(10);
        let s = snapshot();
        let vol_key = if s.tv_on { "tv" } else { "stage" };
        if get_user_volume(vol_key) == 0 {
            set_user_volume("tv", restore);
            set_user_volume("stage", restore);
        }
    }
}

pub fn toggle_pip() {
    forma_core::set_pip_state_listener(|open| {
        if !open {
            restore_pip_local_pause();
        }
        notify_ui_subscribers();
    });
    if forma_core::is_pip_window_open() {
        close_pip();
    } else {
        PIP_LOCAL_PAUSED.store(false, Ordering::SeqCst);
        let s = snapshot();
        let label = if !s.tv_label.is_empty() {
            format!("Tawks · {}", s.tv_label)
        } else if !s.stage_source.is_empty() {
            format!("Tawks · {}", s.stage_source)
        } else if !s.joined_lobby_name.is_empty() {
            format!("Tawks · {}", s.joined_lobby_name)
        } else {
            "Tawks · Picture-in-Picture".into()
        };
        forma_core::set_pip_action_handler(|action| {
            let s = snapshot();
            let vol_key = if s.tv_on { "tv" } else { "stage" };
            match action {
                forma_core::PipControlAction::PlayPause => {
                    if s.tv_on && s.tv_source_kind == "netflix" {
                        let next_paused = !PIP_LOCAL_PAUSED.load(Ordering::Relaxed);
                        PIP_LOCAL_PAUSED.store(next_paused, Ordering::SeqCst);
                        tv_netflix_action(if next_paused { "pause" } else { "resume" });
                    } else if s.tv_on && s.tv_source_kind == "music" {
                        let next_paused = !PIP_LOCAL_PAUSED.load(Ordering::Relaxed);
                        PIP_LOCAL_PAUSED.store(next_paused, Ordering::SeqCst);
                        tv_send_key("play_pause");
                    } else if s.music_on && !s.tv_on {
                        music_toggle_pause();
                    } else if s.tv_on && s.tv_has_remote && s.tv_source_kind != "live" && s.tv_source_kind != "browser" {
                        let next_paused = !PIP_LOCAL_PAUSED.load(Ordering::Relaxed);
                        PIP_LOCAL_PAUSED.store(next_paused, Ordering::SeqCst);
                        tv_send_key("play_pause");
                    } else {
                        let next_paused = !PIP_LOCAL_PAUSED.load(Ordering::Relaxed);
                        PIP_LOCAL_PAUSED.store(next_paused, Ordering::SeqCst);
                        if next_paused {
                            let cur_v = get_user_volume(vol_key);
                            if cur_v > 0 {
                                PIP_PRE_PAUSE_VOL.store(cur_v, Ordering::Relaxed);
                            }
                            set_user_volume("tv", 0);
                            set_user_volume("stage", 0);
                        } else {
                            let restore = PIP_PRE_PAUSE_VOL.load(Ordering::Relaxed).max(10);
                            set_user_volume("tv", restore);
                            set_user_volume("stage", restore);
                        }
                    }
                    sync_pip_controls_from_state();
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::MuteToggle => {
                    let cur_v = get_user_volume(vol_key);
                    let next = if cur_v > 0 {
                        PIP_PRE_MUTE_VOL.store(cur_v, Ordering::Relaxed);
                        0
                    } else {
                        PIP_PRE_MUTE_VOL.load(Ordering::Relaxed).max(40)
                    };
                    set_user_volume("tv", next);
                    set_user_volume("stage", next);
                    sync_pip_controls_from_state();
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::SetVolume(frac) => {
                    let pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u32;
                    if pct > 0 {
                        PIP_PRE_MUTE_VOL.store(pct, Ordering::Relaxed);
                    }
                    set_user_volume("tv", pct);
                    set_user_volume("stage", pct);
                    sync_pip_controls_from_state();
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::Prev => {
                    if s.tv_on && s.tv_source_kind == "live" {
                        tv_step_channel(-1);
                    } else if s.tv_on && s.tv_source_kind == "music" {
                        tv_music_seek(-15.0, true);
                    }
                }
                forma_core::PipControlAction::Next => {
                    if s.tv_on && s.tv_source_kind == "live" {
                        tv_step_channel(1);
                    } else if s.tv_on && s.tv_source_kind == "music" {
                        tv_music_skip();
                    }
                }
                forma_core::PipControlAction::SeekBack15 => {
                    if s.tv_on && s.tv_source_kind == "music" {
                        tv_music_seek(-15.0, true);
                    }
                }
                forma_core::PipControlAction::SeekFwd15 => {
                    if s.tv_on && s.tv_source_kind == "music" {
                        tv_music_seek(15.0, true);
                    }
                }
                forma_core::PipControlAction::Skip => {
                    if s.tv_on && s.tv_source_kind == "music" {
                        tv_music_skip();
                    }
                }
                forma_core::PipControlAction::SwitchSide => {
                    if let Some(side_sw) = active_nhl_opposite_side(&s) {
                        tv_start_nhl_option(&side_sw.2, &side_sw.1);
                        notify_ui_subscribers();
                    }
                }
                forma_core::PipControlAction::OpenSource => {
                    open_tv_picker();
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::AddSong => {
                    open_music_picker(true);
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::PowerOff => {
                    tv_stop();
                    close_pip();
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::ReturnToMain => {
                    restore_pip_local_pause();
                    notify_ui_subscribers();
                }
                forma_core::PipControlAction::ToggleStats
                | forma_core::PipControlAction::ToggleFullscreen
                | forma_core::PipControlAction::Seek(_) => {}
            }
        });
        forma_core::open_pip_window("lobby-video-surface", label);
        sync_pip_controls_from_state();
        notify_ui_subscribers();
    }
}

pub fn close_pip() {
    restore_pip_local_pause();
    if forma_core::is_pip_window_open() {
        forma_core::close_pip_window();
        notify_ui_subscribers();
    }
}

pub fn watch_lobby(lobby_id: &str) {
    if stack::is_guest_session() && !cfg!(test) {
        crate::tawks_runtime::toast_info("Sign in to watch lobbies.");
        return;
    }
    start_soundhouse_bridge();
    mutate_state(|s| {
        s.watching_lobby_id = lobby_id.to_string();
        s.watch_tv_active = false;
    });
    send_sh(json!({
        "type": "lobby_watch",
        "lobby_id": lobby_id,
    }));
    refresh_lobby_page_bg(lobby_id);
}

pub fn unwatch_lobby() {
    send_sh(json!({ "type": "lobby_unwatch" }));
    send_rtc(RtcCmd::DisconnectWatch);
    mutate_state(|s| s.watching_lobby_id.clear());
    notify_ui_subscribers();
}

pub fn open_watch_tv() {
    if stack::is_guest_session() && !cfg!(test) {
        return;
    }
    start_soundhouse_bridge();
    mutate_state(|s| s.watch_tv_active = true);
    soundhouse::sync_active_tv_for_room();
    send_sh(json!({ "type": "tv_watch" }));
    request_tv_guide();
    notify_ui_subscribers();
}

pub fn close_watch_tv() {
    let was_watching = snapshot().watch_tv_active;
    if !was_watching {
        return;
    }
    send_sh(json!({ "type": "tv_unwatch" }));
    send_rtc(RtcCmd::DisconnectWatch);
    mutate_state(|s| s.watch_tv_active = false);
    soundhouse::sync_active_tv_for_room();
    notify_ui_subscribers();
}

pub fn request_tv_guide() {
    let req_id = format!("g-{}", TV_REQ_SEQ.fetch_add(1, Ordering::Relaxed));
    send_sh(json!({ "type": "tv_guide", "request_id": req_id }));
    fetch_nhl_streams_bg(false);
}

pub fn tv_start_live_channel(channel_key: &str) {
    let st = snapshot();
    if st.tv_on
        && st.tv_source_kind == "live"
        && !st.tv_channel_key.starts_with("nhl:")
        && st.tv_channel_key != "browser"
        && !channel_key.starts_with("nhl:")
        && channel_key != "browser"
    {
        send_sh(json!({ "type": "tv_tune", "channel": channel_key }));
    } else {
        send_sh(json!({
            "type": "tv_start",
            "source": { "kind": "live", "channel": channel_key }
        }));
    }
}

pub fn tv_start_netflix() {
    send_sh(json!({
        "type": "tv_start",
        "source": { "kind": "netflix" }
    }));
}

pub fn tv_step_channel(delta: i32) {
    let st = snapshot();
    if st.tv_channels.is_empty() {
        request_tv_guide();
        return;
    }
    let idx = st
        .tv_channels
        .iter()
        .position(|c| c.name == st.tv_label)
        .unwrap_or(0) as i32;
    let len = st.tv_channels.len() as i32;
    let next = ((idx + delta) % len + len) % len;
    if let Some(ch) = st.tv_channels.get(next as usize) {
        tv_start_live_channel(&ch.key);
    }
}

pub fn tv_start_app(app: &str) {
    let st = snapshot();
    if st.tv_on && st.tv_source_kind == "shield" {
        send_sh(json!({ "type": "tv_launch", "app": app }));
    } else {
        send_sh(json!({
            "type": "tv_start",
            "source": { "kind": "shield", "app": app }
        }));
    }
}

pub fn tv_start_youtube() {
    send_sh(json!({ "type": "tv_start", "source": { "kind": "youtube" } }));
}

pub fn tv_start_browser() {
    send_sh(json!({
        "type": "tv_start",
        "source": { "kind": "live", "channel": "browser" }
    }));
}

pub fn tv_start_music() {
    send_sh(json!({ "type": "tv_start", "source": { "kind": "music" } }));
}

pub fn start_lobby_music() {
    send_sh(json!({ "type": "music_start" }));
}

pub fn open_music_picker(to_tv: bool) {
    mutate_state(|s| {
        if s.music_picker_to_tv != to_tv {
            s.music_search_songs.clear();
            s.music_search_videos.clear();
        }
        s.music_picker_open = true;
        s.music_picker_to_tv = to_tv;
        s.music_search_error.clear();
    });
    notify_ui_subscribers();
}

pub fn close_music_picker() {
    mutate_state(|s| {
        s.music_picker_open = false;
        s.music_search_loading = false;
        s.music_search_songs.clear();
        s.music_search_videos.clear();
    });
    notify_ui_subscribers();
}

pub fn stop_watching_tv() {
    let st = snapshot();
    if st.watch_tv_active {
        close_watch_tv();
        return;
    }
    mutate_state(|s| {
        s.tv_locally_hidden = true;
    });
    notify_ui_subscribers();
}

pub fn resume_watching_tv() {
    mutate_state(|s| {
        s.tv_locally_hidden = false;
    });
    notify_ui_subscribers();
}

pub fn debounced_search_music(query: &str, to_tv: bool) {
    static DEBOUNCE_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = DEBOUNCE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let q = query.trim().to_string();
    if q.is_empty() {
        search_music("", to_tv);
        return;
    }
    if cfg!(test) {
        search_music(&q, to_tv);
        return;
    }
    forma_core::spawn_bg(move || {
        std::thread::sleep(Duration::from_millis(320));
        if DEBOUNCE_SEQ.load(Ordering::SeqCst) == seq {
            search_music(&q, to_tv);
        }
    });
}

pub fn search_music(query: &str, to_tv: bool) {
    let q = query.trim();
    if q.is_empty() {
        mutate_state(|s| {
            s.music_search_loading = false;
            s.music_search_error.clear();
            s.music_search_songs.clear();
            s.music_search_videos.clear();
        });
        notify_ui_subscribers();
        return;
    }
    let req_id = soundhouse::next_music_search_request_id();
    let mode = if to_tv { "music_video" } else { "music" };
    mutate_state(|s| {
        s.music_search_loading = true;
        s.music_search_error.clear();
        s.music_picker_to_tv = to_tv;
    });
    notify_ui_subscribers();
    send_sh(json!({
        "type": "music_search",
        "request_id": req_id,
        "query": q,
        "mode": mode,
    }));
}

pub fn queue_music_track(track: &MusicTrackItem, next: bool, to_tv: bool) {
    let cur = snapshot();
    if to_tv {
        if !cur.tv_on || cur.tv_source_kind != "music" {
            send_sh(json!({ "type": "tv_start", "source": { "kind": "music" } }));
        }
        send_sh(json!({
            "type": "tv_music_queue",
            "track": track.to_soundhouse_json(),
            "next": next,
        }));
    } else {
        if cur.tv_on {
            if !cur.tv_has_remote && !cfg!(test) {
                crate::tawks_runtime::toast_info("Only whoever started the TV (or the host) can switch to audio-only music.");
                return;
            }
            send_sh(json!({ "type": "tv_stop" }));
        }
        send_sh(json!({
            "type": "music_queue",
            "track": track.to_soundhouse_json(),
            "next": next,
        }));
    }
}

pub fn music_toggle_pause() {
    send_sh(json!({ "type": "music_toggle_pause" }));
}

pub fn music_stop() {
    send_sh(json!({ "type": "music_stop" }));
}

pub fn music_skip() {
    send_sh(json!({ "type": "music_skip" }));
}

pub fn music_seek(seconds: f32, relative: bool) {
    send_sh(json!({
        "type": "music_seek",
        "seconds": seconds,
        "relative": relative,
    }));
}

pub fn tv_music_skip() {
    send_sh(json!({ "type": "tv_music_skip" }));
}

pub fn tv_music_seek(seconds: f32, relative: bool) {
    send_sh(json!({
        "type": "tv_music_seek",
        "seconds": seconds,
        "relative": relative,
    }));
}

pub fn tv_send_key(key: &str) {
    send_sh(json!({ "type": "tv_key", "key": key }));
}

pub fn tv_netflix_action(action: &str) {
    send_sh(json!({ "type": "tv_netflix", "control": { "action": action } }));
}

pub fn tv_stop() {
    let st = snapshot();
    if st.tv_on && !st.tv_has_remote && !cfg!(test) {
        crate::tawks_runtime::toast_info("Only the person holding the TV remote can turn it off.");
        return;
    }
    send_sh(json!({ "type": "tv_stop" }));
    if !st.screen_on && !st.camera_on && !st.go_live {
        close_pip();
    }
    if st.tv_has_remote || cfg!(test) {
        mutate_state(|s| {
            s.tv_on = false;
            s.tv_has_remote = false;
            s.tv_source_kind.clear();
            s.tv_label.clear();
            s.tv_channel_key.clear();
            s.tv_started_by.clear();
            s.tv_music_now = None;
            s.tv_music_position_secs = 0.0;
            s.tv_music_queue.clear();
        });
        clear_remote_video_tracks(Some("tawks-tv"));
    }
}

pub fn update_mute_deaf(muted: bool, deafened: bool) {
    set_deafened_flag(deafened);
    send_sh(json!({
        "type": "update_deafened",
        "deafened": deafened,
        "muted": muted,
    }));
}

fn push_stream_flags() {
    let st = snapshot();
    send_sh(json!({
        "type": "update_streams",
        "screen": st.screen_on || st.go_live,
        "camera": st.camera_on,
    }));
}

fn map_activity_icon(icon: &str) -> String {
    match icon {
        "game" => "gamepad-2".into(),
        "" => "gamepad-2".into(),
        other => other.to_string(),
    }
}

pub const ONLINE_EMULATOR_ACTIVITY_ID: &str = "wf-online-emulator-local";
pub const ENCORE_ACTIVITY_ID: &str = "wf-encore-bot";

static END_ACTIVITY_GRACE_UNTIL: OnceLock<Mutex<Option<std::time::Instant>>> = OnceLock::new();

pub(super) fn end_activity_grace_active() -> bool {
    END_ACTIVITY_GRACE_UNTIL
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|until| std::time::Instant::now() < until)
        .unwrap_or(false)
}

fn set_end_activity_grace(dur: Option<Duration>) {
    if let Ok(mut g) = END_ACTIVITY_GRACE_UNTIL.get_or_init(|| Mutex::new(None)).lock() {
        *g = dur.map(|d| std::time::Instant::now() + d);
    }
}

pub fn is_console_emulator_activity(workflow_id: &str) -> bool {
    matches!(
        workflow_id,
        "wf-remote_play-bot"
            | "wf-remote_play_ps1-bot"
            | "wf-remote_play_ps2-bot"
            | "wf-remote_play_n64-bot"
            | "wf-remote_play_snes-bot"
            | "wf-remote_play_gb-bot"
            | "wf-remote_play_gc-bot"
            | "wf-remote_play_gba-bot"
            | "wf-remote_play_nes-bot"
            | "wf-remote_play_genesis-bot"
            | "wf-remote_play_arcade-bot"
    )
}

fn is_hidden_lobby_activity(workflow_id: &str) -> bool {
    is_console_emulator_activity(workflow_id)
        || matches!(workflow_id, "wf-remote_play_cs-bot" | "wf-party-bot")
}

fn insert_activity_sorted(list: &mut Vec<LobbyActivity>, act: LobbyActivity) {
    let key = act.label.to_ascii_lowercase();
    let pos = list
        .iter()
        .position(|a| a.label.to_ascii_lowercase() > key)
        .unwrap_or(list.len());
    list.insert(pos, act);
}

fn append_local_emulator_activity(list: &mut Vec<LobbyActivity>) {
    if std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    if !list.iter().any(|a| a.id == ONLINE_EMULATOR_ACTIVITY_ID) {
        insert_activity_sorted(
            list,
            LobbyActivity {
                id: ONLINE_EMULATOR_ACTIVITY_ID.into(),
                label: "Emulator".into(),
                icon: "gamepad-2".into(),
                description: "Play retro consoles together with 60fps WebRTC rollback netplay.".into(),
                enabled: true,
            },
        );
    }
}

/// Allow Encore in the lobby activity picker for everyone holding TV permission (`site.tv`).
pub(super) fn apply_tv_encore_visibility(
    enabled_only: &mut Vec<LobbyActivity>,
    all: &[LobbyActivity],
    tv_allowed: bool,
) {
    if std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    if tv_allowed {
        if !enabled_only.iter().any(|a| a.id == ENCORE_ACTIVITY_ID) {
            let mut encore = all
                .iter()
                .find(|a| a.id == ENCORE_ACTIVITY_ID)
                .cloned()
                .unwrap_or_else(|| LobbyActivity {
                    id: ENCORE_ACTIVITY_ID.into(),
                    label: "Encore".into(),
                    icon: "music".into(),
                    description: "Plug in a guitar or drums and play songs together".into(),
                    enabled: true,
                });
            encore.enabled = true;
            insert_activity_sorted(enabled_only, encore);
        }
    } else {
        enabled_only.retain(|a| a.id != ENCORE_ACTIVITY_ID);
    }
}

fn parse_activities_array(arr: &[Value]) -> (Vec<LobbyActivity>, Vec<LobbyActivity>) {
    let mut all = Vec::new();
    let mut enabled_only = Vec::new();
    for item in arr {
        let enabled = item.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let id = item
            .get("workflow_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut label = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Activity")
            .to_string();
        if id.is_empty() || is_hidden_lobby_activity(&id) {
            continue;
        }
        if id == "wf-party-bot" {
            label = "Snowdrift".into();
        }
        let icon = map_activity_icon(
            item.get("icon").and_then(|v| v.as_str()).unwrap_or("gamepad-2"),
        );
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Play it as a room.")
            .to_string();
        let act = LobbyActivity {
            id,
            label,
            icon,
            description,
            enabled,
        };
        if enabled {
            enabled_only.push(act.clone());
        }
        all.push(act);
    }
    enabled_only.sort_by(|a, b| {
        a.label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase())
    });
    all.sort_by(|a, b| {
        a.label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase())
    });
    (enabled_only, all)
}

pub fn load_activities_pair_sync(lobby_id: Option<&str>) -> (Vec<LobbyActivity>, Vec<LobbyActivity>) {
    let tv_allowed = snapshot().tv_allowed;
    if let Some(val) = stack::fetch_lobby_activities(lobby_id) {
        if let Some(arr) = val.as_array() {
            let (mut enabled_only, all) = parse_activities_array(arr);
            if !all.is_empty() {
                append_local_emulator_activity(&mut enabled_only);
                apply_tv_encore_visibility(&mut enabled_only, &all, tv_allowed);
                return (enabled_only, all);
            }
        }
    }
    let mut fallback = vec![
        LobbyActivity {
            id: "wf-made-arcade-bot".into(),
            label: "Minigames".into(),
            icon: "joystick".into(),
            description: "Pick a Builder game or a Tawkathon classic and call who wins".into(),
            enabled: true,
        },
        LobbyActivity {
            id: "wf-predictions-bot".into(),
            label: "Predictions".into(),
            icon: "trending-up".into(),
            description: "Call what happens next, for your record or for IOUs with friends".into(),
            enabled: true,
        },
    ];
    let all = fallback.clone();
    append_local_emulator_activity(&mut fallback);
    apply_tv_encore_visibility(&mut fallback, &all, tv_allowed);
    (fallback, all)
}

#[allow(dead_code)]
pub fn load_activities_sync(lobby_id: Option<&str>) -> Vec<LobbyActivity> {
    load_activities_pair_sync(lobby_id).0
}

static ACTIVITIES_FETCH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

pub fn refresh_activities(lobby_id: Option<String>) {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        let (mut enabled, all) = load_activities_pair_sync(lobby_id.as_deref());
        mutate_state(|s| {
            apply_tv_encore_visibility(&mut enabled, &all, s.tv_allowed);
            s.activities = enabled;
            s.all_activities = all;
        });
        notify_ui_subscribers();
        return;
    }
    if ACTIVITIES_FETCH_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    forma_core::spawn_bg(move || {
        let (mut enabled, all) = load_activities_pair_sync(lobby_id.as_deref());
        ACTIVITIES_FETCH_IN_FLIGHT.store(false, Ordering::SeqCst);
        mutate_state(|s| {
            apply_tv_encore_visibility(&mut enabled, &all, s.tv_allowed);
            s.activities = enabled;
            s.all_activities = all;
        });
        notify_ui_subscribers();
    });
}

pub fn toggle_lobby_activity(workflow_id: &str, enabled: bool) {
    let snap = snapshot();
    let lid = snap.joined_lobby_id;
    if lid.is_empty() || lid.starts_with("local-") || !snap.is_lobby_owner {
        crate::tawks_runtime::toast_info("Only the lobby host can change lobby games.");
        return;
    }
    let wf_owned = workflow_id.to_string();
    mutate_state(|s| {
        for a in &mut s.all_activities {
            if a.id == wf_owned {
                a.enabled = enabled;
            }
        }
        let mut next: Vec<LobbyActivity> = s
            .all_activities
            .iter()
            .filter(|a| a.enabled)
            .cloned()
            .collect();
        append_local_emulator_activity(&mut next);
        apply_tv_encore_visibility(&mut next, &s.all_activities, s.tv_allowed);
        s.activities = next;
    });
    notify_ui_subscribers();

    let wf_bg = workflow_id.to_string();
    forma_core::spawn_bg(move || {
        match stack::set_lobby_activity_enabled(&lid, &wf_bg, enabled) {
            Ok(val) => {
                if let Some(arr) = val.as_array() {
                    let (mut next_enabled, all) = parse_activities_array(arr);
                    if !all.is_empty() {
                        append_local_emulator_activity(&mut next_enabled);
                        mutate_state(|s| {
                            apply_tv_encore_visibility(&mut next_enabled, &all, s.tv_allowed);
                            s.activities = next_enabled;
                            s.all_activities = all;
                        });
                        notify_ui_subscribers();
                    }
                } else {
                    refresh_activities(Some(lid));
                }
            }
            Err(e) => {
                crate::tawks_runtime::toast_error(&e);
                refresh_activities(Some(lid));
            }
        }
    });
}

pub fn start_lobby_activity(workflow_id: &str, label: &str) {
    let snap = snapshot();
    let lid = snap.joined_lobby_id;
    let can_manage = snap.is_lobby_owner || lid.is_empty() || lid.starts_with("local-") || cfg!(test);
    if !can_manage {
        crate::tawks_runtime::toast_info("Only the lobby host can change the activity.");
        return;
    }
    let prev_game_id = snap.active_game_id.clone();
    if prev_game_id != workflow_id {
        crate::activity_webview::close_active();
    }
    set_end_activity_grace(None);
    let starter_id = crate::seed_current_user().id;
    mutate_state(|s| {
        s.active_game_id = workflow_id.to_string();
        s.active_game_label = label.to_string();
        s.active_game_host_id = starter_id;
        s.is_activity_host = true;
    });
    sounds::play_activity_sound(true);
    if !lid.is_empty() && !lid.starts_with("local-") && !cfg!(test) {
        if workflow_id == ONLINE_EMULATOR_ACTIVITY_ID {
            if !prev_game_id.is_empty() && prev_game_id != ONLINE_EMULATOR_ACTIVITY_ID {
                forma_core::spawn_bg(move || {
                    let _ = stack::set_lobby_game_workflow(&lid, None);
                });
            }
        } else {
            let wf_owned = workflow_id.to_string();
            forma_core::spawn_bg(move || {
                let _ = stack::set_lobby_game_workflow(&lid, Some(&wf_owned));
            });
        }
    }
    notify_ui_subscribers();
}

pub fn end_lobby_activity() {
    let snap = snapshot();
    let lid = snap.joined_lobby_id;
    let can_manage = snap.is_lobby_owner
        || snap.is_activity_host
        || lid.is_empty()
        || lid.starts_with("local-")
        || cfg!(test);
    if !can_manage {
        crate::tawks_runtime::toast_info("Only the lobby host can end the activity.");
        return;
    }
    let was_active = !snap.active_game_id.is_empty();
    let was_local_emu = snap.active_game_id == ONLINE_EMULATOR_ACTIVITY_ID;
    crate::activity_webview::close_active();
    set_end_activity_grace(Some(Duration::from_millis(2500)));
    mutate_state(|s| {
        s.active_game_id.clear();
        s.active_game_label.clear();
        s.active_game_host_id.clear();
        s.is_activity_host = false;
        s.active_game_host_id.clear();
        s.is_activity_host = false;
    });
    if was_active {
        sounds::play_activity_sound(false);
    }
    if !lid.is_empty() && !lid.starts_with("local-") && !was_local_emu && !cfg!(test) {
        forma_core::spawn_bg(move || {
            let _ = stack::set_lobby_game_workflow(&lid, None);
        });
    }
    notify_ui_subscribers();
}

pub fn enable_lobby_chat() {
    let lid = snapshot().joined_lobby_id;
    mutate_state(|s| s.has_lobby_chat = true);
    if !lid.is_empty() && !lid.starts_with("local-") && !cfg!(test) {
        forma_core::spawn_bg(move || {
            let _ = stack::add_lobby_workflow(&lid, "chat", "Lobby Chat");
        });
    }
    notify_ui_subscribers();
}

static USER_VOLUMES: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();

pub fn get_user_volume(key: &str) -> u32 {
    USER_VOLUMES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|m| m.get(key).copied())
        .unwrap_or(100)
}

pub fn set_user_volume(key: &str, pct: u32) {
    if let Ok(mut m) = USER_VOLUMES.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        m.insert(key.to_string(), pct.min(200));
    }
}

pub fn start_call(peer_name: &str) {
    let clean = peer_name.trim();
    let label = if clean.is_empty() {
        "Direct Call".to_string()
    } else {
        format!("Call with {clean}")
    };
    join_lobby(&format!("call-{}", clean.to_ascii_lowercase()), &label);
}


pub fn start_screen_share() {
    if snapshot().go_live {
        stop_go_live();
    }
    let (w, h, fps) = desired_screen_dims();
    start_os_screen_capture(3);
    mutate_state(|s| {
        s.screen_on = true;
        s.studio_capturing_screen = true;
        s.go_live = false;
        s.stage_source = "Your screen".into();
    });
    sounds::play_stream_sound(true);
    voice::render_lobby_video_frame();
    push_stream_flags();
    send_rtc(RtcCmd::PublishVideo {
        is_screen: true,
        is_studio: false,
        title: "Screen Share".into(),
        scene: "Screen".into(),
        width: w,
        height: h,
        fps,
    });
    notify_ui_subscribers();
}

pub fn stop_screen_share() {
    let was_on = snapshot().screen_on;
    stop_os_screen_capture();
    mutate_state(|s| {
        s.screen_on = false;
        s.studio_capturing_screen = false;
    });
    if was_on {
        sounds::play_stream_sound(false);
    }
    push_stream_flags();
    send_rtc(RtcCmd::UnpublishVideo { is_screen: true });
    notify_ui_subscribers();
}

pub fn start_camera() {
    start_os_camera_capture();
    mutate_state(|s| {
        s.camera_on = true;
        s.studio_capturing_camera = true;
        if !s.screen_on && !s.go_live {
            s.stage_source = "Your camera".into();
        }
    });
    sounds::play_stream_sound(true);
    voice::render_lobby_video_frame();
    push_stream_flags();
    send_rtc(RtcCmd::PublishVideo {
        is_screen: false,
        is_studio: false,
        title: "Camera".into(),
        scene: "Camera".into(),
        width: STAGE_W,
        height: STAGE_H,
        fps: 24,
    });
    notify_ui_subscribers();
}

pub fn stop_camera() {
    let was_on = snapshot().camera_on;
    stop_os_camera_capture();
    mutate_state(|s| {
        s.camera_on = false;
        s.studio_capturing_camera = false;
    });
    if was_on {
        sounds::play_stream_sound(false);
    }
    push_stream_flags();
    send_rtc(RtcCmd::UnpublishVideo { is_screen: false });
    notify_ui_subscribers();
}

pub fn start_go_live(title: &str, scene: &str) {
    if snapshot().screen_on {
        stop_screen_share();
    }
    let clean_title = if title.trim().is_empty() {
        "Tawks Live Stream".to_string()
    } else {
        title.trim().to_string()
    };
    let clean_scene = if scene.trim().is_empty() {
        "Screen".to_string()
    } else {
        scene.trim().to_string()
    };
    let cur = snapshot();
    if !cur.studio_capturing_screen && !clean_scene.to_ascii_lowercase().contains("back") {
        start_os_screen_capture(3);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(1);
    GO_LIVE_SINCE.store(now, Ordering::Relaxed);
    mutate_state(|s| {
        s.go_live = true;
        s.screen_on = false;
        s.studio_capturing_screen = !clean_scene.to_ascii_lowercase().contains("back");
        s.go_live_title = clean_title.clone();
        s.go_live_scene = clean_scene.clone();
        s.stage_source = format!("LIVE · {clean_title} ({clean_scene})");
    });
    sounds::play_stream_sound(true);
    voice::render_lobby_video_frame();
    push_stream_flags();
    let (w, h, fps) = desired_screen_dims();
    send_rtc(RtcCmd::PublishVideo {
        is_screen: true,
        is_studio: true,
        title: clean_title,
        scene: clean_scene,
        width: w,
        height: h,
        fps,
    });
    notify_ui_subscribers();
}

pub fn stop_go_live() {
    let was_live = snapshot().go_live;
    GO_LIVE_SINCE.store(0, Ordering::Relaxed);
    stop_os_screen_capture();
    mutate_state(|s| {
        s.go_live = false;
        s.studio_capturing_screen = false;
    });
    if was_live {
        sounds::play_stream_sound(false);
    }
    push_stream_flags();
    send_rtc(RtcCmd::UnpublishVideo { is_screen: true });
    notify_ui_subscribers();
}

thread_local! {
    static POLL_CBS: std::cell::RefCell<Vec<(u64, Box<dyn Fn(LobbyStateSnapshot)>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static LAST_DELIVERED_SNAP: std::cell::RefCell<Option<LobbyStateSnapshot>> =
        const { std::cell::RefCell::new(None) };
}

static POLL_LOOP_STARTED: AtomicBool = AtomicBool::new(false);
static UI_NOTIFY_PENDING: AtomicBool = AtomicBool::new(false);

pub fn notify_ui_subscribers() {
    let (in_call, muted, deafened) = state_cell()
        .lock()
        .map(|s| (!s.joined_lobby_id.is_empty(), s.muted, s.deafened))
        .unwrap_or((false, false, false));
    crate::voice::set_mic_in_call(in_call);
    crate::desktop::update_voice_state(in_call, muted, deafened, false);
    sync_pip_controls_from_state();
    // Coalesce bursts of backend mutations into a single pending UI-thread delivery
    // so rapid Soundhouse/LiveKit updates can never flood the UI task queue.
    if UI_NOTIFY_PENDING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    forma_core::post_ui_task(move || {
        UI_NOTIFY_PENDING.store(false, Ordering::Release);
        let snap = snapshot();
        let should_deliver = LAST_DELIVERED_SNAP.with(|prev| {
            let mut slot = prev.borrow_mut();
            let changed = match slot.as_ref() {
                Some(p) => !p.eq_ui(&snap),
                None => true,
            };
            if changed {
                *slot = Some(snap.clone());
            }
            changed
        });
        if !should_deliver {
            return;
        }
        POLL_CBS.with(|c| {
            for (_, f) in c.borrow().iter() {
                f(snap.clone());
            }
        });
    });
}

/// Register a UI subscriber (event-driven wake + coalesced instant push) for Soundhouse/LiveKit state.
pub fn start_ui_poll(on_tick: impl Fn(LobbyStateSnapshot) + 'static) -> u64 {
    let gen = UI_POLL_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    POLL_CBS.with(|c| c.borrow_mut().push((gen, Box::new(on_tick))));
    LAST_DELIVERED_SNAP.with(|prev| *prev.borrow_mut() = None);
    if cfg!(test) {
        return gen;
    }
    // In parity harness mode (`FORMA_PARITY_PORT`), hydrate `rspc/lobby_panel` synchronously once
    // (so "Bring back <lobby>" matches Tauri's sidebar) without starting live Soundhouse/WebRTC loops.
    if std::env::var_os("FORMA_PARITY_PORT").is_some() {
        if !POLL_LOOP_STARTED.swap(true, Ordering::SeqCst) {
            let initial = voice::load_lobbies();
            if !initial.is_empty() {
                mutate_state(|s| {
                    if s.active_lobbies.is_empty() {
                        s.active_lobbies = initial;
                    }
                });
                notify_ui_subscribers();
            }
        } else {
            let cur = snapshot();
            POLL_CBS.with(|c| {
                if let Some((_, f)) = c.borrow().iter().find(|(g, _)| *g == gen) {
                    f(cur);
                }
            });
        }
        return gen;
    }
    if std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return gen;
    }
    start_soundhouse_bridge();
    if !POLL_LOOP_STARTED.swap(true, Ordering::SeqCst) {
        // Hydrate initial active lobbies from rspc/lobby_panel in background
        forma_core::spawn_bg(|| {
            let initial = voice::load_lobbies();
            if !initial.is_empty() {
                mutate_state(|s| {
                    if s.active_lobbies.is_empty() {
                        s.active_lobbies = initial;
                    }
                });
                notify_ui_subscribers();
            }
        });
        forma_core::spawn_bg(move || {
            let mut last_pushed: Option<LobbyStateSnapshot> = None;
            let mut seen_ver: u64 = u64::MAX;
            let (lock, cvar) = state_wake();
            loop {
                let cur_ver = {
                    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    while *guard == seen_ver {
                        let (g, _) = cvar
                            .wait_timeout(guard, Duration::from_secs(30))
                            .unwrap_or_else(|e| e.into_inner());
                        guard = g;
                        if *guard == seen_ver {
                            // 30s safety wakeup only checks without cloning if version unchanged
                            break;
                        }
                    }
                    *guard
                };
                if cur_ver == seen_ver && last_pushed.is_some() {
                    continue;
                }
                seen_ver = cur_ver;
                let snap = snapshot();
                let changed = match last_pushed.as_ref() {
                    None => true,
                    Some(prev) => !prev.eq_ui(&snap),
                };
                if changed {
                    last_pushed = Some(snap);
                    notify_ui_subscribers();
                }
            }
        });
    }
    gen
}

pub fn stop_ui_poll(gen: u64) {
    POLL_CBS.with(|c| c.borrow_mut().retain(|(g, _)| *g != gen));
}

pub fn format_elapsed(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}


#[cfg(test)]
mod sound_event_tests {
    use super::*;
    use livekit::webrtc::prelude::I420Buffer;

    #[test]
    fn lobby_voice_and_stream_actions_emit_exact_web_sound_events() {
        reset_for_test();
        sounds::reset_for_tests();

        join_lobby("lby-snd-1", "dazed's lobby");
        toggle_mute();
        toggle_mute();
        toggle_deafen();
        // While deafened, stream-started must be suppressed!
        start_screen_share();
        toggle_deafen();
        stop_screen_share();
        leave_lobby();

        let played = sounds::take_played_log();
        assert_eq!(
            played,
            vec![
                SoundName::Join,
                SoundName::Mute,
                SoundName::Unmute,
                SoundName::Deafen,
                SoundName::Undeafen,
                SoundName::StreamStopped,
                SoundName::YouLeave,
            ]
        );
        reset_for_test();
    }

    #[test]
    fn i420_to_rgba_native_preserves_1080p_and_rgba_channel_order() {
        let mut src = vec![0u8; 16 * 16 * 4];
        for px in src.chunks_exact_mut(4) {
            px[0] = 240; // R
            px[1] = 20;  // G
            px[2] = 20;  // B
            px[3] = 255; // A
        }
        let i420 = rgba_to_i420(&src, 16, 16);
        let (ow, oh, out) = i420_to_rgba_native(&i420);
        assert_eq!((ow, oh), (16, 16));
        assert!(out[0] > 200, "R channel must stay red, got {:?}", &out[..4]);
        assert!(out[1] < 50, "G channel must stay low, got {:?}", &out[..4]);
        assert!(out[2] < 50, "B channel must stay low, got {:?}", &out[..4]);
        assert_eq!(out[3], 255);

        let hd = I420Buffer::new(1920, 1080);
        let (hw, hh, _) = i420_to_rgba_native(&hd);
        assert_eq!((hw, hh), (1920, 1080));
    }

    #[test]
    fn emulator_activities_collapse_into_single_emulator_entry() {
        let raw = vec![
            serde_json::json!({ "workflow_id": "wf-cardgame_activity-bot", "name": "Cards", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play_cs-bot", "name": "Counter-Strike", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-encore-bot", "name": "Encore", "enabled": false }),
            serde_json::json!({ "workflow_id": "wf-remote_play_gb-bot", "name": "Game Boy", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play_n64-bot", "name": "N64", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play_pc-bot", "name": "PC", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play_ps1-bot", "name": "PS1", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play_ps2-bot", "name": "PS2", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play-bot", "name": "PS3", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-remote_play_snes-bot", "name": "SNES", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-party-bot", "name": "Tawkathon", "enabled": true }),
            serde_json::json!({ "workflow_id": "wf-trivia_multiplayer-bot", "name": "Trivia", "enabled": true }),
        ];
        let (mut enabled, all) = parse_activities_array(&raw);
        append_local_emulator_activity(&mut enabled);
        apply_tv_encore_visibility(&mut enabled, &all, false);
        let labels_no_tv: Vec<&str> = enabled.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels_no_tv, vec!["Cards", "Emulator", "PC", "Trivia"]);

        apply_tv_encore_visibility(&mut enabled, &all, true);
        let labels_with_tv: Vec<&str> = enabled.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels_with_tv, vec!["Cards", "Emulator", "Encore", "PC", "Trivia"]);
        assert!(
            !all.iter().any(|a| matches!(
                a.label.as_str(),
                "Counter-Strike" | "Game Boy" | "N64" | "PS1" | "PS2" | "PS3" | "SNES" | "Snowdrift" | "Tawkathon"
            )),
            "console emulator, Counter-Strike & Snowdrift entries must be excluded from all_activities: {all:?}"
        );
    }
}
