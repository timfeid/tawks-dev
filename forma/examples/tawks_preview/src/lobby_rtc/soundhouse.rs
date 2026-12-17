//! Persistent Soundhouse WebSocket bridge (using shared `tawks_net::ws` TLS timeouts & auth reconnect).

use super::livekit_room::send_rtc;
use super::{
    clear_joined_lobby_local, clear_remote_video_tracks, leave_lobby, mutate_state,
    notify_ui_subscribers, refresh_activities, refresh_lobby_page_bg, refresh_lobby_panel_bg,
    request_tv_guide, snapshot, LobbyActivity, RtcCmd, TvChannelEntry, TvGameEntry, SH_STARTED,
    SH_TX,
};
use crate::sounds;
use crate::stack;
use crate::voice::{self, LobbyEntry, VoiceParticipant};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tungstenite::{connect, Message};

static TV_BY_LOBBY: OnceLock<Mutex<HashMap<String, Option<Value>>>> = OnceLock::new();
static MUSIC_BY_LOBBY: OnceLock<Mutex<HashMap<String, Option<Value>>>> = OnceLock::new();
static MUSIC_SEARCH_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static ACTIVE_MUSIC_SEARCH_ID: OnceLock<Mutex<String>> = OnceLock::new();

pub(super) fn next_music_search_request_id() -> String {
    let seq = MUSIC_SEARCH_SEQ.fetch_add(1, Ordering::SeqCst);
    let id = format!("forma-ms-{seq}");
    if let Ok(mut g) = ACTIVE_MUSIC_SEARCH_ID.get_or_init(|| Mutex::new(String::new())).lock() {
        *g = id.clone();
    }
    id
}

fn music_map() -> &'static Mutex<HashMap<String, Option<Value>>> {
    MUSIC_BY_LOBBY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn parse_music_track_item(v: &Value, requested_by: Option<&str>) -> Option<super::MusicTrackItem> {
    let video_id = v.get("video_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if video_id.is_empty() && title.is_empty() {
        return None;
    }
    Some(super::MusicTrackItem {
        video_id,
        title,
        artist: v.get("artist").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        album_art: v.get("album_art").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        duration_secs: v
            .get("duration_secs")
            .and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64)))
            .unwrap_or(0),
        kind: v.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        requested_by: requested_by.unwrap_or("").to_string(),
    })
}

fn apply_music_value_to_state(s: &mut super::LobbyStateSnapshot, music_opt: Option<&Value>) {
    if let Some(m) = music_opt {
        s.music_on = true;
        s.music_started_by = m
            .get("started_by")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        s.music_started_by_uid = m
            .get("started_by_user_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        s.music_skip_cost = m.get("skip_cost").and_then(|x| x.as_u64()).unwrap_or(2) as u32;
        s.music_play_next_cost =
            m.get("play_next_cost").and_then(|x| x.as_u64()).unwrap_or(1) as u32;
        if let Some(np) = m.get("now_playing").filter(|v| v.is_object()) {
            s.music_paused = np.get("paused").and_then(|x| x.as_bool()).unwrap_or(false);
            s.music_position_secs = np
                .get("position_secs")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.0) as f32;
            s.music_now = np
                .get("track")
                .and_then(|t| parse_music_track_item(t, None));
        } else {
            s.music_paused = false;
            s.music_position_secs = 0.0;
            s.music_now = None;
        }
        let mut q = Vec::new();
        if let Some(arr) = m.get("queue").and_then(|x| x.as_array()) {
            for item in arr {
                let req = item.get("requested_by").and_then(|x| x.as_str());
                if let Some(tr) = item.get("track").and_then(|t| parse_music_track_item(t, req)) {
                    q.push(tr);
                }
            }
        }
        s.music_queue = q;
    } else {
        s.music_on = false;
        s.music_started_by.clear();
        s.music_started_by_uid.clear();
        s.music_paused = false;
        s.music_now = None;
        s.music_position_secs = 0.0;
        s.music_queue.clear();
    }
}

pub(super) fn sync_active_music_for_room() {
    let cur = snapshot();
    let key = if !cur.joined_lobby_id.is_empty() {
        cur.joined_lobby_id
    } else {
        cur.watching_lobby_id
    };
    let music_opt = music_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&key).cloned())
        .flatten();
    mutate_state(|s| apply_music_value_to_state(s, music_opt.as_ref()));
}
static SEEDED_ACTIVITY_LOBBIES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static ACTIVITY_PACE_SECS: AtomicU64 = AtomicU64::new(0);
static CLIENT_KEY: OnceLock<String> = OnceLock::new();
static CONFIRMED_SEAT_LOBBY: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static PENDING_REJOIN_LOBBY: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static PENDING_MANUAL_JOIN_LOBBY: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn client_key() -> &'static str {
    CLIENT_KEY.get_or_init(|| {
        let pid = std::process::id();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("forma-{pid}-{ts:x}")
    })
}

pub(super) fn note_manual_join(lobby_id: &str, switching: bool) {
    if let Ok(mut g) = PENDING_REJOIN_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = PENDING_MANUAL_JOIN_LOBBY
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *g = Some(lobby_id.to_string());
    }
    if switching {
        if let Ok(mut g) = CONFIRMED_SEAT_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
            *g = None;
        }
    }
}

pub(super) fn clear_seat_tracking() {
    if let Ok(mut g) = CONFIRMED_SEAT_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = PENDING_REJOIN_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = PENDING_MANUAL_JOIN_LOBBY
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *g = None;
    }
}

fn note_confirmed_seat(lobby_id: &str) {
    if let Ok(mut g) = CONFIRMED_SEAT_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(lobby_id.to_string());
    }
    if let Ok(mut g) = PENDING_REJOIN_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = PENDING_MANUAL_JOIN_LOBBY
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *g = None;
    }
}

fn confirmed_seat() -> Option<String> {
    CONFIRMED_SEAT_LOBBY
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

fn has_pending_manual_join() -> bool {
    PENDING_MANUAL_JOIN_LOBBY
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| !s.is_empty()))
        .unwrap_or(false)
}

fn set_pending_rejoin(lobby_id: Option<String>) {
    if let Ok(mut g) = PENDING_REJOIN_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        *g = lobby_id;
    }
}

fn take_pending_rejoin_if_matches(lobby_id: &str) -> bool {
    if let Ok(mut g) = PENDING_REJOIN_LOBBY.get_or_init(|| Mutex::new(None)).lock() {
        if let Some(ref pending) = *g {
            if lobby_id.is_empty() || pending == lobby_id {
                *g = None;
                return true;
            }
        }
    }
    false
}

fn tv_map() -> &'static Mutex<HashMap<String, Option<Value>>> {
    TV_BY_LOBBY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn apply_tv_value_to_state(s: &mut super::LobbyStateSnapshot, tv_opt: Option<&Value>, me_id: &str) {
    if let Some(tv) = tv_opt {
        s.tv_on = true;
        s.tv_started_by = tv
            .get("started_by")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let started_uid = tv
            .get("started_by_user_id")
            .and_then(|x| x.as_str())
            .unwrap_or("");
        s.tv_has_remote = started_uid.is_empty() || started_uid == me_id || (!s.watch_tv_active && s.is_lobby_owner);
        s.tv_source_kind = tv
            .pointer("/source/kind")
            .and_then(|x| x.as_str())
            .unwrap_or("live")
            .to_string();
        s.tv_channel_key = tv
            .pointer("/source/channel/key")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        s.tv_label = tv
            .get("source")
            .map(parse_tv_source_label)
            .unwrap_or_else(|| "Lobby TV".into());
        if s.tv_source_kind == "music" {
            if let Some(now) = tv.pointer("/source/now").filter(|v| v.is_object()) {
                let req = now.get("requested_by").and_then(|x| x.as_str());
                let mut tr = now.get("track").and_then(|t| parse_music_track_item(t, req));
                if let Some(ref mut item) = tr {
                    if item.duration_secs == 0 {
                        item.duration_secs = now
                            .get("duration_secs")
                            .and_then(|x| x.as_u64().or_else(|| x.as_f64().map(|f| f.max(0.0) as u64)))
                            .unwrap_or(0);
                    }
                }
                s.tv_music_now = tr;
                s.tv_music_position_secs = now
                    .get("position_secs")
                    .and_then(|x| x.as_f64())
                    .unwrap_or(0.0) as f32;
            } else {
                s.tv_music_now = None;
                s.tv_music_position_secs = 0.0;
            }
            let mut tq = Vec::new();
            if let Some(arr) = tv.pointer("/source/queue").and_then(|x| x.as_array()) {
                for item in arr {
                    let req = item.get("requested_by").and_then(|x| x.as_str());
                    if let Some(tr) = item.get("track").and_then(|t| parse_music_track_item(t, req)) {
                        tq.push(tr);
                    }
                }
            }
            s.tv_music_queue = tq;
        } else {
            s.tv_music_now = None;
            s.tv_music_position_secs = 0.0;
            s.tv_music_queue.clear();
        }
        s.stage_source = format!("TV · {}", s.tv_label);
    } else {
        s.tv_on = false;
        s.tv_has_remote = false;
        s.tv_source_kind.clear();
        s.tv_channel_key.clear();
        s.tv_label.clear();
        s.tv_started_by.clear();
        s.tv_music_now = None;
        s.tv_music_position_secs = 0.0;
        s.tv_music_queue.clear();
    }
}

fn apply_lobby_tv_summary(s: &mut super::LobbyStateSnapshot, tv_opt: Option<&Value>, me_id: &str) {
    if let Some(tv) = tv_opt {
        s.lobby_tv_on = true;
        let started_id = tv
            .pointer("/started_by/id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        s.lobby_tv_has_remote = s.is_lobby_owner || (!me_id.is_empty() && started_id == me_id);
        let source = tv.get("source").unwrap_or(&Value::Null);
        s.lobby_tv_source_kind = source
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        s.lobby_tv_label = parse_tv_source_label(source);
    } else {
        s.lobby_tv_on = false;
        s.lobby_tv_has_remote = false;
        s.lobby_tv_source_kind.clear();
        s.lobby_tv_label.clear();
    }
}

/// Sync the displayed TV fields from `TV_BY_LOBBY` for the active room ("watch-tv" vs current lobby),
/// while keeping `lobby_tv_*` strictly anchored to the joined lobby so Watch Party never mutates the sidebar!
pub(super) fn sync_active_tv_for_room() {
    let cur = snapshot();
    let key = if cur.watch_tv_active {
        "watch-tv".to_string()
    } else if !cur.joined_lobby_id.is_empty() {
        cur.joined_lobby_id.clone()
    } else {
        cur.watching_lobby_id.clone()
    };
    let (tv_opt, joined_tv_opt) = tv_map()
        .lock()
        .ok()
        .map(|m| {
            let active = m.get(&key).cloned().flatten();
            let joined = if cur.joined_lobby_id.is_empty() {
                None
            } else {
                m.get(&cur.joined_lobby_id).cloned().flatten()
            };
            (active, joined)
        })
        .unwrap_or((None, None));
    let me_id = crate::seed_current_user().id;
    let is_off = tv_opt.is_none();
    mutate_state(|s| {
        apply_tv_value_to_state(s, tv_opt.as_ref(), &me_id);
        apply_lobby_tv_summary(s, joined_tv_opt.as_ref(), &me_id);
    });
    if is_off && !cur.watch_tv_active {
        clear_remote_video_tracks(Some("tawks-tv"));
    }
}

pub(super) fn send_sh(msg: Value) {
    start_soundhouse_bridge();
    if let Some(tx) = SH_TX
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
    {
        let _ = tx.send(msg);
    }
}

fn parse_tv_source_label(source: &Value) -> String {
    match source.get("kind").and_then(|v| v.as_str()).unwrap_or("") {
        "live" => source
            .pointer("/channel/name")
            .and_then(|v| v.as_str())
            .unwrap_or("Live TV")
            .to_string(),
        "netflix" => source
            .pointer("/media/title")
            .and_then(|v| v.as_str())
            .map(|t| format!("Netflix · {t}"))
            .unwrap_or_else(|| "Netflix".into()),
        "youtube" => "YouTube".into(),
        "browser" => "Browser".into(),
        "shield" => match source.get("app").and_then(|v| v.as_str()) {
            Some("prime") => "Prime Video".into(),
            Some("youtube") => "YouTube".into(),
            Some("plex") => "Plex".into(),
            _ => "Shield TV".into(),
        },
        "music" => source
            .pointer("/now/track/title")
            .and_then(|v| v.as_str())
            .map(|t| format!("Music TV · {t}"))
            .unwrap_or_else(|| "Music Videos".into()),
        _ => "Lobby TV".into(),
    }
}

fn resolve_activity_label(activities: &[LobbyActivity], wf_id: &str) -> String {
    if wf_id.is_empty() {
        return String::new();
    }
    if wf_id == super::ONLINE_EMULATOR_ACTIVITY_ID || super::is_console_emulator_activity(wf_id) {
        return "Emulator".into();
    }
    if wf_id == "wf-party-bot" || wf_id == "party" {
        return "Snowdrift".into();
    }
    if let Some(a) = activities.iter().find(|a| a.id == wf_id) {
        return a.label.clone();
    }
    let lower = wf_id.to_ascii_lowercase();
    if lower.contains("prediction") {
        "Predictions".into()
    } else if lower.contains("arcade") || lower.contains("minigame") {
        "Minigames".into()
    } else {
        wf_id
            .trim_start_matches("wf-")
            .trim_end_matches("-bot")
            .replace(['_', '-'], " ")
    }
}

fn handle_soundhouse_incoming(v: &Value) {
    let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
    match kind {
        "join_success" => {
            let lobby_id = v
                .get("lobby_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let lobby_name = v
                .pointer("/lobby/name")
                .and_then(|x| x.as_str())
                .unwrap_or("Lobby")
                .to_string();
            let owner_uid = v
                .pointer("/lobby/owner_user_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let game_wf = v
                .pointer("/lobby/game_workflow")
                .or_else(|| v.pointer("/lobby/view_workflow"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let token = v
                .get("room_token")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let server_url = v
                .get("server_url")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let me = crate::seed_current_user();
            let is_owner = !owner_uid.is_empty() && owner_uid == me.id;
            note_confirmed_seat(&lobby_id);
            eprintln!(
                "[soundhouse] join_success lobby_id='{lobby_id}' name='{lobby_name}' token={} url='{server_url}'",
                !token.is_empty()
            );
            if let Ok(mut seeded) = SEEDED_ACTIVITY_LOBBIES
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
            {
                seeded.remove(&lobby_id);
            }
            let mut need_page_name = false;
            mutate_state(|s| {
                s.joined_lobby_id = lobby_id.clone();
                let existing_non_generic = s
                    .active_lobbies
                    .iter()
                    .find(|l| l.id == lobby_id && !super::is_generic_lobby_name(&l.name))
                    .map(|l| l.name.clone());
                let preferred_name = if super::is_generic_lobby_name(&lobby_name) {
                    if let Some(n) = existing_non_generic {
                        n
                    } else if s.card_lobby_id == lobby_id
                        && !super::is_generic_lobby_name(&s.card_title)
                    {
                        s.card_title.clone()
                    } else {
                        need_page_name = true;
                        lobby_name.clone()
                    }
                } else {
                    lobby_name.clone()
                };
                s.joined_lobby_name = preferred_name.clone();
                if s.viewing_lobby_id == lobby_id {
                    s.viewing_lobby_name = preferred_name.clone();
                }
                if let Some(entry) = s.active_lobbies.iter_mut().find(|l| l.id == lobby_id) {
                    if !super::is_generic_lobby_name(&preferred_name) {
                        entry.name = preferred_name.clone();
                    }
                }
                if !owner_uid.is_empty() {
                    s.joined_lobby_owner_id = owner_uid.clone();
                    s.is_lobby_owner = is_owner;
                }
                s.watching_lobby_id.clear();
                s.watch_tv_active = false;
                s.stage_source = format!("Voice Stage · {preferred_name}");
                s.active_game_id = game_wf.clone();
                s.active_game_label = resolve_activity_label(&s.activities, &game_wf);
                if game_wf.is_empty() {
                    s.active_game_host_id.clear();
                    s.is_activity_host = false;
                } else {
                    s.active_game_host_id = s.joined_lobby_owner_id.clone();
                    s.is_activity_host = s.is_lobby_owner;
                }
            });
            if need_page_name {
                super::refresh_lobby_page_bg(&lobby_id);
            }
            // Web parity (`presence.svelte.ts`): sync mute/deafen immediately after join_success!
            let cur = snapshot();
            let eff_muted = cur.muted || cur.deafened || voice::is_voice_settings_hold();
            send_sh(json!({
                "type": "update_deafened",
                "deafened": cur.deafened,
                "muted": eff_muted,
            }));
            sync_active_tv_for_room();
            sync_active_music_for_room();
            // Pre-load TV guide channels and lobby page (saved custom name, banner, look) on join!
            request_tv_guide();
            super::refresh_lobby_page_bg(&lobby_id);
            notify_ui_subscribers();
            if !token.is_empty() && !server_url.is_empty() {
                send_rtc(RtcCmd::Connect {
                    url: server_url,
                    token,
                    room_label: lobby_id,
                    can_publish: true,
                });
            }
        }
        "tv_watching" => {
            let room = v
                .get("room")
                .and_then(|x| x.as_str())
                .unwrap_or("watch-tv")
                .to_string();
            let token = v
                .get("token")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let url = v
                .get("url")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            mutate_state(|s| {
                s.watch_tv_active = true;
                s.stage_source = "Watch Party TV".into();
            });
            sync_active_tv_for_room();
            notify_ui_subscribers();
            if !token.is_empty() && !url.is_empty() {
                send_rtc(RtcCmd::ConnectWatch {
                    url,
                    token,
                    room_label: room,
                });
            }
        }
        "lobby_watching" => {
            let lobby_id = v
                .get("lobby_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let token = v
                .get("token")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let url = v
                .get("url")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            mutate_state(|s| {
                s.watching_lobby_id = lobby_id.clone();
                s.stage_source = format!("Watching Lobby · {lobby_id}");
            });
            sync_active_tv_for_room();
            notify_ui_subscribers();
            if !token.is_empty() && !url.is_empty() {
                send_rtc(RtcCmd::ConnectWatch {
                    url,
                    token,
                    room_label: lobby_id,
                });
            }
        }
        "lobby_watch_ended" => {
            let reason = v
                .get("reason")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            send_rtc(RtcCmd::DisconnectWatch);
            mutate_state(|s| {
                s.watching_lobby_id.clear();
                if !reason.is_empty() {
                    s.tv_notice = reason;
                }
            });
            notify_ui_subscribers();
        }
        "activity_pace" => {
            let secs = v
                .get("interval_secs")
                .or_else(|| v.get("seconds"))
                .and_then(|x| x.as_u64())
                .unwrap_or(30)
                .clamp(5, 120);
            ACTIVITY_PACE_SECS.store(secs, Ordering::Relaxed);
        }
        "afk_state" => {
            // Soundhouse schema (`types.d.ts:172`): `{ type: "afk_state", afk: AfkView | null }`.
            // Joining a lobby calls `afk_end` which emits `{ type: "afk_state", afk: null }` —
            // `afk: null` means NOT AFK and must NEVER kick the user out of the lobby!
            let afk_val = v.get("afk");
            let is_afk_active = afk_val
                .map(|x| !x.is_null() && x.as_bool() != Some(false))
                .unwrap_or(false);
            if is_afk_active && !has_pending_manual_join() {
                let cur = snapshot();
                if !cur.joined_lobby_id.is_empty() && !cur.joined_lobby_id.starts_with("call:") {
                    let reason = afk_val
                        .and_then(|x| x.get("problem"))
                        .or_else(|| v.get("reason"))
                        .or_else(|| v.get("message"))
                        .and_then(|x| x.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Moved out of lobby due to inactivity.")
                        .to_string();
                    eprintln!("[soundhouse] afk_state active -> leaving local lobby: {reason}");
                    clear_joined_lobby_local(true);
                    crate::tawks_runtime::toast_info(&reason);
                }
            }
        }
        "removed_from_lobby" => {
            let msg_lid = v.get("lobby_id").and_then(|x| x.as_str()).unwrap_or("");
            let reason = v
                .get("reason")
                .or_else(|| v.get("message"))
                .and_then(|x| x.as_str())
                .unwrap_or("Disconnected from lobby.")
                .to_string();
            eprintln!("[soundhouse] removed_from_lobby lobby_id='{msg_lid}' reason='{reason}'");
            let cur = snapshot();
            if msg_lid.is_empty() || cur.joined_lobby_id == msg_lid {
                clear_joined_lobby_local(true);
            }
            crate::tawks_runtime::toast_info(&reason);
        }
        "rejoin_declined" => {
            let msg_lid = v.get("lobby_id").and_then(|x| x.as_str()).unwrap_or("");
            eprintln!("[soundhouse] rejoin_declined lobby_id='{msg_lid}'");
            // Web parity (`presence.svelte.ts:713`): only drop seat if THIS lobby was an active resume attempt.
            if take_pending_rejoin_if_matches(msg_lid) {
                let cur = snapshot();
                if msg_lid.is_empty() || cur.joined_lobby_id == msg_lid {
                    clear_joined_lobby_local(false);
                }
            }
        }
        "call_moved_elsewhere" => {
            let msg_lid = v.get("lobby_id").and_then(|x| x.as_str()).unwrap_or("");
            let device = v
                .get("device_label")
                .and_then(|x| x.as_str())
                .unwrap_or("another device");
            eprintln!("[soundhouse] call_moved_elsewhere lobby_id='{msg_lid}' device='{device}'");
            let cur = snapshot();
            if msg_lid.is_empty() || cur.joined_lobby_id == msg_lid {
                clear_joined_lobby_local(false);
                crate::tawks_runtime::toast_info(&format!("Call continued on {device}"));
            }
        }
        "lobby_added" => {
            if let Some(lob) = v.get("lobby") {
                let lid = lob.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if !lid.is_empty() {
                    let name = lob.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let owner = lob
                        .get("owner_user_id")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let game_wf = lob
                        .get("game_workflow")
                        .or_else(|| lob.get("view_workflow"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let me = crate::seed_current_user();
                    let mut owner_changed_for_joined = false;
                    mutate_state(|s| {
                        if let Some(existing) = s.active_lobbies.iter_mut().find(|x| x.id == lid) {
                            if !name.is_empty()
                                && (!super::is_generic_lobby_name(&name)
                                    || super::is_generic_lobby_name(&existing.name))
                            {
                                existing.name = name.clone();
                            }
                            if !owner.is_empty() {
                                existing.owner_user_id = owner.clone();
                                existing.mine = owner == me.id;
                            }
                        }
                        if s.joined_lobby_id == lid {
                            if !name.is_empty()
                                && (!super::is_generic_lobby_name(&name)
                                    || super::is_generic_lobby_name(&s.joined_lobby_name))
                            {
                                s.joined_lobby_name = name.clone();
                            }
                            if !owner.is_empty() && owner != s.joined_lobby_owner_id {
                                s.joined_lobby_owner_id = owner.clone();
                                s.is_lobby_owner = owner == me.id;
                                owner_changed_for_joined = true;
                            }
                            let keep_local_emu =
                                s.active_game_id == super::ONLINE_EMULATOR_ACTIVITY_ID
                                    && game_wf.is_empty();
                            let ignore_stale_after_end = super::end_activity_grace_active()
                                && s.active_game_id.is_empty()
                                && !game_wf.is_empty();
                            if !keep_local_emu && !ignore_stale_after_end && game_wf != s.active_game_id {
                                if game_wf.is_empty() {
                                    crate::activity_webview::close_active();
                                }
                                s.active_game_id = game_wf.clone();
                                s.active_game_label =
                                    resolve_activity_label(&s.activities, &game_wf);
                                if game_wf.is_empty() {
                                    s.active_game_host_id.clear();
                                    s.is_activity_host = false;
                                } else {
                                    s.active_game_host_id = s.joined_lobby_owner_id.clone();
                                    s.is_activity_host = s.is_lobby_owner;
                                }
                            }
                        }
                    });
                    if owner_changed_for_joined {
                        refresh_lobby_page_bg(&lid);
                    }
                    notify_ui_subscribers();
                }
            }
        }
        "lobby_removed" => {
            let lid = v
                .get("lobby_id")
                .or_else(|| v.pointer("/lobby/id"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if !lid.is_empty() {
                mutate_state(|s| {
                    s.active_lobbies.retain(|x| x.id != lid);
                });
                notify_ui_subscribers();
            }
        }
        "lobby_watchers" => {
            let n = v
                .get("watchers")
                .and_then(|x| x.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            mutate_state(|s| s.watchers_count = n);
        }
        "tv_access" => {
            let allowed = v.get("allowed").and_then(|x| x.as_bool()).unwrap_or(false);
            mutate_state(|s| {
                s.tv_allowed = allowed;
                super::apply_tv_encore_visibility(&mut s.activities, &s.all_activities, allowed);
            });
            notify_ui_subscribers();
        }
        "tv_state" => {
            let msg_lobby_id = v
                .get("lobby_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let tv_obj = v.get("tv").filter(|x| !x.is_null()).cloned();
            if !msg_lobby_id.is_empty() {
                if let Ok(mut map) = tv_map().lock() {
                    map.insert(msg_lobby_id.clone(), tv_obj.clone());
                }
            }
            let me_id = crate::seed_current_user().id;
            let mut tv_stopped_here = false;
            mutate_state(|s| {
                if !msg_lobby_id.is_empty() && msg_lobby_id == s.joined_lobby_id {
                    apply_lobby_tv_summary(s, tv_obj.as_ref(), &me_id);
                }
                let matches_room = msg_lobby_id.is_empty()
                    || (s.watch_tv_active && msg_lobby_id == "watch-tv")
                    || (!s.watch_tv_active
                        && (msg_lobby_id == s.joined_lobby_id
                            || msg_lobby_id == s.watching_lobby_id));
                if !matches_room {
                    return;
                }
                apply_tv_value_to_state(s, tv_obj.as_ref(), &me_id);
                if tv_obj.is_none() {
                    tv_stopped_here = true;
                }
            });
            if tv_stopped_here {
                clear_remote_video_tracks(Some("tawks-tv"));
            } else {
                notify_ui_subscribers();
            }
        }
        "tv_notice" => {
            if let Some(txt) = v.get("text").and_then(|x| x.as_str()) {
                let msg = txt.to_string();
                mutate_state(|s| s.tv_notice = msg.clone());
                notify_ui_subscribers();
                if !msg.is_empty() {
                    crate::tawks_runtime::toast_info(&msg);
                }
            }
        }
        "music_state" => {
            let msg_lobby_id = v
                .get("lobby_id")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let music_obj = v.get("music").filter(|x| x.is_object()).cloned();
            if !msg_lobby_id.is_empty() {
                if let Ok(mut map) = music_map().lock() {
                    map.insert(msg_lobby_id.clone(), music_obj.clone());
                }
            }
            mutate_state(|s| {
                let matches_room = msg_lobby_id.is_empty()
                    || msg_lobby_id == s.joined_lobby_id
                    || msg_lobby_id == s.watching_lobby_id;
                if matches_room {
                    apply_music_value_to_state(s, music_obj.as_ref());
                }
            });
            notify_ui_subscribers();
        }
        "music_search_results" => {
            let req_id = v.get("request_id").and_then(|x| x.as_str()).unwrap_or("");
            let expected = ACTIVE_MUSIC_SEARCH_ID
                .get_or_init(|| Mutex::new(String::new()))
                .lock()
                .ok()
                .map(|g| g.clone())
                .unwrap_or_default();
            if !expected.is_empty() && !req_id.is_empty() && req_id != expected {
                return;
            }
            let err = v
                .get("error")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let videos_first = v
                .get("videos_first")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);
            let songs: Vec<super::MusicTrackItem> = v
                .get("results")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| parse_music_track_item(t, None))
                        .collect()
                })
                .unwrap_or_default();
            let videos: Vec<super::MusicTrackItem> = v
                .get("videos")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| parse_music_track_item(t, None))
                        .collect()
                })
                .unwrap_or_default();
            mutate_state(|s| {
                s.music_search_loading = false;
                s.music_search_error = err;
                s.music_search_songs = songs;
                s.music_search_videos = videos;
                s.music_search_videos_first = videos_first;
            });
            notify_ui_subscribers();
        }
        "music_notice" => {
            if let Some(txt) = v.get("text").and_then(|x| x.as_str()) {
                let text = txt.to_string();
                mutate_state(|s| s.music_notice = text.clone());
                forma_core::post_ui_task(move || {
                    crate::tawks_runtime::toast_info(&text);
                });
                notify_ui_subscribers();
            }
        }
        "tv_guide" => {
            let mut chs = Vec::new();
            if let Some(arr) = v.get("channels").and_then(|x| x.as_array()) {
                for c in arr {
                    let key = c.get("key").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let name = c.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if key.is_empty() || name.is_empty() {
                        continue;
                    }
                    chs.push(TvChannelEntry {
                        key,
                        name,
                        number: c
                            .get("number")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        sports: c.get("sports").and_then(|x| x.as_bool()).unwrap_or(false),
                    });
                }
            }
            let nhl_live = v
                .get("nhl_games")
                .map(super::nhl::parse_nhl_stream_games)
                .unwrap_or_default();
            mutate_state(|s| {
                s.tv_channels = chs;
                s.tv_nhl_live_games = nhl_live;
            });
            notify_ui_subscribers();
        }
        "tv_sports" => {
            let mut games = Vec::new();
            if let Some(arr) = v.get("games").and_then(|x| x.as_array()) {
                for g in arr {
                    let id = g.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let short = g
                        .get("short")
                        .or_else(|| g.get("title"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let title = g
                        .get("title")
                        .or_else(|| g.get("short"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    if id.is_empty() || short.is_empty() {
                        continue;
                    }
                    let ch_key = g
                        .get("channels")
                        .and_then(|x| x.as_array())
                        .and_then(|a| a.first())
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    games.push(TvGameEntry {
                        id,
                        league: g.get("league").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        title,
                        short,
                        detail: g.get("detail").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        live: g.get("live").and_then(|x| x.as_bool()).unwrap_or(false),
                        channel_key: ch_key,
                        prime: g.get("prime").and_then(|x| x.as_bool()).unwrap_or(false),
                    });
                }
            }
            mutate_state(|s| s.tv_games = games);
            notify_ui_subscribers();
        }
        "active_lobbies" => {
            let me = crate::seed_current_user();
            let mut entries = Vec::new();
            let mut roster_by_lobby: HashMap<String, Vec<VoiceParticipant>> = HashMap::new();
            let mut game_wf_by_lobby: HashMap<String, String> = HashMap::new();
            if let Some(map) = v.get("lobbies").and_then(|x| x.as_object()) {
                for (lid, room) in map {
                    let name = room
                        .pointer("/lobby/name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Voice Lobby")
                        .to_string();
                    let owner_user_id = room
                        .pointer("/lobby/owner_user_id")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let game_wf = room
                        .pointer("/lobby/game_workflow")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    game_wf_by_lobby.insert(lid.clone(), game_wf);
                    let mut members = Vec::new();
                    if let Some(users_obj) = room.get("users").and_then(|x| x.as_object()) {
                        for (uid_key, val) in users_obj {
                            // Soundhouse `LobbyRoomResource.users` is `HashMap<UserId, Vec<UserRoomResource>>`
                            let entry = val
                                .as_array()
                                .and_then(|arr| arr.first())
                                .unwrap_or(val);
                            let user_obj = entry.get("user").unwrap_or(entry);
                            let uid = user_obj
                                .get("id")
                                .and_then(|x| x.as_str())
                                .unwrap_or(uid_key)
                                .to_string();
                            let username = user_obj
                                .get("username")
                                .and_then(|x| x.as_str())
                                .unwrap_or(&uid)
                                .to_string();
                            let uname = user_obj
                                .get("display_name")
                                .and_then(|x| x.as_str())
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or(&username)
                                .to_string();
                            let is_self = uid == me.id
                                || username.eq_ignore_ascii_case(&me.username)
                                || uname.eq_ignore_ascii_case(&me.display_name);
                            let raw_av = user_obj
                                .get("avatar_url")
                                .or_else(|| user_obj.get("avatar"))
                                .and_then(|x| x.as_str());
                            let av = if is_self && !me.avatar_url.is_empty() {
                                me.avatar_url.clone()
                            } else {
                                crate::shell_data::resolve_avatar_url_for_user(raw_av, &uid, &username)
                            };
                            let is_muted = entry
                                .get("is_muted")
                                .or_else(|| entry.get("muted"))
                                .and_then(|x| x.as_bool())
                                .unwrap_or(false);
                            let is_deafened = entry
                                .get("is_deafened")
                                .or_else(|| entry.get("deafened"))
                                .and_then(|x| x.as_bool())
                                .unwrap_or(false);
                            members.push(VoiceParticipant {
                                id: uid,
                                name: uname,
                                avatar_url: av,
                                muted: is_muted,
                                deafened: is_deafened,
                                speaking: false,
                                is_self,
                            });
                        }
                    }
                    let mine = !owner_user_id.is_empty() && owner_user_id == me.id;
                    let host_name = members
                        .iter()
                        .find(|m| !owner_user_id.is_empty() && m.id == owner_user_id)
                        .or_else(|| members.first())
                        .map(|m| m.name.clone())
                        .unwrap_or_else(|| "Host".into());
                    entries.push(LobbyEntry {
                        id: lid.clone(),
                        name,
                        host_name,
                        owner_user_id,
                        member_count: members.len(),
                        bring_back: mine,
                        mine,
                        is_live: !members.is_empty(),
                        roster: members.clone(),
                    });
                    roster_by_lobby.insert(lid.clone(), members);
                }
            }
            mutate_state(|s| {
                // Merge Soundhouse active rooms with panel metadata (preserving comeback rows!)
                for e in &entries {
                    if let Some(existing) = s.active_lobbies.iter_mut().find(|x| x.id == e.id) {
                        existing.name = e.name.clone();
                        existing.member_count = e.member_count;
                        existing.is_live = e.is_live;
                        if !e.roster.is_empty() {
                            existing.roster = e.roster.clone();
                        }
                        if !e.owner_user_id.is_empty() {
                            existing.owner_user_id = e.owner_user_id.clone();
                            existing.mine = e.mine;
                        }
                    } else {
                        s.active_lobbies.push(e.clone());
                    }
                }
                // Update member counts for any lobby no longer reported active by Soundhouse
                for existing in &mut s.active_lobbies {
                    if !entries.iter().any(|e| e.id == existing.id) && existing.id != s.joined_lobby_id {
                        existing.member_count = 0;
                        existing.is_live = false;
                        existing.roster.clear();
                    }
                }
                let mut activity_changed: Option<bool> = None;
                if !s.joined_lobby_id.is_empty() {
                    if let Some(mut list) = roster_by_lobby.remove(&s.joined_lobby_id) {
                        if !list.is_empty() {
                            let prev_speaking: HashSet<String> = s
                                .participants
                                .iter()
                                .filter(|p| p.speaking)
                                .map(|p| p.id.clone())
                                .collect();
                            for p in &mut list {
                                if prev_speaking.contains(&p.id) {
                                    p.speaking = true;
                                }
                            }
                            s.participants = list;
                        }
                    }
                    if let Some(next_gw) = game_wf_by_lobby.remove(&s.joined_lobby_id) {
                        let already_seeded = SEEDED_ACTIVITY_LOBBIES
                            .get_or_init(|| Mutex::new(HashSet::new()))
                            .lock()
                            .map(|mut set| !set.insert(s.joined_lobby_id.clone()))
                            .unwrap_or(true);
                        let keep_local_emu =
                            s.active_game_id == super::ONLINE_EMULATOR_ACTIVITY_ID
                                && next_gw.is_empty();
                        let ignore_stale_after_end = super::end_activity_grace_active()
                            && s.active_game_id.is_empty()
                            && !next_gw.is_empty();
                        if !keep_local_emu && !ignore_stale_after_end && next_gw != s.active_game_id {
                            if already_seeded {
                                activity_changed = Some(!next_gw.is_empty());
                            }
                            if next_gw.is_empty() {
                                crate::activity_webview::close_active();
                            }
                            s.active_game_id = next_gw.clone();
                            s.active_game_label = resolve_activity_label(&s.activities, &next_gw);
                            if next_gw.is_empty() {
                                s.active_game_host_id.clear();
                                s.is_activity_host = false;
                            } else {
                                s.active_game_host_id = s.joined_lobby_owner_id.clone();
                                s.is_activity_host = s.is_lobby_owner;
                            }
                        }
                    }
                    if let Some(cur_row) = entries.iter().find(|e| e.id == s.joined_lobby_id) {
                        if !cur_row.owner_user_id.is_empty() {
                            s.joined_lobby_owner_id = cur_row.owner_user_id.clone();
                            s.is_lobby_owner = cur_row.mine;
                        }
                    }
                }
                if let Some(started) = activity_changed {
                    sounds::play_activity_sound(started);
                }
            });
            notify_ui_subscribers();
        }
        "lobbies_changed" => {
            refresh_lobby_panel_bg();
        }
        "error" => {
            if let Some(msg) = v.get("message").and_then(|x| x.as_str()) {
                eprintln!("[soundhouse] server error: {msg}");
                mutate_state(|s| s.last_error = msg.to_string());
                crate::tawks_runtime::toast_info(msg);
            }
        }
        _ => {}
    }
}

/// Clear stale lobby/TV state after signing in or signing out; the Soundhouse bridge loop detects
/// the changed JWT within ~80ms and reconnects immediately with the new account!
pub fn reconnect_for_new_session() {
    leave_lobby();
    if let Ok(mut map) = tv_map().lock() {
        map.clear();
    }
    if let Ok(mut seeded) = SEEDED_ACTIVITY_LOBBIES
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
    {
        seeded.clear();
    }
    mutate_state(|s| {
        s.active_lobbies.clear();
        s.tv_allowed = cfg!(test);
        s.tv_channels.clear();
        s.tv_games.clear();
        s.tv_nhl_live_games.clear();
        s.tv_nhl_api_games.clear();
        s.tv_nhl_error.clear();
        s.tv_notice.clear();
        s.watch_tv_active = false;
        s.watching_lobby_id.clear();
    });
    send_rtc(RtcCmd::DisconnectWatch);
    notify_ui_subscribers();
    refresh_lobby_panel_bg();
    refresh_activities(None);
}

/// Start the persistent Soundhouse WS bridge (connects with JWT, keeps alive, decodes all Lobby + TV messages).
pub fn start_soundhouse_bridge() {
    if std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    if SH_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(ws_url) = stack::soundhouse_ws_url() else {
        SH_STARTED.store(false, Ordering::SeqCst);
        return;
    };
    let (tx, rx) = std::sync::mpsc::channel::<Value>();
    if let Ok(mut g) = SH_TX.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(tx);
    }

    forma_core::spawn_bg(move || {
        let mut backoff = Duration::from_secs(1);
        loop {
            let Some(token) = stack::access_token() else {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            };
            let connected_token = token.clone();
            match connect(&ws_url) {
                Ok((mut socket, _)) => {
                    tawks_net::ws::set_read_timeout(socket.get_ref(), Some(Duration::from_millis(160)));
                    let init = json!({
                        "type": "init",
                        "auth_code": token,
                        "device_label": "Forma Desktop",
                        "reports_activity": true,
                        "client_key": client_key(),
                    });
                    if socket.send(Message::Text(init.to_string().into())).is_ok() {
                        eprintln!("[soundhouse] connected to {ws_url}");
                        mutate_state(|s| s.soundhouse_connected = true);
                        backoff = Duration::from_secs(1);

                        // Drain queued outgoing commands first so a fresh user `join` (`resume: false`)
                        // is never preempted by a speculative `resume: true`!
                        let mut sent_join_for_current = false;
                        let snap = snapshot();
                        let mut send_failed = false;
                        while let Ok(cmd) = rx.try_recv() {
                            if cmd.get("type").and_then(|t| t.as_str()) == Some("join")
                                && cmd.get("lobby_id").and_then(|l| l.as_str())
                                    == Some(snap.joined_lobby_id.as_str())
                            {
                                sent_join_for_current = true;
                            }
                            if let Err(e) = socket.send(Message::Text(cmd.to_string().into())) {
                                eprintln!("[soundhouse] initial queue send failed: {e}");
                                send_failed = true;
                                break;
                            }
                        }

                        // Web parity (`presence.svelte.ts:585-591`): only pass `resume: true` when
                        // reclaiming a previously confirmed seat; an unconfirmed press must send `resume: false`.
                        if !send_failed
                            && !sent_join_for_current
                            && !snap.joined_lobby_id.is_empty()
                            && !snap.joined_lobby_id.starts_with("local-")
                        {
                            let is_confirmed_resume =
                                confirmed_seat().as_deref() == Some(snap.joined_lobby_id.as_str());
                            if is_confirmed_resume {
                                set_pending_rejoin(Some(snap.joined_lobby_id.clone()));
                            }
                            if let Err(e) = socket.send(Message::Text(
                                json!({
                                    "type": "join",
                                    "lobby_id": snap.joined_lobby_id,
                                    "resume": is_confirmed_resume,
                                })
                                .to_string()
                                .into(),
                            )) {
                                eprintln!("[soundhouse] reconnect join send failed: {e}");
                                send_failed = true;
                            }
                        }
                        if !send_failed && snap.watch_tv_active {
                            let _ = socket.send(Message::Text(json!({ "type": "tv_watch" }).to_string().into()));
                        }
                        if !send_failed && !snap.watching_lobby_id.is_empty() {
                            let _ = socket.send(Message::Text(
                                json!({ "type": "lobby_watch", "lobby_id": snap.watching_lobby_id })
                                    .to_string()
                                    .into(),
                            ));
                        }

                        let mut last_ping = Instant::now();
                        let mut pending_ping_at: Option<Instant> = None;
                        let mut missed_pongs: u32 = 0;
                        let mut last_voice_active = Instant::now();
                        let mut token_switched = false;
                        let mut auth_expired = false;
                        let mut received_any_server_msg = false;

                        if !send_failed {
                            'conn: loop {
                                // Reconnect immediately whenever the user signs in / signs out!
                                if stack::access_token().as_deref() != Some(connected_token.as_str()) {
                                    let _ = socket.close(None);
                                    token_switched = true;
                                    break 'conn;
                                }
                                while let Ok(cmd) = rx.try_recv() {
                                    if let Err(e) = socket.send(Message::Text(cmd.to_string().into())) {
                                        eprintln!("[soundhouse] send failed: {e}");
                                        break 'conn;
                                    }
                                }
                                // Periodic `voice_active` heartbeat matching `activity_pace` so active users aren't AFK-kicked
                                let pace = ACTIVITY_PACE_SECS.load(Ordering::Relaxed);
                                if pace > 0 && last_voice_active.elapsed() >= Duration::from_secs(pace) {
                                    last_voice_active = Instant::now();
                                    let cur = snapshot();
                                    if !cur.joined_lobby_id.is_empty() && !cur.deafened {
                                        let _ = socket.send(Message::Text(
                                            json!({ "type": "voice_active" }).to_string().into(),
                                        ));
                                    }
                                }
                                // Web parity (`presence.svelte.ts`): 5s ping/pong RTT measurement + 3-timeout reconnect
                                if let Some(sent_at) = pending_ping_at {
                                    if sent_at.elapsed() >= Duration::from_secs(3) {
                                        missed_pongs += 1;
                                        pending_ping_at = None;
                                        if missed_pongs >= 3 {
                                            eprintln!("[soundhouse] 3 missed pongs, reconnecting");
                                            let _ = socket.close(None);
                                            break 'conn;
                                        }
                                    }
                                } else if last_ping.elapsed() >= Duration::from_secs(5) {
                                    if socket
                                        .send(Message::Text(json!({"type": "ping"}).to_string().into()))
                                        .is_err()
                                    {
                                        break 'conn;
                                    }
                                    let now = Instant::now();
                                    last_ping = now;
                                    pending_ping_at = Some(now);
                                }
                                match socket.read() {
                                    Ok(Message::Text(txt)) => {
                                        received_any_server_msg = true;
                                        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                            let msg_type = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
                                            if msg_type == "ping" {
                                                let _ = socket.send(Message::Text(
                                                    json!({"type": "pong"}).to_string().into(),
                                                ));
                                            } else if msg_type == "pong" {
                                                missed_pongs = 0;
                                                if let Some(sent_at) = pending_ping_at.take() {
                                                    let rtt = sent_at.elapsed().as_millis().clamp(1, 9999) as u32;
                                                    mutate_state(|s| s.latency_ms = rtt);
                                                }
                                            } else {
                                                handle_soundhouse_incoming(&v);
                                            }
                                        }
                                    }
                                    Ok(Message::Ping(p)) => {
                                        let _ = socket.send(Message::Pong(p));
                                    }
                                    Ok(Message::Close(frame)) => {
                                        let code = frame.as_ref().map(|f| u16::from(f.code));
                                        let reason = frame
                                            .as_ref()
                                            .map(|f| f.reason.to_string())
                                            .unwrap_or_default();
                                        eprintln!(
                                            "[soundhouse] closed by server: code={code:?} reason='{reason}'"
                                        );
                                        if code == Some(4001) || (!received_any_server_msg && code != Some(1000)) {
                                            auth_expired = true;
                                        }
                                        break 'conn;
                                    }
                                    Ok(_) => {}
                                    Err(ref e) if tawks_net::ws::is_would_block(e) => {}
                                    Err(e) => {
                                        eprintln!("[soundhouse] read error: {e}");
                                        break 'conn;
                                    }
                                }
                            }
                        }
                        mutate_state(|s| s.soundhouse_connected = false);
                        if auth_expired {
                            eprintln!("[soundhouse] access token expired (4001), forcing refresh");
                            let _ = stack::force_refresh_access_token(Some(&connected_token));
                            backoff = Duration::from_secs(1);
                            continue;
                        }
                        if token_switched {
                            continue;
                        }
                    }
                }
                Err(e) => {
                    eprintln!("[soundhouse] connect failed ({ws_url}): {e}");
                }
            }
            std::thread::sleep(backoff);
            backoff = (backoff * 2).min(Duration::from_secs(15));
        }
    });
}

#[cfg(test)]
mod protocol_tests {
    use super::*;
    use crate::lobby_rtc::{join_lobby, reset_for_test};

    #[test]
    fn afk_state_null_on_join_does_not_disconnect_lobby() {
        reset_for_test();
        join_lobby("lby-dazed-1", "GET IN HERE");
        assert_eq!(snapshot().joined_lobby_id, "lby-dazed-1");

        // Exact Soundhouse `afk_end` payload emitted when joining a lobby:
        handle_soundhouse_incoming(&json!({
            "type": "afk_state",
            "afk": null,
        }));
        assert_eq!(
            snapshot().joined_lobby_id,
            "lby-dazed-1",
            "afk_state with afk: null must NOT disconnect the joined lobby"
        );

        // Now confirm the seat via join_success, then simulate a real AFK kick (non-null AfkView):
        handle_soundhouse_incoming(&json!({
            "type": "join_success",
            "lobby_id": "lby-dazed-1",
            "lobby": { "id": "lby-dazed-1", "name": "GET IN HERE", "owner_user_id": "u-dazed" },
            "room_token": "",
            "server_url": "",
        }));
        assert_eq!(snapshot().joined_lobby_id, "lby-dazed-1");

        handle_soundhouse_incoming(&json!({
            "type": "afk_state",
            "afk": { "from_lobby_name": "GET IN HERE", "problem": null },
        }));
        assert!(
            snapshot().joined_lobby_id.is_empty(),
            "non-null AfkView must move seated user out of lobby"
        );
        reset_for_test();
    }

    #[test]
    fn rejoin_declined_and_removed_from_other_lobby_do_not_drop_fresh_join() {
        reset_for_test();
        join_lobby("lby-dazed-2", "GET IN HERE");
        assert_eq!(snapshot().joined_lobby_id, "lby-dazed-2");

        // Fresh user join has no pending resume, so a stale rejoin_declined must be ignored:
        handle_soundhouse_incoming(&json!({
            "type": "rejoin_declined",
            "lobby_id": "lby-dazed-2",
        }));
        assert_eq!(
            snapshot().joined_lobby_id,
            "lby-dazed-2",
            "rejoin_declined without an active resume attempt must NOT disconnect"
        );

        // removed_from_lobby for a different lobby must NOT drop the current lobby:
        handle_soundhouse_incoming(&json!({
            "type": "removed_from_lobby",
            "lobby_id": "lby-other-999",
            "reason": "Old lobby closed.",
            "banned": false,
        }));
        assert_eq!(snapshot().joined_lobby_id, "lby-dazed-2");

        // When a resume IS pending for this lobby, rejoin_declined DOES drop the seat:
        set_pending_rejoin(Some("lby-dazed-2".into()));
        handle_soundhouse_incoming(&json!({
            "type": "rejoin_declined",
            "lobby_id": "lby-dazed-2",
        }));
        assert!(snapshot().joined_lobby_id.is_empty());

        // removed_from_lobby for the active lobby DOES drop the seat:
        join_lobby("lby-dazed-3", "GET IN HERE");
        handle_soundhouse_incoming(&json!({
            "type": "removed_from_lobby",
            "lobby_id": "lby-dazed-3",
            "reason": "This lobby isn't available.",
            "banned": false,
        }));
        assert!(snapshot().joined_lobby_id.is_empty());

        // call_moved_elsewhere for the active lobby DOES drop local seat cleanly:
        join_lobby("lby-dazed-4", "GET IN HERE");
        handle_soundhouse_incoming(&json!({
            "type": "call_moved_elsewhere",
            "lobby_id": "lby-dazed-4",
            "device_label": "Tawks on Windows",
        }));
        assert!(snapshot().joined_lobby_id.is_empty());
        reset_for_test();
    }
}

