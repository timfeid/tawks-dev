//! Native Local Emulator + Zero-Config WebRTC Rollback Netplay + Shared Save Drives
//! + Retro Trophies + Deterministic Tiny Replays (`<50 KB` `.temu`) Pane (`EmuPane`).

use crate::emu_rtc::{connect_webrtc_transport, EmuRtcHandle};
use crate::game_controls;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use forma_core::{
    create_effect, create_signal, el_button, el_canvas, el_col, el_icon, el_input, el_overlay,
    el_row, el_scroll, el_stack, el_text, is_physical_key_held, is_text_input_focused, on_cleanup,
    post_ui_task, update_canvas_rgba, with_ui, write_clipboard, Align, Color, Corners, Edges,
    Justify, NodeId, Overflow, Signal, Size, StylePatch, StyleRule, StyleSheet,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tawks_emu::builtin_core::HyperPuckCore;
use tawks_emu::library::{
    current_os_tag, ConsolePlatform, EmuLibrary, LocalRomEntry, RemoteCatalog, RemoteCoreItem,
    RemoteOnlineRoom, RemoteReplayEntry, RemoteRomItem,
};
use tawks_emu::libretro::LibretroCore;
use tawks_emu::netplay::{NetRole, NetplayStats, OnlineRoomDescriptor, RollbackSession};
use tawks_emu::replay::{ReplayFile, ReplayPlayer, ReplayRecorder};
use tawks_emu::trophies::{TrophyUnlock, TrophyWatcher};
use tawks_emu::{EmuCore, PadState};

const EMU_CANVAS_KEY: &str = "tawks-emu-stage";
static ACTIVE_EMU_GEN: AtomicU64 = AtomicU64::new(0);

/// Immediately stop and silence any background emulator thread + audio stream
/// (called when closing or navigating away from the Emulator activity/channel).
pub fn stop_active_emulator() {
    ACTIVE_EMU_GEN.store(0, Ordering::SeqCst);
}

#[derive(Clone)]
pub struct EmuPaneProps {
    pub active_channel: Signal<String>,
    pub show_userlist: Signal<bool>,
    pub lobby_id: forma_core::Prop<String>,
    pub is_activity_host: forma_core::Prop<bool>,
}

enum EmuCmd {
    LoadBuiltin,
    LoadRom {
        core_path: PathBuf,
        rom_path: PathBuf,
        rom_id: Option<String>,
        title: String,
    },
    LoadAndJoinRoom {
        core_path: Option<PathBuf>,
        rom_path: Option<PathBuf>,
        rom_id: Option<String>,
        title: String,
        room_id: String,
        host_addr: String,
        use_webrtc: bool,
        spectator: bool,
        input_delay: u32,
    },
    Reset,
    EnableOnlineWebRtc,
    EnableOnlineUdp,
    JoinOnlineUdp(String),
    GoSolo,
    SwapPorts,
    TakeP2,
    ToggleBotPeer,
    // Shared Friend-Group Save Drives & Cloud Savestate Bookmarks
    SetDrive(String, String),
    SyncSramNow,
    SaveCloudSlot(u8),
    LoadCloudSlot(u8),
    // Deterministic Tiny Replays (`.temu`)
    #[allow(dead_code)]
    ToggleRecordReplay,
    PlayReplay(ReplayFile, String),
    ReplayTogglePause,
    ReplaySeekDelta(i64),
    ReplayCycleSpeed,
    ReplayStop,
}

#[derive(Clone, Debug, Default)]
struct EmuUiSnapshot {
    rom_title: String,
    core_sha_short: String,
    rom_sha_short: String,
    width: u32,
    height: u32,
    role_label: String,
    is_online: bool,
    is_host: bool,
    is_spectator: bool,
    host_addr: String,
    rtc_status: String,
    bot_peer_running: bool,
    active_drive_name: String,
    trophies_unlocked: usize,
    last_trophy: String,
    #[allow(dead_code)]
    recording_frames: Option<u64>,
    replay_label: Option<String>,
    replay_cursor: u64,
    replay_total: u64,
    replay_paused: bool,
    replay_speed: f32,
    stats: NetplayStats,
    status_line: String,
}

fn emu_api_base() -> String {
    if let Ok(custom) = std::env::var("TAWKS_EMU_API_URL") {
        if !custom.trim().is_empty() {
            return custom.trim().trim_end_matches('/').to_string();
        }
    }
    if let Ok(party_url) = std::env::var("PARTY_PUBLIC_URL") {
        let trimmed = party_url.trim();
        if !trimmed.is_empty() {
            let base = trimmed
                .trim_end_matches('/')
                .trim_end_matches("/party/ws")
                .replacen("wss://", "https://", 1)
                .replacen("ws://", "http://", 1);
            return format!("{base}/party/emu");
        }
    }
    if std::env::var("TAWKS_ENV")
        .map(|v| v.eq_ignore_ascii_case("local"))
        .unwrap_or(false)
    {
        return "http://127.0.0.1:8095/party/emu".into();
    }
    format!("{}/party/emu", crate::stack::PROD_API_URL)
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn resolve_or_download_core(
    lib: &EmuLibrary,
    core_prefix: &str,
    remote_cores: &[RemoteCoreItem],
    token: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(local) = lib.find_installed_core(core_prefix) {
        return Ok(local);
    }
    let os = current_os_tag();
    let needle = core_prefix.to_ascii_lowercase();
    if let Some(rc) = remote_cores
        .iter()
        .find(|c| c.platform_os == os && c.name.to_ascii_lowercase().contains(&needle))
    {
        let (path, _sha) = lib.download_verified_with_auth(
            &rc.download_url,
            token,
            &lib.cores_dir,
            &rc.filename,
            rc.sha256.as_deref(),
        )?;
        return Ok(path);
    }
    Err(format!(
        "Missing {os} libretro core matching '{core_prefix}' in ~/.tawks/emu/cores/"
    ))
}

/// Acquires the ROM and matching libretro core needed to join an online room:
/// 1) Local library cache hit by SHA-256,
/// 2) Host's ephemerally shared room ROM (`/party/emu/rooms/:id/rom`) — works without server library permission,
/// 3) Private server ROM catalog (when the user has permission).
fn acquire_room_rom_and_core(
    lib: &EmuLibrary,
    api_base: &str,
    rm: &RemoteOnlineRoom,
    cat: &RemoteCatalog,
    token: Option<&str>,
) -> Result<(PathBuf, PathBuf, Option<String>, String), String> {
    let mut rom_id_out = rm.rom_id.clone();
    let mut title_out = rm.rom_title.clone();
    let mut fallback_core = rm.core_id.clone();

    let rom_path = if !rm.rom_sha256.is_empty() {
        lib.scan()
            .into_iter()
            .find(|e| e.rom_sha256.eq_ignore_ascii_case(&rm.rom_sha256))
            .and_then(|e| e.rom_path)
    } else {
        None
    };

    let rom_path = match rom_path {
        Some(local) => local,
        None if rm.has_shared_rom => {
            let (p, _) = lib.download_shared_room_rom(
                api_base,
                token,
                &rm.id,
                rm.rom_filename.as_deref(),
                (!rm.rom_sha256.is_empty()).then_some(rm.rom_sha256.as_str()),
            )?;
            p
        }
        None => {
            let found = cat.roms.iter().find(|r| {
                rm.rom_id.as_deref() == Some(r.id.as_str())
                    || r.sha256.as_deref() == Some(rm.rom_sha256.as_str())
                    || r.title == rm.rom_title
            });
            let Some(rom_item) = found else {
                return Err(format!(
                    "Waiting for host to share '{}' (or load a local copy)",
                    rm.rom_title
                ));
            };
            rom_id_out = Some(rom_item.id.clone());
            title_out = rom_item.title.clone();
            fallback_core = rom_item.recommended_core.clone();
            let (p, _) = lib.download_verified_with_auth(
                &rom_item.download_url,
                token,
                &lib.roms_dir,
                &rom_item.filename,
                (!rm.rom_sha256.is_empty()).then_some(rm.rom_sha256.as_str()),
            )?;
            p
        }
    };

    let detected_core = ConsolePlatform::detect_for_path(&rom_path)
        .map(|p| p.recommended_core_prefix().to_string())
        .unwrap_or(fallback_core);
    let core_path = resolve_or_download_core(lib, &detected_core, &cat.cores, token)?;
    Ok((rom_path, core_path, rom_id_out, title_out))
}

fn ensure_emu_styles() {
    if with_ui(|ui| ui.has_rule("emu::pane")) {
        return;
    }
    let bg = forma_core::resolve_token("tawks.bg").unwrap_or(Color::rgb(9, 9, 11));
    let border = forma_core::resolve_token("tawks.border").unwrap_or(Color::rgba(255, 255, 255, 18));
    let primary = forma_core::resolve_token("tawks.primary").unwrap_or(Color::rgb(57, 255, 20));
    let primary_fg = forma_core::resolve_token("tawks.primary_fg").unwrap_or(Color::rgb(5, 5, 7));
    let hover = forma_core::resolve_token("tawks.hover").unwrap_or(Color::rgb(39, 39, 42));
    let fg = forma_core::resolve_token("tawks.fg").unwrap_or(Color::rgb(250, 250, 250));
    let muted = forma_core::resolve_token("tawks.muted").unwrap_or(Color::rgb(161, 161, 170));
    let dim = forma_core::resolve_token("tawks.dim").unwrap_or(Color::rgb(113, 113, 122));
    let surface = Color::rgb(20, 20, 23); // exact Tawks #141417 card/toolbar surface
    let subtle_border = Color::rgba(255, 255, 255, 16);
    let sec_bg = Color::rgb(39, 39, 42); // exact Tawks #27272a secondary button
    let sec_hover = Color::rgb(63, 63, 70); // exact Tawks #3f3f46 secondary hover

    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "emu::pane",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(bg),
                        radius: Some(Corners::new(0.0, 8.0, 0.0, 0.0)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::header",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(48.0)),
                        pad: Some(Edges::xy(0.0, 16.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        bg: Some(bg),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::hdivider",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(1.0)),
                        bg: Some(border),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::vdivider",
                    base: StylePatch {
                        w: Some(Size::Px(1.0)),
                        h: Some(Size::Fill),
                        bg: Some(border),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::header_left",
                    base: StylePatch {
                        align: Some(Align::Center),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::header_right",
                    base: StylePatch {
                        align: Some(Align::Center),
                        gap: Some(6.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::title",
                    base: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(600),
                        color: Some(fg),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::badge",
                    base: StylePatch {
                        pad: Some(Edges::xy(2.5, 8.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(57, 255, 20, 31)),
                        border_color: Some(Color::rgba(57, 255, 20, 77)),
                        border_width: Some(1.0),
                        font_size: Some(11.0),
                        font_weight: Some(600),
                        color: Some(primary),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::badge_dim",
                    base: StylePatch {
                        pad: Some(Edges::xy(2.5, 8.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(surface),
                        border_color: Some(subtle_border),
                        border_width: Some(1.0),
                        font_size: Some(11.0),
                        font_weight: Some(500),
                        color: Some(muted),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::body",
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
                    class: "emu::stage_col",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        pad: Some(Edges::all(16.0)),
                        gap: Some(10.0),
                        align: Some(Align::Stretch),
                        justify: Some(Justify::Start),
                        bg: Some(bg),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::canvas_frame",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgb(0, 0, 0)),
                        border_color: Some(subtle_border),
                        border_width: Some(1.0),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::canvas",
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
                    class: "emu::fs_overlay",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgb(0, 0, 0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::fs_stage",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgb(0, 0, 0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::fs_hud",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::all(14.0)),
                        justify: Some(Justify::End),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::fs_exit_btn",
                    base: StylePatch {
                        pad: Some(Edges::xy(7.0, 10.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgba(14, 14, 18, 170)),
                        border_color: Some(Color::rgba(255, 255, 255, 36)),
                        border_width: Some(1.0),
                        align: Some(Align::Center),
                        opacity: Some(0.35),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(24, 24, 30, 235)),
                        border_color: Some(Color::rgba(255, 255, 255, 72)),
                        opacity: Some(1.0),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::fs_exit_lbl",
                    base: StylePatch {
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::stage_bar",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(8.0, 12.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(surface),
                        border_color: Some(subtle_border),
                        border_width: Some(1.0),
                        gap: Some(6.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::dot_live",
                    base: StylePatch {
                        w: Some(Size::Px(8.0)),
                        h: Some(Size::Px(8.0)),
                        radius: Some(Corners::all(99.0)),
                        bg: Some(primary),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::dot_dim",
                    base: StylePatch {
                        w: Some(Size::Px(8.0)),
                        h: Some(Size::Px(8.0)),
                        radius: Some(Corners::all(99.0)),
                        bg: Some(dim),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::stats_panel",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(6.0, 0.0, 0.0, 0.0)),
                        gap: Some(4.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::slot_col",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::side_slot",
                    base: StylePatch {
                        h: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::stat_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        justify: Some(Justify::Between),
                        align: Some(Align::Center),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::inline_row",
                    base: StylePatch {
                        align: Some(Align::Center),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::wrap_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(Align::Center),
                        gap: Some(6.0),
                        wrap: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::mono",
                    base: StylePatch {
                        font_size: Some(11.5),
                        color: Some(Color::rgb(212, 212, 216)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::muted",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: Some(muted),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::eyebrow",
                    base: StylePatch {
                        font_size: Some(10.5),
                        font_weight: Some(600),
                        tracking: Some(0.8),
                        color: Some(dim),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::gold",
                    base: StylePatch {
                        font_size: Some(11.5),
                        font_weight: Some(600),
                        color: Some(Color::rgb(250, 204, 21)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::sidebar",
                    base: StylePatch {
                        w: Some(Size::Px(324.0)),
                        h: Some(Size::Fill),
                        bg: Some(bg),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::tabs_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(12.0, 12.0, 4.0, 12.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::tabs_rail",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::all(3.0)),
                        gap: Some(3.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(surface),
                        border_color: Some(subtle_border),
                        border_width: Some(1.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::tab_pill",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(28.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        font_size: Some(12.0),
                        font_weight: Some(500),
                        color: Some(muted),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 16)),
                        color: Some(fg),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::tab_pill_active",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(28.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(primary),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(primary_fg),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(82, 255, 51)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::side_scroll",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        pad: Some(Edges::trbl(8.0, 12.0, 14.0, 12.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::side_col",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::all(12.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(surface),
                        border_color: Some(subtle_border),
                        border_width: Some(1.0),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::card_title",
                    base: StylePatch {
                        font_size: Some(13.0),
                        font_weight: Some(600),
                        color: Some(fg),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::ghost_btn",
                    base: StylePatch {
                        h: Some(Size::Px(30.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        font_size: Some(12.0),
                        font_weight: Some(500),
                        color: Some(Color::rgb(212, 212, 216)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(hover),
                        color: Some(fg),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::ghost_btn_active",
                    base: StylePatch {
                        h: Some(Size::Px(30.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(57, 255, 20, 26)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(primary),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(57, 255, 20, 42)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::btn",
                    base: StylePatch {
                        h: Some(Size::Px(30.0)),
                        pad: Some(Edges::xy(0.0, 11.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(sec_bg),
                        font_size: Some(12.0),
                        font_weight: Some(500),
                        color: Some(fg),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(sec_hover),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::btn_primary",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(34.0)),
                        pad: Some(Edges::xy(0.0, 14.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(primary),
                        font_size: Some(12.5),
                        font_weight: Some(600),
                        color: Some(primary_fg),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(82, 255, 51)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::btn_danger",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(34.0)),
                        pad: Some(Edges::xy(0.0, 14.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgb(220, 38, 38)),
                        font_size: Some(12.5),
                        font_weight: Some(600),
                        color: Some(Color::rgb(255, 255, 255)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(239, 68, 68)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::btn_rec_live",
                    base: StylePatch {
                        h: Some(Size::Px(30.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgb(220, 38, 38)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(255, 255, 255)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(239, 68, 68)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::input",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(34.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(bg),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        border_width: Some(1.0),
                        font_size: Some(12.5),
                        color: Some(fg),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: Some(StylePatch {
                        border_color: Some(primary),
                        ..Default::default()
                    }),
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::rom_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(8.0, 10.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(255, 255, 255, 6)),
                        gap: Some(2.0),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(hover),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::room_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(8.0, 10.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(57, 255, 20, 16)),
                        border_color: Some(Color::rgba(57, 255, 20, 64)),
                        border_width: Some(1.0),
                        gap: Some(6.0),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(57, 255, 20, 26)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::ico",
                    base: StylePatch {
                        w: Some(Size::Px(16.0)),
                        h: Some(Size::Px(16.0)),
                        color: Some(primary),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::icon_btn",
                    base: StylePatch {
                        w: Some(Size::Px(32.0)),
                        h: Some(Size::Px(32.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        color: Some(muted),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(hover),
                        color: Some(fg),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "emu::icon_btn_ico",
                    base: StylePatch {
                        w: Some(Size::Px(15.0)),
                        h: Some(Size::Px(15.0)),
                        color: Some(muted),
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

fn poll_local_pads(kb_as_p2: bool) -> ([PadState; 4], usize) {
    let mut out = [PadState::default(); 4];
    let mut kb_p2_touched = false;

    if !is_text_input_focused() {
        let mut kb1 = PadState::default();
        kb1.set(PadState::UP, is_physical_key_held("KeyW") || is_physical_key_held("ArrowUp"));
        kb1.set(PadState::DOWN, is_physical_key_held("KeyS") || is_physical_key_held("ArrowDown"));
        kb1.set(PadState::LEFT, is_physical_key_held("KeyA") || is_physical_key_held("ArrowLeft"));
        kb1.set(PadState::RIGHT, is_physical_key_held("KeyD") || is_physical_key_held("ArrowRight"));
        kb1.set(PadState::A, is_physical_key_held("KeyZ") || is_physical_key_held("Space"));
        kb1.set(PadState::B, is_physical_key_held("KeyX") || is_physical_key_held("ShiftLeft"));
        kb1.set(PadState::X, is_physical_key_held("KeyC"));
        kb1.set(PadState::Y, is_physical_key_held("KeyV"));
        kb1.set(PadState::L, is_physical_key_held("KeyQ"));
        kb1.set(PadState::R, is_physical_key_held("KeyE"));
        kb1.set(PadState::L2, is_physical_key_held("KeyF") || is_physical_key_held("ControlLeft"));
        kb1.set(PadState::R2, is_physical_key_held("KeyR"));
        kb1.set(PadState::START, is_physical_key_held("Enter"));
        kb1.set(PadState::SELECT, is_physical_key_held("Backspace"));

        let mut kb2 = PadState::default();
        kb2.set(PadState::UP, is_physical_key_held("KeyI"));
        kb2.set(PadState::DOWN, is_physical_key_held("KeyK"));
        kb2.set(PadState::LEFT, is_physical_key_held("KeyJ"));
        kb2.set(PadState::RIGHT, is_physical_key_held("KeyL"));
        kb2.set(PadState::A, is_physical_key_held("KeyU"));
        kb2.set(PadState::B, is_physical_key_held("KeyO"));
        kb2.set(PadState::START, is_physical_key_held("KeyY"));
        kb2.set(PadState::SELECT, is_physical_key_held("KeyH"));
        if kb2.0 != 0 {
            kb_p2_touched = true;
        }

        if kb_as_p2 {
            out[1].0 |= kb1.0 | kb2.0;
        } else {
            out[0].0 |= kb1.0;
            out[1].0 |= kb2.0;
        }
    }

    let pads = game_controls::connected_pads();
    let hw_count = pads.len().min(4);
    let window_focused = forma_core::is_window_focused();
    let mut analog_axes = [[0i16; 4]; 4];
    let mut dpad_held = [false; 4];
    let axis_i16 = |v: f32| -> i16 {
        if v.abs() < 0.12 {
            0
        } else {
            (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
        }
    };
    if window_focused {
        // When `kb_as_p2` is enabled with 1+ gamepads, map Gamepad #0 -> slot 0, Keyboard -> slot 1,
        // and any additional gamepads (#1, #2) -> slots 2, 3 so nobody collides on slot 1.
        for (idx, gp) in pads.iter().take(4).enumerate() {
            let dst_slot = if kb_as_p2 {
                match idx {
                    0 => 0,
                    1 => 2,
                    2 => 3,
                    _ => continue,
                }
            } else {
                idx
            };
            let dst = &mut out[dst_slot];
            let has_dpad = gp.buttons[12] > 0.5
                || gp.buttons[13] > 0.5
                || gp.buttons[14] > 0.5
                || gp.buttons[15] > 0.5;
            dpad_held[dst_slot] = has_dpad;
            analog_axes[dst_slot] = [
                axis_i16(gp.axes[0]),
                axis_i16(gp.axes[1]),
                axis_i16(gp.axes[2]),
                axis_i16(gp.axes[3]),
            ];
            if gp.axes[1] < -0.35 || gp.buttons[12] > 0.5 {
                dst.set(PadState::UP, true);
            }
            if gp.axes[1] > 0.35 || gp.buttons[13] > 0.5 {
                dst.set(PadState::DOWN, true);
            }
            if gp.axes[0] < -0.35 || gp.buttons[14] > 0.5 {
                dst.set(PadState::LEFT, true);
            }
            if gp.axes[0] > 0.35 || gp.buttons[15] > 0.5 {
                dst.set(PadState::RIGHT, true);
            }
            // Standard RetroPad physical layout (Xbox / PlayStation -> libretro RetroPad):
            //   South (Xbox A / PS Cross)    -> RetroPad B (N64 A, SNES B, PS1 Cross)
            //   East  (Xbox B / PS Circle)   -> RetroPad A (SNES A, PS1 Circle)
            //   West  (Xbox X / PS Square)   -> RetroPad Y (N64 B, SNES Y, PS1 Square)
            //   North (Xbox Y / PS Triangle) -> RetroPad X (SNES X, PS1 Triangle)
            //   LT / L2                      -> RetroPad L2 (N64 Z-Trigger)
            //   RT / R2                      -> RetroPad R2 (N64 C-buttons shift)
            if gp.buttons[0] > 0.5 {
                dst.set(PadState::B, true);
            }
            if gp.buttons[1] > 0.5 {
                dst.set(PadState::A, true);
            }
            if gp.buttons[2] > 0.5 {
                dst.set(PadState::Y, true);
            }
            if gp.buttons[3] > 0.5 {
                dst.set(PadState::X, true);
            }
            if gp.buttons[4] > 0.5 {
                dst.set(PadState::L, true);
            }
            if gp.buttons[5] > 0.5 {
                dst.set(PadState::R, true);
            }
            if gp.buttons[6] > 0.5 {
                dst.set(PadState::L2, true);
            }
            if gp.buttons[7] > 0.5 {
                dst.set(PadState::R2, true);
            }
            if gp.buttons[8] > 0.5 {
                dst.set(PadState::SELECT, true);
            }
            if gp.buttons[9] > 0.5 {
                dst.set(PadState::START, true);
            }
        }
    }
    tawks_emu::libretro::set_local_analog_axes(analog_axes, dpad_held);

    let mut local_count = hw_count.max(1);
    if kb_as_p2 {
        local_count = (hw_count + 1).clamp(2, 4);
    } else if kb_p2_touched {
        local_count = local_count.max(2);
    }
    (out, local_count)
}

fn spawn_emu_audio_stream(
    ring: Arc<Mutex<VecDeque<f32>>>,
    muted: Arc<AtomicBool>,
    gen_id: u64,
) -> (Option<cpal::Stream>, u32) {
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        return (None, 48_000);
    };
    let Ok(config) = device.default_output_config() else {
        return (None, 48_000);
    };
    let channels = config.channels() as usize;
    let out_rate = config.sample_rate().0.max(8_000);
    let stream_cfg: cpal::StreamConfig = config.into();
    let Ok(stream) = device.build_output_stream(
        &stream_cfg,
        move |data: &mut [f32], _| {
            let is_muted =
                muted.load(Ordering::Relaxed) || ACTIVE_EMU_GEN.load(Ordering::Relaxed) != gen_id;
            let mut q = match ring.lock() {
                Ok(g) => g,
                Err(_) => {
                    data.fill(0.0);
                    return;
                }
            };
            for frame in data.chunks_mut(channels.max(1)) {
                let l = q.pop_front().unwrap_or(0.0);
                let r = q.pop_front().unwrap_or(l);
                let (vl, vr) = if is_muted { (0.0, 0.0) } else { (l, r) };
                if frame.len() >= 2 {
                    frame[0] = vl;
                    frame[1] = vr;
                    for s in &mut frame[2..] {
                        *s = (vl + vr) * 0.5;
                    }
                } else if let Some(s) = frame.first_mut() {
                    *s = (vl + vr) * 0.5;
                }
            }
        },
        |_err| {},
        None,
    ) else {
        return (None, out_rate);
    };
    let _ = stream.play();
    (Some(stream), out_rate)
}

fn push_resampled_stereo(
    ring: &mut VecDeque<f32>,
    pcm_i16: &[i16],
    src_rate: u32,
    dst_rate: u32,
) {
    let src_frames = pcm_i16.len() / 2;
    if src_frames == 0 {
        return;
    }
    let max_samples = 16_384;
    if src_rate == dst_rate || src_rate == 0 || dst_rate == 0 {
        for &s in pcm_i16 {
            if ring.len() >= max_samples {
                ring.pop_front();
            }
            ring.push_back(s as f32 / 32768.0);
        }
        return;
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let dst_frames = ((src_frames as f64) / ratio).round().max(1.0) as usize;
    for i in 0..dst_frames {
        let pos = i as f64 * ratio;
        let idx = (pos as usize).min(src_frames - 1);
        let next = (idx + 1).min(src_frames - 1);
        let frac = (pos - idx as f64) as f32;
        let l0 = pcm_i16[idx * 2] as f32 / 32768.0;
        let r0 = pcm_i16[idx * 2 + 1] as f32 / 32768.0;
        let l1 = pcm_i16[next * 2] as f32 / 32768.0;
        let r1 = pcm_i16[next * 2 + 1] as f32 / 32768.0;
        if ring.len() + 2 > max_samples {
            ring.pop_front();
            ring.pop_front();
        }
        ring.push_back(l0 + (l1 - l0) * frac);
        ring.push_back(r0 + (r1 - r0) * frac);
    }
}

fn spawn_bot_p2_udp_peer(host_addr: String, stop: Arc<AtomicBool>) {
    std::thread::Builder::new()
        .name("tawks-emu-p2-bot".into())
        .spawn(move || {
            let mut p2 = RollbackSession::new_solo(HyperPuckCore::new());
            if p2.join_online_udp(&host_addr, 1).is_err() {
                return;
            }
            let frame_dur = Duration::from_micros(16_667);
            let mut next = Instant::now();
            let mut phase: u64 = 0;
            while !stop.load(Ordering::Relaxed) {
                let mut pad = PadState::default();
                let cyc = phase % 90;
                if cyc < 45 {
                    pad.set(PadState::UP, true);
                } else {
                    pad.set(PadState::DOWN, true);
                }
                if cyc % 30 == 0 {
                    pad.set(PadState::A, true);
                }
                p2.tick(pad, PadState::default());
                phase += 1;
                next += frame_dur;
                let now = Instant::now();
                if next > now {
                    std::thread::sleep(next - now);
                } else {
                    next = now;
                }
            }
        })
        .ok();
}

static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

pub struct EmuPane;

impl EmuPane {
    #[allow(dead_code)]
    pub fn mount(props: EmuPaneProps) -> NodeId {
        let host = el_col();
        with_ui(|ui| ui.root = Some(host));
        Self::mount_into(host, props)
    }

    pub fn mount_into(parent: NodeId, props: EmuPaneProps) -> NodeId {
        let _ = props.active_channel;
        let show_userlist = props.show_userlist;
        ensure_emu_styles();

        let root = el_col();
        with_ui(|ui| {
            ui.add_class(root, "emu::pane");
            ui.append_child(parent, root);
        });

        let lobby_id_str = props.lobby_id.get().trim().to_string();
        let in_lobby = !lobby_id_str.is_empty();
        let is_lobby_host = in_lobby && props.is_activity_host.get();
        let lobby_room_id: Option<String> = if in_lobby {
            let clean: String = lobby_id_str
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(48)
                .collect();
            Some(format!("lobby-{clean}"))
        } else {
            None
        };

        let api_base = emu_api_base();
        let initial_muted = std::env::var("FORMA_EMU_MUTE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let alive = Arc::new(AtomicBool::new(true));
        let muted = Arc::new(AtomicBool::new(initial_muted));
        let user_picked_rom = Arc::new(AtomicBool::new(false));
        let gen_id = NEXT_GEN.fetch_add(1, Ordering::Relaxed).wrapping_add(1).max(1);
        ACTIVE_EMU_GEN.store(gen_id, Ordering::SeqCst);
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<EmuCmd>();
        let cmd_tx = Arc::new(Mutex::new(cmd_tx));

        // Friend-group Save Drives (`Public` + live user friend groups)
        let mut drive_options: Vec<(String, String)> = vec![("public".into(), "Public".into())];
        for fg in crate::seed_friend_group_options() {
            if !fg.id.is_empty() && !fg.name.is_empty() {
                drive_options.push((fg.id, fg.name));
            }
        }
        let drive_idx_sig = create_signal(0usize);

        let snap_sig = create_signal(EmuUiSnapshot {
            rom_title: "Hyper Puck '94 (Built-In)".into(),
            core_sha_short: "builtin-hyper".into(),
            rom_sha_short: "builtin-hyper".into(),
            width: 320,
            height: 200,
            role_label: if is_lobby_host {
                "ONLINE HOST (P1)".into()
            } else if in_lobby {
                "WAITING FOR HOST".into()
            } else {
                "SOLO LOCAL".into()
            },
            is_online: is_lobby_host,
            is_host: is_lobby_host,
            active_drive_name: "Public".into(),
            replay_speed: 1.0,
            status_line: if is_lobby_host {
                "Hosting lobby (P1) — pick any game and teammates auto-join!".into()
            } else if in_lobby {
                "Waiting for lobby activity host to start a game…".into()
            } else {
                "60fps local emulation • Zero-config WebRTC rollback, Peer ROM Sharing, Shared Saves & Tiny Replays!".into()
            },
            ..Default::default()
        });
        let muted_sig = create_signal(initial_muted);
        let side_tab_sig = create_signal(0u8); // 0 = Games, 1 = Online, 2 = Saves
        let panel_open_sig = create_signal(true);
        let stats_open_sig = create_signal(false);
        let controls_open_sig = create_signal(false);
        let local_roms_sig = create_signal(EmuLibrary::default().scan());
        let nas_catalog_sig = create_signal(RemoteCatalog::default());
        let nas_status_sig = create_signal("Checking library...".to_string());
        let nas_search_sig = create_signal(String::new());
        let active_rooms_sig = create_signal(Vec::<RemoteOnlineRoom>::new());
        let replays_sig = create_signal(Vec::<RemoteReplayEntry>::new());
        let join_addr_sig = create_signal(String::new());
        let pads_shared: Arc<Mutex<([PadState; 4], usize)>> =
            Arc::new(Mutex::new(([PadState::default(); 4], 1)));
        let kb_as_p2_flag = Arc::new(AtomicBool::new(false));
        let kb_as_p2_sig = create_signal(false);

        let fetch_remote = {
            let api = api_base.clone();
            move |query: String| {
                let api = api.clone();
                nas_status_sig.set("Loading library...".into());
                std::thread::spawn(move || {
                    let lib = EmuLibrary::default();
                    let token = crate::stack::access_token();
                    let cat_res = lib.fetch_remote_catalog(
                        &api,
                        token.as_deref(),
                        if query.trim().is_empty() {
                            None
                        } else {
                            Some(query.trim())
                        },
                    );
                    let rooms_res = lib.fetch_remote_rooms(&api, token.as_deref());
                    let replays_res = lib.list_remote_replays(&api, token.as_deref());
                    post_ui_task(move || {
                        match cat_res {
                            Ok(cat) => {
                                let msg = if cat.has_library || !cat.roms.is_empty() {
                                    format!(
                                        "{} games • {} cores available",
                                        cat.roms.len(),
                                        cat.cores.len(),
                                    )
                                } else {
                                    format!(
                                        "{} cores ready • Use 'Load ROM...' or join a friend's shared room.",
                                        cat.cores.len(),
                                    )
                                };
                                nas_catalog_sig.set(cat);
                                nas_status_sig.set(msg);
                            }
                            Err(_) => {
                                nas_status_sig.set("Server library offline — use 'Load ROM...' or local ROMs above.".into());
                            }
                        }
                        if let Ok(rooms) = rooms_res {
                            active_rooms_sig.set(rooms);
                        }
                        if let Ok(reps) = replays_res {
                            replays_sig.set(reps);
                        }
                    });
                });
            }
        };

        fetch_remote(String::new());

        // ── Tawks-native Header bar (48px + 1px divider, matching Builder/Lobby/Chat) ──
        let header = el_row();
        let h_divider = el_row();
        let h_left = el_row();
        let h_ico = el_icon("gamepad-2");
        let h_title = el_text("Emulator");
        let role_badge = el_text(if is_lobby_host {
            "Host"
        } else if in_lobby {
            "Waiting"
        } else {
            "Solo"
        });
        let h_right = el_row();
        let reset_btn = el_button("Reset");
        let mute_btn = el_button(if initial_muted { "Muted" } else { "Sound" });
        let panel_btn = el_button("Library");
        let fs_btn = el_row();
        let fs_ico = el_icon("maximize");
        let fs_sig = create_signal(false);
        let fs_overlay_slot = el_col();
        let _ = show_userlist;

        with_ui(|ui| {
            ui.add_class(header, "emu::header");
            ui.add_class(h_divider, "emu::hdivider");
            ui.add_class(h_left, "emu::header_left");
            ui.add_class(h_ico, "emu::ico");
            ui.add_class(h_title, "emu::title");
            ui.add_class(role_badge, "emu::badge_dim");
            ui.add_class(h_right, "emu::header_right");
            ui.add_class(reset_btn, "emu::ghost_btn");
            ui.add_class(mute_btn, "emu::ghost_btn");
            ui.add_class(panel_btn, "emu::ghost_btn_active");
            ui.add_class(fs_btn, "emu::icon_btn");
            ui.add_class(fs_ico, "emu::icon_btn_ico");

            ui.append_child(h_left, h_ico);
            ui.append_child(h_left, h_title);
            ui.append_child(h_left, role_badge);
            ui.append_child(fs_btn, fs_ico);
            ui.append_child(h_right, reset_btn);
            ui.append_child(h_right, mute_btn);
            ui.append_child(h_right, panel_btn);
            ui.append_child(h_right, fs_btn);
            ui.append_child(header, h_left);
            ui.append_child(header, h_right);
            ui.append_child(root, header);
            ui.append_child(root, h_divider);

            let tx = cmd_tx.clone();
            ui.set_on_press(reset_btn, move || {
                if let Ok(g) = tx.lock() {
                    let _ = g.send(EmuCmd::Reset);
                }
            });
            let muted_flag = muted.clone();
            ui.set_on_press(mute_btn, move || {
                let next = !muted_sig.get_untracked();
                muted_flag.store(next, Ordering::Relaxed);
                muted_sig.set(next);
            });
            ui.set_on_press(panel_btn, move || {
                panel_open_sig.set(!panel_open_sig.get_untracked());
            });
            ui.set_on_press(fs_btn, move || {
                let next = !fs_sig.get_untracked();
                fs_sig.set(next);
                forma_core::set_window_fullscreen(next);
            });
        });

        // ── Main split body: Left maximized #000 stage + Right collapsible tabbed Tawks drawer ──
        let body = el_row();
        let stage_col = el_col();
        let canvas_frame = el_col();
        let canvas_node = el_canvas(EMU_CANVAS_KEY, 640, 480);

        // Sleek Tawks stage footer (matching LobbyPane `.tv_bar`)
        let stage_bar = el_col();
        let bar_top = el_row();
        let bar_left = el_row();
        let bar_dot = el_row();
        let bar_game_title = el_text("Hyper Puck '94");
        let bar_port_badge = el_text("P1");
        let bar_pad_lbl = el_text("Keyboard");
        let bar_right = el_row();
        let kb_p2_btn = el_button("KB -> P2");
        let controls_btn = el_button("Controls");
        let stats_btn = el_button("Stats");

        // Conditional Replay scrub bar (only mounted while playing a replay!)
        let replay_slot = el_col();
        let replay_bar = el_row();
        let rep_status_lbl = el_text("");
        let rep_pause_btn = el_button("Pause");
        let rep_back_btn = el_button("-5s");
        let rep_fwd_btn = el_button("+5s");
        let rep_spd_btn = el_button("1x");
        let rep_stop_btn = el_button("Exit");

        // Conditional Stats & Diagnostics panel (only mounted when `Stats` toggled on!)
        let stats_slot = el_col();
        let stats_box = el_col();
        let telem_line1 = el_text("Frame 0 • 320x200 @ 60fps");
        let telem_line2 = el_text("Rollbacks 0 • Resyncs 0 • TX 0 KB / RX 0 KB");
        let trophy_line = el_text("Trophies: 0 unlocked");

        // Right collapsible tabbed drawer
        let body_side_slot = el_row();
        let side_vdiv = el_row();
        let sidebar = el_col();
        let tabs_wrap = el_col();
        let tabs_rail = el_row();
        let tab_games_btn = el_button("Games");
        let tab_online_btn = el_button("Online");
        let tab_saves_btn = el_button("Saves");
        let side_scroll = el_scroll();
        let side_tab_host = el_col();

        // Tab 0: Games (Local ready games + Server catalog)
        let games_tab_col = el_col();
        let lib_card = el_col();
        let lib_hdr_row = el_row();
        let lib_hdr = el_text("Ready to Play");
        let lib_hdr_btns = el_row();
        let load_rom_btn = el_button("Load ROM...");
        let rescan_btn = el_button("Rescan");
        let rom_list_box = el_col();

        let nas_card = el_col();
        let nas_hdr_row = el_row();
        let nas_hdr = el_text("Server Library");
        let nas_refresh_btn = el_button("Refresh");
        let nas_search_in = el_input();
        let nas_status_txt = el_text("");
        let nas_list_box = el_col();

        // Tab 1: Online (WebRTC P2P + Active Rooms + Direct LAN UDP)
        let online_tab_col = el_col();
        let online_card = el_col();
        let online_hdr = el_text("Online Session");
        let online_status = el_text("Play solo or go online mid-game.");
        let online_toggle_btn = el_button("Go Online (P2P)");
        let online_ctx_row = el_row();
        let swap_ports_btn = el_button("Swap P1 / P2");
        let take_p2_btn = el_button("Take P2");
        let rooms_box = el_col();

        let lan_card = el_col();
        let lan_hdr = el_text("Direct LAN / UDP");
        let host_addr_text = el_text("Not hosting on LAN");
        let lan_btn_row = el_row();
        let udp_host_btn = el_button("Host LAN");
        let copy_addr_btn = el_button("Copy Addr");
        let bot_peer_btn = el_button("P2 Bot");
        let join_input = el_input();
        let join_btn = el_button("Join Host as P2");

        // Tab 2: Saves & Replays & Trophies
        let saves_tab_col = el_col();
        let save_card = el_col();
        let save_hdr_row = el_row();
        let save_hdr = el_text("Save Drive: Public");
        let drive_cycle_btn = el_button("Switch");
        let sync_sram_btn = el_button("Sync SRAM");
        let slots_row = el_row();
        let s1_save = el_button("Save 1");
        let s1_load = el_button("Load 1");
        let s2_save = el_button("Save 2");
        let s2_load = el_button("Load 2");
        let s3_save = el_button("Save 3");
        let s3_load = el_button("Load 3");

        let replay_card = el_col();
        let replay_hdr_row = el_row();
        let replay_hdr = el_text("Replays");
        let replay_ref_btn = el_button("Refresh");
        let replay_list_box = el_col();

        let trophy_card = el_col();
        let trophy_card_hdr = el_text("Retro Trophies");
        let trophy_card_lbl = el_text("0 unlocked — play to earn retro trophies.");

        let controls_overlay_slot = el_col();

        with_ui(|ui| {
            ui.add_class(body, "emu::body");
            ui.add_class(stage_col, "emu::stage_col");
            ui.add_class(canvas_frame, "emu::canvas_frame");
            ui.add_class(canvas_node, "emu::canvas");
            ui.add_class(stage_bar, "emu::stage_bar");
            ui.add_class(bar_top, "emu::stat_row");
            ui.add_class(bar_left, "emu::inline_row");
            ui.add_class(bar_dot, "emu::dot_dim");
            ui.add_class(bar_game_title, "emu::card_title");
            ui.add_class(bar_port_badge, "emu::badge_dim");
            ui.add_class(bar_pad_lbl, "emu::muted");
            ui.add_class(bar_right, "emu::inline_row");
            ui.add_class(kb_p2_btn, "emu::ghost_btn");
            ui.add_class(controls_btn, "emu::ghost_btn");
            ui.add_class(stats_btn, "emu::ghost_btn");

            ui.add_class(replay_slot, "emu::slot_col");
            ui.add_class(replay_bar, "emu::wrap_row");
            ui.add_class(rep_status_lbl, "emu::mono");
            ui.add_class(rep_pause_btn, "emu::btn");
            ui.add_class(rep_back_btn, "emu::btn");
            ui.add_class(rep_fwd_btn, "emu::btn");
            ui.add_class(rep_spd_btn, "emu::btn");
            ui.add_class(rep_stop_btn, "emu::btn");

            ui.add_class(stats_slot, "emu::slot_col");
            ui.add_class(stats_box, "emu::stats_panel");
            ui.add_class(telem_line1, "emu::mono");
            ui.add_class(telem_line2, "emu::mono");
            ui.add_class(trophy_line, "emu::gold");

            ui.append_child(canvas_frame, canvas_node);
            ui.append_child(bar_left, bar_dot);
            ui.append_child(bar_left, bar_game_title);
            ui.append_child(bar_left, bar_port_badge);
            ui.append_child(bar_left, bar_pad_lbl);
            ui.append_child(bar_right, kb_p2_btn);
            ui.append_child(bar_right, controls_btn);
            ui.append_child(bar_right, stats_btn);
            ui.append_child(bar_top, bar_left);
            ui.append_child(bar_top, bar_right);

            ui.append_child(replay_bar, rep_status_lbl);
            ui.append_child(replay_bar, rep_pause_btn);
            ui.append_child(replay_bar, rep_back_btn);
            ui.append_child(replay_bar, rep_fwd_btn);
            ui.append_child(replay_bar, rep_spd_btn);
            ui.append_child(replay_bar, rep_stop_btn);

            ui.append_child(stats_box, telem_line1);
            ui.append_child(stats_box, telem_line2);
            ui.append_child(stats_box, trophy_line);

            ui.append_child(stage_bar, bar_top);
            ui.append_child(stage_bar, replay_slot);
            ui.append_child(stage_bar, stats_slot);
            ui.append_child(stage_col, canvas_frame);
            ui.append_child(stage_col, stage_bar);

            // Right sidebar + segmented pill tabs
            ui.add_class(body_side_slot, "emu::side_slot");
            ui.add_class(side_vdiv, "emu::vdivider");
            ui.add_class(sidebar, "emu::sidebar");
            ui.add_class(tabs_wrap, "emu::tabs_wrap");
            ui.add_class(tabs_rail, "emu::tabs_rail");
            ui.add_class(tab_games_btn, "emu::tab_pill_active");
            ui.add_class(tab_online_btn, "emu::tab_pill");
            ui.add_class(tab_saves_btn, "emu::tab_pill");
            ui.add_class(side_scroll, "emu::side_scroll");
            ui.add_class(side_tab_host, "emu::slot_col");

            ui.append_child(tabs_rail, tab_games_btn);
            ui.append_child(tabs_rail, tab_online_btn);
            ui.append_child(tabs_rail, tab_saves_btn);
            ui.append_child(tabs_wrap, tabs_rail);
            ui.append_child(side_scroll, side_tab_host);
            ui.append_child(sidebar, tabs_wrap);
            ui.append_child(sidebar, side_scroll);

            // Tab 0: Games
            ui.add_class(games_tab_col, "emu::side_col");
            ui.add_class(lib_card, "emu::card");
            ui.add_class(lib_hdr_row, "emu::stat_row");
            ui.add_class(lib_hdr, "emu::card_title");
            ui.add_class(lib_hdr_btns, "emu::inline_row");
            ui.add_class(load_rom_btn, "emu::ghost_btn");
            ui.add_class(rescan_btn, "emu::ghost_btn");
            ui.add_class(rom_list_box, "emu::side_col");
            ui.append_child(lib_hdr_btns, load_rom_btn);
            ui.append_child(lib_hdr_btns, rescan_btn);
            ui.append_child(lib_hdr_row, lib_hdr);
            ui.append_child(lib_hdr_row, lib_hdr_btns);
            ui.append_child(lib_card, lib_hdr_row);
            ui.append_child(lib_card, rom_list_box);

            ui.add_class(nas_card, "emu::card");
            ui.add_class(nas_hdr_row, "emu::stat_row");
            ui.add_class(nas_hdr, "emu::card_title");
            ui.add_class(nas_refresh_btn, "emu::ghost_btn");
            ui.add_class(nas_search_in, "emu::input");
            ui.set_placeholder(nas_search_in, "Search games...".into());
            ui.bind_input(nas_search_in, nas_search_sig);
            ui.add_class(nas_status_txt, "emu::muted");
            ui.add_class(nas_list_box, "emu::side_col");
            ui.append_child(nas_hdr_row, nas_hdr);
            ui.append_child(nas_hdr_row, nas_refresh_btn);
            ui.append_child(nas_card, nas_hdr_row);
            ui.append_child(nas_card, nas_search_in);
            ui.append_child(nas_card, nas_status_txt);
            ui.append_child(nas_card, nas_list_box);

            ui.append_child(games_tab_col, lib_card);
            ui.append_child(games_tab_col, nas_card);

            // Tab 1: Online
            ui.add_class(online_tab_col, "emu::side_col");
            ui.add_class(online_card, "emu::card");
            ui.add_class(online_hdr, "emu::card_title");
            ui.add_class(online_status, "emu::muted");
            ui.add_class(online_toggle_btn, "emu::btn_primary");
            ui.add_class(online_ctx_row, "emu::wrap_row");
            ui.add_class(swap_ports_btn, "emu::btn");
            ui.add_class(take_p2_btn, "emu::btn");
            ui.add_class(rooms_box, "emu::side_col");
            ui.append_child(online_card, online_hdr);
            ui.append_child(online_card, online_status);
            ui.append_child(online_card, online_toggle_btn);
            ui.append_child(online_card, online_ctx_row);
            ui.append_child(online_card, rooms_box);

            ui.add_class(lan_card, "emu::card");
            ui.add_class(lan_hdr, "emu::card_title");
            ui.add_class(host_addr_text, "emu::mono");
            ui.add_class(lan_btn_row, "emu::wrap_row");
            ui.add_class(udp_host_btn, "emu::btn");
            ui.add_class(copy_addr_btn, "emu::btn");
            ui.add_class(bot_peer_btn, "emu::btn");
            ui.add_class(join_input, "emu::input");
            ui.set_placeholder(join_input, "Host address (e.g. 127.0.0.1:47794)".into());
            ui.bind_input(join_input, join_addr_sig);
            ui.add_class(join_btn, "emu::btn");
            ui.append_child(lan_btn_row, udp_host_btn);
            ui.append_child(lan_btn_row, copy_addr_btn);
            ui.append_child(lan_btn_row, bot_peer_btn);
            ui.append_child(lan_card, lan_hdr);
            ui.append_child(lan_card, host_addr_text);
            ui.append_child(lan_card, lan_btn_row);
            ui.append_child(lan_card, join_input);
            ui.append_child(lan_card, join_btn);

            ui.append_child(online_tab_col, online_card);
            ui.append_child(online_tab_col, lan_card);

            // Tab 2: Saves & Replays & Trophies
            ui.add_class(saves_tab_col, "emu::side_col");
            ui.add_class(save_card, "emu::card");
            ui.add_class(save_hdr_row, "emu::stat_row");
            ui.add_class(save_hdr, "emu::card_title");
            ui.add_class(drive_cycle_btn, "emu::ghost_btn");
            ui.add_class(sync_sram_btn, "emu::btn");
            ui.add_class(slots_row, "emu::wrap_row");
            for b in [s1_save, s1_load, s2_save, s2_load, s3_save, s3_load] {
                ui.add_class(b, "emu::btn");
                ui.append_child(slots_row, b);
            }
            ui.append_child(save_hdr_row, save_hdr);
            ui.append_child(save_hdr_row, drive_cycle_btn);
            ui.append_child(save_card, save_hdr_row);
            ui.append_child(save_card, sync_sram_btn);
            ui.append_child(save_card, slots_row);

            ui.add_class(replay_card, "emu::card");
            ui.add_class(replay_hdr_row, "emu::stat_row");
            ui.add_class(replay_hdr, "emu::card_title");
            ui.add_class(replay_ref_btn, "emu::ghost_btn");
            ui.add_class(replay_list_box, "emu::side_col");
            ui.append_child(replay_hdr_row, replay_hdr);
            ui.append_child(replay_hdr_row, replay_ref_btn);
            ui.append_child(replay_card, replay_hdr_row);
            ui.append_child(replay_card, replay_list_box);

            ui.add_class(trophy_card, "emu::card");
            ui.add_class(trophy_card_hdr, "emu::card_title");
            ui.add_class(trophy_card_lbl, "emu::muted");
            ui.append_child(trophy_card, trophy_card_hdr);
            ui.append_child(trophy_card, trophy_card_lbl);

            ui.append_child(saves_tab_col, save_card);
            ui.append_child(saves_tab_col, replay_card);
            ui.append_child(saves_tab_col, trophy_card);

            ui.append_child(body, stage_col);
            ui.append_child(body, body_side_slot);
            ui.append_child(root, body);
            ui.append_child(root, controls_overlay_slot);
            ui.append_child(root, fs_overlay_slot);

            // Wire tab & stage toolbar controls
            ui.set_on_press(tab_games_btn, move || side_tab_sig.set(0));
            ui.set_on_press(tab_online_btn, move || side_tab_sig.set(1));
            ui.set_on_press(tab_saves_btn, move || side_tab_sig.set(2));
            ui.set_on_press(stats_btn, move || {
                stats_open_sig.set(!stats_open_sig.get_untracked());
            });
            let kb_p2_toggle = kb_as_p2_flag.clone();
            ui.set_on_press(kb_p2_btn, move || {
                let next = !kb_as_p2_sig.get_untracked();
                kb_p2_toggle.store(next, Ordering::Relaxed);
                kb_as_p2_sig.set(next);
            });
            ui.set_on_press(controls_btn, move || {
                controls_open_sig.set(!controls_open_sig.get_untracked());
            });

            // Wire controls
            let tx_on = cmd_tx.clone();
            ui.set_on_press(online_toggle_btn, move || {
                let s = snap_sig.get_untracked();
                if let Ok(g) = tx_on.lock() {
                    if s.is_online {
                        let _ = g.send(EmuCmd::GoSolo);
                    } else {
                        let _ = g.send(EmuCmd::EnableOnlineWebRtc);
                    }
                }
            });
            let tx_udp = cmd_tx.clone();
            ui.set_on_press(udp_host_btn, move || {
                if let Ok(g) = tx_udp.lock() {
                    let _ = g.send(EmuCmd::EnableOnlineUdp);
                }
            });
            let tx_swap = cmd_tx.clone();
            ui.set_on_press(swap_ports_btn, move || {
                if let Ok(g) = tx_swap.lock() {
                    let _ = g.send(EmuCmd::SwapPorts);
                }
            });
            let tx_p2 = cmd_tx.clone();
            ui.set_on_press(take_p2_btn, move || {
                if let Ok(g) = tx_p2.lock() {
                    let _ = g.send(EmuCmd::TakeP2);
                }
            });
            ui.set_on_press(copy_addr_btn, move || {
                let addr = snap_sig.get_untracked().host_addr;
                if addr.is_empty() {
                    crate::tawks_runtime::toast_info("Click Host LAN first to get a copyable address.");
                } else if addr.starts_with("webrtc:") {
                    crate::tawks_runtime::toast_info("WebRTC rooms are joined directly from the Online Rooms list.");
                } else {
                    write_clipboard(&addr);
                    crate::tawks_runtime::toast_success("Copied host address");
                }
            });
            let tx_bot = cmd_tx.clone();
            ui.set_on_press(bot_peer_btn, move || {
                if let Ok(g) = tx_bot.lock() {
                    let _ = g.send(EmuCmd::ToggleBotPeer);
                }
            });
            let tx_join = cmd_tx.clone();
            let tx_join_sub = cmd_tx.clone();
            ui.set_on_submit(join_input, move || {
                let addr = join_addr_sig.get_untracked().trim().to_string();
                if addr.is_empty() {
                    crate::tawks_runtime::toast_info("Enter a host ip:port address first.");
                    return;
                }
                if let Ok(g) = tx_join_sub.lock() {
                    let _ = g.send(EmuCmd::JoinOnlineUdp(addr));
                }
            });
            ui.set_on_press(join_btn, move || {
                let addr = join_addr_sig.get_untracked().trim().to_string();
                if addr.is_empty() {
                    crate::tawks_runtime::toast_info("Enter a host ip:port address first.");
                    return;
                }
                if let Ok(g) = tx_join.lock() {
                    let _ = g.send(EmuCmd::JoinOnlineUdp(addr));
                }
            });

            // Save Drive & Cloud Slots
            let tx_drv = cmd_tx.clone();
            let drv_list = drive_options.clone();
            ui.set_on_press(drive_cycle_btn, move || {
                if drv_list.is_empty() {
                    return;
                }
                let next = (drive_idx_sig.get_untracked() + 1) % drv_list.len();
                drive_idx_sig.set(next);
                let (id, name) = drv_list[next].clone();
                if let Ok(g) = tx_drv.lock() {
                    let _ = g.send(EmuCmd::SetDrive(id, name));
                }
            });
            let tx_srm = cmd_tx.clone();
            ui.set_on_press(sync_sram_btn, move || {
                if let Ok(g) = tx_srm.lock() {
                    let _ = g.send(EmuCmd::SyncSramNow);
                }
            });
            for (slot, btn_s, btn_l) in [(1u8, s1_save, s1_load), (2u8, s2_save, s2_load), (3u8, s3_save, s3_load)] {
                let txs = cmd_tx.clone();
                ui.set_on_press(btn_s, move || {
                    if let Ok(g) = txs.lock() {
                        let _ = g.send(EmuCmd::SaveCloudSlot(slot));
                    }
                });
                let txl = cmd_tx.clone();
                ui.set_on_press(btn_l, move || {
                    if let Ok(g) = txl.lock() {
                        let _ = g.send(EmuCmd::LoadCloudSlot(slot));
                    }
                });
            }

            // Replay playback scrub bar controls
            let tx_rp = cmd_tx.clone();
            ui.set_on_press(rep_pause_btn, move || {
                if let Ok(g) = tx_rp.lock() {
                    let _ = g.send(EmuCmd::ReplayTogglePause);
                }
            });
            let tx_rb = cmd_tx.clone();
            ui.set_on_press(rep_back_btn, move || {
                if let Ok(g) = tx_rb.lock() {
                    let _ = g.send(EmuCmd::ReplaySeekDelta(-300));
                }
            });
            let tx_rf = cmd_tx.clone();
            ui.set_on_press(rep_fwd_btn, move || {
                if let Ok(g) = tx_rf.lock() {
                    let _ = g.send(EmuCmd::ReplaySeekDelta(300));
                }
            });
            let tx_rs = cmd_tx.clone();
            ui.set_on_press(rep_spd_btn, move || {
                if let Ok(g) = tx_rs.lock() {
                    let _ = g.send(EmuCmd::ReplayCycleSpeed);
                }
            });
            let tx_rx = cmd_tx.clone();
            ui.set_on_press(rep_stop_btn, move || {
                if let Ok(g) = tx_rx.lock() {
                    let _ = g.send(EmuCmd::ReplayStop);
                }
            });

            let fb0 = fetch_remote.clone();
            ui.set_on_press(replay_ref_btn, move || fb0(nas_search_sig.get_untracked()));
            let fb1 = fetch_remote.clone();
            ui.set_on_press(nas_refresh_btn, move || fb1(nas_search_sig.get_untracked()));
            let fb2 = fetch_remote.clone();
            ui.set_on_submit(nas_search_in, move || fb2(nas_search_sig.get_untracked()));
            ui.set_on_press(rescan_btn, move || local_roms_sig.set(EmuLibrary::default().scan()));

            let tx_pick = cmd_tx.clone();
            let api_pick = api_base.clone();
            ui.set_on_press(load_rom_btn, move || {
                let tx_p = tx_pick.clone();
                let api_p = api_pick.clone();
                let cat_now = nas_catalog_sig.get_untracked();
                crate::attachments::open_file_picker(move |paths| {
                    let Some(rom_path) = paths.into_iter().next() else {
                        return;
                    };
                    let Some(plat) = ConsolePlatform::detect_for_path(&rom_path) else {
                        crate::tawks_runtime::toast_error(
                            "Unsupported ROM file (supports .nes, .sfc/.smc, .gb/.gbc, .gba, .md/.gen, .z64/.n64, .zip)",
                        );
                        return;
                    };
                    let title = rom_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Local ROM")
                        .to_string();
                    post_ui_task({
                        let t = title.clone();
                        move || {
                            nas_status_sig.set(format!(
                                "Preparing {} ({})...",
                                t,
                                plat.recommended_core_prefix()
                            ));
                        }
                    });
                    forma_core::spawn_bg(move || {
                        let lib = EmuLibrary::default();
                        let tok = crate::stack::access_token();
                        let cores = if !cat_now.cores.is_empty() {
                            cat_now.cores
                        } else {
                            lib.fetch_remote_catalog(&api_p, tok.as_deref(), None)
                                .map(|c| c.cores)
                                .unwrap_or_default()
                        };
                        match resolve_or_download_core(
                            &lib,
                            plat.recommended_core_prefix(),
                            &cores,
                            tok.as_deref(),
                        ) {
                            Ok(core_path) => {
                                let t = title.clone();
                                if let Ok(g) = tx_p.lock() {
                                    let _ = g.send(EmuCmd::LoadRom {
                                        core_path,
                                        rom_path,
                                        rom_id: None,
                                        title: t.clone(),
                                    });
                                }
                                let scanned = lib.scan();
                                post_ui_task(move || {
                                    local_roms_sig.set(scanned);
                                    nas_status_sig.set(format!("Loaded {t} — go online to share with friends!"));
                                });
                            }
                            Err(e) => {
                                crate::tawks_runtime::toast_error(&format!("Core error: {e}"));
                                post_ui_task(move || {
                                    nas_status_sig.set(format!("Missing core: {e}"));
                                });
                            }
                        }
                    });
                });
            });
        });

        // Sidebar tab switcher + collapsible drawer
        create_effect(move || {
            let tab = side_tab_sig.get();
            with_ui(|ui| {
                for (idx, btn) in [(0u8, tab_games_btn), (1u8, tab_online_btn), (2u8, tab_saves_btn)] {
                    ui.toggle_class(btn, "emu::tab_pill_active", tab == idx);
                    ui.toggle_class(btn, "emu::tab_pill", tab != idx);
                }
                ui.detach_children(side_tab_host);
                let target = match tab {
                    1 => online_tab_col,
                    2 => saves_tab_col,
                    _ => games_tab_col,
                };
                ui.append_child(side_tab_host, target);
                ui.reset_scroll(side_scroll);
            });
        });

        create_effect(move || {
            let open = panel_open_sig.get();
            with_ui(|ui| {
                ui.toggle_class(panel_btn, "emu::ghost_btn_active", open);
                ui.toggle_class(panel_btn, "emu::ghost_btn", !open);
                ui.detach_children(body_side_slot);
                if open {
                    ui.append_child(body_side_slot, side_vdiv);
                    ui.append_child(body_side_slot, sidebar);
                }
            });
        });

        create_effect(move || {
            let open = stats_open_sig.get();
            with_ui(|ui| {
                ui.toggle_class(stats_btn, "emu::ghost_btn_active", open);
                ui.toggle_class(stats_btn, "emu::ghost_btn", !open);
                ui.detach_children(stats_slot);
                if open {
                    ui.append_child(stats_slot, stats_box);
                }
            });
        });

        create_effect(move || {
            let open = controls_open_sig.get();
            with_ui(|ui| {
                ui.toggle_class(controls_btn, "emu::ghost_btn_active", open);
                ui.toggle_class(controls_btn, "emu::ghost_btn", !open);
                ui.clear_children(controls_overlay_slot);
            });
            if open {
                game_controls::mount_controls_modal(
                    controls_overlay_slot,
                    std::rc::Rc::new(move || controls_open_sig.set(false)),
                );
            }
        });

        create_effect(move || {
            let fs = fs_sig.get();
            with_ui(|ui| {
                ui.clear_children(fs_overlay_slot);
            });
            if fs {
                on_cleanup(|| {
                    forma_core::set_window_fullscreen(false);
                });
                let ov = el_overlay();
                let stack = el_stack();
                let fs_canvas = el_canvas(EMU_CANVAS_KEY, 640, 480);
                let hud = el_row();
                let exit_btn = el_row();
                let exit_ico = el_icon("minimize");
                let exit_lbl = el_text("Exit fullscreen");
                with_ui(|ui| {
                    ui.add_class(ov, "emu::fs_overlay");
                    ui.add_class(stack, "emu::fs_stage");
                    ui.add_class(fs_canvas, "emu::canvas");
                    ui.add_class(hud, "emu::fs_hud");
                    ui.add_class(exit_btn, "emu::fs_exit_btn");
                    ui.add_class(exit_ico, "emu::icon_btn_ico");
                    ui.add_class(exit_lbl, "emu::fs_exit_lbl");
                    ui.set_on_dismiss(ov, move || {
                        fs_sig.set(false);
                        forma_core::set_window_fullscreen(false);
                    });
                    ui.set_on_press(exit_btn, move || {
                        fs_sig.set(false);
                        forma_core::set_window_fullscreen(false);
                    });
                    ui.append_child(exit_btn, exit_ico);
                    ui.append_child(exit_btn, exit_lbl);
                    ui.append_child(hud, exit_btn);
                    ui.append_child(stack, fs_canvas);
                    ui.append_child(stack, hud);
                    ui.append_child(ov, stack);
                    ui.append_child(fs_overlay_slot, ov);
                });
            }
        });

        // Reactive UI updates
        create_effect(move || {
            let s = snap_sig.get();
            let is_muted = muted_sig.get();
            let nas_msg = nas_status_sig.get();
            with_ui(|ui| {
                let compact_role = match s.role_label.as_str() {
                    "SOLO LOCAL" => {
                        if in_lobby && !is_lobby_host {
                            "Waiting for Host".to_string()
                        } else {
                            "Solo".to_string()
                        }
                    }
                    "ONLINE HOST (P1)" => {
                        if is_lobby_host {
                            "Host".to_string()
                        } else {
                            "Online P1".to_string()
                        }
                    }
                    "WAITING FOR HOST" => "Waiting for Host".to_string(),
                    "HOT-JOINING (P2)..." => "Joining P2...".to_string(),
                    "SPECTATOR (0-VIDEO)" => "Spectating".to_string(),
                    "REPLAY PLAYBACK" => "Replay".to_string(),
                    other => other.to_string(),
                };
                ui.set_text(role_badge, compact_role);
                ui.toggle_class(role_badge, "emu::badge", s.is_online);
                ui.toggle_class(role_badge, "emu::badge_dim", !s.is_online);
                ui.toggle_class(bar_dot, "emu::dot_live", s.is_online && s.stats.peer_connected);
                ui.toggle_class(bar_dot, "emu::dot_dim", !(s.is_online && s.stats.peer_connected));
                ui.set_text(bar_game_title, s.rom_title.clone());
                let kb_p2_on = kb_as_p2_sig.get();
                ui.toggle_class(kb_p2_btn, "emu::btn_primary", kb_p2_on);
                ui.toggle_class(kb_p2_btn, "emu::ghost_btn", !kb_p2_on);
                ui.set_text(
                    kb_p2_btn,
                    if kb_p2_on { "KB: P2".into() } else { "KB -> P2".into() },
                );
                let port_badge_txt = if s.stats.local_ports.len() > 1 {
                    s.stats
                        .local_ports
                        .iter()
                        .map(|p| format!("P{}", p + 1))
                        .collect::<Vec<_>>()
                        .join("+")
                } else {
                    format!("P{}", s.stats.local_port + 1)
                };
                ui.set_text(bar_port_badge, port_badge_txt);

                ui.set_text(
                    mute_btn,
                    if is_muted { "Muted".into() } else { "Sound".into() },
                );

                // Contextual online buttons (only show Swap P1/P2 for Host, Take P2 for Spectator)
                ui.detach_children(online_ctx_row);
                if s.is_host {
                    ui.append_child(online_ctx_row, swap_ports_btn);
                }
                if s.is_spectator {
                    ui.append_child(online_ctx_row, take_p2_btn);
                }

                // Only show replay scrub bar while playing a replay
                ui.detach_children(replay_slot);
                if let Some(lbl) = &s.replay_label {
                    ui.set_text(
                        rep_status_lbl,
                        format!(
                            "{lbl} • {:.1}s / {:.1}s",
                            s.replay_cursor as f32 / 60.0,
                            s.replay_total as f32 / 60.0
                        ),
                    );
                    ui.set_text(
                        rep_pause_btn,
                        if s.replay_paused { "Play".into() } else { "Pause".into() },
                    );
                    ui.set_text(rep_spd_btn, format!("{}x", s.replay_speed));
                    ui.append_child(replay_slot, replay_bar);
                }

                ui.set_text(
                    telem_line1,
                    format!(
                        "{} • Frame {} • {}x{} @ 60fps • Hash {}",
                        s.rom_title,
                        s.stats.frame,
                        s.width,
                        s.height,
                        if s.stats.state_hash_hex.is_empty() {
                            "local".to_string()
                        } else {
                            s.stats.state_hash_hex.clone()
                        }
                    ),
                );
                ui.set_text(
                    telem_line2,
                    format!(
                        "Rollbacks {} • Resyncs {} • TX {:.1} KB / RX {:.1} KB • Snapshot {} B",
                        s.stats.rollbacks,
                        s.stats.desync_resyncs,
                        s.stats.bytes_sent as f64 / 1024.0,
                        s.stats.bytes_recv as f64 / 1024.0,
                        s.stats.last_snapshot_zstd_bytes,
                    ),
                );
                let trophy_summary = if s.last_trophy.is_empty() {
                    format!("{} unlocked", s.trophies_unlocked)
                } else {
                    format!("{} unlocked • {}", s.trophies_unlocked, s.last_trophy)
                };
                ui.set_text(trophy_line, format!("Trophies: {trophy_summary}"));
                ui.set_text(trophy_card_lbl, trophy_summary);

                let pads_now = game_controls::connected_pads();
                let pad_label = if pads_now.is_empty() {
                    if kb_p2_on {
                        "Keyboard (P2)".to_string()
                    } else {
                        "Keyboard".to_string()
                    }
                } else {
                    let mut parts: Vec<String> = pads_now
                        .iter()
                        .take(4)
                        .enumerate()
                        .map(|(i, p)| format!("Pad {}: {}", i + 1, p.name))
                        .collect();
                    if kb_p2_on {
                        parts.push("KB -> P2".into());
                    }
                    parts.join(" • ")
                };
                ui.set_text(bar_pad_lbl, pad_label);

                ui.set_text(online_status, s.status_line.clone());
                ui.toggle_class(online_toggle_btn, "emu::btn_danger", s.is_online);
                ui.toggle_class(online_toggle_btn, "emu::btn_primary", !s.is_online);
                ui.set_text(
                    online_toggle_btn,
                    if s.is_online {
                        "Disconnect".into()
                    } else {
                        "Go Online (P2P)".into()
                    },
                );
                ui.set_text(
                    host_addr_text,
                    if !s.rtc_status.is_empty() {
                        format!("{} • {}", s.rtc_status, s.host_addr)
                    } else if !s.host_addr.is_empty() {
                        format!(
                            "{} • {}",
                            s.host_addr,
                            if s.stats.peer_connected { "Connected" } else { "Waiting for P2" }
                        )
                    } else {
                        format!("Core {}.. • ROM {}..", s.core_sha_short, s.rom_sha_short)
                    },
                );
                ui.set_text(
                    bot_peer_btn,
                    if s.bot_peer_running { "Stop Bot".into() } else { "P2 Bot".into() },
                );
                ui.set_text(save_hdr, format!("Save Drive: {}", s.active_drive_name));
                ui.set_text(nas_status_txt, nas_msg);
            });
        });

        // Reactive Active Online Rooms (Join as P2 OR Watch as Zero-Video Spectator!)
        let cmd_tx_rooms = cmd_tx.clone();
        let api_rooms = api_base.clone();
        create_effect(move || {
            let rooms = active_rooms_sig.get();
            let catalog = nas_catalog_sig.get_untracked();
            with_ui(|ui| ui.clear_children(rooms_box));
            if rooms.is_empty() {
                return;
            }
            let hdr = el_text("Live Online Games (WebRTC / UDP):");
            with_ui(|ui| {
                ui.add_class(hdr, "emu::card_title");
                ui.append_child(rooms_box, hdr);
            });
            for rm in rooms {
                let row = el_col();
                let room_label = if rm.has_shared_rom {
                    format!("{} — {} • Shared ROM", rm.host_name, rm.rom_title)
                } else {
                    format!("{} — {}", rm.host_name, rm.rom_title)
                };
                let t = el_text(room_label);
                let btn_row = el_row();
                let join_p2_b = el_button("Join P2");
                let watch_b = el_button("Spectate (0-Video)");
                with_ui(|ui| {
                    ui.add_class(row, "emu::room_row");
                    ui.add_class(t, "emu::card_title");
                    ui.add_class(btn_row, "emu::wrap_row");
                    ui.add_class(join_p2_b, "emu::btn");
                    ui.add_class(watch_b, "emu::btn");
                    ui.append_child(btn_row, join_p2_b);
                    ui.append_child(btn_row, watch_b);
                    ui.append_child(row, t);
                    ui.append_child(row, btn_row);
                    ui.append_child(rooms_box, row);

                    for (btn, spectator) in [(join_p2_b, false), (watch_b, true)] {
                        let tx = cmd_tx_rooms.clone();
                        let rm_c = rm.clone();
                        let cat_c = catalog.clone();
                        let api_c = api_rooms.clone();
                        ui.set_on_press(btn, move || {
                            if rm_c.core_id == tawks_emu::builtin_core::BUILTIN_CORE_ID {
                                if let Ok(g) = tx.lock() {
                                    let _ = g.send(EmuCmd::LoadAndJoinRoom {
                                        core_path: None,
                                        rom_path: None,
                                        rom_id: None,
                                        title: rm_c.rom_title.clone(),
                                        room_id: rm_c.id.clone(),
                                        host_addr: rm_c.host_addr.clone(),
                                        use_webrtc: rm_c.webrtc_signaling,
                                        spectator,
                                        input_delay: rm_c.input_delay,
                                    });
                                }
                                return;
                            }
                            let tx_bg = tx.clone();
                            let rm_bg = rm_c.clone();
                            let cat_bg = cat_c.clone();
                            let api_bg_j = api_c.clone();
                            nas_status_sig.set(format!(
                                "Fetching '{}'{}...",
                                rm_bg.rom_title,
                                if rm_bg.has_shared_rom { " from host" } else { "" }
                            ));
                            std::thread::spawn(move || {
                                let lib = EmuLibrary::default();
                                let token = crate::stack::access_token();
                                let cat_eff = if !cat_bg.cores.is_empty() || !cat_bg.roms.is_empty()
                                {
                                    cat_bg
                                } else {
                                    lib.fetch_remote_catalog(&api_bg_j, token.as_deref(), None)
                                        .unwrap_or_default()
                                };
                                match acquire_room_rom_and_core(
                                    &lib,
                                    &api_bg_j,
                                    &rm_bg,
                                    &cat_eff,
                                    token.as_deref(),
                                ) {
                                    Ok((rom_path, core_path, rom_id, title)) => {
                                        if let Ok(g) = tx_bg.lock() {
                                            let _ = g.send(EmuCmd::LoadAndJoinRoom {
                                                core_path: Some(core_path),
                                                rom_path: Some(rom_path),
                                                rom_id,
                                                title: title.clone(),
                                                room_id: rm_bg.id.clone(),
                                                host_addr: rm_bg.host_addr.clone(),
                                                use_webrtc: rm_bg.webrtc_signaling,
                                                spectator,
                                                input_delay: rm_bg.input_delay,
                                            });
                                        }
                                        post_ui_task(move || {
                                            nas_status_sig.set(format!("Joined {title}!"));
                                        });
                                    }
                                    Err(err) => {
                                        crate::tawks_runtime::toast_error(&err);
                                        post_ui_task(move || {
                                            nas_status_sig.set(err);
                                        });
                                    }
                                }
                            });
                        });
                    }
                });
            }
        });

        // Reactive Replay Vault list (`/party/emu/replays`)
        let cmd_tx_rep = cmd_tx.clone();
        create_effect(move || {
            let reps = replays_sig.get();
            with_ui(|ui| ui.clear_children(replay_list_box));
            if reps.is_empty() {
                let empty = el_text("No replays yet — click Record Replay above to capture a tiny .temu clip!");
                with_ui(|ui| {
                    ui.add_class(empty, "emu::muted");
                    ui.append_child(replay_list_box, empty);
                });
                return;
            }
            for rep in reps.iter().take(12) {
                let row = el_col();
                let t = el_text(rep.title.clone());
                let sub = el_text(format!(
                    "{:.1}s • {} • by {} (Click to watch locally)",
                    rep.duration_secs,
                    format_bytes(rep.size_bytes),
                    rep.recorded_by
                ));
                with_ui(|ui| {
                    ui.add_class(row, "emu::rom_row");
                    ui.add_class(t, "emu::card_title");
                    ui.add_class(sub, "emu::muted");
                    ui.append_child(row, t);
                    ui.append_child(row, sub);
                    ui.append_child(replay_list_box, row);

                    let dl_url = rep.download_url.clone();
                    let label = rep.title.clone();
                    let tx = cmd_tx_rep.clone();
                    ui.set_on_press(row, move || {
                        let dl_u = dl_url.clone();
                        let lbl = label.clone();
                        let tx_bg = tx.clone();
                        std::thread::spawn(move || {
                            let lib = EmuLibrary::default();
                            let tok = crate::stack::access_token();
                            if let Ok(file) = lib.download_remote_replay(&dl_u, tok.as_deref()) {
                                if let Ok(g) = tx_bg.lock() {
                                    let _ = g.send(EmuCmd::PlayReplay(file, lbl));
                                }
                            }
                        });
                    });
                });
            }
        });

        // Reactive Server ROM browser (prioritize clean retail USA/U dumps ahead of LodgeNet/Beta/JP)
        let cmd_tx_nas = cmd_tx.clone();
        let picked_nas = user_picked_rom.clone();
        create_effect(move || {
            let cat: RemoteCatalog = nas_catalog_sig.get();
            with_ui(|ui| ui.clear_children(nas_list_box));
            let lib_check = EmuLibrary::default();
            let mut filtered: Vec<&RemoteRomItem> = cat
                .roms
                .iter()
                .filter(|r| !r.filename.starts_with("._") && !r.title.starts_with("._"))
                .collect();
            filtered.sort_by_key(|r| {
                let lower = r.title.to_ascii_lowercase();
                let penalty: u8 = if lower.contains("lodgenet") {
                    5
                } else if lower.contains("beta") || lower.contains("proto") || lower.contains("demo") {
                    4
                } else if lower.contains("virtual console") {
                    3
                } else if lower.contains("(japan)") || lower.contains("(j)") {
                    2
                } else if lower.contains("(usa)") || lower.contains("(u)") {
                    0
                } else {
                    1
                };
                (penalty, lower)
            });
            for item in filtered.into_iter().take(30) {
                let cached = lib_check.roms_dir.join(&item.filename).exists();
                let row = el_col();
                let title = el_text(format!("{} [{}]", item.title, item.platform_label));
                let sub = el_text(format!(
                    "{} • {} • {}",
                    format_bytes(item.size_bytes),
                    item.recommended_core,
                    if cached { "Cached — Play" } else { "Download & Play" }
                ));
                with_ui(|ui| {
                    ui.add_class(row, "emu::rom_row");
                    ui.add_class(title, "emu::card_title");
                    ui.add_class(sub, "emu::muted");
                    ui.append_child(row, title);
                    ui.append_child(row, sub);
                    ui.append_child(nas_list_box, row);

                    let item_c: RemoteRomItem = item.clone();
                    let cores_c = cat.cores.clone();
                    let tx = cmd_tx_nas.clone();
                    let picked_row = picked_nas.clone();
                    ui.set_on_press(row, move || {
                        let item_bg = item_c.clone();
                        let cores_bg = cores_c.clone();
                        let tx_bg = tx.clone();
                        picked_row.store(true, Ordering::Relaxed);
                        nas_status_sig.set(format!("Downloading {}...", item_bg.title));
                        std::thread::spawn(move || {
                            let lib = EmuLibrary::default();
                            let token = crate::stack::access_token();
                            let dl_res = lib.download_verified_with_auth(
                                &item_bg.download_url,
                                token.as_deref(),
                                &lib.roms_dir,
                                &item_bg.filename,
                                item_bg.sha256.as_deref(),
                            );
                            let detected_core = dl_res
                                .as_ref()
                                .ok()
                                .and_then(|(rp, _)| ConsolePlatform::detect_for_path(rp))
                                .map(|p| p.recommended_core_prefix().to_string())
                                .unwrap_or_else(|| item_bg.recommended_core.clone());
                            let core_res = resolve_or_download_core(
                                &lib,
                                &detected_core,
                                &cores_bg,
                                token.as_deref(),
                            );
                            match (dl_res, core_res) {
                                (Ok((rom_path, sha)), Ok(core_path)) => {
                                    let title = item_bg.title.clone();
                                    if let Ok(g) = tx_bg.lock() {
                                        let _ = g.send(EmuCmd::LoadRom {
                                            core_path,
                                            rom_path,
                                            rom_id: Some(item_bg.id.clone()),
                                            title: title.clone(),
                                        });
                                    }
                                    post_ui_task({
                                        let title = title.clone();
                                        let sha_short = sha[..sha.len().min(12)].to_string();
                                        move || {
                                            nas_status_sig.set(format!(
                                                "Loading {title} (SHA {sha_short}..)..."
                                            ));
                                        }
                                    });
                                    // Refresh local library cache in the background AFTER sending LoadRom
                                    // so SHA-256 scanning doesn't delay ROM boot!
                                    let scanned = lib.scan();
                                    post_ui_task(move || {
                                        local_roms_sig.set(scanned);
                                    });
                                }
                                (Ok((_, sha)), Err(core_err)) => {
                                    eprintln!("[tawks-emu] core resolution failed: {core_err}");
                                    let scanned = lib.scan();
                                    post_ui_task(move || {
                                        crate::tawks_runtime::toast_error(&format!(
                                            "Core error: {core_err}"
                                        ));
                                        local_roms_sig.set(scanned);
                                        nas_status_sig.set(format!(
                                            "ROM cached (SHA {}..), {core_err}",
                                            &sha[..sha.len().min(12)]
                                        ));
                                    });
                                }
                                (Err(e), _) => {
                                    eprintln!("[tawks-emu] ROM download failed: {e}");
                                    post_ui_task(move || {
                                        crate::tawks_runtime::toast_error(&format!(
                                            "ROM download failed: {e}"
                                        ));
                                        nas_status_sig.set(format!("Download failed: {e}"));
                                    });
                                }
                            }
                        });
                    });
                });
            }
        });

        // Reactive Local Cache list
        let cmd_tx_lib = cmd_tx.clone();
        let api_lib = api_base.clone();
        let picked_lib = user_picked_rom.clone();
        create_effect(move || {
            let roms: Vec<LocalRomEntry> = local_roms_sig.get();
            with_ui(|ui| ui.clear_children(rom_list_box));
            for r in roms {
                let row = el_col();
                let title = el_text(format!("{} [{}]", r.title, r.platform.label()));
                let sub_txt = if r.platform == ConsolePlatform::Builtin {
                    "60fps built-in 2P • WebRTC Rollback, Trophies & Tiny Replays".to_string()
                } else if r.core_path.is_some() {
                    format!("SHA {}.. • Ready", &r.rom_sha256[..r.rom_sha256.len().min(12)])
                } else {
                    format!(
                        "SHA {}.. • Missing core {}",
                        &r.rom_sha256[..r.rom_sha256.len().min(12)],
                        r.platform.recommended_core_prefix()
                    )
                };
                let sub = el_text(sub_txt);
                with_ui(|ui| {
                    ui.add_class(row, "emu::rom_row");
                    ui.add_class(title, "emu::card_title");
                    ui.add_class(sub, "emu::muted");
                    ui.append_child(row, title);
                    ui.append_child(row, sub);
                    ui.append_child(rom_list_box, row);

                    if r.platform == ConsolePlatform::Builtin {
                        let tx = cmd_tx_lib.clone();
                        ui.set_on_press(row, move || {
                            if let Ok(g) = tx.lock() {
                                let _ = g.send(EmuCmd::LoadBuiltin);
                            }
                        });
                    } else if let (Some(core_path), Some(rom_path)) =
                        (r.core_path.clone(), r.rom_path.clone())
                    {
                        let rom_title = r.title.clone();
                        let tx = cmd_tx_lib.clone();
                        let picked_row = picked_lib.clone();
                        ui.set_on_press(row, move || {
                            picked_row.store(true, Ordering::Relaxed);
                            nas_status_sig.set(format!("Loading {rom_title}..."));
                            if let Ok(g) = tx.lock() {
                                let _ = g.send(EmuCmd::LoadRom {
                                    core_path: core_path.clone(),
                                    rom_path: rom_path.clone(),
                                    rom_id: None,
                                    title: rom_title.clone(),
                                });
                            }
                        });
                    } else if let Some(rom_path) = r.rom_path.clone() {
                        let rom_title = r.title.clone();
                        let plat = r.platform;
                        let tx = cmd_tx_lib.clone();
                        let api_c = api_lib.clone();
                        let picked_row = picked_lib.clone();
                        ui.set_on_press(row, move || {
                            picked_row.store(true, Ordering::Relaxed);
                            nas_status_sig.set(format!("Fetching core {} for {rom_title}...", plat.recommended_core_prefix()));
                            let api_bg = api_c.clone();
                            let tx_bg = tx.clone();
                            let rp_bg = rom_path.clone();
                            let rt_bg = rom_title.clone();
                            forma_core::spawn_bg(move || {
                                let lib = EmuLibrary::default();
                                let tok = crate::stack::access_token();
                                let cores = lib
                                    .fetch_remote_catalog(&api_bg, tok.as_deref(), None)
                                    .map(|c| c.cores)
                                    .unwrap_or_default();
                                let core_res = resolve_or_download_core(
                                    &lib,
                                    plat.recommended_core_prefix(),
                                    &cores,
                                    tok.as_deref(),
                                );
                                match core_res {
                                    Ok(cp) => {
                                        let refreshed = lib.scan();
                                        post_ui_task(move || {
                                            local_roms_sig.set(refreshed);
                                            nas_status_sig.set(format!("Core ready — launching {rt_bg}"));
                                            if let Ok(g) = tx_bg.lock() {
                                                let _ = g.send(EmuCmd::LoadRom {
                                                    core_path: cp,
                                                    rom_path: rp_bg,
                                                    rom_id: None,
                                                    title: rt_bg,
                                                });
                                            }
                                        });
                                    }
                                    Err(e) => {
                                        crate::tawks_runtime::toast_error(&format!("Core download failed: {e}"));
                                        post_ui_task(move || {
                                            nas_status_sig.set(format!("Missing core {}: {e}", plat.recommended_core_prefix()));
                                        });
                                    }
                                }
                            });
                        });
                    }
                });
            }
        });

        // When in a lobby as a non-host member, automatically follow the lobby activity host's room.
        if let Some(target_room_id) = lobby_room_id.clone().filter(|_| !is_lobby_host) {
            let alive_follow = alive.clone();
            let api_follow = api_base.clone();
            let tx_follow = cmd_tx.clone();
            let picked_follow = user_picked_rom.clone();
            std::thread::Builder::new()
                .name(format!("tawks-emu-follow-{gen_id}"))
                .spawn(move || {
                    let lib = EmuLibrary::default();
                    let mut joined_sig: Option<(String, String)> = None;
                    let mut cached_cat: Option<RemoteCatalog> = None;
                    while alive_follow.load(Ordering::Relaxed)
                        && ACTIVE_EMU_GEN.load(Ordering::Relaxed) == gen_id
                    {
                        if picked_follow.load(Ordering::Relaxed) {
                            // User manually chose a game locally; do not overwrite it with the lobby's default Hyper Puck room!
                            break;
                        }
                        let tok = crate::stack::access_token();
                        if let Ok(rooms) = lib.fetch_remote_rooms(&api_follow, tok.as_deref()) {
                            if let Some(rm) = rooms.into_iter().find(|r| r.id == target_room_id) {
                                let sig = (rm.rom_sha256.clone(), rm.core_id.clone());
                                if joined_sig.as_ref() != Some(&sig)
                                    && !picked_follow.load(Ordering::Relaxed)
                                {
                                    if rm.core_id == tawks_emu::builtin_core::BUILTIN_CORE_ID {
                                        if let Ok(g) = tx_follow.lock() {
                                            let _ = g.send(EmuCmd::LoadAndJoinRoom {
                                                core_path: None,
                                                rom_path: None,
                                                rom_id: None,
                                                title: rm.rom_title.clone(),
                                                room_id: rm.id.clone(),
                                                host_addr: rm.host_addr.clone(),
                                                use_webrtc: rm.webrtc_signaling,
                                                spectator: false,
                                                input_delay: rm.input_delay,
                                            });
                                        }
                                        joined_sig = Some(sig);
                                    } else {
                                        if cached_cat.is_none() {
                                            cached_cat = lib
                                                .fetch_remote_catalog(&api_follow, tok.as_deref(), None)
                                                .ok();
                                        }
                                        let cat_ref = cached_cat.clone().unwrap_or_default();
                                        let title_dl = rm.rom_title.clone();
                                        post_ui_task(move || {
                                            nas_status_sig.set(format!(
                                                "Joining host's game: {title_dl}…"
                                            ));
                                        });
                                        if let Ok((rom_path, core_path, rom_id, title)) =
                                            acquire_room_rom_and_core(
                                                &lib,
                                                &api_follow,
                                                &rm,
                                                &cat_ref,
                                                tok.as_deref(),
                                            )
                                        {
                                            if !picked_follow.load(Ordering::Relaxed) {
                                                if let Ok(g) = tx_follow.lock() {
                                                    let _ = g.send(EmuCmd::LoadAndJoinRoom {
                                                        core_path: Some(core_path),
                                                        rom_path: Some(rom_path),
                                                        rom_id,
                                                        title,
                                                        room_id: rm.id.clone(),
                                                        host_addr: rm.host_addr.clone(),
                                                        use_webrtc: rm.webrtc_signaling,
                                                        spectator: false,
                                                        input_delay: rm.input_delay,
                                                    });
                                                }
                                            }
                                            joined_sig = Some(sig);
                                        }
                                    }
                                }
                            }
                        }
                        for _ in 0..20 {
                            if !alive_follow.load(Ordering::Relaxed) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                })
                .ok();
        }

        // ── Background 60fps Emulation + WebRTC Rollback + Save Drives + Trophies + Replays Loop ──
        let alive_bg = alive.clone();
        let muted_bg = muted.clone();
        let pads_bg = pads_shared.clone();
        let kb_p2_bg = kb_as_p2_flag.clone();
        let api_bg = api_base.clone();
        let lobby_room_bg = lobby_room_id.clone();
        let refresh_after_replay = fetch_remote.clone();
        std::thread::Builder::new()
            .name(format!("tawks-emu-loop-{gen_id}"))
            .spawn(move || {
                let lib = EmuLibrary::default();
                let audio_ring: Arc<Mutex<VecDeque<f32>>> =
                    Arc::new(Mutex::new(VecDeque::with_capacity(16384)));
                let (audio_stream, out_sample_rate) =
                    spawn_emu_audio_stream(audio_ring.clone(), muted_bg, gen_id);

                let mut session: RollbackSession<Box<dyn EmuCore>> =
                    RollbackSession::new_solo(Box::new(HyperPuckCore::new()));
                let mut trophies = TrophyWatcher::default();
                {
                    let tok = crate::stack::access_token();
                    trophies.extend_rules(lib.fetch_trophy_rules(&api_bg, tok.as_deref()));
                }
                let mut current_rom_id: Option<String> = None;
                let mut current_rom_path: Option<PathBuf> = None;
                let mut active_drive_id = "public".to_string();
                let mut active_drive_name = "Public".to_string();
                let mut host_desc: Option<OnlineRoomDescriptor> = None;
                let mut published_room_id: Option<String> = None;
                let mut rtc_handle: Option<EmuRtcHandle> = None;
                let mut bot_stop: Option<Arc<AtomicBool>> = None;
                let mut recorder: Option<ReplayRecorder> = None;
                let mut replay_player: Option<(ReplayPlayer, String)> = None;
                let mut last_trophy = String::new();
                let mut status_line =
                    "60fps local emulation • Zero-config WebRTC rollback, Peer ROM Sharing, Shared Saves & Tiny Replays!"
                        .to_string();

                let start_webrtc_host = |session: &mut RollbackSession<Box<dyn EmuCore>>,
                                             rtc_handle: &mut Option<EmuRtcHandle>,
                                             published_room_id: &mut Option<String>,
                                             host_desc: &mut Option<OnlineRoomDescriptor>,
                                             current_rom_id: &Option<String>,
                                             current_rom_path: &Option<PathBuf>,
                                             status_line: &mut String| {
                    if let Some(h) = rtc_handle.take() {
                        h.stop();
                    }
                    let room_id = lobby_room_bg.clone().unwrap_or_else(|| {
                        format!(
                            "emu-rtc-{}",
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(1)
                        )
                    });
                    let tok = crate::stack::access_token();
                    let (tr, handle) =
                        connect_webrtc_transport(&api_bg, &room_id, true, false, tok.clone());
                    let desc = session.enable_online_with_transport(Box::new(tr), 1);
                    *rtc_handle = Some(handle);
                    let rom_filename = current_rom_path
                        .as_deref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str());
                    if let Ok(room) = lib.publish_online_room(
                        &api_bg,
                        tok.as_deref(),
                        Some(&room_id),
                        current_rom_id.as_deref(),
                        &desc.rom_title,
                        &desc.rom_sha256,
                        rom_filename,
                        &desc.core_id,
                        &desc.core_sha256,
                        &desc.host_addr,
                        true,
                        desc.current_frame,
                        desc.input_delay,
                    ) {
                        let rid = room.id.clone();
                        *published_room_id = Some(room.id);
                        if let Some(rp) = current_rom_path.clone() {
                            let api_u = api_bg.clone();
                            let tok_u = tok.clone();
                            std::thread::spawn(move || {
                                let lib_u = EmuLibrary::default();
                                let _ = lib_u.upload_shared_room_rom(
                                    &api_u,
                                    tok_u.as_deref(),
                                    &rid,
                                    &rp,
                                );
                            });
                        }
                    }
                    *host_desc = Some(desc);
                    *status_line = if is_lobby_host {
                        format!(
                            "Hosting lobby ({}) — ROM shared, teammates auto-join!",
                            session.core.rom_title()
                        )
                    } else if current_rom_path.is_some() {
                        "Online WebRTC P2P Host active — ROM shared with joining peers!".into()
                    } else {
                        "Online WebRTC P2P Host active — zero port forwarding needed!".into()
                    };
                };

                // Optional env-var auto-boot / auto-netplay startup for instant 2-client sessions
                if let (Ok(core_env), Ok(rom_env)) = (
                    std::env::var("FORMA_EMU_CORE"),
                    std::env::var("FORMA_EMU_ROM"),
                ) {
                    if !core_env.trim().is_empty() && !rom_env.trim().is_empty() {
                        match LibretroCore::load(&core_env, &rom_env, &lib.saves_dir) {
                            Ok(core) => {
                                let title = core.rom_title().to_string();
                                eprintln!(
                                    "[tawks-emu] Auto-loaded '{title}' ({}x{} @ {}Hz)",
                                    core.width(),
                                    core.height(),
                                    core.sample_rate()
                                );
                                session = RollbackSession::new_solo(Box::new(core));
                                current_rom_path = Some(PathBuf::from(&rom_env));
                                status_line = format!("Loaded {title} via libretro!");
                            }
                            Err(err) => {
                                eprintln!("[tawks-emu] Auto-load error: {err}");
                                status_line = format!("Auto-load error: {err}");
                            }
                        }
                    }
                }
                if let Ok(host_bind) = std::env::var("FORMA_EMU_HOST") {
                    let bind = host_bind.trim();
                    if !bind.is_empty() {
                        match session.enable_online_udp(bind, 1) {
                            Ok(desc) => {
                                eprintln!(
                                    "[tawks-emu] Auto-hosting P1 UDP on {} ({})",
                                    desc.host_addr, desc.rom_title
                                );
                                status_line = format!(
                                    "Online Host (P1) active on {} — waiting for P2...",
                                    desc.host_addr
                                );
                                host_desc = Some(desc);
                            }
                            Err(err) => {
                                eprintln!("[tawks-emu] Auto-host bind failed ({bind}): {err}");
                                status_line = format!("Auto-host bind failed: {err}");
                            }
                        }
                    }
                } else if let Ok(join_addr) = std::env::var("FORMA_EMU_JOIN") {
                    let addr = join_addr.trim();
                    if !addr.is_empty() {
                        match session.join_online_udp(addr, 1) {
                            Ok(()) => {
                                eprintln!("[tawks-emu] Auto-joining P2 UDP -> {addr}");
                                status_line = format!(
                                    "Hot-joining {addr} as P2 (waiting for zstd savestate)..."
                                );
                            }
                            Err(err) => {
                                eprintln!("[tawks-emu] Auto-join failed ({addr}): {err}");
                                status_line = format!("Auto-join failed: {err}");
                            }
                        }
                    }
                } else if is_lobby_host && !cfg!(test) {
                    // Whoever started the lobby activity is automatically the P1 WebRTC Host.
                    start_webrtc_host(
                        &mut session,
                        &mut rtc_handle,
                        &mut published_room_id,
                        &mut host_desc,
                        &current_rom_id,
                        &current_rom_path,
                        &mut status_line,
                    );
                }

                let mut logged_peer_connected = false;
                let base_frame_us: i64 = 16_667;
                let mut next_tick = Instant::now();
                let mut ui_counter: u64 = 0;

                while alive_bg.load(Ordering::Relaxed)
                    && ACTIVE_EMU_GEN.load(Ordering::Relaxed) == gen_id
                {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            EmuCmd::LoadBuiltin => {
                                let keep_hosting =
                                    is_lobby_host || session.role() == NetRole::HostOnline;
                                if let Some(s) = bot_stop.take() {
                                    s.store(true, Ordering::Relaxed);
                                }
                                if let Some(h) = rtc_handle.take() {
                                    h.stop();
                                }
                                if !keep_hosting {
                                    if let Some(rid) = published_room_id.take() {
                                        let tok = crate::stack::access_token();
                                        lib.delete_online_room(&api_bg, tok.as_deref(), &rid);
                                    }
                                }
                                replay_player = None;
                                recorder = None;
                                session = RollbackSession::new_solo(Box::new(HyperPuckCore::new()));
                                trophies.reset_ram_history();
                                current_rom_id = None;
                                current_rom_path = None;
                                host_desc = None;
                                if keep_hosting && !cfg!(test) {
                                    start_webrtc_host(
                                        &mut session,
                                        &mut rtc_handle,
                                        &mut published_room_id,
                                        &mut host_desc,
                                        &current_rom_id,
                                        &current_rom_path,
                                        &mut status_line,
                                    );
                                } else {
                                    status_line = "Loaded Hyper Puck '94 (Built-In 2P Core)".into();
                                }
                            }
                            EmuCmd::LoadRom {
                                core_path,
                                rom_path,
                                rom_id,
                                title,
                            } => {
                                let keep_hosting =
                                    is_lobby_host || session.role() == NetRole::HostOnline;
                                if let Some(s) = bot_stop.take() {
                                    s.store(true, Ordering::Relaxed);
                                }
                                if let Some(h) = rtc_handle.take() {
                                    h.stop();
                                }
                                if !keep_hosting {
                                    if let Some(rid) = published_room_id.take() {
                                        let tok = crate::stack::access_token();
                                        lib.delete_online_room(&api_bg, tok.as_deref(), &rid);
                                    }
                                }
                                replay_player = None;
                                recorder = None;
                                // Drop any active libretro core BEFORE loading the next ROM so
                                // singleton C cores (e.g. snes9x) unload cleanly before re-init.
                                session =
                                    RollbackSession::new_solo(Box::new(HyperPuckCore::new()));
                                eprintln!(
                                    "[tawks-emu] Loading '{title}' core={} rom={}",
                                    core_path.display(),
                                    rom_path.display()
                                );
                                match LibretroCore::load(&core_path, &rom_path, &lib.saves_dir) {
                                    Ok(mut core) => {
                                        eprintln!(
                                            "[tawks-emu] Loaded '{title}' ({}x{} @ {:.1}fps, {}Hz)",
                                            core.width(),
                                            core.height(),
                                            core.fps(),
                                            core.sample_rate()
                                        );
                                        // Auto-load Friend-Group Drive SRAM (or local cache)
                                        let tok = crate::stack::access_token();
                                        if let Some(sram) = lib.fetch_drive_sram(
                                            &api_bg,
                                            tok.as_deref(),
                                            &active_drive_id,
                                            core.rom_sha256(),
                                        ) {
                                            core.sram_load(&sram);
                                        }
                                        let title_ui = title.clone();
                                        session = RollbackSession::new_solo(Box::new(core));
                                        trophies.reset_ram_history();
                                        current_rom_id = rom_id;
                                        current_rom_path = Some(rom_path.clone());
                                        host_desc = None;
                                        if keep_hosting && !cfg!(test) {
                                            start_webrtc_host(
                                                &mut session,
                                                &mut rtc_handle,
                                                &mut published_room_id,
                                                &mut host_desc,
                                                &current_rom_id,
                                                &current_rom_path,
                                                &mut status_line,
                                            );
                                        } else {
                                            status_line = format!(
                                                "Loaded {title} (Drive: {active_drive_name})"
                                            );
                                        }
                                        post_ui_task(move || {
                                            nas_status_sig.set(format!("Playing {title_ui}"));
                                        });
                                    }
                                    Err(err) => {
                                        eprintln!("[tawks-emu] LoadRom failed for '{title}': {err}");
                                        status_line = format!("Load error: {err}");
                                        let err_ui = err.clone();
                                        let title_ui = title.clone();
                                        post_ui_task(move || {
                                            crate::tawks_runtime::toast_error(&format!(
                                                "Failed to load {title_ui}: {err_ui}"
                                            ));
                                            nas_status_sig
                                                .set(format!("Load error ({title_ui}): {err_ui}"));
                                        });
                                    }
                                }
                            }
                            EmuCmd::LoadAndJoinRoom {
                                core_path,
                                rom_path,
                                rom_id,
                                title,
                                room_id,
                                host_addr,
                                use_webrtc,
                                spectator,
                                input_delay,
                            } => {
                                if let Some(s) = bot_stop.take() {
                                    s.store(true, Ordering::Relaxed);
                                }
                                if let Some(h) = rtc_handle.take() {
                                    h.stop();
                                }
                                replay_player = None;
                                // Drop any active libretro core BEFORE loading the joined ROM.
                                session =
                                    RollbackSession::new_solo(Box::new(HyperPuckCore::new()));
                                let joined_rom_path = rom_path.clone();
                                let loaded_ok = if let (Some(cp), Some(rp)) = (core_path, rom_path)
                                {
                                    match LibretroCore::load(&cp, &rp, &lib.saves_dir) {
                                        Ok(c) => {
                                            eprintln!(
                                                "[tawks-emu] Joined room '{title}' ({}x{} @ {:.1}fps)",
                                                c.width(),
                                                c.height(),
                                                c.fps()
                                            );
                                            session = RollbackSession::new_solo(Box::new(c));
                                            true
                                        }
                                        Err(e) => {
                                            eprintln!("[tawks-emu] LoadAndJoinRoom failed for '{title}': {e}");
                                            status_line = format!("Load error: {e}");
                                            let err_ui = e.clone();
                                            let title_ui = title.clone();
                                            post_ui_task(move || {
                                                crate::tawks_runtime::toast_error(&format!(
                                                    "Failed to load {title_ui}: {err_ui}"
                                                ));
                                                nas_status_sig.set(format!(
                                                    "Load error ({title_ui}): {err_ui}"
                                                ));
                                            });
                                            false
                                        }
                                    }
                                } else {
                                    session =
                                        RollbackSession::new_solo(Box::new(HyperPuckCore::new()));
                                    true
                                };
                                if loaded_ok {
                                    current_rom_id = rom_id;
                                    current_rom_path = joined_rom_path;
                                    host_desc = None;
                                    if use_webrtc {
                                        let tok = crate::stack::access_token();
                                        let (tr, handle) = connect_webrtc_transport(
                                            &api_bg, &room_id, false, spectator, tok,
                                        );
                                        rtc_handle = Some(handle);
                                        if spectator {
                                            session.join_as_spectator_with_transport(Box::new(tr));
                                            status_line =
                                                format!("Spectating {title} via WebRTC (0-video)!");
                                        } else {
                                            session.join_online_with_transport(
                                                Box::new(tr),
                                                input_delay,
                                            );
                                            status_line = format!(
                                                "Hot-joining {title} as P2 via WebRTC DataChannel!"
                                            );
                                        }
                                    } else if spectator {
                                        let _ = session.join_as_spectator_udp(&host_addr);
                                        status_line = format!("Spectating {title} over UDP!");
                                    } else {
                                        let _ = session.join_online_udp(&host_addr, input_delay);
                                        status_line = format!("Hot-joining {title} over UDP!");
                                    }
                                }
                            }
                            EmuCmd::Reset => {
                                session.core.reset();
                                trophies.reset_ram_history();
                                status_line = "Core reset.".into();
                            }
                            EmuCmd::EnableOnlineWebRtc => {
                                start_webrtc_host(
                                    &mut session,
                                    &mut rtc_handle,
                                    &mut published_room_id,
                                    &mut host_desc,
                                    &current_rom_id,
                                    &current_rom_path,
                                    &mut status_line,
                                );
                            }
                            EmuCmd::EnableOnlineUdp => {
                                if let Some(h) = rtc_handle.take() {
                                    h.stop();
                                }
                                match session.enable_online_udp("0.0.0.0:0", 1) {
                                    Ok(desc) => {
                                        let tok = crate::stack::access_token();
                                        let rom_filename = current_rom_path
                                            .as_deref()
                                            .and_then(|p| p.file_name())
                                            .and_then(|s| s.to_str());
                                        if let Ok(room) = lib.publish_online_room(
                                            &api_bg,
                                            tok.as_deref(),
                                            lobby_room_bg.as_deref(),
                                            current_rom_id.as_deref(),
                                            &desc.rom_title,
                                            &desc.rom_sha256,
                                            rom_filename,
                                            &desc.core_id,
                                            &desc.core_sha256,
                                            &desc.host_addr,
                                            false,
                                            desc.current_frame,
                                            desc.input_delay,
                                        ) {
                                            let rid = room.id.clone();
                                            published_room_id = Some(room.id);
                                            if let Some(rp) = current_rom_path.clone() {
                                                let api_u = api_bg.clone();
                                                let tok_u = tok.clone();
                                                std::thread::spawn(move || {
                                                    let lib_u = EmuLibrary::default();
                                                    let _ = lib_u.upload_shared_room_rom(
                                                        &api_u,
                                                        tok_u.as_deref(),
                                                        &rid,
                                                        &rp,
                                                    );
                                                });
                                            }
                                        }
                                        status_line = format!("LAN UDP Host on {}", desc.host_addr);
                                        host_desc = Some(desc);
                                    }
                                    Err(e) => status_line = format!("UDP bind failed: {e}"),
                                }
                            }
                            EmuCmd::JoinOnlineUdp(addr) => {
                                if let Some(s) = bot_stop.take() {
                                    s.store(true, Ordering::Relaxed);
                                }
                                if let Some(h) = rtc_handle.take() {
                                    h.stop();
                                }
                                match session.join_online_udp(&addr, 1) {
                                    Ok(()) => {
                                        host_desc = None;
                                        status_line = format!("Hot-joining {addr} as P2...");
                                    }
                                    Err(e) => status_line = format!("Join failed: {e}"),
                                }
                            }
                            EmuCmd::GoSolo => {
                                if let Some(s) = bot_stop.take() {
                                    s.store(true, Ordering::Relaxed);
                                }
                                if let Some(h) = rtc_handle.take() {
                                    h.stop();
                                }
                                if let Some(rid) = published_room_id.take() {
                                    let tok = crate::stack::access_token();
                                    lib.delete_online_room(&api_bg, tok.as_deref(), &rid);
                                }
                                session.disable_online();
                                host_desc = None;
                                status_line = "Returned to Solo Local (state preserved).".into();
                            }
                            EmuCmd::SwapPorts => {
                                session.swap_ports();
                                status_line = format!(
                                    "Swapped controllers! You are now P{}.",
                                    session.local_port() + 1
                                );
                            }
                            EmuCmd::TakeP2 => {
                                session.request_take_p2();
                                status_line = "Promoted from Spectator -> P2 Controller!".into();
                            }
                            EmuCmd::ToggleBotPeer => {
                                if let Some(s) = bot_stop.take() {
                                    s.store(true, Ordering::Relaxed);
                                    status_line = "Stopped P2 test bot.".into();
                                } else {
                                    let needs_udp = session.role() != NetRole::HostOnline
                                        || host_desc
                                            .as_ref()
                                            .map(|d| d.host_addr.starts_with("webrtc:"))
                                            .unwrap_or(true);
                                    if needs_udp {
                                        if let Ok(desc) =
                                            session.enable_online_udp("127.0.0.1:0", 1)
                                        {
                                            host_desc = Some(desc);
                                        }
                                    }
                                    if let Some(desc) = host_desc.as_ref().filter(|d| !d.host_addr.starts_with("webrtc:")) {
                                        let target =
                                            desc.host_addr.replace("0.0.0.0:", "127.0.0.1:");
                                        let stop = Arc::new(AtomicBool::new(false));
                                        spawn_bot_p2_udp_peer(target.clone(), stop.clone());
                                        bot_stop = Some(stop);
                                        status_line = format!("P2 test bot hot-joined {target}!");
                                    } else {
                                        status_line = "Could not start local UDP host for P2 bot.".into();
                                    }
                                }
                            }
                            EmuCmd::SetDrive(id, name) => {
                                active_drive_id = id;
                                active_drive_name = name.clone();
                                let tok = crate::stack::access_token();
                                if let Some(sram) = lib.fetch_drive_sram(
                                    &api_bg,
                                    tok.as_deref(),
                                    &active_drive_id,
                                    session.core.rom_sha256(),
                                ) {
                                    session.core.sram_load(&sram);
                                    status_line = format!("Loaded SRAM from Save Drive '{name}'!");
                                } else {
                                    status_line = format!("Active Save Drive: {name}");
                                }
                            }
                            EmuCmd::SyncSramNow => {
                                let sram = session.core.sram_save();
                                let tok = crate::stack::access_token();
                                match lib.upload_drive_sram(
                                    &api_bg,
                                    tok.as_deref(),
                                    &active_drive_id,
                                    session.core.rom_sha256(),
                                    &sram,
                                ) {
                                    Ok(()) => {
                                        status_line = format!(
                                            "Synced {} B SRAM to '{active_drive_name}'!",
                                            sram.len()
                                        );
                                    }
                                    Err(e) => status_line = format!("SRAM sync failed: {e}"),
                                }
                            }
                            EmuCmd::SaveCloudSlot(slot) => {
                                let raw = session.core.serialize();
                                let tok = crate::stack::access_token();
                                let lbl = format!("Slot {slot} (F{})", session.frame());
                                match lib.upload_cloud_state(
                                    &api_bg,
                                    tok.as_deref(),
                                    &active_drive_id,
                                    session.core.rom_sha256(),
                                    slot,
                                    &lbl,
                                    &raw,
                                ) {
                                    Ok(meta) => {
                                        status_line = format!(
                                            "Saved Cloud Slot {slot} to '{active_drive_name}' ({} zstd)",
                                            format_bytes(meta.size_bytes)
                                        );
                                    }
                                    Err(e) => status_line = format!("Save Slot {slot} failed: {e}"),
                                }
                            }
                            EmuCmd::LoadCloudSlot(slot) => {
                                let tok = crate::stack::access_token();
                                match lib.download_cloud_state(
                                    &api_bg,
                                    tok.as_deref(),
                                    &active_drive_id,
                                    session.core.rom_sha256(),
                                    slot,
                                ) {
                                    Ok(raw) => {
                                        if session.core.unserialize(&raw) {
                                            status_line = format!(
                                                "Restored Cloud Slot {slot} from '{active_drive_name}'!"
                                            );
                                        }
                                    }
                                    Err(e) => status_line = format!("Load Slot {slot} failed: {e}"),
                                }
                            }
                            EmuCmd::ToggleRecordReplay => {
                                if let Some(rec) = recorder.take() {
                                    let file = rec.finish();
                                    let frames = file.total_frames;
                                    let title = format!("{} Clip", file.rom_title);
                                    let tok = crate::stack::access_token();
                                    match lib.upload_remote_replay(
                                        &api_bg,
                                        tok.as_deref(),
                                        &title,
                                        &file,
                                    ) {
                                        Ok(entry) => {
                                            status_line = format!(
                                                "Saved Tiny Replay ({} for {:.1}s) to Replay Vault!",
                                                format_bytes(entry.size_bytes),
                                                frames as f32 / 60.0
                                            );
                                            let rf = refresh_after_replay.clone();
                                            post_ui_task(move || rf(String::new()));
                                        }
                                        Err(e) => {
                                            let sz = file.to_bytes().map(|b| b.len()).unwrap_or(0);
                                            status_line = format!(
                                                "Saved local replay ({} B); cloud upload skipped: {e}",
                                                sz
                                            );
                                        }
                                    }
                                } else {
                                    recorder = Some(ReplayRecorder::start(&session.core));
                                    status_line = "Recording tiny .temu input replay...".into();
                                }
                            }
                            EmuCmd::PlayReplay(file, label) => {
                                match ReplayPlayer::load(file, &mut session.core) {
                                    Ok(pl) => {
                                        let total = pl.total_frames();
                                        replay_player = Some((pl, label.clone()));
                                        status_line = format!(
                                            "Playing tiny replay '{label}' ({:.1}s) — use -5s / +5s / 2x!",
                                            total as f32 / 60.0
                                        );
                                    }
                                    Err(e) => status_line = format!("Replay error: {e}"),
                                }
                            }
                            EmuCmd::ReplayTogglePause => {
                                if let Some((pl, _)) = replay_player.as_mut() {
                                    pl.paused = !pl.paused;
                                }
                            }
                            EmuCmd::ReplaySeekDelta(delta) => {
                                if let Some((pl, _)) = replay_player.as_mut() {
                                    let target = (pl.cursor as i64 + delta).max(0) as u64;
                                    pl.seek(target, &mut session.core);
                                }
                            }
                            EmuCmd::ReplayCycleSpeed => {
                                if let Some((pl, _)) = replay_player.as_mut() {
                                    pl.speed_x = if pl.speed_x < 1.0 {
                                        1.0
                                    } else if pl.speed_x < 2.0 {
                                        2.0
                                    } else {
                                        0.5
                                    };
                                }
                            }
                            EmuCmd::ReplayStop => {
                                replay_player = None;
                                status_line = "Exited replay playback -> Live Mode.".into();
                            }
                        }
                    }

                    // Step either Replay Playback OR Live Emulation / Rollback Netplay
                    if let Some((pl, _)) = replay_player.as_mut() {
                        pl.tick(&mut session.core);
                    } else {
                        let (local_pads, local_count) = pads_bg
                            .lock()
                            .map(|g| *g)
                            .unwrap_or(([PadState::default(); 4], 1));
                        session.tick_pads(local_pads, local_count);
                        if let Some(rec) = recorder.as_mut() {
                            rec.push_frame(&session.last_step_pads());
                        }
                        // Evaluate Retro Trophy RAM watchers every frame!
                        let newly: Vec<TrophyUnlock> = trophies.poll(
                            session.core.core_id(),
                            session.core.rom_title(),
                            session.core.rom_sha256(),
                            session.frame(),
                            session.core.read_system_ram(),
                        );
                        for u in newly {
                            last_trophy = format!("🏆 {} — {}", u.title, u.description);
                            let api_t = api_bg.clone();
                            let rt = session.core.rom_title().to_string();
                            let rs = session.core.rom_sha256().to_string();
                            let ci = session.core.core_id().to_string();
                            let u_toast = u.title.clone();
                            let u_clone = u.clone();
                            std::thread::spawn(move || {
                                let l = EmuLibrary::default();
                                let tok = crate::stack::access_token();
                                l.report_trophy_unlock(&api_t, tok.as_deref(), &u_clone, &rt, &rs, &ci);
                            });
                            post_ui_task(move || {
                                crate::tawks_runtime::toast_success(&format!(
                                    "Retro Trophy Unlocked: {u_toast}!"
                                ));
                            });
                        }
                    }

                    if session.stats.peer_connected && !logged_peer_connected {
                        logged_peer_connected = true;
                        eprintln!(
                            "[tawks-emu] Peer CONNECTED! role={:?} frame={} zstd_snap={} B (raw {} B)",
                            session.role(),
                            session.frame(),
                            session.stats.last_snapshot_zstd_bytes,
                            session.stats.last_snapshot_raw_bytes
                        );
                        status_line = match session.role() {
                            NetRole::HostOnline => "Online Host (P1) — P2 Connected & Synced!".into(),
                            NetRole::ClientOnline => "Online Client (P2) — Hot-Joined & Synced!".into(),
                            NetRole::SpectatorOnline => "Spectator — Synced (0-Video Input Stream)!".into(),
                            NetRole::Solo => status_line,
                        };
                    }

                    let pcm = session.core.take_audio_pcm();
                    if !pcm.is_empty() {
                        let src_rate = session.core.sample_rate();
                        if let Ok(mut q) = audio_ring.lock() {
                            push_resampled_stereo(&mut q, &pcm, src_rate, out_sample_rate);
                        }
                    }

                    let w = session.core.width();
                    let h = session.core.height();
                    let rgba = session.core.framebuffer_rgba().to_vec();
                    let pads_ui = pads_bg.clone();
                    let push_ui_snap = ui_counter % 6 == 0;
                    let ui_snap = if push_ui_snap {
                        let role_label = if replay_player.is_some() {
                            "REPLAY PLAYBACK".to_string()
                        } else {
                            match session.role() {
                                NetRole::Solo => "SOLO LOCAL".to_string(),
                                NetRole::HostOnline => "ONLINE HOST (P1)".to_string(),
                                NetRole::ClientOnline => {
                                    if session.is_waiting_for_hot_join() {
                                        "HOT-JOINING (P2)...".to_string()
                                    } else {
                                        format!("ONLINE P{}", session.local_port() + 1)
                                    }
                                }
                                NetRole::SpectatorOnline => "SPECTATOR (0-VIDEO)".to_string(),
                            }
                        };
                        let csha = session.core.core_sha256();
                        let rsha = session.core.rom_sha256();
                        Some(EmuUiSnapshot {
                            rom_title: session.core.rom_title().to_string(),
                            core_sha_short: csha[..csha.len().min(12)].to_string(),
                            rom_sha_short: rsha[..rsha.len().min(12)].to_string(),
                            width: w,
                            height: h,
                            role_label,
                            is_online: session.role() != NetRole::Solo,
                            is_host: session.role() == NetRole::HostOnline,
                            is_spectator: session.role() == NetRole::SpectatorOnline,
                            host_addr: host_desc
                                .as_ref()
                                .map(|d| d.host_addr.clone())
                                .unwrap_or_default(),
                            rtc_status: rtc_handle
                                .as_ref()
                                .map(|h| h.status_text())
                                .unwrap_or_default(),
                            bot_peer_running: bot_stop.is_some(),
                            active_drive_name: active_drive_name.clone(),
                            trophies_unlocked: trophies.unlocked_count(),
                            last_trophy: last_trophy.clone(),
                            recording_frames: recorder.as_ref().map(|r| r.total_frames()),
                            replay_label: replay_player.as_ref().map(|(_, l)| l.clone()),
                            replay_cursor: replay_player.as_ref().map(|(p, _)| p.cursor).unwrap_or(0),
                            replay_total: replay_player
                                .as_ref()
                                .map(|(p, _)| p.total_frames())
                                .unwrap_or(0),
                            replay_paused: replay_player.as_ref().map(|(p, _)| p.paused).unwrap_or(false),
                            replay_speed: replay_player.as_ref().map(|(p, _)| p.speed_x).unwrap_or(1.0),
                            stats: session.stats.clone(),
                            status_line: status_line.clone(),
                        })
                    } else {
                        None
                    };
                    ui_counter += 1;

                    // Poll keyboard/gamepad & push emulator framebuffer directly from the emu thread!
                    // This eliminates 60Hz `post_ui_task` UI-thread hops, cuts input latency by 1 frame,
                    // and lets `forma-render` take its 0.2ms zero-UI-rebuild GPU fast path!
                    let polled = poll_local_pads(kb_p2_bg.load(Ordering::Relaxed));
                    if let Ok(mut g) = pads_ui.lock() {
                        *g = polled;
                    }
                    if !rgba.is_empty() && w > 0 && h > 0 {
                        forma_core::set_canvas_display_aspect(
                            EMU_CANVAS_KEY,
                            session.core.aspect_ratio(),
                        );
                        update_canvas_rgba(EMU_CANVAS_KEY, w, h, rgba);
                    }
                    if let Some(s) = ui_snap {
                        post_ui_task(move || {
                            snap_sig.set(s);
                        });
                    }

                    let adv = if session.stats.peer_connected {
                        session.frame_advantage().clamp(-4, 4)
                    } else {
                        0
                    };
                    let step_us = (base_frame_us + adv * 1500).clamp(10_000, 24_000) as u64;
                    next_tick += Duration::from_micros(step_us);
                    let now = Instant::now();
                    if next_tick > now {
                        std::thread::sleep(next_tick - now);
                    } else {
                        next_tick = now;
                    }
                }

                // Silence & drop OS audio stream immediately BEFORE any blocking network cleanup.
                if let Ok(mut q) = audio_ring.lock() {
                    q.clear();
                }
                drop(audio_stream);

                if let Some(s) = bot_stop.take() {
                    s.store(true, Ordering::Relaxed);
                }
                if let Some(h) = rtc_handle.take() {
                    h.stop();
                }
                if let Some(rid) = published_room_id.take() {
                    let tok = crate::stack::access_token();
                    lib.delete_online_room(&api_bg, tok.as_deref(), &rid);
                }
            })
            .ok();

        let muted_cleanup = muted.clone();
        on_cleanup(move || {
            muted_cleanup.store(true, Ordering::Relaxed);
            alive.store(false, Ordering::Relaxed);
            let _ = ACTIVE_EMU_GEN.compare_exchange(gen_id, 0, Ordering::SeqCst, Ordering::Relaxed);
        });

        root
    }
}
