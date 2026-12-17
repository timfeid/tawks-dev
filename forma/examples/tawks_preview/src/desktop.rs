//! Native desktop integration for Tawks Forma (1:1 parity with `apps/tawks/src-tauri/src/`):
//! - Discord Rich Presence & First-Party Rich Presence (`tawks-rich-presence`)
//! - PC Game Activity detection (`tawks-game-detect` + `sysinfo`) + server presence reporting
//! - Global Push-to-Talk & Global Background Call Shortcuts (`device_query`, adaptive low-CPU poll)
//! - System Tray (`tray-icon` + `muda`), Minimize-to-Tray, and OS Start-on-Login
//! - Native OS Notifications & Dock Attention when window is hidden/unfocused

#![allow(dead_code)]

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use device_query::{DeviceQuery, DeviceState, Keycode};
use serde::{Deserialize, Serialize};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tawks_game_detect::{DetectableGame, Matcher, Platform};
use tawks_rich_presence::{
    hub::{Hub, Source},
    run::{self, CancellationToken, DiscordRelay},
};
use tokio::sync::watch;

pub const AUTOSTART_ARG: &str = "--autostart";
const GAMES_LIST_FILE: &str = "detectable-games.json";
const SCAN_EVERY_SECS: u64 = 20;
const LIST_CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);
const REPORT_EVERY: Duration = Duration::from_secs(120);
const RICH_REPORT_EVERY: Duration = Duration::from_secs(45);
const SETTLE_DURATION: Duration = Duration::from_millis(750);

// ── Shared Voice & Desktop Action State ───────────────────────────────────────

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DesktopVoiceState {
    pub active: bool,
    pub muted: bool,
    pub deafened: bool,
    pub incoming: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopCallAction {
    Answer,
    Decline,
    ToggleMute,
    ToggleDeafen,
    GoToCall,
    Hangup,
    Focus,
}

type ActionCallback = Arc<dyn Fn(DesktopCallAction) + Send + Sync + 'static>;

static STARTED: AtomicBool = AtomicBool::new(false);
static VOICE_STATE: OnceLock<Mutex<DesktopVoiceState>> = OnceLock::new();
static ACTION_CB: OnceLock<Mutex<Option<ActionCallback>>> = OnceLock::new();

fn voice_state_lock() -> &'static Mutex<DesktopVoiceState> {
    VOICE_STATE.get_or_init(|| Mutex::new(DesktopVoiceState::default()))
}

pub fn voice_state() -> DesktopVoiceState {
    voice_state_lock().lock().map(|g| *g).unwrap_or_default()
}

pub fn register_call_action_handler(cb: impl Fn(DesktopCallAction) + Send + Sync + 'static) {
    if let Ok(mut g) = ACTION_CB.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(Arc::new(cb));
    }
}

pub fn dispatch_call_action(action: DesktopCallAction) {
    if matches!(
        action,
        DesktopCallAction::Focus | DesktopCallAction::Answer | DesktopCallAction::GoToCall
    ) {
        forma_core::show_and_focus_window();
    }
    if let Some(cb) = ACTION_CB
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
    {
        forma_core::post_ui_task(move || cb(action));
    }
}

pub fn update_voice_state(active: bool, muted: bool, deafened: bool, incoming: bool) {
    let next = DesktopVoiceState {
        active,
        muted,
        deafened,
        incoming,
    };
    let changed = {
        let mut g = voice_state_lock().lock().unwrap_or_else(|e| e.into_inner());
        if *g == next {
            false
        } else {
            *g = next;
            true
        }
    };
    if changed {
        update_tray_menu_items(next);
    }
}

// ── Config Paths ──────────────────────────────────────────────────────────────

fn config_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".config").join("tawks")
}

// ── Close-to-Tray & Start-on-Login ────────────────────────────────────────────

pub fn is_close_to_tray_enabled() -> bool {
    if std::env::var_os("FORMA_PARITY_PORT").is_some() {
        return false;
    }
    crate::stack::get_local_pref_bool("desktop.close_to_tray", false)
}

pub fn set_close_to_tray(enabled: bool) {
    crate::stack::save_local_pref("desktop.close_to_tray", serde_json::json!(enabled));
    forma_core::set_close_to_tray(enabled);
}

#[cfg(target_os = "macos")]
fn launch_agent_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join("Library")
            .join("LaunchAgents")
            .join("app.tawks.forma.plist"),
    )
}

#[cfg(target_os = "macos")]
pub fn build_macos_launch_agent_plist(exe_path: &str) -> String {
    let escaped = exe_path
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>app.tawks.forma</string>
  <key>ProgramArguments</key>
  <array>
    <string>{escaped}</string>
    <string>{AUTOSTART_ARG}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
</dict>
</plist>
"#
    )
}

pub fn is_start_on_login_enabled() -> bool {
    if std::env::var_os("FORMA_PARITY_PORT").is_some() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(p) = launch_agent_path() {
            if p.exists() {
                return true;
            }
        }
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let p = PathBuf::from(home)
                .join(".config")
                .join("autostart")
                .join("tawks.desktop");
            return p.exists();
        }
        return false;
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        crate::stack::get_local_pref_bool("desktop.start_on_login", false)
    }
}

pub fn set_start_on_login(enabled: bool) -> Result<(), String> {
    crate::stack::save_local_pref("desktop.start_on_login", serde_json::json!(enabled));
    #[cfg(test)]
    {
        let _ = enabled;
        return Ok(());
    }
    #[cfg(all(not(test), target_os = "macos"))]
    {
        let path = launch_agent_path().ok_or_else(|| "missing HOME".to_string())?;
        if enabled {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let exe = std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| {
                    let home = std::env::var("HOME").unwrap_or_default();
                    format!("{home}/Applications/Tawks.app/Contents/MacOS/forma-tawks-preview")
                });
            let plist = build_macos_launch_agent_plist(&exe);
            std::fs::write(&path, plist).map_err(|e| e.to_string())?;
        } else if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        Ok(())
    }
    #[cfg(all(not(test), target_os = "linux"))]
    {
        let home = std::env::var_os("HOME").ok_or_else(|| "missing HOME".to_string())?;
        let path = PathBuf::from(home)
            .join(".config")
            .join("autostart")
            .join("tawks.desktop");
        if enabled {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "forma-tawks-preview".into());
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=Tawks\nExec=\"{exe}\" {AUTOSTART_ARG}\nX-GNOME-Autostart-enabled=true\n"
            );
            std::fs::write(&path, entry).map_err(|e| e.to_string())?;
        } else if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        Ok(())
    }
    #[cfg(all(not(test), target_os = "windows"))]
    {
        use std::process::Command;
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let val = format!("\"{exe}\" {AUTOSTART_ARG}");
            let _ = Command::new("reg")
                .args(["add", key, "/v", "Tawks", "/t", "REG_SZ", "/d", &val, "/f"])
                .status();
        } else {
            let _ = Command::new("reg")
                .args(["delete", key, "/v", "Tawks", "/f"])
                .status();
        }
        Ok(())
    }
}

// ── System Tray (`tray-icon` + `muda`) ────────────────────────────────────────

#[cfg(not(test))]
struct TrayHandles {
    _tray: tray_icon::TrayIcon,
    mute_item: tray_icon::menu::MenuItem,
    deafen_item: tray_icon::menu::MenuItem,
    hangup_item: tray_icon::menu::MenuItem,
}

#[cfg(not(test))]
thread_local! {
    static TRAY_HANDLE: std::cell::RefCell<Option<TrayHandles>> = const { std::cell::RefCell::new(None) };
}

#[cfg(not(test))]
static TRAY_ICON_PNG: &[u8] = include_bytes!("../assets/icons/32x32.png");

/// Must be called on the main OS UI thread (e.g. inside `forma_render::run` mount closure).
pub fn init_tray_on_main_thread() {
    #[cfg(test)]
    return;

    #[cfg(not(test))]
    {
        if std::env::var_os("FORMA_PARITY_PORT").is_some()
            || std::env::var_os("FORMA_SCREENSHOT").is_some()
            || std::env::var_os("TAWKS_SMOKE").is_some()
        {
            return;
        }
        use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
        use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let icon = match image::load_from_memory(TRAY_ICON_PNG) {
            Ok(img) => {
                let rgba = img.into_rgba8();
                let (w, h) = rgba.dimensions();
                Icon::from_rgba(rgba.into_raw(), w, h).ok()
            }
            Err(_) => None,
        };

        let open_item = MenuItem::with_id("open", "Open Tawks", true, None);
        let mute_item = MenuItem::with_id("call-mute", "Mute microphone", false, None);
        let deafen_item = MenuItem::with_id("call-deafen", "Turn audio off", false, None);
        let hangup_item = MenuItem::with_id("call-hangup", "Leave call", false, None);
        let quit_item = MenuItem::with_id("quit", "Quit Tawks", true, None);
        let sep1 = PredefinedMenuItem::separator();
        let sep2 = PredefinedMenuItem::separator();

        let menu = Menu::new();
        let _ = menu.append(&open_item);
        let _ = menu.append(&sep1);
        let _ = menu.append(&mute_item);
        let _ = menu.append(&deafen_item);
        let _ = menu.append(&hangup_item);
        let _ = menu.append(&sep2);
        let _ = menu.append(&quit_item);

        let mut builder = TrayIconBuilder::new()
            .with_tooltip("Tawks")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false);
        if let Some(ic) = icon {
            builder = builder.with_icon(ic);
        }

        if let Ok(tray) = builder.build() {
            TRAY_HANDLE.with(|cell| {
                *cell.borrow_mut() = Some(TrayHandles {
                    _tray: tray,
                    mute_item,
                    deafen_item,
                    hangup_item,
                });
            });

            // Blocking event pump threads — 0% CPU while idle!
            std::thread::Builder::new()
                .name("tawks-tray-menu".into())
                .spawn(move || {
                    let rx = MenuEvent::receiver();
                    while let Ok(ev) = rx.recv() {
                        match ev.id.0.as_str() {
                            "open" => forma_core::show_and_focus_window(),
                            "quit" => forma_core::quit_app(),
                            "call-mute" => dispatch_call_action(DesktopCallAction::ToggleMute),
                            "call-deafen" => dispatch_call_action(DesktopCallAction::ToggleDeafen),
                            "call-hangup" => dispatch_call_action(DesktopCallAction::Hangup),
                            _ => {}
                        }
                    }
                })
                .ok();

            std::thread::Builder::new()
                .name("tawks-tray-click".into())
                .spawn(move || {
                    let rx = TrayIconEvent::receiver();
                    while let Ok(ev) = rx.recv() {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = ev
                        {
                            forma_core::show_and_focus_window();
                        }
                    }
                })
                .ok();
        }
    }
}

fn update_tray_menu_items(st: DesktopVoiceState) {
    #[cfg(test)]
    {
        let _ = st;
        return;
    }
    #[cfg(not(test))]
    {
        forma_core::post_ui_task(move || {
            TRAY_HANDLE.with(|cell| {
                if let Some(handles) = cell.borrow().as_ref() {
                    handles.mute_item.set_enabled(st.active);
                    handles.mute_item.set_text(if st.muted {
                        "Unmute microphone"
                    } else {
                        "Mute microphone"
                    });
                    handles.deafen_item.set_enabled(st.active);
                    handles.deafen_item.set_text(if st.deafened {
                        "Turn audio on"
                    } else {
                        "Turn audio off"
                    });
                    handles.hangup_item.set_enabled(st.active);
                }
            });
        });
    }
}

// ── Native OS Notifications & Incoming Call Alerts ────────────────────────────

fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', " ")
        .replace('\r', " ")
}

/// Fires a native OS notification when Tawks is unfocused/hidden and `notif.os_hidden` is enabled.
/// Also requests dock/taskbar attention when `attention` is true.
pub fn notify_os_if_hidden(title: &str, subtitle: &str, body: &str, attention: bool) {
    #[cfg(test)]
    {
        let _ = (title, subtitle, body, attention);
        return;
    }
    #[cfg(not(test))]
    {
        if forma_core::is_window_focused() {
            return;
        }
        if !crate::stack::get_local_pref_bool("notif.os_hidden", true) {
            return;
        }
        if attention {
            forma_core::request_window_attention();
        }
        let title_s = title.chars().take(120).collect::<String>();
        let subtitle_s = subtitle.chars().take(120).collect::<String>();
        let body_s = body.chars().take(280).collect::<String>();

        std::thread::spawn(move || {
            #[cfg(target_os = "macos")]
            {
                let t = escape_applescript(&title_s);
                let sub = escape_applescript(&subtitle_s);
                let b = escape_applescript(&body_s);
                let script = if sub.is_empty() {
                    format!("display notification \"{b}\" with title \"{t}\"")
                } else {
                    format!("display notification \"{b}\" with title \"{t}\" subtitle \"{sub}\"")
                };
                let _ = std::process::Command::new("osascript")
                    .args(["-e", &script])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            #[cfg(target_os = "linux")]
            {
                let heading = if subtitle_s.is_empty() {
                    title_s
                } else {
                    format!("{title_s} — {subtitle_s}")
                };
                let _ = std::process::Command::new("notify-send")
                    .args(["-a", "Tawks", &heading, &body_s])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = (title_s, subtitle_s, body_s);
            }
        });
    }
}

// ── Discord Rich Presence & PC Game Detection Engine ──────────────────────────

#[derive(Serialize, Deserialize)]
struct SavedGamesList {
    version: String,
    games: Vec<DetectableGame>,
}

struct PresenceEngine {
    hub: Arc<Hub>,
    first_party: Mutex<Option<CancellationToken>>,
    discord: Mutex<Option<CancellationToken>>,
    share_game: AtomicBool,
    discord_allowed: AtomicBool,
    relay: watch::Sender<DiscordRelay>,
    games_version: Mutex<Option<String>>,
    matcher: Mutex<Option<Arc<Matcher>>>,
    detected_game: Mutex<Option<String>>,
    rescan: AtomicBool,
    sync_list_now: AtomicBool,
    report_dirty: AtomicBool,
    wake: (Mutex<u64>, std::sync::Condvar),
    runtime: OnceLock<tokio::runtime::Runtime>,
}

static PRESENCE: OnceLock<Arc<PresenceEngine>> = OnceLock::new();

fn presence_engine() -> &'static Arc<PresenceEngine> {
    PRESENCE.get_or_init(|| {
        let share_game = crate::stack::get_local_pref_bool("desktop.share_game", true);
        let discord_allowed = crate::stack::get_local_pref_bool("desktop.discord_relay", false);
        Arc::new(PresenceEngine {
            hub: Hub::new(),
            first_party: Mutex::new(None),
            discord: Mutex::new(None),
            share_game: AtomicBool::new(share_game),
            discord_allowed: AtomicBool::new(discord_allowed),
            relay: watch::channel(DiscordRelay::Off).0,
            games_version: Mutex::new(None),
            matcher: Mutex::new(None),
            detected_game: Mutex::new(None),
            rescan: AtomicBool::new(false),
            sync_list_now: AtomicBool::new(false),
            report_dirty: AtomicBool::new(false),
            wake: (Mutex::new(0), std::sync::Condvar::new()),
            runtime: OnceLock::new(),
        })
    })
}

impl PresenceEngine {
    fn notify_worker(&self) {
        if let Ok(mut g) = self.wake.0.lock() {
            *g = g.wrapping_add(1);
            self.wake.1.notify_all();
        }
    }

    fn rt(&self) -> Option<&tokio::runtime::Runtime> {
        self.runtime.get()
    }

    fn switch(
        &self,
        slot: &Mutex<Option<CancellationToken>>,
        on: bool,
        source: Source,
        begin: impl FnOnce(CancellationToken),
    ) {
        let mut running = slot.lock().unwrap_or_else(|e| e.into_inner());
        match (on, running.is_some()) {
            (true, false) => {
                let stop = CancellationToken::new();
                begin(stop.clone());
                *running = Some(stop);
            }
            (false, true) => {
                if let Some(stop) = running.take() {
                    stop.cancel();
                }
                self.hub.remove_source(source);
                if source == Source::Discord {
                    self.hub.remove_source(Source::ArRpc);
                }
            }
            _ => {}
        }
    }

    fn apply(&self) {
        let Some(rt) = self.rt() else {
            return;
        };
        let game_activity = self.share_game.load(Ordering::Relaxed);
        let hub = self.hub.clone();
        self.switch(&self.first_party, game_activity, Source::FirstParty, |stop| {
            rt.spawn(async move {
                if let Some(listener) = run::bind_first_party().await {
                    run::first_party(listener, hub, stop).await;
                }
            });
        });

        let hub = self.hub.clone();
        let relay = self.relay.clone();
        let discord = game_activity && self.discord_allowed.load(Ordering::Relaxed);
        self.switch(&self.discord, discord, Source::Discord, |stop| {
            rt.spawn(run::discord(hub, stop, relay));
        });
    }

    fn install_games(&self, version: String, games: Vec<DetectableGame>) {
        let matcher = Matcher::new(games, Platform::current());
        *self.matcher.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(matcher));
        *self.games_version.lock().unwrap_or_else(|e| e.into_inner()) = Some(version);
        self.rescan.store(true, Ordering::Relaxed);
    }

    fn current_payload(&self) -> (Option<String>, Option<serde_json::Value>, bool) {
        if !self.share_game.load(Ordering::Relaxed) {
            return (None, None, false);
        }
        if let Some(rich) = self.hub.current() {
            let act_val = serde_json::to_value(&rich.activity).ok();
            return (Some(rich.game_id), act_val, true);
        }
        let detected = self
            .detected_game
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        (detected, None, false)
    }
}

pub fn is_share_game_enabled() -> bool {
    presence_engine().share_game.load(Ordering::Relaxed)
}

pub fn set_share_game_enabled(enabled: bool) {
    crate::stack::save_local_pref("desktop.share_game", serde_json::json!(enabled));
    let eng = presence_engine();
    eng.share_game.store(enabled, Ordering::Relaxed);
    if !enabled {
        *eng.detected_game.lock().unwrap_or_else(|e| e.into_inner()) = None;
    } else {
        eng.sync_list_now.store(true, Ordering::Relaxed);
        eng.rescan.store(true, Ordering::Relaxed);
    }
    eng.apply();
    eng.report_dirty.store(true, Ordering::Relaxed);
    eng.notify_worker();
    #[cfg(not(test))]
    std::thread::spawn(move || {
        let _ = crate::stack::set_presence_sharing(enabled);
        if !enabled {
            let _ = crate::stack::report_presence_game(None, None);
        }
    });
}

pub fn is_discord_relay_enabled() -> bool {
    presence_engine().discord_allowed.load(Ordering::Relaxed)
}

pub fn set_discord_relay_enabled(enabled: bool) {
    crate::stack::save_local_pref("desktop.discord_relay", serde_json::json!(enabled));
    let eng = presence_engine();
    eng.discord_allowed.store(enabled, Ordering::Relaxed);
    eng.apply();
}

pub fn discord_relay_status() -> DiscordRelay {
    let eng = presence_engine();
    if !eng.share_game.load(Ordering::Relaxed) || !eng.discord_allowed.load(Ordering::Relaxed) {
        return DiscordRelay::Off;
    }
    *eng.relay.borrow()
}

/// Exact relay status note matching `apps/tawks/src/lib/components/settings/panels/desktop-panel.svelte`.
pub fn discord_relay_note(relay: DiscordRelay) -> &'static str {
    match relay {
        DiscordRelay::Off => "",
        DiscordRelay::Pipe => {
            "Receiving from games now. If Discord is open, it still gets their status."
        }
        DiscordRelay::ArRpc => "Reading games through arRPC.",
        DiscordRelay::Busy => {
            "Discord started before Tawks, so only the game name shows here until Discord closes."
        }
    }
}

pub fn current_detected_game_id() -> Option<String> {
    let eng = presence_engine();
    if !eng.share_game.load(Ordering::Relaxed) {
        return None;
    }
    if let Some(r) = eng.hub.current() {
        return Some(r.game_id);
    }
    eng.detected_game
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn games_list_path() -> PathBuf {
    config_dir().join(GAMES_LIST_FILE)
}

fn load_cached_games_list() -> Option<SavedGamesList> {
    let bytes = std::fs::read(games_list_path()).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_cached_games_list(saved: &SavedGamesList) {
    let path = games_list_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = serde_json::to_vec(saved) {
        let _ = std::fs::write(path, bytes);
    }
}

fn sync_detectable_games_from_server(eng: &PresenceEngine) {
    if !eng.share_game.load(Ordering::Relaxed) || !crate::stack::is_live_api() {
        return;
    }
    let cur_ver = eng
        .games_version
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let Some(val) = crate::stack::fetch_detectable_games(cur_ver.as_deref()) else {
        return;
    };
    let latest_ver = val
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let latest_games = val
        .get("games")
        .and_then(|v| serde_json::from_value::<Vec<DetectableGame>>(v.clone()).ok());
    if let (Some(ver), Some(games)) = (latest_ver, latest_games) {
        if cur_ver.as_deref() != Some(ver.as_str()) {
            let saved = SavedGamesList {
                version: ver.clone(),
                games,
            };
            save_cached_games_list(&saved);
            eng.install_games(saved.version, saved.games);
        }
    }
}

fn running_processes(system: &mut System) -> Vec<Vec<String>> {
    let cmd = if cfg!(target_os = "linux") {
        UpdateKind::OnlyIfNotSet
    } else {
        UpdateKind::Never
    };
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(cmd),
    );
    system
        .processes()
        .values()
        .map(|process| {
            let mut paths = Vec::with_capacity(2);
            if let Some(exe) = process.exe() {
                paths.push(exe.to_string_lossy().into_owned());
            }
            if let Some(first) = process.cmd().first() {
                paths.push(first.to_string_lossy().into_owned());
            }
            if paths.is_empty() {
                paths.push(process.name().to_string_lossy().into_owned());
            }
            paths
        })
        .collect()
}

fn start_presence_workers() {
    let eng = presence_engine().clone();
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("tawks-presence-rt")
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(_) => return,
    };
    let _ = eng.runtime.set(rt);

    if let Some(saved) = load_cached_games_list() {
        eng.install_games(saved.version, saved.games);
    }

    // Subscribe to rich presence changes & offline game results
    if let Some(rt) = eng.rt() {
        let eng_rich = eng.clone();
        let mut shown = eng.hub.subscribe();
        rt.spawn(async move {
            while shown.changed().await.is_ok() {
                let _ = shown.borrow_and_update();
                eng_rich.report_dirty.store(true, Ordering::Relaxed);
                eng_rich.notify_worker();
            }
        });

        let mut results = eng.hub.subscribe_results();
        rt.spawn(async move {
            loop {
                match results.recv().await {
                    Ok(report) => {
                        if let Ok(val) = serde_json::to_value(&report) {
                            tokio::task::spawn_blocking(move || {
                                let _ = crate::stack::report_presence_offline_result(&val);
                            });
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        });
    }

    eng.apply();

    // Background thread: sync account setting, detectable games list, process scanner (20s), and debounced server reporter
    let eng_bg = eng.clone();
    std::thread::Builder::new()
        .name("tawks-game-presence".into())
        .spawn(move || {
            // Sync account-level `presence_sharing` once on startup
            if crate::stack::is_live_api() {
                if let Some((share, chosen)) = crate::stack::fetch_presence_sharing() {
                    if chosen {
                        eng_bg.share_game.store(share, Ordering::Relaxed);
                        crate::stack::save_local_pref(
                            "desktop.share_game",
                            serde_json::json!(share),
                        );
                        eng_bg.apply();
                    }
                }
            }

            sync_detectable_games_from_server(&eng_bg);
            let mut last_list_sync = Instant::now();
            let mut last_scan = Instant::now() - Duration::from_secs(SCAN_EVERY_SECS);
            let mut last_report = Instant::now() - REPORT_EVERY;
            let mut last_sent_key = String::new();
            let mut pending_since: Option<Instant> = None;
            let mut system = System::new();

            loop {
                // 1. Periodic detectable games list refresh
                if eng_bg.sync_list_now.swap(false, Ordering::Relaxed)
                    || last_list_sync.elapsed() >= LIST_CHECK_EVERY
                {
                    sync_detectable_games_from_server(&eng_bg);
                    last_list_sync = Instant::now();
                }

                // 2. Process scan every 20s only while `share_game` is enabled
                if eng_bg.rescan.swap(false, Ordering::Relaxed)
                    || last_scan.elapsed() >= Duration::from_secs(SCAN_EVERY_SECS)
                {
                    last_scan = Instant::now();
                    if eng_bg.share_game.load(Ordering::Relaxed) {
                        let matcher = eng_bg
                            .matcher
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if let Some(m) = matcher.filter(|m| !m.is_empty()) {
                            let cur = eng_bg
                                .detected_game
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .clone();
                            let procs = running_processes(&mut system);
                            let found = m.detect(procs, cur.as_deref()).map(|g| g.id.clone());
                            let mut cur_slot =
                                eng_bg.detected_game.lock().unwrap_or_else(|e| e.into_inner());
                            if *cur_slot != found {
                                *cur_slot = found;
                                eng_bg.report_dirty.store(true, Ordering::Relaxed);
                            }
                        }
                    } else {
                        let mut cur_slot =
                            eng_bg.detected_game.lock().unwrap_or_else(|e| e.into_inner());
                        if cur_slot.is_some() {
                            *cur_slot = None;
                            eng_bg.report_dirty.store(true, Ordering::Relaxed);
                        }
                    }
                }

                // 3. Debounced server reporting (750ms settle) + heartbeats (45s rich / 120s detected)
                if eng_bg.report_dirty.swap(false, Ordering::Relaxed) {
                    pending_since = Some(Instant::now());
                }
                let (gid, act, is_rich) = eng_bg.current_payload();
                let heartbeat_due = if is_rich {
                    last_report.elapsed() >= RICH_REPORT_EVERY
                } else if gid.is_some() {
                    last_report.elapsed() >= REPORT_EVERY
                } else {
                    false
                };
                let settle_due = pending_since.is_some_and(|t| t.elapsed() >= SETTLE_DURATION);

                if settle_due || heartbeat_due {
                    pending_since = None;
                    let key = format!("{gid:?}|{act:?}");
                    if (heartbeat_due || key != last_sent_key) && crate::stack::is_live_api() {
                        last_sent_key = key;
                        last_report = Instant::now();
                        let _ = crate::stack::report_presence_game(gid.as_deref(), act.as_ref());
                    }
                }

                let sleep_for = if let Some(since) = pending_since {
                    SETTLE_DURATION.saturating_sub(since.elapsed()).max(Duration::from_millis(50))
                } else if eng_bg.share_game.load(Ordering::Relaxed) {
                    let until_scan = Duration::from_secs(SCAN_EVERY_SECS)
                        .saturating_sub(last_scan.elapsed());
                    let until_hb = if is_rich {
                        RICH_REPORT_EVERY.saturating_sub(last_report.elapsed())
                    } else if gid.is_some() {
                        REPORT_EVERY.saturating_sub(last_report.elapsed())
                    } else {
                        Duration::from_secs(SCAN_EVERY_SECS)
                    };
                    until_scan.min(until_hb).max(Duration::from_secs(1))
                } else {
                    Duration::from_secs(60)
                };
                if let Ok(guard) = eng_bg.wake.0.lock() {
                    let _ = eng_bg.wake.1.wait_timeout(guard, sleep_for);
                }
            }
        })
        .ok();
}

// ── Global Push-to-Talk & Global Background Call Shortcuts ────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PttBinding {
    Key(Keycode),
    Mouse(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Modifiers {
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub modifiers: Modifiers,
    pub key: Keycode,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CallShortcut {
    Fixed(&'static str),
    User(&'static str),
}

const FIXED_CALL_SHORTCUTS: [(&str, Keycode); 4] = [
    ("answer", Keycode::Y),
    ("decline", Keycode::D),
    ("mute", Keycode::M),
    ("focus", Keycode::F),
];

const USER_CALL_IDS: [&str; 3] = ["mute", "deafen", "goToCall"];

static PTT_BINDING: OnceLock<Mutex<Option<PttBinding>>> = OnceLock::new();
static USER_CALL_SHORTCUTS: OnceLock<Mutex<Vec<(&'static str, Combo)>>> = OnceLock::new();

pub fn parse_ptt_binding(binding: &str) -> Option<PttBinding> {
    if binding == " " {
        return Some(PttBinding::Key(Keycode::Space));
    }
    let lower = binding.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if let Some(n) = lower.strip_prefix("mouse") {
        return n
            .parse()
            .ok()
            .filter(|n| (1..=5).contains(n))
            .map(PttBinding::Mouse);
    }
    let name = match lower.as_str() {
        " " | "space" => "Space".to_string(),
        "control" | "ctrl" => "LControl".to_string(),
        "shift" => "LShift".to_string(),
        "alt" | "option" => "LAlt".to_string(),
        "meta" | "cmd" | "command" => "LMeta".to_string(),
        "capslock" => "CapsLock".to_string(),
        "`" | "backquote" | "grave" => "Grave".to_string(),
        "tab" => "Tab".to_string(),
        "enter" => "Enter".to_string(),
        "backspace" => "Backspace".to_string(),
        "escape" | "esc" => "Escape".to_string(),
        key if key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()) => format!("Key{key}"),
        key if key.len() == 1 => key.to_uppercase(),
        key if key.starts_with('f') && key[1..].parse::<u8>().is_ok() => key.to_uppercase(),
        other => other.to_string(),
    };
    Keycode::from_str(&name).ok().map(PttBinding::Key)
}

pub fn parse_combo(combo: &str) -> Option<Combo> {
    let mut parts: Vec<&str> = combo.split('+').collect();
    let key = parts.pop()?;
    let mut modifiers = Modifiers::default();
    for part in parts {
        match part {
            "Ctrl" => modifiers.ctrl = true,
            "Meta" | "Cmd" => modifiers.meta = true,
            "Alt" => modifiers.alt = true,
            "Shift" => modifiers.shift = true,
            _ => return None,
        }
    }
    let name = match key {
        "Esc" => "Escape".to_string(),
        "[" => "LeftBracket".to_string(),
        "]" => "RightBracket".to_string(),
        "\\" => "BackSlash".to_string(),
        "/" => "Slash".to_string(),
        "," => "Comma".to_string(),
        "." => "Dot".to_string(),
        ";" => "Semicolon".to_string(),
        "'" => "Apostrophe".to_string(),
        "`" => "Grave".to_string(),
        "-" => "Minus".to_string(),
        "=" => "Equal".to_string(),
        key if key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()) => format!("Key{key}"),
        key if key.len() == 1 && key.chars().all(|c| c.is_ascii_uppercase()) => key.to_string(),
        "Up" | "Down" | "Left" | "Right" | "Space" | "Enter" | "Tab" | "Backspace" | "Delete"
        | "Home" | "End" | "PageUp" | "PageDown" | "Insert" => key.to_string(),
        key if key.starts_with('F') && key[1..].parse::<u8>().is_ok() => key.to_string(),
        _ => return None,
    };
    let key = Keycode::from_str(&name).ok()?;
    Some(Combo { modifiers, key })
}

fn held_modifiers(keys: &[Keycode]) -> Modifiers {
    let any = |codes: &[Keycode]| codes.iter().any(|code| keys.contains(code));
    Modifiers {
        ctrl: any(&[Keycode::LControl, Keycode::RControl]),
        meta: any(&[Keycode::LMeta, Keycode::RMeta, Keycode::Command]),
        alt: any(&[
            Keycode::LAlt,
            Keycode::RAlt,
            Keycode::LOption,
            Keycode::ROption,
        ]),
        shift: any(&[Keycode::LShift, Keycode::RShift]),
    }
}

pub fn combo_down(combo: &Combo, keys: &[Keycode]) -> bool {
    held_modifiers(keys) == combo.modifiers
        && (keys.contains(&combo.key)
            || (combo.key == Keycode::Enter && keys.contains(&Keycode::NumpadEnter)))
}

fn fixed_combo(key: Keycode) -> Combo {
    Combo {
        modifiers: Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::default()
        },
        key,
    }
}

pub fn held_call_shortcuts(keys: &[Keycode], user: &[(&'static str, Combo)]) -> Vec<CallShortcut> {
    let fixed = FIXED_CALL_SHORTCUTS
        .into_iter()
        .filter(|(_, key)| {
            let combo = fixed_combo(*key);
            !user.iter().any(|(_, bound)| *bound == combo) && combo_down(&combo, keys)
        })
        .map(|(action, _)| CallShortcut::Fixed(action));
    let user = user
        .iter()
        .filter(|(_, combo)| combo_down(combo, keys))
        .map(|(id, _)| CallShortcut::User(id));
    fixed.chain(user).collect()
}

/// Refreshes global PTT binding and background Calls shortcuts from current voice & shortcuts stores.
pub fn sync_global_bindings() {
    let vs = crate::voice::load_settings();
    let ptt = if vs.capture_mode == "ptt" {
        parse_ptt_binding(&vs.capture_binding)
    } else {
        None
    };
    if let Ok(mut g) = PTT_BINDING.get_or_init(|| Mutex::new(None)).lock() {
        *g = ptt;
    }

    let bg_enabled = crate::shortcuts::background_enabled();
    let user_bindings: Vec<(&'static str, Combo)> = if bg_enabled {
        crate::shortcuts::list_for_group("Calls")
            .into_iter()
            .filter_map(|item| {
                let id = USER_CALL_IDS.into_iter().find(|&k| k == item.def.id)?;
                Some((id, parse_combo(item.combo.as_deref()?)?))
            })
            .collect()
    } else {
        Vec::new()
    };
    if let Ok(mut g) = USER_CALL_SHORTCUTS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        *g = user_bindings;
    }
}

fn start_global_hotkey_watcher() {
    sync_global_bindings();
    std::thread::Builder::new()
        .name("tawks-global-ptt".into())
        .spawn(move || {
            let Some(device) = DeviceState::checked_new() else {
                return;
            };
            let mut was_ptt_down = false;
            let mut shortcuts_down: Vec<CallShortcut> = Vec::new();
            loop {
                let voice = voice_state();
                let binding = PTT_BINDING
                    .get_or_init(|| Mutex::new(None))
                    .lock()
                    .ok()
                    .and_then(|g| *g);

                // Adaptive low-CPU poll:
                // - 20ms ONLY when Push-to-Talk is actually bound or an incoming call is ringing
                // - 120ms when in Voice Activity mode (still snappy for Ctrl+Shift+M mute/deafen hotkeys,
                //   saving ~55 idle wakeups/sec and hundreds of macOS CGEvent syscalls/sec behind games!)
                // - 400ms when completely idle
                let poll_ms = if binding.is_some() || voice.incoming {
                    20
                } else if voice.active {
                    120
                } else {
                    400
                };
                std::thread::sleep(Duration::from_millis(poll_ms));

                let keys = device.get_keys();
                let user_sc = USER_CALL_SHORTCUTS
                    .get_or_init(|| Mutex::new(Vec::new()))
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let shortcuts = held_call_shortcuts(&keys, &user_sc);
                let focused = forma_core::is_window_focused();

                for sc in shortcuts.iter().filter(|s| !shortcuts_down.contains(s)) {
                    match *sc {
                        CallShortcut::Fixed("answer") if voice.incoming => {
                            dispatch_call_action(DesktopCallAction::Answer);
                        }
                        CallShortcut::Fixed("decline") if voice.incoming => {
                            dispatch_call_action(DesktopCallAction::Decline);
                        }
                        CallShortcut::Fixed("mute") if voice.active => {
                            dispatch_call_action(DesktopCallAction::ToggleMute);
                        }
                        CallShortcut::Fixed("focus") => {
                            dispatch_call_action(DesktopCallAction::Focus);
                        }
                        CallShortcut::User(id) if voice.active && !focused => match id {
                            "mute" => dispatch_call_action(DesktopCallAction::ToggleMute),
                            "deafen" => dispatch_call_action(DesktopCallAction::ToggleDeafen),
                            "goToCall" => dispatch_call_action(DesktopCallAction::GoToCall),
                            _ => {}
                        },
                        _ => {}
                    }
                }
                shortcuts_down = shortcuts;

                let ptt_down = match binding {
                    Some(PttBinding::Key(key)) => keys.contains(&key),
                    Some(PttBinding::Mouse(button)) => device
                        .get_mouse()
                        .button_pressed
                        .get(button)
                        .copied()
                        .unwrap_or(false),
                    None => false,
                };
                if ptt_down != was_ptt_down {
                    was_ptt_down = ptt_down;
                    let vs = crate::voice::load_settings();
                    if ptt_down || vs.ptt_release_delay_ms <= 1.0 {
                        crate::voice::set_ptt_held(ptt_down);
                    } else {
                        let delay_ms = vs.ptt_release_delay_ms.clamp(0.0, 1000.0) as u64;
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(delay_ms));
                            // Only release if user hasn't pressed again during release delay
                            let still_bound = PTT_BINDING
                                .get_or_init(|| Mutex::new(None))
                                .lock()
                                .ok()
                                .and_then(|g| *g);
                            if still_bound.is_none() || !crate::voice::is_ptt_held() {
                                return;
                            }
                            crate::voice::set_ptt_held(false);
                        });
                    }
                    if vs.ptt_sounds && voice.active {
                        crate::sounds::play_ptt_sound(ptt_down);
                    }
                }
            }
        })
        .ok();
}

// ── Startup Entrypoint ────────────────────────────────────────────────────────

/// Configures window close-to-tray & autostart-hidden flags before `forma_render::run` creates the window.
pub fn configure_window_startup() {
    let close_to_tray = is_close_to_tray_enabled();
    forma_core::set_close_to_tray(close_to_tray);
    let launched_by_login = std::env::args().any(|a| a == AUTOSTART_ARG);
    if launched_by_login && close_to_tray {
        forma_core::set_start_hidden(true);
    }
}

/// Starts all native desktop background services (Rich Presence + Discord IPC relay,
/// PC Game Detection, Global Push-to-Talk & Call Shortcuts). Safe to call multiple times.
pub fn start() {
    #[cfg(test)]
    return;

    #[cfg(not(test))]
    {
        if std::env::var_os("FORMA_PARITY_PORT").is_some()
            || std::env::var_os("FORMA_SCREENSHOT").is_some()
            || std::env::var_os("TAWKS_SMOKE").is_some()
        {
            return;
        }
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        start_presence_workers();
        start_global_hotkey_watcher();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ptt_binding_parses_keys_and_mouse_buttons() {
        assert_eq!(parse_ptt_binding(" "), Some(PttBinding::Key(Keycode::Space)));
        assert_eq!(parse_ptt_binding("Space"), Some(PttBinding::Key(Keycode::Space)));
        assert_eq!(parse_ptt_binding("`"), Some(PttBinding::Key(Keycode::Grave)));
        assert_eq!(parse_ptt_binding("capslock"), Some(PttBinding::Key(Keycode::CapsLock)));
        assert_eq!(parse_ptt_binding("v"), Some(PttBinding::Key(Keycode::V)));
        assert_eq!(parse_ptt_binding("mouse4"), Some(PttBinding::Mouse(4)));
        assert_eq!(parse_ptt_binding("mouse9"), None);
        assert_eq!(parse_ptt_binding(""), None);
    }

    #[test]
    fn global_call_shortcuts_and_user_override_precedence() {
        let fixed_only = held_call_shortcuts(&[Keycode::LControl, Keycode::RAlt, Keycode::M], &[]);
        assert_eq!(fixed_only, vec![CallShortcut::Fixed("mute")]);

        let user = vec![("mute", parse_combo("Ctrl+Alt+M").unwrap())];
        let overridden =
            held_call_shortcuts(&[Keycode::LControl, Keycode::LAlt, Keycode::M], &user);
        assert_eq!(overridden, vec![CallShortcut::User("mute")]);

        let focus = held_call_shortcuts(&[Keycode::RControl, Keycode::LOption, Keycode::F], &user);
        assert_eq!(focus, vec![CallShortcut::Fixed("focus")]);
    }

    #[test]
    fn discord_relay_notes_match_tauri_copy() {
        assert_eq!(discord_relay_note(DiscordRelay::Off), "");
        assert!(discord_relay_note(DiscordRelay::Pipe).contains("Receiving from games now"));
        assert!(discord_relay_note(DiscordRelay::ArRpc).contains("arRPC"));
        assert!(discord_relay_note(DiscordRelay::Busy).contains("Discord started before Tawks"));
    }

    #[test]
    fn strip_json_nulls_matches_tauri_activity_input() {
        let raw = serde_json::json!({
            "details": "Ranked 2v2",
            "state": null,
            "nested": { "a": 1, "b": null }
        });
        let cleaned = crate::stack::strip_json_nulls(&raw);
        assert_eq!(
            cleaned,
            serde_json::json!({
                "details": "Ranked 2v2",
                "nested": { "a": 1 }
            })
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_launch_agent_plist_includes_autostart_flag() {
        let plist = build_macos_launch_agent_plist("/Applications/Tawks.app/Contents/MacOS/forma-tawks-preview");
        assert!(plist.contains("app.tawks.forma"));
        assert!(plist.contains("--autostart"));
        assert!(plist.contains("<true/>"));
    }
}
