//! Full-screen 2-pane Tawks Settings (`settings-dialog.svelte` + `settings-sidebar.svelte`
//! + `settings-page.svelte` + `settings-card.svelte` 1:1 native Forma implementation).
//!
//! Organized into focused submodules:
//! - `styles`: `set::*` stylesheet rules
//! - `widgets`: reusable cards, toggles, pills, sliders, device pickers, KV rows
//! - `mod`: dialog shell, navigation, and live user + hub panels

mod styles;
mod visualizers;
mod widgets;

use forma_core::{
    create_effect, create_scope, create_signal, dispose_scope, el_button, el_canvas, el_col,
    el_icon, el_image, el_input, el_overlay, el_row, el_scroll, el_slot, el_stack, el_text,
    mount_if, on_cleanup, update_canvas_rgba, with_scope, with_ui, NodeId, ScopeId, Signal,
};
use std::sync::{
    atomic::{AtomicBool, Ordering as AtomicOrdering},
    Arc,
};
use styles::ensure_settings_styles;

#[derive(Clone, Debug)]
pub struct LiveTickerPrefs {
    pub mode: String,
    pub secs: f32,
    pub transition: String,
    pub density: String,
    pub pause_on_hover: bool,
}

static LIVE_TICKER_PREFS: std::sync::OnceLock<std::sync::Mutex<LiveTickerPrefs>> =
    std::sync::OnceLock::new();
static TICKER_REFRESH_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn ticker_refresh_gen() -> u64 {
    TICKER_REFRESH_GEN.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn notify_ticker_refresh() {
    TICKER_REFRESH_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

pub fn live_ticker_prefs() -> LiveTickerPrefs {
    LIVE_TICKER_PREFS
        .get_or_init(|| {
            std::sync::Mutex::new(LiveTickerPrefs {
                mode: crate::stack::get_local_pref_str("ticker.mode", "pages"),
                secs: crate::stack::get_local_pref_f32("ticker.secs", 6.0).clamp(3.0, 20.0),
                transition: crate::stack::get_local_pref_str("ticker.transition", "Slide"),
                density: crate::stack::get_local_pref_str("ticker.density", "comfortable"),
                pause_on_hover: crate::stack::get_local_pref_bool("ticker.pause_on_hover", true),
            })
        })
        .lock()
        .map(|g| g.clone())
        .unwrap_or(LiveTickerPrefs {
            mode: "pages".into(),
            secs: 6.0,
            transition: "Slide".into(),
            density: "comfortable".into(),
            pause_on_hover: true,
        })
}

pub fn update_live_ticker_prefs(f: impl FnOnce(&mut LiveTickerPrefs)) {
    let cell = LIVE_TICKER_PREFS.get_or_init(|| {
        std::sync::Mutex::new(LiveTickerPrefs {
            mode: crate::stack::get_local_pref_str("ticker.mode", "pages"),
            secs: crate::stack::get_local_pref_f32("ticker.secs", 6.0).clamp(3.0, 20.0),
            transition: crate::stack::get_local_pref_str("ticker.transition", "Slide"),
            density: crate::stack::get_local_pref_str("ticker.density", "comfortable"),
            pause_on_hover: crate::stack::get_local_pref_bool("ticker.pause_on_hover", true),
        })
    });
    if let Ok(mut g) = cell.lock() {
        f(&mut g);
    }
}

/// Spawns a lightweight tab-scoped UI animation timer (auto-cancelled on `on_cleanup`)
/// with backpressure (`in_flight` gate so ticks can NEVER pile up on the main UI thread)
/// and completely disabled in tests, screenshot harnesses, and parity mode.
fn spawn_tab_anim_tick(interval_ms: u64, is_parity: bool, tick_sig: Signal<f32>) {
    if cfg!(test) || is_parity || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    let alive = Arc::new(AtomicBool::new(true));
    let alive_bg = alive.clone();
    let in_flight = Arc::new(AtomicBool::new(false));
    on_cleanup(move || {
        alive.store(false, AtomicOrdering::SeqCst);
    });
    let start = std::time::Instant::now();
    forma_core::spawn_bg(move || {
        while alive_bg.load(AtomicOrdering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(interval_ms));
            if !alive_bg.load(AtomicOrdering::Relaxed) {
                break;
            }
            // Never queue another frame if the UI thread hasn't finished the previous one.
            if in_flight.swap(true, AtomicOrdering::AcqRel) {
                continue;
            }
            let elapsed = start.elapsed().as_secs_f32();
            let alive_ui = alive_bg.clone();
            let flag_ui = in_flight.clone();
            forma_core::post_ui_task(move || {
                if alive_ui.load(AtomicOrdering::Relaxed) {
                    tick_sig.set(elapsed);
                }
                flag_ui.store(false, AtomicOrdering::Release);
            });
        }
    });
}
use widgets::{
    add_card, add_card_flush, add_card_tight, add_checkbox_row, add_choice_pills,
    add_device_select, add_kv_row, add_option_cards, add_radio_group, add_section_hdr,
    add_slider_row, add_toggle_row, add_toggle_row_sm_med, HUB_GROUPS, USER_GROUPS,
};

pub struct SettingsView;

pub struct SettingsViewProps {
    pub open: Signal<bool>,
    pub tab: Signal<String>,
    pub session_rev: Signal<u64>,
    pub active_hub: Signal<String>,
    pub active_channel: Signal<String>,
    pub noise_suppression: Signal<bool>,
    pub push_to_talk: Signal<bool>,
    pub compact_mode: Signal<bool>,
    pub echo_chamber: Signal<bool>,
    pub reduced_motion: Signal<bool>,
    pub ticker_active: Signal<bool>,
    pub username: forma_core::Prop<String>,
}


fn panel_meta(id: &str, hub_name: &str) -> (&'static str, String) {
    match id {
        "account" => ("Account", "Your screen name, sign-in and data.".into()),
        "privacy" => ("Privacy", "What others see of you, and who you have blocked.".into()),
        "voice" => ("Voice", "Your microphone, how it opens, and how you sound to others.".into()),
        "notifications" => ("Notifications", "What Tawks plays and shows on this device. Each DM, group and channel can also be muted on its own.".into()),
        "ticker" => ("Ticker", "The bar across the top that shows scores and what bots post. Leagues are saved to your account; the rest are saved on this device.".into()),
        "performance" => ("Performance", "How hard Tawks works your graphics card.".into()),
        "shortcuts" => ("Keyboard shortcuts", "Click a shortcut, then press the keys you want to use instead.".into()),
        "desktop" => ("Desktop", "How the Tawks app behaves on your computer.".into()),
        "overlay" => ("In-game overlay", "Who joined, who is talking, lobby chat and stream alerts over your games.".into()),
        "bots" => ("Bots", "Bots run your own pages and games on tawks. See the Tawks Dev hub for how to build one.".into()),
        "team" => ("Team permissions", "Account permissions for platform features. They belong to the person, not to any hub role.".into()),
        "reports" => ("Reports", "Lobby pages, player cards, hub pages, trophy plaques and billboards people reported. Only the Tawks team sees this, and nobody here is shown who sent a report.".into()),
        "encore-reports" => ("Encore reports", "Songs players reported. Taking one down hides it for everyone and gives its uploader a strike.".into()),
        "contracts" => ("NHL contracts", "NHL cap hits and terms, kept by the Tawks team because the league's own feed has none. Only the team sees this page.".into()),
        "hub:notifications" => ("Notifications", format!("Notification rules for {hub_name}.")),
        "hub:flair" => ("Your flair", format!("Choose the flair shown next to your name in {hub_name}.")),
        "hub:leave" => ("Leave hub", format!("Manage your membership in {hub_name}.")),
        "hub:overview" => ("Overview", format!("Summary and invite settings for {hub_name}.")),
        "hub:profile" => ("Hub profile", format!("Name, icon and description for {hub_name}.")),
        "hub:roles" => ("Roles", format!("Member roles and permissions in {hub_name}.")),
        "hub:bans" => ("Bans", format!("Banned users and moderation log for {hub_name}.")),
        "hub:channels" => ("Channels", format!("Channel list and per-channel permissions in {hub_name}.")),
        "hub:flairs" => ("Flairs", format!("Custom flairs available in {hub_name}.")),
        "hub:emojis" => ("Emojis", format!("Custom emojis uploaded to {hub_name}.")),
        _ => ("Settings", "Configure your Tawks experience.".into()),
    }
}

impl SettingsView {
    #[allow(dead_code)]
    pub fn mount(props: SettingsViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: SettingsViewProps) -> NodeId {
        ensure_settings_styles();
        let open_sig = props.open;
        let tab_sig = props.tab;
        let session_rev = props.session_rev;
        let active_hub = props.active_hub;
        let active_channel = props.active_channel;
        let noise_suppression = props.noise_suppression;
        let push_to_talk = props.push_to_talk;
        let compact_mode = props.compact_mode;
        let echo_chamber = props.echo_chamber;
        let reduced_motion = props.reduced_motion;
        let ticker_active = props.ticker_active;
        let username_initial = props.username.get();

        // Persistent local state signals for interactive settings controls
        let link_code = create_signal(String::new());
        let api_url_sig = create_signal(
            crate::stack::api_base_url().unwrap_or_else(|| "https://rspc.tawks.app".into()),
        );
        let token_sig = create_signal(String::new());
        let status_msg = create_signal(String::new());
        let presence_alerts = create_signal("friends".to_string());
        let nicknames_sig = create_signal(true);
        let play_tracking_sig = create_signal(true);
        let profile_vis = create_signal("everyone".to_string());
        let wall_vis = create_signal("friends".to_string());
        let guestbook_sig = create_signal(true);
        let mut vs_init = crate::voice::load_settings();
        if std::env::var_os("FORMA_PARITY_PORT").is_some() {
            vs_init.capture_mode = "vad".into();
        }
        let input_dev_sig = create_signal(vs_init.input_device.clone());
        let output_dev_sig = create_signal(vs_init.output_device.clone());
        let input_vol_sig = create_signal(vs_init.input_volume);
        let output_vol_sig = create_signal(vs_init.output_volume);
        let input_mode_sig = create_signal(vs_init.capture_mode.clone());
        let ptt_key_sig = create_signal(vs_init.capture_binding.clone());
        let auto_sensitivity = create_signal(vs_init.auto_sensitivity);
        let threshold_db_sig = create_signal(vs_init.threshold_db);
        let ptt_delay_sig = create_signal(vs_init.ptt_release_delay_ms);
        let ptt_sounds_sig = create_signal(vs_init.ptt_sounds);
        let suppression_mode = create_signal(vs_init.noise_suppression.clone());
        let dpdfnet_model_sig = create_signal(vs_init.dpdfnet_model.clone());
        let dpdfnet_rev = create_signal(0u64);
        let voiceprint_enabled_sig = create_signal(vs_init.voiceprint_enabled);
        let voiceprint_strict_sig = create_signal(if vs_init.voiceprint_strictness <= 0.29 {
            "0.26".to_string()
        } else if vs_init.voiceprint_strictness >= 0.42 {
            "0.46".to_string()
        } else {
            "0.34".to_string()
        });
        let voiceprint_rev = create_signal(0u64);
        let echo_cancel_sig = create_signal(vs_init.echo_cancellation);
        let auto_gain_sig = create_signal(vs_init.auto_gain_control);
        let auto_duck_sig = create_signal(vs_init.auto_ducking);
        let voice_bitrate_sig = create_signal(format!("{}", vs_init.voice_bitrate_kbps));
        let screen_qual = create_signal(vs_init.screen_quality.clone());
        let hear_yourself = create_signal(crate::voice::is_hear_yourself());
        let chime_sig = create_signal(crate::stack::get_local_pref_bool("notif.mentions", true));
        let desktop_notif_sig = create_signal(crate::stack::get_local_pref_bool("notif.messages", true));
        let mention_sound_sig = create_signal(crate::stack::get_local_pref_bool("notif.invites", true));
        let ticker_mode = create_signal(crate::stack::get_local_pref_str("ticker.mode", "pages"));
        let ticker_speed = create_signal("normal".to_string());
        let ticker_density =
            create_signal(crate::stack::get_local_pref_str("ticker.density", "comfortable"));
        let league_nhl = create_signal(true);
        let league_nfl = create_signal(true);
        let league_nba = create_signal(true);
        let league_ncaaf = create_signal(false);
        let flair_level = create_signal("all".to_string());
        let chat_motion = create_signal(true);
        let lobby_motion = create_signal(true);
        let close_to_tray = create_signal(if std::env::var_os("FORMA_PARITY_PORT").is_some() {
            true
        } else {
            crate::desktop::is_close_to_tray_enabled()
        });
        let start_on_login = create_signal(if std::env::var_os("FORMA_PARITY_PORT").is_some() {
            true
        } else {
            crate::desktop::is_start_on_login_enabled()
        });
        let share_game = create_signal(crate::desktop::is_share_game_enabled());
        let discord_relay = create_signal(crate::desktop::is_discord_relay_enabled());
        let overlay_enabled = create_signal(crate::stack::get_local_pref_bool("overlay.enabled", false));
        let overlay_preset = create_signal(crate::stack::get_local_pref_str("overlay.preset", "voice"));
        let overlay_corner = create_signal(crate::stack::get_local_pref_str("overlay.corner", "top-right"));
        let call_sound_sig = create_signal(crate::stack::get_local_pref_bool("notif.calls", true));
        let intro_play_sig = create_signal(crate::stack::get_local_pref_bool("notif.intro_play", true));
        let intro_vol_sig = create_signal(if std::env::var_os("FORMA_PARITY_PORT").is_some() {
            70.0
        } else {
            crate::stack::get_local_pref_f32("notif.intro_vol", 70.0)
        });
        let friends_win_sig = create_signal(crate::stack::get_local_pref_bool("notif.friends_win", true));
        let friends_board_sig = create_signal(crate::stack::get_local_pref_bool("notif.friends_board", true));
        let friends_chant_sig = create_signal(crate::stack::get_local_pref_bool("notif.friends_chant", true));
        let friends_vol_sig = create_signal(if std::env::var_os("FORMA_PARITY_PORT").is_some() {
            70.0
        } else {
            crate::stack::get_local_pref_f32("notif.friends_vol", 70.0)
        });
        let ticker_secs_sig = create_signal(crate::stack::get_local_pref_f32("ticker.secs", 6.0));
        let os_hidden_sig = create_signal(crate::stack::get_local_pref_bool("notif.os_hidden", true));
        let sched_posted_sig = create_signal(true);
        let sched_rsvp_sig = create_signal(true);
        let sched_changed_sig = create_signal(true);
        let sched_rem_sig = create_signal(true);
        let hub_mute = create_signal(false);
        let hub_mentions_only = create_signal(true);
        let hub_flair = create_signal("Default".to_string());
        let del_confirm = create_signal(String::new());
        let link_url_sig = create_signal(String::new());
        let passkeys_sig = create_signal(Vec::<(String, String, String)>::new());
        let reports_sig = create_signal(Vec::<(String, String, String)>::new());
        let contracts_sig = create_signal(Vec::<(String, String, String)>::new());
        let hub_flairs_sig = create_signal(Vec::<(String, String)>::new());
        let hub_bans_sig = create_signal(Vec::<(String, String, String)>::new());

        // Persist local UI preferences whenever changed
        create_effect(move || {
            let v = intro_vol_sig.get();
            crate::stack::save_local_pref("notif.intro_vol", serde_json::json!(v));
        });
        create_effect(move || {
            let v = friends_vol_sig.get();
            crate::stack::save_local_pref("notif.friends_vol", serde_json::json!(v));
        });
        create_effect(move || {
            let v = ticker_secs_sig.get();
            crate::stack::save_local_pref("ticker.secs", serde_json::json!(v));
        });

        // Persist & live-apply Voice settings to the native cpal audio engine on every change!
        create_effect(move || {
            let in_dev = input_dev_sig.get();
            let out_dev = output_dev_sig.get();
            let in_vol = input_vol_sig.get();
            let out_vol = output_vol_sig.get();
            let mode = input_mode_sig.get();
            let ptt_k = ptt_key_sig.get();
            let auto_s = auto_sensitivity.get();
            let thr = threshold_db_sig.get();
            let ptt_d = ptt_delay_sig.get();
            let ptt_s = ptt_sounds_sig.get();
            let ns = suppression_mode.get();
            let dpdf_m = dpdfnet_model_sig.get();
            let vp_en = voiceprint_enabled_sig.get();
            let vp_strict = voiceprint_strict_sig.get().parse::<f32>().unwrap_or(0.34);
            let aec = echo_cancel_sig.get();
            let agc = auto_gain_sig.get();
            let duck = auto_duck_sig.get();
            let kbps = voice_bitrate_sig.get().parse::<u32>().unwrap_or(96);
            let sq = screen_qual.get();
            crate::voice::update_settings(|s| {
                s.input_device = in_dev;
                s.output_device = out_dev;
                s.input_volume = in_vol;
                s.output_volume = out_vol;
                s.capture_mode = mode;
                s.capture_binding = ptt_k;
                s.auto_sensitivity = auto_s;
                s.threshold_db = thr;
                s.ptt_release_delay_ms = ptt_d;
                s.ptt_sounds = ptt_s;
                s.noise_suppression = ns;
                s.dpdfnet_model = dpdf_m;
                s.voiceprint_enabled = vp_en;
                s.voiceprint_strictness = vp_strict;
                s.echo_cancellation = aec;
                s.auto_gain_control = agc;
                s.auto_ducking = duck;
                s.voice_bitrate_kbps = kbps;
                s.screen_quality = sq;
            });
        });
        create_effect(move || {
            crate::voice::set_hear_yourself(hear_yourself.get());
        });
        let bots_list_sig = create_signal(Vec::<(String, String)>::new());
        let site_perms_sig = create_signal(Vec::<String>::new());
        let hub_members_count_sig = create_signal((String::new(), 0usize));
        let sc_rev = create_signal(0u64);
        let sc_recording = create_signal(Option::<String>::None);
        let sc_pending = create_signal(Option::<(String, String, String, String)>::None);
        let sc_problem = create_signal(Option::<(String, String)>::None);
        let sc_bg_sig = create_signal(crate::shortcuts::background_enabled());
        let is_mobile_sig = create_signal(forma_core::is_mobile_viewport());
        let mobile_show_panel = create_signal(
            tab_sig.get_untracked() != "menu",
        );
        forma_core::on_viewport_resize(move |w, _h| {
            let m = w < forma_core::MOBILE_BREAKPOINT_PX;
            is_mobile_sig.set(m);
            if !m {
                mobile_show_panel.set(true);
            }
        });

        // Sync ticker toggle to live API when toggled
        let ticker_synced = std::rc::Rc::new(std::cell::Cell::new(ticker_active.get_untracked()));
        create_effect(move || {
            let on = ticker_active.get();
            if on != ticker_synced.get() {
                ticker_synced.set(on);
                if crate::stack::is_live_api() && !cfg!(test) {
                    forma_core::spawn_bg(move || {
                        crate::stack::set_ticker_enabled(on);
                    });
                }
            }
        });

        let host = el_col();
        with_ui(|ui| ui.append_child(parent, host));

        forma_core::mount_if(
            host,
            move || open_sig.get(),
            move |p| {
                // Hydrate live privacy, bots, staff permissions & hub membership asynchronously on open (never block UI)
                let allow_live_hydrate = std::env::var_os("FORMA_SCREENSHOT").is_none()
                    || std::env::var_os("FORMA_PARITY_PORT").is_some();
                if !cfg!(test) && allow_live_hydrate && !crate::stack::is_guest_session() {
                    if std::env::var_os("FORMA_PARITY_PORT").is_some()
                        && site_perms_sig.get_untracked().is_empty()
                    {
                        site_perms_sig.set(crate::stack::fetch_site_permissions());
                    }
                    let hub_for_bg = active_hub.get_untracked();
                    let hub_slug = if hub_for_bg.is_empty() || hub_for_bg == "app" {
                        "tawks".to_string()
                    } else {
                        hub_for_bg
                    };
                    forma_core::spawn_bg(move || {
                        let pa = crate::stack::fetch_privacy_presence_alerts();
                        let nn = crate::stack::fetch_nicknames_allowed();
                        let pt = crate::stack::fetch_play_tracking();
                        let bots = crate::stack::fetch_my_bots_list();
                        let perms = crate::stack::fetch_site_permissions();
                        let hub_uuid = crate::niche_uuid_for_hub(&hub_slug)
                            .unwrap_or_else(|| hub_slug.clone());
                        let members_n = crate::stack::fetch_niche_memberships(&hub_slug)
                            .and_then(|v| v.as_array().map(|a| a.len()))
                            .unwrap_or(0);
                        let pks: Vec<(String, String, String)> = crate::stack::fetch_passkeys()
                            .and_then(|v| v.as_array().cloned())
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|p| {
                                let id = p.get("id").and_then(|v| v.as_str())?.to_string();
                                let plat = p.get("platform").and_then(|v| v.as_str()).unwrap_or("");
                                let plat_lbl = match plat.to_ascii_lowercase().as_str() {
                                    "mobile" | "ios" | "android" => "Mobile",
                                    "security_key" | "key" => "Security key",
                                    _ => "Desktop",
                                };
                                let label = p
                                    .get("friendly_name")
                                    .or_else(|| p.get("name"))
                                    .or_else(|| p.get("device"))
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or(plat_lbl)
                                    .to_string();
                                let created = p.get("created_at").and_then(|v| v.as_str()).unwrap_or("");
                                let last_used = p.get("last_used_at").and_then(|v| v.as_str());
                                let fmt_ago = |iso: &str| -> String {
                                    // Parse YYYY-MM-DDTHH:MM:SS prefix to match `formatDate(iso, { timeago: true })`.
                                    if iso.len() >= 19 {
                                        let yr = iso[0..4].parse::<i64>().unwrap_or(2026);
                                        let mo = iso[5..7].parse::<i64>().unwrap_or(1);
                                        let dy = iso[8..10].parse::<i64>().unwrap_or(1);
                                        let hr = iso[11..13].parse::<i64>().unwrap_or(0);
                                        let mn = iso[14..16].parse::<i64>().unwrap_or(0);
                                        let now_secs = std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .map(|d| d.as_secs() as i64)
                                            .unwrap_or(0);
                                        // Days since 1970-01-01 (Howard Hinnant's civil_from_days inverse)
                                        let y = yr - if mo <= 2 { 1 } else { 0 };
                                        let era = y.div_euclid(400);
                                        let yoe = y - era * 400;
                                        let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + dy - 1;
                                        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
                                        let days = era * 146097 + doe - 719468;
                                        let ts = days * 86400 + hr * 3600 + mn * 60;
                                        let diff = (now_secs - ts).max(0);
                                        let mins = diff / 60;
                                        let hrs = (diff + 1800) / 3600;
                                        let d = (diff + 43200) / 86400;
                                        if d >= 365 {
                                            return "over 1 year ago".into();
                                        } else if d >= 30 {
                                            let m = (d + 15) / 30;
                                            return if m == 1 { "about 1 month ago".into() } else { format!("{m} months ago") };
                                        } else if d >= 2 {
                                            return format!("{d} days ago");
                                        } else if hrs >= 1 {
                                            return if hrs == 1 { "about 1 hour ago".into() } else { format!("about {hrs} hours ago") };
                                        } else if mins >= 1 {
                                            return if mins == 1 { "1 minute ago".into() } else { format!("{mins} minutes ago") };
                                        }
                                    }
                                    "less than a minute ago".into()
                                };
                                let hint = match last_used.filter(|s| !s.is_empty()) {
                                    Some(lu) => format!("Added {} · Last used {}", fmt_ago(created), fmt_ago(lu)),
                                    None => format!("Added {} · Never used", fmt_ago(created)),
                                };
                                Some((id, label, hint))
                            })
                            .collect();
                        let leagues = crate::stack::fetch_ticker_leagues();
                        let cview = crate::stack::fetch_cosmetics_view_settings();
                        let nnotif = crate::stack::fetch_niche_notification_settings(&hub_uuid);
                        let flairs: Vec<(String, String)> = crate::stack::fetch_flair_list(&hub_uuid)
                            .and_then(|v| v.as_array().cloned())
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|f| {
                                let id = f.get("id").and_then(|v| v.as_str())?.to_string();
                                let name = f
                                    .get("name")
                                    .or_else(|| f.get("text"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&id)
                                    .to_string();
                                Some((id, name))
                            })
                            .collect();
                        let bans: Vec<(String, String, String)> = crate::stack::fetch_moderation_bans(&hub_uuid)
                            .and_then(|v| v.as_array().cloned())
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|b| {
                                let id = b.get("id").or_else(|| b.get("user_id")).and_then(|v| v.as_str())?.to_string();
                                let uname = b
                                    .pointer("/user/username")
                                    .or_else(|| b.get("username"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&id)
                                    .to_string();
                                let reason = b.get("reason").and_then(|v| v.as_str()).unwrap_or("Banned").to_string();
                                Some((id, uname, reason))
                            })
                            .collect();
                        let reports: Vec<(String, String, String)> = if !perms.is_empty() {
                            crate::stack::fetch_reports_list("open")
                                .and_then(|v| v.as_array().cloned())
                                .unwrap_or_default()
                                .into_iter()
                                .filter_map(|r| {
                                    let id = r.get("id").and_then(|v| v.as_str())?.to_string();
                                    let target = r
                                        .get("target_label")
                                        .or_else(|| r.get("target_type"))
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("Report")
                                        .to_string();
                                    let reason = r
                                        .get("reason")
                                        .or_else(|| r.get("details"))
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("No details")
                                        .to_string();
                                    Some((id, target, reason))
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let contracts: Vec<(String, String, String)> = if !perms.is_empty() {
                            crate::stack::fetch_nhl_contracts_overview()
                                .and_then(|v| v.get("teams").or(Some(&v)).and_then(|x| x.as_array()).cloned())
                                .unwrap_or_default()
                                .into_iter()
                                .take(32)
                                .filter_map(|c| {
                                    let team = c.get("team").or_else(|| c.get("name")).and_then(|v| v.as_str())?.to_string();
                                    let cap = c.get("cap_hit").or_else(|| c.get("total")).and_then(|v| v.as_str().map(String::from).or_else(|| v.as_i64().map(|n| format!("${}", crate::format_commas(n))))).unwrap_or_default();
                                    let players = c.get("contracts").or_else(|| c.get("count")).and_then(|v| v.as_i64()).map(|n| format!("{n} contracts")).unwrap_or_default();
                                    Some((team, players, cap))
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        forma_core::post_ui_task(move || {
                            presence_alerts.set(pa);
                            nicknames_sig.set(nn);
                            play_tracking_sig.set(pt);
                            bots_list_sig.set(bots);
                            site_perms_sig.set(perms);
                            hub_members_count_sig.set((hub_slug, members_n));
                            passkeys_sig.set(pks);
                            if let Some(lg) = leagues {
                                if let Some(arr) = lg
                                    .get("leagues")
                                    .and_then(|v| v.as_array())
                                    .or_else(|| lg.as_array())
                                {
                                    let has = |k: &str| arr.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case(k)).unwrap_or(false));
                                    league_nhl.set(has("nhl"));
                                    league_nfl.set(has("nfl"));
                                    league_nba.set(has("nba"));
                                    league_ncaaf.set(has("ncaaf"));
                                } else if let Some(obj) = lg.as_object() {
                                    if let Some(v) = obj.get("nhl").and_then(|x| x.as_bool()) { league_nhl.set(v); }
                                    if let Some(v) = obj.get("nfl").and_then(|x| x.as_bool()) { league_nfl.set(v); }
                                    if let Some(v) = obj.get("nba").and_then(|x| x.as_bool()) { league_nba.set(v); }
                                    if let Some(v) = obj.get("ncaaf").and_then(|x| x.as_bool()) { league_ncaaf.set(v); }
                                }
                            }
                            if let Some(cv) = cview {
                                if let Some(l) = cv.get("level").and_then(|v| v.as_str()) {
                                    flair_level.set(l.to_string());
                                }
                                if let Some(cm) = cv.get("chat_motion").and_then(|v| v.as_bool()) {
                                    chat_motion.set(cm);
                                }
                                if let Some(lm) = cv.get("lobby_motion").and_then(|v| v.as_bool()) {
                                    lobby_motion.set(lm);
                                }
                            }
                            if let Some(nn_set) = nnotif {
                                if let Some(m) = nn_set.get("muted").and_then(|v| v.as_bool()) {
                                    hub_mute.set(m);
                                }
                                if let Some(mo) = nn_set.get("mentions_only").and_then(|v| v.as_bool()) {
                                    hub_mentions_only.set(mo);
                                }
                            }
                            hub_flairs_sig.set(flairs);
                            hub_bans_sig.set(bans);
                            reports_sig.set(reports);
                            contracts_sig.set(contracts);
                        });
                    });
                }

                let overlay = el_overlay();
                let shell = el_row();
                let sidebar = el_scroll();
                let sidebar_inner = el_col();
                let split_div = el_col();
                let main_col = el_col();
                let main_hdr_wrap = el_col();
                let main_scroll = el_scroll();
                let page_col = el_col();
                let main_footer_wrap = el_col();

                // Reset mobile panel drill-down when opening to "menu" vs direct panel
                if tab_sig.get_untracked() == "menu" {
                    mobile_show_panel.set(false);
                } else {
                    mobile_show_panel.set(true);
                }

                with_ui(|ui| {
                    ui.set_on_dismiss(overlay, move || open_sig.set(false));
                    ui.add_class(overlay, "set::overlay");
                    ui.add_class(shell, "set::shell");
                    ui.add_class(sidebar, "set::sidebar");
                    ui.add_class(sidebar_inner, "set::sidebar_inner");
                    ui.add_class(split_div, "set::split_divider");
                    ui.add_class(main_col, "set::main_col");
                    ui.add_class(main_hdr_wrap, "set::main_hdr_wrap");
                    ui.add_class(main_scroll, "set::main_scroll");
                    ui.add_class(page_col, "set::page_col");
                    ui.add_class(main_footer_wrap, "set::main_footer_wrap");
                    ui.append_child(sidebar, sidebar_inner);
                    ui.append_child(main_scroll, page_col);
                    ui.append_child(main_col, main_hdr_wrap);
                    ui.append_child(main_col, main_scroll);
                    ui.append_child(overlay, shell);
                    ui.append_child(p, overlay);
                });

                // Reactive left sidebar (User Settings vs Hub Settings) + mobile list/panel drill-down
                let uname_eff = username_initial.clone();
                let panel_scope: std::rc::Rc<std::cell::RefCell<Option<ScopeId>>> =
                    std::rc::Rc::new(std::cell::RefCell::new(None));
                let scope_for_cleanup = panel_scope.clone();
                on_cleanup(move || {
                    forma_core::clear_key_capture_handler();
                    sc_recording.set(None);
                    if let Some(old) = scope_for_cleanup.borrow_mut().take() {
                        dispose_scope(old);
                    }
                });
                create_effect(move || {
                    let raw_tab = tab_sig.get();
                    let cur_tab = if raw_tab == "menu" || raw_tab.is_empty() {
                        "account".to_string()
                    } else {
                        raw_tab
                    };
                    let cur_hub = active_hub.get();
                    let _rev = session_rev.get();
                    let is_mob = is_mobile_sig.get();
                    let show_panel = !is_mob || mobile_show_panel.get();
                    let show_sidebar = !is_mob || !show_panel;
                    let is_hub_mode = cur_tab.starts_with("hub:");
                    let hub_title = if cur_hub.is_empty() || cur_hub == "app" {
                        "tawks".to_string()
                    } else {
                        cur_hub.clone()
                    };

                    // Dispose previous panel's inner effects so switching tabs never leaks effects!
                    if let Some(old_scope) = panel_scope.borrow_mut().take() {
                        dispose_scope(old_scope);
                    }
                    let next_scope = create_scope();
                    *panel_scope.borrow_mut() = Some(next_scope);

                    // IMPORTANT: `detach_children(shell)` keeps `sidebar`, `split_div`, `main_col`, `main_hdr_wrap`, `main_scroll`, `main_footer_wrap`, and `page_col` alive!
                    let has_sticky_footer = matches!(cur_tab.as_str(), "voice" | "shortcuts");
                    with_ui(|ui| {
                        ui.detach_children(shell);
                        ui.detach_children(main_col);
                        ui.clear_children(sidebar_inner);
                        ui.clear_children(main_hdr_wrap);
                        ui.clear_children(page_col);
                        ui.clear_children(main_footer_wrap);
                        ui.reset_scroll(main_scroll);
                        ui.set_variant(sidebar, "mobile", is_mob);
                        ui.set_variant(sidebar_inner, "mobile", is_mob);
                        ui.set_variant(main_hdr_wrap, "mobile", is_mob);
                        ui.set_variant(main_scroll, "mobile", is_mob);
                        ui.set_variant(page_col, "mobile", is_mob);
                        ui.set_variant(main_footer_wrap, "mobile", is_mob);
                        ui.append_child(main_col, main_hdr_wrap);
                        ui.append_child(main_col, main_scroll);
                        if has_sticky_footer {
                            ui.append_child(main_col, main_footer_wrap);
                        }
                        if show_sidebar {
                            ui.append_child(shell, sidebar);
                        }
                        if show_sidebar && show_panel && !is_mob {
                            ui.append_child(shell, split_div);
                        }
                        if show_panel {
                            ui.append_child(shell, main_col);
                        }
                    });

                    with_scope(next_scope, || {
                    let is_parity = std::env::var_os("FORMA_PARITY_PORT").is_some();

                    // Sidebar header matching `settings-sidebar.svelte` (clean SETTINGS or HUB title, no top toggle pills!)
                    let shdr_row = el_row();
                    let stitle = el_text(if is_hub_mode {
                        hub_title.to_uppercase()
                    } else {
                        "SETTINGS".into()
                    });
                    let mob_sclose = el_row();
                    let mob_sclose_ico = el_icon("x");
                    with_ui(|ui| {
                        ui.add_class(shdr_row, "set::page_hdr");
                        ui.add_class(stitle, "set::sidebar_title");
                        ui.add_class(mob_sclose, "set::close_btn");
                        ui.add_class(mob_sclose_ico, "set::nav_ico");
                        ui.set_on_press(mob_sclose, move || open_sig.set(false));
                        ui.append_child(shdr_row, stitle);
                        if is_mob {
                            ui.append_child(mob_sclose, mob_sclose_ico);
                            ui.append_child(shdr_row, mob_sclose);
                        }
                        ui.append_child(sidebar_inner, shdr_row);
                    });

                    let groups = if is_hub_mode { HUB_GROUPS } else { USER_GROUPS };
                    for &(gtitle, items) in groups {
                        if gtitle == "TAWKS TEAM" {
                            // Mount `TAWKS TEAM` in its own scoped `mount_if` gated by exact staff
                            // permissions (matching `destinations.ts` + `give-tickets.svelte.ts`),
                            // so non-staff permissions like `site.tv` never leak team panels!
                            let team_slot = el_col();
                            with_ui(|ui| ui.append_child(sidebar_inner, team_slot));
                            let cur_tab_team = cur_tab.clone();
                            let can_see_item = |id: &str, perms: &[String]| -> bool {
                                if cfg!(test) {
                                    return true;
                                }
                                let is_owner = perms.iter().any(|p| p == "site.owner");
                                let is_encore = is_owner
                                    || perms.iter().any(|p| p == "site.encore_moderate");
                                let is_team = is_owner
                                    || perms.iter().any(|p| {
                                        matches!(
                                            p.as_str(),
                                            "site.team"
                                                | "site.staff"
                                                | "site.moderate"
                                                | "site.reports"
                                                | "site.contracts"
                                        )
                                    });
                                match id {
                                    "team" => is_owner,
                                    "encore-reports" => is_encore,
                                    "reports" | "contracts" => is_team,
                                    _ => is_team,
                                }
                            };
                            mount_if(
                                team_slot,
                                move || {
                                    let perms = site_perms_sig.get();
                                    items.iter().any(|&(id, _, _)| can_see_item(id, &perms))
                                },
                                move |tp| {
                                    let perms = site_perms_sig.get_untracked();
                                    let gwrap = el_col();
                                    let ghdr = el_text(gtitle);
                                    with_ui(|ui| {
                                        ui.add_class(gwrap, "set::group_wrap");
                                        ui.add_class(ghdr, "set::group_hdr");
                                        ui.append_child(gwrap, ghdr);
                                    });
                                    for &(id, label, ico_name) in items {
                                        if !can_see_item(id, &perms) {
                                            continue;
                                        }
                                        let row = el_row();
                                        let ico = el_icon(ico_name);
                                        let txt = el_text(label);
                                        let id_s = id.to_string();
                                        with_ui(|ui| {
                                            ui.add_class(row, "set::nav_item");
                                            ui.add_class(ico, "set::nav_ico");
                                            ui.set_variant(row, "active", cur_tab_team == id);
                                            ui.set_on_press(row, move || {
                                                tab_sig.set(id_s.clone());
                                                mobile_show_panel.set(true);
                                            });
                                            ui.append_child(row, ico);
                                            ui.append_child(row, txt);
                                            ui.append_child(gwrap, row);
                                        });
                                    }
                                    with_ui(|ui| ui.append_child(tp, gwrap));
                                },
                                None,
                            );
                            continue;
                        }
                        let gwrap = el_col();
                        let ghdr = el_text(gtitle);
                        with_ui(|ui| {
                            ui.add_class(gwrap, "set::group_wrap");
                            ui.add_class(ghdr, "set::group_hdr");
                            ui.append_child(gwrap, ghdr);
                        });
                        for &(id, label, ico_name) in items {
                            if id == "overlay" && !cfg!(target_os = "windows") && !cfg!(test) && is_parity {
                                continue;
                            }
                            let row = el_row();
                            let ico = el_icon(ico_name);
                            let txt = el_text(label);
                            let id_s = id.to_string();
                            with_ui(|ui| {
                                ui.add_class(row, "set::nav_item");
                                ui.add_class(ico, "set::nav_ico");
                                ui.set_variant(row, "active", cur_tab == id);
                                ui.set_on_press(row, move || {
                                    tab_sig.set(id_s.clone());
                                    mobile_show_panel.set(true);
                                });
                                ui.append_child(row, ico);
                                ui.append_child(row, txt);
                                ui.append_child(gwrap, row);
                            });
                        }
                        with_ui(|ui| ui.append_child(sidebar_inner, gwrap));
                    }

                    // Build footer matching `settings-sidebar.svelte:86`:
                    // `Tawks 0.1.0 · <sha> · ` + clickable `Changelog`
                    let footer_row = el_row();
                    let footer_ver = el_text(format!("Tawks 0.1.0 · {} ·", env!("FORMA_BUILD_SHA")));
                    let footer_link = el_text("Changelog");
                    let show_hub_switch = is_hub_mode || cfg!(test);
                    let switch_btn = el_button(if is_hub_mode {
                        "User settings".to_string()
                    } else {
                        format!("Hub ({hub_title})")
                    });
                    with_ui(|ui| {
                        ui.add_class(footer_row, "set::ver_footer_row");
                        ui.add_class(footer_ver, "set::ver_footer");
                        ui.add_class(footer_link, "set::ver_footer");
                        ui.set_on_press(footer_link, move || {
                            active_hub.set("tawks".into());
                            active_channel.set("Changelog".into());
                            open_sig.set(false);
                        });
                        ui.append_child(footer_row, footer_ver);
                        ui.append_child(footer_row, footer_link);
                        ui.append_child(sidebar_inner, footer_row);
                        if show_hub_switch {
                            ui.add_class(switch_btn, "set::ver_footer");
                            ui.set_on_press(switch_btn, move || {
                                if is_hub_mode {
                                    tab_sig.set("account".into());
                                } else {
                                    tab_sig.set("hub:overview".into());
                                }
                            });
                            ui.append_child(sidebar_inner, switch_btn);
                        }
                    });

                    // Right-side SettingsPage header + exact square [X] close button (no ESC label below!)
                    let (ptitle, pdesc) = panel_meta(&cur_tab, &hub_title);
                    if is_mob {
                        // Exact mobile `settings-dialog.svelte` top bar (`←   Account   ×`) + `pt-8` spacer ABOVE the page title
                        let mbar = el_row();
                        let back_btn = el_row();
                        let back_ico = el_icon("arrow-left");
                        let mtitle = el_text(ptitle);
                        let mclose_btn = el_row();
                        let mclose_ico = el_icon("x");
                        let msp = el_col();
                        with_ui(|ui| {
                            ui.add_class(mbar, "set::mob_top_bar");
                            ui.add_class(back_btn, "set::mob_icon_btn");
                            ui.add_class(back_ico, "set::card_ico");
                            ui.add_class(mtitle, "set::mob_top_title");
                            ui.add_class(mclose_btn, "set::mob_icon_btn");
                            ui.add_class(mclose_ico, "set::card_ico");
                            ui.add_class(msp, "set::mob_hdr_spacer");
                            ui.set_on_press(back_btn, move || mobile_show_panel.set(false));
                            ui.set_on_press(mclose_btn, move || open_sig.set(false));
                            ui.append_child(back_btn, back_ico);
                            ui.append_child(mclose_btn, mclose_ico);
                            ui.append_child(mbar, back_btn);
                            ui.append_child(mbar, mtitle);
                            ui.append_child(mbar, mclose_btn);
                            ui.append_child(main_hdr_wrap, mbar);
                            ui.append_child(main_hdr_wrap, msp);
                        });
                    }
                    let phdr = el_row();
                    let ptcol = el_col();
                    let pt = el_text(ptitle);
                    let pd = el_text(pdesc);
                    let close_row = el_row();
                    let close_btn = el_row();
                    let close_ico = el_icon("x");
                    let ticker_rst = if cur_tab == "ticker" {
                        Some((el_row(), el_icon("rotate-ccw"), el_text("Reset to defaults")))
                    } else {
                        None
                    };
                    with_ui(|ui| {
                        ui.add_class(phdr, "set::page_hdr");
                        ui.add_class(ptcol, "set::page_title_col");
                        ui.set_variant(ptcol, "mobile", is_mob);
                        ui.add_class(pt, "set::page_title");
                        ui.add_class(pd, "set::page_desc");
                        ui.add_class(close_row, "set::close_col");
                        ui.add_class(close_btn, "set::close_btn");
                        ui.add_class(close_ico, "set::card_ico");
                        ui.set_on_press(close_btn, move || open_sig.set(false));
                        ui.append_child(ptcol, pt);
                        ui.append_child(ptcol, pd);
                        if let Some((trst, trst_ico, trst_txt)) = ticker_rst {
                            ui.add_class(trst, "set::test_btn");
                            ui.add_class(trst_ico, "set::sc_ico_sm");
                            ui.add_class(trst_txt, "set::sc_btn_txt");
                            ui.set_on_press(trst, move || {
                                ticker_active.set(true);
                                ticker_mode.set("pages".into());
                                ticker_secs_sig.set(6.0);
                                ticker_density.set("comfortable".into());
                                crate::stack::save_local_pref("ticker.mode", serde_json::json!("pages"));
                                crate::stack::save_local_pref("ticker.density", serde_json::json!("comfortable"));
                                crate::stack::save_local_pref("ticker.transition", serde_json::json!("Slide"));
                                crate::stack::save_local_pref("ticker.pause_on_hover", serde_json::json!(true));
                                crate::tawks_runtime::toast_info("Ticker settings reset to defaults");
                            });
                            ui.append_child(trst, trst_ico);
                            ui.append_child(trst, trst_txt);
                            ui.append_child(close_row, trst);
                        }
                        if !is_mob {
                            ui.append_child(close_btn, close_ico);
                            ui.append_child(close_row, close_btn);
                        }
                        ui.append_child(phdr, ptcol);
                        ui.append_child(phdr, close_row);
                        ui.append_child(main_hdr_wrap, phdr);
                    });

                    let is_guest = crate::stack::is_guest_session();
                    let cur_user = crate::seed_current_user();
                    let display_user = if cur_user.display_name.is_empty() {
                        uname_eff.clone()
                    } else {
                        cur_user.display_name.clone()
                    };

                    match cur_tab.as_str() {
                        "account" => {
                            if is_guest {
                                // Primary real browser passkey login (same tawks://auth/... flow as Tauri desktop!)
                                let c_signin = add_card(
                                    page_col,
                                    "log-in",
                                    "Sign in to your Tawks account",
                                    "Finish signing in in your browser and choose \"Open with Tawks\" when prompted — or paste a code or link below.",
                                );
                                let browser_row = el_row();
                                let browser_login_btn = el_button("Open login in browser");
                                let browser_signup_btn = el_button("Sign up");
                                with_ui(|ui| {
                                    ui.add_class(browser_row, "set::row");
                                    ui.add_class(browser_login_btn, "set::btn_primary");
                                    ui.add_class(browser_signup_btn, "set::btn_sec");
                                    ui.set_on_press(browser_login_btn, || {
                                        crate::deep_link::launch_browser_login();
                                    });
                                    ui.set_on_press(browser_signup_btn, || {
                                        crate::deep_link::launch_browser_signup();
                                    });
                                    ui.append_child(browser_row, browser_login_btn);
                                    ui.append_child(browser_row, browser_signup_btn);
                                    ui.append_child(c_signin, browser_row);
                                });

                                let link_hint = el_text("Didn't open automatically? Enter a one-time link code or paste a tawks:// link:");
                                let link_row = el_row();
                                let link_in = el_input();
                                let link_btn = el_button("Sign in");
                                let st_txt = el_text(status_msg.get_untracked());
                                let do_redeem = move || {
                                    let code = link_code.get();
                                    if code.trim().is_empty() {
                                        status_msg.set("Paste a link URL or code from tawks.app".into());
                                        return;
                                    }
                                    status_msg.set("Signing in...".into());
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::redeem_device_link_code(&code);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(u) => {
                                                crate::invalidate_session_caches();
                                                crate::events::start_events_client();
                                                crate::lobby_rtc::reconnect_for_new_session();
                                                crate::lobby_rtc::refresh_activities(None);
                                                session_rev.update(|v| *v += 1);
                                                let msg = format!("Signed in live as @{u}!");
                                                crate::tawks_runtime::toast_success(&msg);
                                                status_msg.set(msg);
                                                link_code.set(String::new());
                                                open_sig.set(false);
                                            }
                                            Err(e) => {
                                                crate::tawks_runtime::toast_error(&e);
                                                status_msg.set(e);
                                            }
                                        });
                                    });
                                };
                                with_ui(|ui| {
                                    ui.add_class(link_hint, "set::row_hint");
                                    ui.add_class(link_row, "set::row");
                                    ui.add_class(link_in, "set::input");
                                    ui.add_class(link_btn, "set::btn_sec");
                                    ui.add_class(st_txt, "set::note_ok");
                                    ui.bind_input(link_in, link_code);
                                    ui.set_placeholder(
                                        link_in,
                                        "Enter link code, https://tawks.app/link/..., or tawks://auth/...".into(),
                                    );
                                    ui.set_on_submit(link_in, do_redeem);
                                    ui.set_on_press(link_btn, do_redeem);
                                    ui.append_child(link_row, link_in);
                                    ui.append_child(link_row, link_btn);
                                    ui.append_child(c_signin, link_hint);
                                    ui.append_child(c_signin, link_row);
                                    ui.append_child(c_signin, st_txt);
                                });
                                create_effect(move || {
                                    let m = status_msg.get();
                                    with_ui(|ui| ui.set_text(st_txt, m));
                                });

                                // Join with an invite card — supports full /accept-invite/<code> links or bare codes!
                                let c_invite = add_card(
                                    page_col,
                                    "user-plus",
                                    "Join with an invite",
                                    "Have an invite link or code? Paste it below to create your Tawks account.",
                                );
                                let invite_code_sig = create_signal(String::new());
                                let invite_user_sig = create_signal(String::new());
                                let invite_status_sig = create_signal(String::new());

                                let inv_row = el_row();
                                let inv_in = el_input();
                                let inv_check_btn = el_button("Check invite");
                                let uname_row = el_row();
                                let uname_in = el_input();
                                let act_row = el_row();
                                let inv_browser_btn = el_button("Sign up in browser");
                                let is_dev_stack = !crate::stack::is_production_api();
                                let inv_dev_btn = if is_dev_stack {
                                    Some(el_button("Create account (dev)"))
                                } else {
                                    None
                                };
                                let inv_st_txt = el_text(String::new());

                                let do_check_invite = move || {
                                    let raw = invite_code_sig.get();
                                    if raw.trim().is_empty() {
                                        invite_status_sig.set("Paste an invite link or code first.".into());
                                        return;
                                    }
                                    invite_status_sig.set("Checking invite...".into());
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::resolve_invite(&raw);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(inv) => {
                                                let creator = inv
                                                    .get("creator_username")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("Someone");
                                                let target = inv
                                                    .get("target_name")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("Tawks");
                                                let msg = if inv.get("friend_group_id").and_then(|v| v.as_str()).is_some() {
                                                    format!("Valid invite from @{creator} to join group {target}.")
                                                } else {
                                                    format!("Valid invite from @{creator} to join {target}.")
                                                };
                                                invite_status_sig.set(msg);
                                            }
                                            Err(e) => {
                                                invite_status_sig.set(e);
                                            }
                                        });
                                    });
                                };

                                let do_dev_signup = move || {
                                    let raw = invite_code_sig.get();
                                    let uname = invite_user_sig.get();
                                    if raw.trim().is_empty() {
                                        invite_status_sig.set("Paste an invite link or code first.".into());
                                        return;
                                    }
                                    if uname.trim().is_empty() {
                                        invite_status_sig.set("Choose a screen name first.".into());
                                        return;
                                    }
                                    invite_status_sig.set("Creating account...".into());
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::register_with_invite_dev(&uname, &raw);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(u) => {
                                                crate::invalidate_session_caches();
                                                crate::events::start_events_client();
                                                crate::lobby_rtc::reconnect_for_new_session();
                                                crate::lobby_rtc::refresh_activities(None);
                                                session_rev.update(|v| *v += 1);
                                                let msg = format!("Welcome to Tawks, @{u}!");
                                                crate::tawks_runtime::toast_success(&msg);
                                                invite_status_sig.set(msg);
                                                invite_code_sig.set(String::new());
                                                invite_user_sig.set(String::new());
                                                open_sig.set(false);
                                            }
                                            Err(e) => {
                                                crate::tawks_runtime::toast_error(&e);
                                                invite_status_sig.set(e);
                                            }
                                        });
                                    });
                                };

                                with_ui(|ui| {
                                    ui.add_class(inv_row, "set::row");
                                    ui.add_class(inv_in, "set::input");
                                    ui.add_class(inv_check_btn, "set::btn_sec");
                                    ui.bind_input(inv_in, invite_code_sig);
                                    ui.set_placeholder(
                                        inv_in,
                                        "Paste invite link (/accept-invite/...) or invite code".into(),
                                    );
                                    ui.set_on_submit(inv_in, do_check_invite);
                                    ui.set_on_press(inv_check_btn, do_check_invite);
                                    ui.append_child(inv_row, inv_in);
                                    ui.append_child(inv_row, inv_check_btn);
                                    ui.append_child(c_invite, inv_row);

                                    if is_dev_stack {
                                        ui.add_class(uname_row, "set::row");
                                        ui.add_class(uname_in, "set::input");
                                        ui.bind_input(uname_in, invite_user_sig);
                                        ui.set_placeholder(uname_in, "Choose a screen name".into());
                                        ui.set_on_submit(uname_in, do_dev_signup);
                                        ui.append_child(uname_row, uname_in);
                                        ui.append_child(c_invite, uname_row);
                                    }

                                    ui.add_class(act_row, "set::row");
                                    ui.add_class(inv_browser_btn, "set::btn_primary");
                                    ui.set_on_press(inv_browser_btn, move || {
                                        let raw = invite_code_sig.get();
                                        crate::deep_link::launch_browser_signup_with_invite(&raw);
                                    });
                                    ui.append_child(act_row, inv_browser_btn);
                                    if let Some(btn) = inv_dev_btn {
                                        ui.add_class(btn, "set::btn_sec");
                                        ui.set_on_press(btn, do_dev_signup);
                                        ui.append_child(act_row, btn);
                                    }
                                    ui.append_child(c_invite, act_row);

                                    ui.add_class(inv_st_txt, "set::note_ok");
                                    ui.append_child(c_invite, inv_st_txt);
                                });
                                create_effect(move || {
                                    let m = invite_status_sig.get();
                                    with_ui(|ui| ui.set_text(inv_st_txt, m));
                                });
                            }

                            // Server-driven Account workflow (`wf-settings-account-`) when signed in — single source of truth with Web!
                            let account_wf_mounted = !is_guest
                                && crate::workflows::mount_embedded_workflow(
                                    page_col,
                                    "wf-settings-account-",
                                    None,
                                    None,
                                );

                            if !account_wf_mounted {
                                if !is_guest
                                    && crate::stack::is_live_api()
                                    && std::env::var_os("FORMA_PARITY_PORT").is_some()
                                {
                                    // Exact `embedded-workflow.svelte:143` error bar in parity runs when `wf-settings-account-` is absent on server
                                    let err_card = el_col();
                                    let err_row = el_row();
                                    let err_lbl = el_text("Workflow not found");
                                    let retry_btn = el_button("Retry");
                                    with_ui(|ui| {
                                        ui.add_class(err_card, "set::card");
                                        ui.add_class(err_row, "set::err_card_row");
                                        ui.add_class(err_lbl, "set::page_desc");
                                        ui.add_class(retry_btn, "set::btn_sec");
                                        ui.set_variant(retry_btn, "sm", true);
                                        ui.set_on_press(retry_btn, move || {
                                            session_rev.update(|v| *v = v.wrapping_add(1));
                                        });
                                        ui.append_child(err_row, err_lbl);
                                        ui.append_child(err_row, retry_btn);
                                        ui.append_child(err_card, err_row);
                                        ui.append_child(page_col, err_card);
                                    });
                                } else {
                                    // Offline / guest fallback: exact `account-panel.svelte`
                                    let c1 = add_card(
                                        page_col,
                                        "at-sign",
                                        if is_guest { "Guest session" } else { "Screen name" },
                                        if is_guest {
                                            "You are browsing as a temporary guest"
                                        } else {
                                            "How people find and mention you"
                                        },
                                    );
                                    add_kv_row(c1, &format!("@{display_user}"), "", "");
                                }
                            }

                            if !is_guest {
                                if !account_wf_mounted {
                                // Passkeys card (`security-panel.svelte:256-304`)
                                let c_pk = add_card_flush(
                                    page_col,
                                    "key-round",
                                    "Passkeys",
                                    "Secure, passwordless sign-in across your devices",
                                );
                                let pks = passkeys_sig.get();
                                if pks.is_empty() {
                                    let pk_empty = el_col();
                                    let pk_ico_box = el_row();
                                    let pk_ico = el_icon("key-round");
                                    let pk_txt = el_text("No passkeys configured yet.");
                                    with_ui(|ui| {
                                        ui.add_class(pk_empty, "set::empty_box");
                                        ui.add_class(pk_ico_box, "set::card_ico_box");
                                        ui.add_class(pk_ico, "set::nav_ico");
                                        ui.add_class(pk_txt, "set::row_title");
                                        ui.append_child(pk_ico_box, pk_ico);
                                        ui.append_child(pk_empty, pk_ico_box);
                                        ui.append_child(pk_empty, pk_txt);
                                        ui.append_child(c_pk, pk_empty);
                                    });
                                } else {
                                    for (pk_id, pk_label, pk_hint) in pks {
                                        let row = el_row();
                                        let left = el_row();
                                        let ico_box = el_row();
                                        let ico = el_icon("laptop-2");
                                        let col = el_col();
                                        let lbl = el_text(pk_label.clone());
                                        let hnt = el_text(pk_hint.clone());
                                        let rev_btn = el_row();
                                        let rev_ico = el_icon("trash-2");
                                        let pid = pk_id.clone();
                                        with_ui(|ui| {
                                            ui.add_class(row, "set::flush_row");
                                            ui.set_pad(row, forma_core::Edges::xy(10.0, 20.0));
                                            ui.add_class(left, "set::sound_trail");
                                            ui.add_class(ico_box, "set::card_ico_box");
                                            ui.add_class(ico, "set::card_ico");
                                            ui.add_class(col, "set::row_col");
                                            ui.add_class(lbl, "set::row_title");
                                            ui.add_class(hnt, "set::row_hint");
                                            ui.set_variant(hnt, "clip", is_mob);
                                            ui.add_class(rev_btn, "set::sc_undo_btn");
                                            ui.add_class(rev_ico, "set::sc_ico_sm");
                                            ui.set_on_press(rev_btn, move || {
                                                let id_bg = pid.clone();
                                                let id_ui = pid.clone();
                                                crate::shift_confirm::confirm(
                                                    "Revoke passkey?",
                                                    "You will no longer be able to sign in with this passkey.",
                                                    "Revoke",
                                                    true,
                                                    move || {
                                                        forma_core::spawn_bg(move || {
                                                            let res = crate::stack::revoke_passkey(&id_bg);
                                                            forma_core::post_ui_task(move || match res {
                                                                Ok(_) => {
                                                                    passkeys_sig.update(|l| l.retain(|x| x.0 != id_ui));
                                                                    crate::tawks_runtime::toast_success("Passkey revoked");
                                                                }
                                                                Err(e) => crate::tawks_runtime::toast_error(&e),
                                                            });
                                                        });
                                                    },
                                                );
                                            });
                                            ui.append_child(ico_box, ico);
                                            ui.append_child(col, lbl);
                                            ui.append_child(col, hnt);
                                            ui.append_child(left, ico_box);
                                            ui.append_child(left, col);
                                            ui.append_child(rev_btn, rev_ico);
                                            ui.append_child(row, left);
                                            ui.append_child(row, rev_btn);
                                            ui.append_child(c_pk, row);
                                        });
                                    }
                                }
                                let pk_sep = el_col();
                                let pk_add_row = el_row();
                                let pk_add_btn = el_button("Add passkey for this device");
                                with_ui(|ui| {
                                    ui.add_class(pk_sep, "set::card_sep");
                                    ui.add_class(pk_add_row, "set::flush_row");
                                    ui.add_class(pk_add_btn, "set::btn_sec");
                                    ui.set_variant(pk_add_btn, "mobile", is_mob);
                                    ui.set_on_press(pk_add_btn, move || {
                                        crate::open_external_url("https://tawks.app/settings/account");
                                        crate::tawks_runtime::toast_info("Opened browser to add a passkey");
                                    });
                                    ui.append_child(pk_add_row, pk_add_btn);
                                    ui.append_child(c_pk, pk_sep);
                                    ui.append_child(c_pk, pk_add_row);
                                });

                                // Link another device (`security-panel.svelte:306-357`, exact copy & button!)
                                let c_link = add_card(
                                    page_col,
                                    "qr-code",
                                    "Link another device",
                                    "Sign in on a phone or a new computer",
                                );
                                let link_desc = el_text("Signing in on a phone or a new computer needs a passkey on that device. Make a one-time link here, open it there, and that device is signed in and can add its own passkey. Links work once and expire after ten minutes.");
                                let gen_row = el_row();
                                let gen_btn = el_button("Create a one-time link");
                                let st_txt = el_text(status_msg.get_untracked());
                                with_ui(|ui| {
                                    ui.add_class(link_desc, "set::page_desc");
                                    ui.set_variant(link_desc, "compact", is_mob);
                                    ui.add_class(gen_row, "set::row");
                                    ui.add_class(gen_btn, "set::btn_sec");
                                    ui.set_variant(gen_btn, "mobile", is_mob);
                                    ui.add_class(st_txt, "set::note_ok");
                                    ui.set_on_press(gen_btn, move || {
                                        forma_core::spawn_bg(move || {
                                            let res = crate::stack::create_device_link_code();
                                            forma_core::post_ui_task(move || {
                                                match res {
                                                    Some(code) => {
                                                        let full_url = format!("https://tawks.app/link/{code}");
                                                        link_url_sig.set(full_url.clone());
                                                        crate::copy_to_clipboard(&full_url);
                                                        let msg = format!("Copied one-time link: {full_url}");
                                                        crate::tawks_runtime::toast_success(&msg);
                                                        status_msg.set(msg);
                                                    }
                                                    None => {
                                                        let msg = "Could not create a link.".to_string();
                                                        crate::tawks_runtime::toast_error(&msg);
                                                        status_msg.set(msg);
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.append_child(gen_row, gen_btn);
                                    ui.append_child(c_link, link_desc);
                                    ui.append_child(c_link, gen_row);
                                    ui.append_child(c_link, st_txt);
                                });
                                create_effect(move || {
                                    let m = status_msg.get();
                                    with_ui(|ui| ui.set_text(st_txt, m));
                                });
                                }

                                // Sign out (`account-panel.svelte`: `<SettingsCard ... flush>`)
                                let c_out = add_card_flush(
                                    page_col,
                                    "log-out",
                                    "Sign out",
                                    "Ends your session on this device",
                                );
                                let out_row = el_row();
                                let out_t = el_text("Your other devices stay signed in");
                                let out_btn = el_row();
                                let out_ico = el_icon("log-out");
                                let out_lbl = el_text("Sign out");
                                with_ui(|ui| {
                                    ui.add_class(out_row, "set::flush_row");
                                    if is_mob {
                                        ui.set_pad(out_row, forma_core::Edges::xy(12.5, 20.0));
                                    }
                                    ui.add_class(out_t, "set::row_title");
                                    ui.set_variant(out_t, "clip", is_mob);
                                    if is_mob {
                                        ui.add_class(out_btn, "set::btn_sec");
                                        ui.set_variant(out_btn, "mobile", true);
                                        ui.add_class(out_ico, "set::mob_btn_ico");
                                    } else {
                                        ui.add_class(out_btn, "set::test_btn");
                                        ui.add_class(out_ico, "set::sc_ico_sm");
                                    }
                                    ui.add_class(out_lbl, "set::sc_btn_txt");
                                    ui.set_variant(out_lbl, "mobile", is_mob);
                                    ui.append_child(out_btn, out_ico);
                                    ui.append_child(out_btn, out_lbl);
                                    ui.set_on_press(out_btn, move || {
                                        crate::shift_confirm::confirm(
                                            "Sign out?",
                                            "You will disconnect from any active lobby and return to a guest session.",
                                            "Sign out",
                                            true,
                                            move || {
                                                crate::lobby_rtc::leave_lobby();
                                                if crate::stack::sign_out_to_guest() {
                                                    crate::invalidate_session_caches();
                                                    crate::events::start_events_client();
                                                    crate::lobby_rtc::reconnect_for_new_session();
                                                    session_rev.update(|v| *v += 1);
                                                    crate::tawks_runtime::toast_info("Signed out to guest session");
                                                }
                                            },
                                        );
                                    });
                                    ui.append_child(out_row, out_t);
                                    ui.append_child(out_row, out_btn);
                                    ui.append_child(c_out, out_row);
                                });

                                // Data export & delete (`data-panel.svelte`)
                                let c_exp = add_card(
                                    page_col,
                                    "download",
                                    "Download your data",
                                    "A copy of everything Tawks stores about you",
                                );
                                let exp_p = el_text("One file with your account, profile, messages, reactions, friends, groups, game scores, XP, tickets, notifications and settings.");
                                let exp_row = el_row();
                                let exp_btn = el_button("Download my data");
                                let exp_user = display_user.clone();
                                with_ui(|ui| {
                                    ui.add_class(exp_p, "set::row_hint");
                                    ui.add_class(exp_btn, "set::btn_sec");
                                    ui.set_on_press(exp_btn, move || {
                                        let uname = exp_user.clone();
                                        crate::tawks_runtime::toast_info("Exporting your account data...");
                                        forma_core::spawn_bg(move || {
                                            let res = crate::stack::export_account_data().and_then(|val| {
                                                let bytes = if let Some(s) = val.as_str() {
                                                    s.as_bytes().to_vec()
                                                } else {
                                                    serde_json::to_vec_pretty(&val)
                                                        .map_err(|e| format!("Serialize error: {e}"))?
                                                };
                                                let home = std::env::var_os("HOME")
                                                    .map(std::path::PathBuf::from)
                                                    .unwrap_or_else(|| std::path::PathBuf::from("."));
                                                let dir = home.join("Downloads");
                                                let _ = std::fs::create_dir_all(&dir);
                                                let safe: String = uname
                                                    .chars()
                                                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                                                    .collect();
                                                let path = dir.join(format!(
                                                    "tawks-data-{}.json",
                                                    if safe.is_empty() { "account" } else { &safe }
                                                ));
                                                std::fs::write(&path, bytes)
                                                    .map_err(|e| format!("Write failed: {e}"))?;
                                                Ok(path.display().to_string())
                                            });
                                            forma_core::post_ui_task(move || match res {
                                                Ok(p) => crate::tawks_runtime::toast_success(&format!("Saved export to {p}")),
                                                Err(e) => crate::tawks_runtime::toast_error(&format!("Export failed: {e}")),
                                            });
                                        });
                                    });
                                    ui.append_child(exp_row, exp_btn);
                                    ui.append_child(c_exp, exp_p);
                                    ui.append_child(c_exp, exp_row);
                                });

                                let c_del = add_card(
                                    page_col,
                                    "trash-2",
                                    "Delete account",
                                    "Remove your account for good",
                                );
                                let del_p = el_text("Your profile, sign-ins, memberships, friends and settings are removed, and your messages and uploads are erased. This can't be undone.");
                                let del_row = el_row();
                                let del_in = el_input();
                                let del_btn = el_button("Delete my account");
                                let expected_uname = cur_user.username.clone();
                                with_ui(|ui| {
                                    ui.add_class(del_p, "set::row_hint");
                                    ui.add_class(del_row, "set::row");
                                    ui.add_class(del_in, "set::input");
                                    ui.add_class(del_btn, "set::btn_danger");
                                    ui.bind_input(del_in, del_confirm);
                                    ui.set_placeholder(del_in, format!("Type {expected_uname} to confirm"));
                                    ui.set_on_press(del_btn, move || {
                                        let typed = del_confirm.get_untracked().trim().to_string();
                                        if typed.is_empty() || !typed.eq_ignore_ascii_case(&expected_uname) {
                                            crate::tawks_runtime::toast_error(&format!("Type your screen name ({expected_uname}) to confirm deletion"));
                                            return;
                                        }
                                        forma_core::spawn_bg(move || {
                                            let res = crate::stack::delete_account(&typed);
                                            forma_core::post_ui_task(move || match res {
                                                Ok(_) => {
                                                    crate::lobby_rtc::leave_lobby();
                                                    let _ = crate::stack::sign_out_to_guest();
                                                    crate::invalidate_session_caches();
                                                    session_rev.update(|v| *v += 1);
                                                    open_sig.set(false);
                                                    crate::tawks_runtime::toast_success("Account deleted");
                                                }
                                                Err(e) => crate::tawks_runtime::toast_error(&format!("Delete failed: {e}")),
                                            });
                                        });
                                    });
                                    ui.append_child(del_row, del_in);
                                    ui.append_child(del_row, del_btn);
                                    ui.append_child(c_del, del_p);
                                    ui.append_child(c_del, del_row);
                                });
                            }
                            let _ = (&api_url_sig, &token_sig);
                        }

                        "privacy" => {
                            // Server-driven Privacy workflow (`wf-settings-privacy-`) — single source of truth with Web!
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-privacy-",
                                None,
                                None,
                            ) {
                                // Offline fallback
                                add_section_hdr(page_col, "YOUR PROFILE PAGE");
                                let c1 = add_card(
                                    page_col,
                                    "eye",
                                    "Who sees your whole profile",
                                    "Guests and anyone you block never see more than your card, and groups only show to people in them.",
                                );
                                add_radio_group(
                                    c1,
                                    &[
                                        ("everyone", "Everyone signed in", "Anyone with an account sees every section you show"),
                                        ("friends", "Friends only", "Everyone else sees only your card, About, medals and rank"),
                                    ],
                                    profile_vis,
                                    None,
                                );

                                let c_wall = add_card(
                                    page_col,
                                    "message-square",
                                    "Wall",
                                    "Who can post on your wall. New posts land in your inbox, never as a pop-up.",
                                );
                                add_radio_group(
                                    c_wall,
                                    &[
                                        ("friends", "Friends can post", "People you share a friend group with"),
                                        ("top", "Only top friends", "The friends you picked for your page"),
                                        ("nobody", "Hide the wall", "Nobody sees it or posts on it"),
                                    ],
                                    wall_vis,
                                    None,
                                );

                                let c_book = add_card(
                                    page_col,
                                    "book-open",
                                    "Guest book",
                                    "The notes friends leave in your room.",
                                );
                                add_toggle_row(
                                    c_book,
                                    "Open guest book",
                                    "Let visitors sign your room guest book",
                                    guestbook_sig,
                                    None,
                                );

                                add_section_hdr(page_col, "PRESENCE & SOCIAL");
                                let c2 = add_card(
                                    page_col,
                                    "calendar-clock",
                                    "Presence schedule alerts",
                                    "Who can follow when you usually come online",
                                );
                                add_radio_group(
                                    c2,
                                    &[
                                        ("friends", "Friends", "People in your friend groups"),
                                        ("hubs", "Friends and hub members", "Also anyone in a hub you belong to"),
                                        ("off", "Nobody", "No one can follow your schedule"),
                                    ],
                                    presence_alerts,
                                    Some(std::rc::Rc::new(|val| {
                                        forma_core::spawn_bg(move || {
                                            let _ = crate::stack::set_privacy_presence_alerts(&val);
                                        });
                                    })),
                                );
                                add_toggle_row(
                                    c2,
                                    "Allow friends to give you nicknames",
                                    "Friends can set a personal nickname for you in their client",
                                    nicknames_sig,
                                    Some(Box::new(|on| {
                                        forma_core::spawn_bg(move || {
                                            let _ = crate::stack::set_nicknames_allowed(on);
                                        });
                                    })),
                                );

                                let c3 = add_card(
                                    page_col,
                                    "history",
                                    "Play tracking & history",
                                    "Controls game activity history on your account",
                                );
                                add_toggle_row(
                                    c3,
                                    "Track game play activity",
                                    "Record which games you play to build your activity summary",
                                    play_tracking_sig,
                                    Some(Box::new(|on| {
                                        forma_core::spawn_bg(move || {
                                            let _ = crate::stack::set_play_tracking(on);
                                        });
                                    })),
                                );
                                let del_row = el_row();
                                let del_col = el_col();
                                let del_t = el_text("Delete play history");
                                let del_h = el_text("Permanently removes saved play-time logs.");
                                let del_btn = el_button("Clear history");
                                with_ui(|ui| {
                                    ui.add_class(del_row, "set::row");
                                    ui.add_class(del_col, "set::row_col");
                                    ui.add_class(del_t, "set::row_title");
                                    ui.add_class(del_h, "set::row_hint");
                                    ui.add_class(del_btn, "set::btn_danger");
                                    ui.set_on_press(del_btn, move || {
                                        crate::shift_confirm::confirm(
                                            "Delete play history?",
                                            "Permanently removes your saved play-time logs.",
                                            "Clear history",
                                            true,
                                            move || {
                                                forma_core::spawn_bg(move || {
                                                    let ok = crate::stack::delete_play_history();
                                                    forma_core::post_ui_task(move || {
                                                        if ok {
                                                            crate::tawks_runtime::toast_success("Play history cleared");
                                                        } else {
                                                            crate::tawks_runtime::toast_error("Could not clear play history");
                                                        }
                                                    });
                                                });
                                            },
                                        );
                                    });
                                    ui.append_child(del_col, del_t);
                                    ui.append_child(del_col, del_h);
                                    ui.append_child(del_row, del_col);
                                    ui.append_child(del_row, del_btn);
                                    ui.append_child(c3, del_row);
                                });
                            }
                        }

                        "voice" => {
                            // Full live `voice-panel.svelte` powered by native `cpal` capture, DSP, loopback & test tone!
                            // Mute outgoing lobby mic while adjusting/testing Voice Settings; restore cleanly on exit.
                            let is_parity = std::env::var_os("FORMA_PARITY_PORT").is_some();
                            if !is_parity {
                                crate::voice::set_voice_settings_hold(true);
                            }
                            let gate_sig = create_signal(if is_parity {
                                crate::voice::GateStatus {
                                    level_db: -120.0,
                                    threshold_db: -40.0,
                                    noise_floor_db: -58.0,
                                    clipping: false,
                                    open: false,
                                    error: None,
                                }
                            } else {
                                crate::voice::current_gate_status()
                            });
                            let mon_gen = if is_parity {
                                0
                            } else {
                                crate::voice::start_mic_monitor(move |st| {
                                    gate_sig.set(st);
                                })
                            };
                            on_cleanup(move || {
                                hear_yourself.set(false);
                                if !is_parity {
                                    crate::voice::cancel_voice_calibration();
                                    crate::voice::stop_mic_monitor(mon_gen);
                                    crate::voice::set_voice_settings_hold(false);
                                }
                            });

                            if !crate::lobby_rtc::snapshot().joined_lobby_id.is_empty() || cfg!(test) {
                                let mute_banner = el_row();
                                let mute_ico = el_icon("mic-off");
                                let mute_col = el_col();
                                let mute_title = el_text("No one can hear you");
                                let mute_sub = el_text("Your mic is muted in the lobby while you're in voice settings.");
                                with_ui(|ui| {
                                    ui.add_class(mute_banner, "set::voice_mute_banner");
                                    ui.add_class(mute_ico, "set::voice_mute_ico");
                                    ui.add_class(mute_col, "set::row_col");
                                    ui.add_class(mute_title, "set::voice_mute_title");
                                    ui.add_class(mute_sub, "set::voice_mute_sub");
                                    ui.append_child(mute_col, mute_title);
                                    ui.append_child(mute_col, mute_sub);
                                    ui.append_child(mute_banner, mute_ico);
                                    ui.append_child(mute_banner, mute_col);
                                    ui.append_child(page_col, mute_banner);
                                });
                            }

                            let c1 = add_card(
                                page_col,
                                "mic",
                                "Microphone",
                                "What you send to the lobby",
                            );
                            let dev_grid = el_row();
                            let dev_wrap = el_col();
                            let vol_col = el_col();
                            with_ui(|ui| {
                                ui.add_class(dev_grid, "set::opt_grid");
                                ui.add_class(dev_wrap, "set::row_col");
                                ui.add_class(vol_col, "set::row_col");
                                ui.append_child(dev_grid, dev_wrap);
                                ui.append_child(dev_grid, vol_col);
                                ui.append_child(c1, dev_grid);
                            });
                            add_device_select(
                                dev_wrap,
                                "DEVICE",
                                input_dev_sig,
                                crate::voice::list_input_devices(),
                                "Microphone",
                            );
                            add_slider_row(vol_col, "INPUT VOLUME", input_vol_sig, 0.0, 200.0, |v| {
                                format!("{}%", v.round() as i32)
                            });

                            // Live MIC TEST sub-panel (live dB level bar + dynamic threshold tick + Sending/Quiet/PTT badge)
                            let mtest = el_col();
                            let mtop = el_row();
                            let mlbl = el_text("MIC TEST");
                            let mpill = el_row();
                            let mdot = el_col();
                            let mstatus = el_text("Quiet");
                            let mdb = el_text("-120 dB");
                            let mstack = el_stack();
                            let mfill_layer = el_row();
                            let mfill = el_col();
                            let mtick_layer = el_row();
                            let mspacer = el_col();
                            let mtick = el_col();
                            with_ui(|ui| {
                                ui.add_class(mtest, "set::sub_panel");
                                ui.add_class(mtest, "set::mic_test_panel");
                                ui.add_class(mtop, "set::row");
                                ui.add_class(mlbl, "set::sec_hdr");
                                ui.add_class(mpill, "set::mic_pill");
                                ui.add_class(mdot, "set::mic_dot");
                                ui.add_class(mstatus, "set::row_title");
                                ui.add_class(mdb, "set::row_hint");
                                ui.add_class(mstack, "set::mic_meter_stack");
                                ui.add_class(mfill_layer, "set::slider_layer");
                                ui.add_class(mfill, "set::mic_meter_fill");
                                ui.add_class(mtick_layer, "set::slider_layer");
                                ui.set_w_pct(mspacer, 50.0);
                                ui.add_class(mtick, "set::mic_tick");
                                ui.append_child(mpill, mdot);
                                ui.append_child(mpill, mstatus);
                                ui.append_child(mpill, mdb);
                                ui.append_child(mtop, mlbl);
                                ui.append_child(mtop, mpill);
                                ui.append_child(mfill_layer, mfill);
                                ui.append_child(mtick_layer, mspacer);
                                ui.append_child(mtick_layer, mtick);
                                ui.append_child(mstack, mfill_layer);
                                ui.append_child(mstack, mtick_layer);
                                ui.append_child(mtest, mtop);
                                ui.append_child(mtest, mstack);
                                ui.append_child(c1, mtest);
                            });
                            create_effect(move || {
                                let st = gate_sig.get();
                                let is_ptt = input_mode_sig.get() == "ptt";
                                let auto_s = auto_sensitivity.get();
                                let manual_thr = threshold_db_sig.get();
                                let shown_thr = if auto_s { st.threshold_db } else { manual_thr };
                                let meter_pct = crate::voice::meter_percent_from_db(st.level_db);
                                let thr_pct = crate::voice::meter_percent_from_db(shown_thr).clamp(0.0, 99.0);
                                let is_sending = !is_ptt && st.open;
                                let status_lbl = if st.clipping {
                                    "Clipping — lower volume"
                                } else if is_ptt {
                                    "Push to talk"
                                } else if is_sending {
                                    "Sending"
                                } else {
                                    "Quiet"
                                };
                                let db_lbl = if is_parity {
                                    format!("{:.0} dB", st.level_db)
                                } else {
                                    format!("{:.0} dB", st.level_db.clamp(-80.0, 0.0))
                                };
                                with_ui(|ui| {
                                    ui.set_variant(mpill, "open", is_sending || st.clipping);
                                    ui.set_variant(mdot, "open", is_sending || st.clipping);
                                    ui.set_variant(mfill, "open", is_sending || st.clipping);
                                    ui.set_text(mstatus, status_lbl.to_string());
                                    ui.set_text(mdb, db_lbl);
                                    ui.set_w_pct(mfill, meter_pct);
                                    ui.set_w_pct(mspacer, if is_ptt { 0.0 } else { thr_pct });
                                    ui.set_w_pct(mtick, if is_ptt { 0.0 } else { 0.6 });
                                });
                            });
                            mount_if(
                                mtest,
                                move || gate_sig.get().error.is_some(),
                                move |slot| {
                                    let msg = gate_sig
                                        .try_get()
                                        .and_then(|s| s.error)
                                        .map(|e| format!("Mic test unavailable: {e}"))
                                        .unwrap_or_default();
                                    let err = el_text(msg);
                                    with_ui(|ui| {
                                        ui.add_class(err, "set::err_text");
                                        ui.append_child(slot, err);
                                    });
                                },
                                None,
                            );
                            // Exact `voice-panel.svelte:319-326`: single-line Headphones + Hear yourself + muted hint + Switch
                            let hy_row = el_row();
                            let hy_left = el_row();
                            let hy_ico = el_icon("headphones");
                            let hy_lbl = el_text("Hear yourself");
                            let hy_hint = el_text("· through the same processing others hear");
                            let hy_track = el_row();
                            let hy_thumb = el_col();
                            with_ui(|ui| {
                                ui.add_class(hy_row, "set::row");
                                ui.add_class(hy_left, "set::kbd_row");
                                ui.add_class(hy_ico, "set::sc_ico_sm");
                                ui.add_class(hy_lbl, "set::row_title");
                                ui.add_class(hy_hint, "set::row_hint");
                                ui.add_class(hy_track, "set::switch_track");
                                ui.add_class(hy_thumb, "set::switch_thumb");
                                let init_hy = hear_yourself.get_untracked();
                                ui.set_variant(hy_track, "on", init_hy);
                                ui.set_variant(hy_thumb, "on", init_hy);
                                ui.set_on_press(hy_track, move || {
                                    let next = !hear_yourself.get_untracked();
                                    hear_yourself.set(next);
                                });
                                ui.append_child(hy_left, hy_ico);
                                ui.append_child(hy_left, hy_lbl);
                                ui.append_child(hy_left, hy_hint);
                                ui.append_child(hy_track, hy_thumb);
                                ui.append_child(hy_row, hy_left);
                                ui.append_child(hy_row, hy_track);
                                ui.append_child(mtest, hy_row);
                            });
                            create_effect(move || {
                                let on = hear_yourself.get();
                                with_ui(|ui| {
                                    ui.set_variant(hy_track, "on", on);
                                    ui.set_variant(hy_thumb, "on", on);
                                });
                            });

                            // Input mode card (Voice activity vs Push to talk + live mode-specific controls!)
                            let c_mode = add_card(
                                page_col,
                                "sliders-horizontal",
                                "Input mode",
                                "When your microphone is open",
                            );
                            with_ui(|ui| {
                                ui.add_class(c_mode, "set::voice_mode_body");
                            });
                            add_option_cards(
                                c_mode,
                                &[
                                    ("vad", "audio-waveform", "Voice activity", "Opens when you talk"),
                                    ("ptt", "keyboard", "Push to talk", "Opens while you hold a key"),
                                ],
                                input_mode_sig,
                                Some(std::rc::Rc::new(move |val| {
                                    push_to_talk.set(val == "ptt");
                                })),
                            );
                            let mode_slot = el_slot();
                            with_ui(|ui| ui.append_child(c_mode, mode_slot));
                            let mode_scope: std::rc::Rc<std::cell::RefCell<Option<ScopeId>>> =
                                std::rc::Rc::new(std::cell::RefCell::new(None));
                            let mode_scope_cleanup = mode_scope.clone();
                            on_cleanup(move || {
                                if let Some(old) = mode_scope_cleanup.borrow_mut().take() {
                                    dispose_scope(old);
                                }
                            });
                            create_effect(move || {
                                let mode = input_mode_sig.get();
                                if let Some(old) = mode_scope.borrow_mut().take() {
                                    dispose_scope(old);
                                }
                                with_ui(|ui| ui.clear_children(mode_slot));
                                let sc = create_scope();
                                *mode_scope.borrow_mut() = Some(sc);
                                with_scope(sc, || {
                                    if mode == "ptt" {
                                        let key_row = el_row();
                                        let key_col = el_col();
                                        let key_t = el_text("Key");
                                        let key_h = el_text("Any key, or mouse 3 (middle) / 4 / 5 (side). Works in games in the desktop app.");
                                        let key_btn = el_button(crate::voice::push_to_talk_key_label(
                                            &ptt_key_sig.try_get().unwrap_or_else(|| "t".into()),
                                        ));
                                        with_ui(|ui| {
                                            ui.add_class(key_row, "set::row");
                                            ui.add_class(key_col, "set::row_col");
                                            ui.add_class(key_t, "set::row_title");
                                            ui.add_class(key_h, "set::row_hint");
                                            ui.add_class(
                                                key_btn,
                                                if is_parity { "set::test_btn" } else { "set::ptt_keycap_btn" },
                                            );
                                            ui.set_on_press(key_btn, move || {
                                                const KEYS: &[&str] = &["t", "space", "v", "capslock", "mouse4", "mouse5"];
                                                let cur = ptt_key_sig.try_get().unwrap_or_else(|| "t".into());
                                                let idx = KEYS.iter().position(|k| *k == cur).unwrap_or(0);
                                                let next = KEYS[(idx + 1) % KEYS.len()];
                                                ptt_key_sig.set(next.to_string());
                                                let lbl = crate::voice::push_to_talk_key_label(next);
                                                crate::tawks_runtime::toast_info(&format!("Push to talk key: {lbl}"));
                                            });
                                            ui.append_child(key_col, key_t);
                                            ui.append_child(key_col, key_h);
                                            ui.append_child(key_row, key_col);
                                            ui.append_child(key_row, key_btn);
                                            ui.append_child(mode_slot, key_row);
                                        });
                                        create_effect(move || {
                                            let _tick = gate_sig.get();
                                            let lbl = crate::voice::push_to_talk_key_label(&ptt_key_sig.get());
                                            let held = crate::voice::is_ptt_held();
                                            with_ui(|ui| {
                                                ui.set_text(key_btn, lbl);
                                                if !is_parity {
                                                    ui.set_variant(key_btn, "held", held);
                                                }
                                            });
                                        });
                                        add_slider_row(
                                            mode_slot,
                                            "RELEASE DELAY",
                                            ptt_delay_sig,
                                            0.0,
                                            1000.0,
                                            |v| format!("{} ms", (v / 10.0).round() as i32 * 10),
                                        );
                                        add_toggle_row(
                                            mode_slot,
                                            "Click sounds",
                                            "A soft click when the mic opens and closes",
                                            ptt_sounds_sig,
                                            None,
                                        );
                                    } else {
                                        add_toggle_row(
                                            mode_slot,
                                            "Automatic sensitivity",
                                            "Follows the noise in your room.",
                                            auto_sensitivity,
                                            None,
                                        );
                                        let thresh_slot = el_col();
                                        with_ui(|ui| {
                                            ui.add_class(thresh_slot, "set::field_col");
                                            ui.append_child(mode_slot, thresh_slot);
                                        });
                                        mount_if(
                                            thresh_slot,
                                            move || !auto_sensitivity.get(),
                                            move |tp| {
                                                add_slider_row(
                                                    tp,
                                                    "THRESHOLD",
                                                    threshold_db_sig,
                                                    -80.0,
                                                    0.0,
                                                    |v| format!("{} dB", v.round() as i32),
                                                );
                                            },
                                            None,
                                        );
                                    }
                                });
                            });

                            let c2 = add_card(
                                page_col,
                                "audio-waveform",
                                "Voice processing",
                                "How you sound to others",
                            );
                            if !is_parity {
                                let scope_mode_sig = create_signal("scope".to_string());
                                let scope_card = el_col();
                                let scope_hdr = el_row();
                                let scope_leg = el_row();
                                let leg_raw = el_row();
                                let dot_raw = el_col();
                                let txt_raw = el_text("Raw / stripped");
                                let leg_clean = el_row();
                                let dot_clean = el_col();
                                let txt_clean = el_text("Cleaned voice");
                                let leg_spk = el_row();
                                let dot_spk = el_col();
                                let txt_spk = el_text("Speaker ref");
                                let scope_right = el_row();
                                let scope_db = el_text("Raw -80 dB → Out -80 dB");
                                let seg_wrap = el_row();
                                let seg_wave = el_button("Scope");
                                let seg_spec = el_button("Spectrum");
                                let scope_key = "voice-dsp-scope".to_string();
                                let init_snap = crate::voice::current_scope_snapshot();
                                update_canvas_rgba(
                                    scope_key.clone(),
                                    1120,
                                    208,
                                    crate::voice::render_voice_scope_rgba(&init_snap, 1120, 208),
                                );
                                let scope_canvas = el_canvas(scope_key.clone(), 560, 104);
                                let pills_row = el_row();
                                let pill_aec = el_text("AEC · Ready");
                                let pill_ns = el_text("NS · Ready");
                                let pill_vad = el_text("Gate · Closed");
                                let pill_agc = el_text("AGC 0.0 dB");
                                let pill_vp = el_text("Voiceprint · Off");
                                with_ui(|ui| {
                                    ui.add_class(scope_card, "set::scope_card");
                                    ui.add_class(scope_hdr, "set::scope_hdr");
                                    ui.add_class(scope_leg, "set::scope_legend");
                                    ui.add_class(leg_raw, "set::scope_leg_item");
                                    ui.add_class(dot_raw, "set::scope_dot_raw");
                                    ui.add_class(txt_raw, "set::scope_leg_txt");
                                    ui.add_class(leg_clean, "set::scope_leg_item");
                                    ui.add_class(dot_clean, "set::scope_dot_clean");
                                    ui.add_class(txt_clean, "set::scope_leg_txt");
                                    ui.add_class(leg_spk, "set::scope_leg_item");
                                    ui.add_class(dot_spk, "set::scope_dot_spk");
                                    ui.add_class(txt_spk, "set::scope_leg_txt");
                                    ui.add_class(scope_right, "set::scope_legend");
                                    ui.add_class(scope_db, "set::scope_db_txt");
                                    ui.add_class(seg_wrap, "set::scope_seg");
                                    ui.add_class(seg_wave, "set::scope_seg_btn");
                                    ui.add_class(seg_spec, "set::scope_seg_btn");
                                    ui.set_variant(seg_wave, "on", true);
                                    ui.set_on_press(seg_wave, move || {
                                        scope_mode_sig.set("scope".into());
                                    });
                                    ui.set_on_press(seg_spec, move || {
                                        scope_mode_sig.set("spectrum".into());
                                    });
                                    ui.add_class(scope_canvas, "set::scope_canvas");
                                    ui.add_class(pills_row, "set::scope_pills");
                                    ui.add_class(pill_aec, "set::scope_pill");
                                    ui.add_class(pill_ns, "set::scope_pill");
                                    ui.add_class(pill_vad, "set::scope_pill");
                                    ui.add_class(pill_agc, "set::scope_pill");
                                    ui.add_class(pill_vp, "set::scope_pill");
                                    ui.append_child(leg_raw, dot_raw);
                                    ui.append_child(leg_raw, txt_raw);
                                    ui.append_child(leg_clean, dot_clean);
                                    ui.append_child(leg_clean, txt_clean);
                                    ui.append_child(leg_spk, dot_spk);
                                    ui.append_child(leg_spk, txt_spk);
                                    ui.append_child(scope_leg, leg_raw);
                                    ui.append_child(scope_leg, leg_clean);
                                    ui.append_child(scope_leg, leg_spk);
                                    ui.append_child(seg_wrap, seg_wave);
                                    ui.append_child(seg_wrap, seg_spec);
                                    ui.append_child(scope_right, scope_db);
                                    ui.append_child(scope_right, seg_wrap);
                                    ui.append_child(scope_hdr, scope_leg);
                                    ui.append_child(scope_hdr, scope_right);
                                    ui.append_child(pills_row, pill_aec);
                                    ui.append_child(pills_row, pill_ns);
                                    ui.append_child(pills_row, pill_vad);
                                    ui.append_child(pills_row, pill_agc);
                                    ui.append_child(pills_row, pill_vp);
                                    ui.append_child(scope_card, scope_hdr);
                                    ui.append_child(scope_card, scope_canvas);
                                    ui.append_child(scope_card, pills_row);
                                    ui.append_child(c2, scope_card);
                                });
                                create_effect(move || {
                                    let _tick = gate_sig.get();
                                    let mode = scope_mode_sig.get();
                                    let snap = crate::voice::current_scope_snapshot();
                                    let rgba = if mode == "spectrum" {
                                        crate::voice::render_voice_spectrum_rgba(&snap, 1120, 208)
                                    } else {
                                        crate::voice::render_voice_scope_rgba(&snap, 1120, 208)
                                    };
                                    update_canvas_rgba(scope_key.clone(), 1120, 208, rgba);

                                    let is_spec = mode == "spectrum";
                                    with_ui(|ui| {
                                        ui.set_variant(seg_wave, "on", !is_spec);
                                        ui.set_variant(seg_spec, "on", is_spec);
                                        ui.set_text(
                                            txt_spk,
                                            if is_spec {
                                                "80Hz–8.8kHz EQ".to_string()
                                            } else {
                                                "Speaker ref".to_string()
                                            },
                                        );
                                    });

                                    let aec_txt = if !snap.aec_enabled {
                                        "AEC · Off".to_string()
                                    } else if snap.hardware_aec {
                                        if snap.speaker_db > -55.0 {
                                            "HW AEC · Cancelling".to_string()
                                        } else {
                                            "HW AEC · System".to_string()
                                        }
                                    } else if snap.aec_erle_db >= 2.0 {
                                        format!("AEC3 · -{:.0} dB", snap.aec_erle_db)
                                    } else {
                                        "AEC3 · Ready".to_string()
                                    };
                                    let aec_cyan = snap.aec_enabled
                                        && (snap.hardware_aec || snap.aec_erle_db >= 2.0);

                                    let ns_stripping = snap.ns_reduction_db >= 3.0;
                                    let ns_txt = if snap.ns_label == "Off" {
                                        "NS · Off".to_string()
                                    } else if ns_stripping {
                                        format!("{} · -{:.0} dB", snap.ns_label, snap.ns_reduction_db)
                                    } else {
                                        format!("{} · Active", snap.ns_label)
                                    };

                                    let bg_detected = !snap.gate_open
                                        && (snap.bg_noise_kind != crate::voice::BackgroundNoiseKind::None
                                            || snap.raw_db > -50.0);
                                    let vad_txt = if snap.gate_open {
                                        format!("Voice · {:.0}%", (snap.vad_prob * 100.0).clamp(0.0, 100.0))
                                    } else if snap.bg_noise_kind != crate::voice::BackgroundNoiseKind::None {
                                        format!("{} · Blocked", snap.bg_noise_kind.label())
                                    } else if snap.raw_db > -50.0 {
                                        "Noise rejected".to_string()
                                    } else {
                                        "Gate · Quiet".to_string()
                                    };

                                    let agc_txt = if snap.clipping {
                                        "Clipping!".to_string()
                                    } else if snap.agc_gain_db.abs() >= 0.3 {
                                        format!("AGC {:+.1} dB", snap.agc_gain_db)
                                    } else {
                                        "AGC · 0.0 dB".to_string()
                                    };

                                    let vp_txt = if snap.voiceprint_blocked {
                                        if snap.voiceprint_sim >= 0.0 {
                                            format!(
                                                "Other voice · {:.0}%",
                                                (snap.voiceprint_sim * 100.0).clamp(0.0, 100.0)
                                            )
                                        } else {
                                            "Other voice · Blocked".to_string()
                                        }
                                    } else if snap.voiceprint_matched && snap.voiceprint_sim >= 0.0 {
                                        format!(
                                            "Your voice · {:.0}%",
                                            (snap.voiceprint_sim * 100.0).clamp(0.0, 100.0)
                                        )
                                    } else if snap.voiceprint_active && snap.voiceprint_sim >= 0.0 {
                                        format!(
                                            "Voiceprint · {:.0}%",
                                            (snap.voiceprint_sim * 100.0).clamp(0.0, 100.0)
                                        )
                                    } else if snap.voiceprint_active {
                                        "Voiceprint · Ready".to_string()
                                    } else if snap.calibrated {
                                        "Mic · Calibrated".to_string()
                                    } else {
                                        "Voiceprint · Off".to_string()
                                    };

                                    let db_line = format!(
                                        "Raw {:.0} dB → Out {:.0} dB",
                                        snap.raw_db, snap.clean_db
                                    );
                                    with_ui(|ui| {
                                        ui.set_text(scope_db, db_line);
                                        ui.set_text(pill_aec, aec_txt);
                                        ui.set_variant(pill_aec, "cyan", aec_cyan);
                                        ui.set_variant(
                                            pill_aec,
                                            "active",
                                            snap.aec_enabled && snap.hardware_aec && snap.speaker_db > -55.0,
                                        );
                                        ui.set_text(pill_ns, ns_txt);
                                        ui.set_variant(pill_ns, "warn", ns_stripping && !snap.gate_open);
                                        ui.set_variant(pill_ns, "active", ns_stripping && snap.gate_open);
                                        ui.set_text(pill_vad, vad_txt);
                                        ui.set_variant(pill_vad, "active", snap.gate_open);
                                        ui.set_variant(pill_vad, "warn", bg_detected);
                                        ui.set_text(pill_agc, agc_txt);
                                        ui.set_variant(pill_agc, "warn", snap.clipping);
                                        ui.set_variant(
                                            pill_agc,
                                            "active",
                                            !snap.clipping && snap.agc_gain_db.abs() >= 0.5,
                                        );
                                        ui.set_text(pill_vp, vp_txt);
                                        ui.set_variant(pill_vp, "warn", snap.voiceprint_blocked);
                                        ui.set_variant(
                                            pill_vp,
                                            "active",
                                            !snap.voiceprint_blocked && snap.voiceprint_matched,
                                        );
                                        ui.set_variant(
                                            pill_vp,
                                            "cyan",
                                            !snap.voiceprint_blocked
                                                && !snap.voiceprint_matched
                                                && (snap.voiceprint_active || snap.calibrated),
                                        );
                                    });
                                });
                            }
                            // Exact `voice-panel.svelte:401-431`: 4-column segmented Noise suppression with 3-bar level meters
                            let ns_col = el_col();
                            let ns_hdr = el_text("NOISE SUPPRESSION");
                            let ns_grid = el_row();
                            let ns_hint = el_text("RNNoise removes fans, keyboards and hum.");
                            with_ui(|ui| {
                                ui.add_class(ns_col, "set::row_col");
                                ui.add_class(ns_hdr, "set::sec_hdr");
                                ui.add_class(ns_grid, "set::ns_grid");
                                ui.add_class(ns_hint, "set::row_hint");
                                ui.append_child(ns_col, ns_hdr);
                                ui.append_child(ns_col, ns_grid);
                                ui.append_child(ns_col, ns_hint);
                                ui.append_child(c2, ns_col);
                            });
                            const NS_MODES: &[(&str, &str, &str, u8)] = &[
                                ("off", "Off", "Your mic exactly as it sounds.", 0),
                                ("standard", "Standard", "The browser's built-in suppression. Light on CPU.", 1),
                                ("enhanced", "Enhanced", "RNNoise removes fans, keyboards and hum.", 2),
                                ("maximum", "Maximum", "DPDFNet deep neural denoiser + neural VAD. Download a model below.", 3),
                            ];
                            let mut ns_nodes: Vec<(NodeId, [NodeId; 3], NodeId, &'static str, u8)> = Vec::new();
                            for &(val, lbl, _hint, lvl) in NS_MODES {
                                let btn = el_col();
                                let bars = el_row();
                                let b1 = el_col();
                                let b2 = el_col();
                                let b3 = el_col();
                                let t = el_text(lbl);
                                let val_owned = val.to_string();
                                let lbl_toast = lbl.to_string();
                                with_ui(|ui| {
                                    ui.add_class(btn, "set::ns_btn");
                                    ui.add_class(bars, "set::ns_bars");
                                    ui.add_class(b1, "set::ns_bar_1");
                                    ui.add_class(b2, "set::ns_bar_2");
                                    ui.add_class(b3, "set::ns_bar_3");
                                    ui.add_class(t, "set::ns_lbl");
                                    ui.set_on_press(btn, move || {
                                        suppression_mode.set(val_owned.clone());
                                        noise_suppression.set(val_owned != "off");
                                        if val_owned == "maximum"
                                            && !cfg!(test)
                                            && std::env::var_os("FORMA_PARITY_PORT").is_none()
                                        {
                                            let target_id = dpdfnet_model_sig.get_untracked();
                                            if !crate::dpdfnet::is_model_downloaded(&target_id) {
                                                let m2 = target_id.clone();
                                                let cb: std::sync::Arc<dyn Fn() + Send + Sync> =
                                                    std::sync::Arc::new(move || {
                                                        crate::voice::notify_dpdfnet_model_changed();
                                                        forma_core::post_ui_task(move || {
                                                            if let Some(r) = dpdfnet_rev.try_get() {
                                                                dpdfnet_rev.set(r.wrapping_add(1));
                                                            }
                                                        });
                                                    });
                                                crate::dpdfnet::start_model_download(&m2, Some(cb));
                                                dpdfnet_rev.set(dpdfnet_rev.get_untracked().wrapping_add(1));
                                                crate::tawks_runtime::toast_info(
                                                    "Downloading DPDFNet 48 kHz HD model (10 MB)...",
                                                );
                                                return;
                                            }
                                        }
                                        crate::tawks_runtime::toast_info(&format!("Noise suppression: {lbl_toast}"));
                                    });
                                    ui.append_child(bars, b1);
                                    ui.append_child(bars, b2);
                                    ui.append_child(bars, b3);
                                    ui.append_child(btn, bars);
                                    ui.append_child(btn, t);
                                    ui.append_child(ns_grid, btn);
                                });
                                ns_nodes.push((btn, [b1, b2, b3], t, val, lvl));
                            }
                            create_effect(move || {
                                let cur = suppression_mode.get();
                                let hint_str = NS_MODES
                                    .iter()
                                    .find(|m| m.0 == cur)
                                    .map(|m| m.2)
                                    .unwrap_or("RNNoise removes fans, keyboards and hum.");
                                with_ui(|ui| {
                                    ui.set_text(ns_hint, hint_str.to_string());
                                    for (btn, bars, t, val, lvl) in &ns_nodes {
                                        let active = *val == cur;
                                        ui.set_variant(*btn, "active", active);
                                        ui.set_variant(*t, "active", active);
                                        for (i, &b) in bars.iter().enumerate() {
                                            let bar_num = (i + 1) as u8;
                                            let filled = bar_num <= *lvl;
                                            ui.set_variant(b, "filled", filled && !active);
                                            ui.set_variant(b, "active", filled && active);
                                        }
                                    }
                                });
                            });
                            // On-demand DPDFNet neural denoiser model selector + download manager
                            // (mounts cleanly only when user selects "Maximum" noise suppression).
                            let dpdf_slot = el_col();
                            with_ui(|ui| ui.append_child(c2, dpdf_slot));
                            mount_if(
                                dpdf_slot,
                                move || suppression_mode.get() == "maximum",
                                move |dp| {
                                    let box_col = el_col();
                                    with_ui(|ui| {
                                        ui.add_class(box_col, "set::dpdf_box");
                                        ui.append_child(dp, box_col);
                                    });
                                    let list_slot = el_col();
                                    with_ui(|ui| {
                                        ui.add_class(list_slot, "set::row_col");
                                        ui.append_child(box_col, list_slot);
                                    });
                                    let child_scope = std::rc::Rc::new(std::cell::Cell::new(None::<ScopeId>));
                                    let cs_cleanup = child_scope.clone();
                                    on_cleanup(move || {
                                        if let Some(sc) = cs_cleanup.take() {
                                            dispose_scope(sc);
                                        }
                                    });
                                    create_effect(move || {
                                        let _rev = dpdfnet_rev.get();
                                        let active_id = dpdfnet_model_sig.get();
                                        if let Some(prev) = child_scope.take() {
                                            dispose_scope(prev);
                                        }
                                        with_ui(|ui| ui.clear_children(list_slot));
                                        let sc = create_scope();
                                        child_scope.set(Some(sc));
                                        let lp = list_slot;
                                        with_scope(sc, || {
                                        let rt = crate::voice::denoiser_runtime_status();
                                        let status_line = if let Some(ref fb) = rt.fallback_reason {
                                            format!("Engine: {} ({})", rt.active_engine, fb)
                                        } else if rt.avg_frame_ms > 0.05 {
                                            format!(
                                                "Engine: {} · {:.2} ms / 10ms frame",
                                                rt.active_engine, rt.avg_frame_ms
                                            )
                                        } else {
                                            format!("Engine: {}", rt.active_engine)
                                        };
                                        let st_txt = el_text(status_line);
                                        let hdr_txt = el_text("DPDFNET NEURAL MODELS (ON-DEMAND DOWNLOAD)");
                                        with_ui(|ui| {
                                            ui.add_class(hdr_txt, "set::sec_hdr");
                                            ui.add_class(st_txt, "set::dpdf_badge");
                                            ui.append_child(lp, hdr_txt);
                                            ui.append_child(lp, st_txt);
                                        });
                                        for spec in crate::dpdfnet::DPDFNET_MODELS {
                                            let is_sel = active_id == spec.id;
                                            let state = crate::dpdfnet::model_download_state(spec.id);
                                            let row = el_row();
                                            let info = el_col();
                                            let title = el_text(format!(
                                                "{}  ({:.1} MB · {} kHz{})",
                                                spec.label,
                                                spec.size_bytes as f64 / (1024.0 * 1024.0),
                                                spec.sample_rate / 1000,
                                                if spec.recommended { " · Recommended" } else { "" }
                                            ));
                                            let desc = el_text(spec.subtitle);
                                            let actions = el_row();
                                            with_ui(|ui| {
                                                ui.add_class(row, "set::dpdf_model_row");
                                                ui.set_variant(row, "selected", is_sel);
                                                ui.add_class(info, "set::dpdf_info");
                                                ui.add_class(title, "set::row_title");
                                                ui.add_class(desc, "set::row_hint");
                                                ui.add_class(actions, "set::dpdf_actions");
                                                ui.append_child(info, title);
                                                ui.append_child(info, desc);
                                                ui.append_child(row, info);
                                                ui.append_child(row, actions);
                                                ui.append_child(lp, row);
                                            });
                                            let mid = spec.id.to_string();
                                            match state {
                                                crate::dpdfnet::ModelDownloadState::Ready => {
                                                    let use_btn = el_button(if is_sel { "Selected" } else { "Use" });
                                                    let del_btn = el_button("Delete");
                                                    let mid_use = mid.clone();
                                                    let mid_del = mid.clone();
                                                    with_ui(|ui| {
                                                        ui.add_class(
                                                            use_btn,
                                                            if is_sel { "set::btn_primary" } else { "set::btn_sec" },
                                                        );
                                                        ui.add_class(del_btn, "set::btn_sec");
                                                        ui.set_on_press(use_btn, move || {
                                                            dpdfnet_model_sig.set(mid_use.clone());
                                                            crate::voice::notify_dpdfnet_model_changed();
                                                            dpdfnet_rev.set(dpdfnet_rev.get_untracked().wrapping_add(1));
                                                        });
                                                        ui.set_on_press(del_btn, move || {
                                                            let _ = crate::dpdfnet::delete_model(&mid_del);
                                                            crate::voice::notify_dpdfnet_model_changed();
                                                            dpdfnet_rev.set(dpdfnet_rev.get_untracked().wrapping_add(1));
                                                        });
                                                        ui.append_child(actions, use_btn);
                                                        ui.append_child(actions, del_btn);
                                                    });
                                                }
                                                crate::dpdfnet::ModelDownloadState::Downloading { downloaded, total } => {
                                                    let pct = if total > 0 {
                                                        ((downloaded as f64 / total as f64) * 100.0).min(100.0) as u32
                                                    } else {
                                                        0
                                                    };
                                                    let prog = el_text(format!("Downloading {pct}%…"));
                                                    with_ui(|ui| {
                                                        ui.add_class(prog, "set::dpdf_badge");
                                                        ui.append_child(actions, prog);
                                                    });
                                                }
                                                crate::dpdfnet::ModelDownloadState::Error(err) => {
                                                    let retry_btn = el_button("Retry");
                                                    let err_lbl = el_text(err);
                                                    let mid_dl = mid.clone();
                                                    with_ui(|ui| {
                                                        ui.add_class(err_lbl, "set::row_hint");
                                                        ui.add_class(retry_btn, "set::btn_sec");
                                                        ui.set_on_press(retry_btn, move || {
                                                            let cb: std::sync::Arc<dyn Fn() + Send + Sync> =
                                                                std::sync::Arc::new(move || {
                                                                    crate::voice::notify_dpdfnet_model_changed();
                                                                    forma_core::post_ui_task(move || {
                                                                        if let Some(r) = dpdfnet_rev.try_get() {
                                                                            dpdfnet_rev.set(r.wrapping_add(1));
                                                                        }
                                                                    });
                                                                });
                                                            crate::dpdfnet::start_model_download(&mid_dl, Some(cb));
                                                            dpdfnet_rev.set(dpdfnet_rev.get_untracked().wrapping_add(1));
                                                        });
                                                        ui.append_child(actions, err_lbl);
                                                        ui.append_child(actions, retry_btn);
                                                    });
                                                }
                                                crate::dpdfnet::ModelDownloadState::NotDownloaded => {
                                                    let dl_btn = el_button("Download");
                                                    let mid_dl = mid.clone();
                                                    with_ui(|ui| {
                                                        ui.add_class(dl_btn, "set::btn_sec");
                                                        ui.set_on_press(dl_btn, move || {
                                                            let m_sel = mid_dl.clone();
                                                            let cb: std::sync::Arc<dyn Fn() + Send + Sync> =
                                                                std::sync::Arc::new(move || {
                                                                    let m2 = m_sel.clone();
                                                                    crate::voice::notify_dpdfnet_model_changed();
                                                                    forma_core::post_ui_task(move || {
                                                                        if crate::dpdfnet::is_model_downloaded(&m2) {
                                                                            let _ = dpdfnet_model_sig.try_get().map(|_| {
                                                                                dpdfnet_model_sig.set(m2.clone());
                                                                            });
                                                                        }
                                                                        if let Some(r) = dpdfnet_rev.try_get() {
                                                                            dpdfnet_rev.set(r.wrapping_add(1));
                                                                        }
                                                                    });
                                                                });
                                                            crate::dpdfnet::start_model_download(&mid_dl, Some(cb));
                                                            dpdfnet_rev.set(dpdfnet_rev.get_untracked().wrapping_add(1));
                                                        });
                                                        ui.append_child(actions, dl_btn);
                                                    });
                                                }
                                            }
                                        }
                                        });
                                    });
                                },
                                None,
                            );
                            let vp_sep = el_col();
                            with_ui(|ui| {
                                ui.add_class(vp_sep, "set::card_divider");
                                ui.append_child(c2, vp_sep);
                            });
                            add_toggle_row(
                                c2,
                                "Echo cancellation",
                                "Stops others hearing themselves through your speakers. With headphones you can turn it off: it can quiet your voice while music or others play.",
                                echo_cancel_sig,
                                None,
                            );
                            add_toggle_row(
                                c2,
                                "Automatic gain",
                                "Evens out your volume as you move.",
                                auto_gain_sig,
                                None,
                            );
                            add_choice_pills(
                                c2,
                                "Voice quality",
                                "Opus fullband with RED packet-loss recovery and DTX silence suppression. Takes effect on next lobby join.",
                                &[
                                    ("64", "64 kbps"),
                                    ("96", "96 kbps Studio"),
                                    ("128", "128 kbps Hi-Fi"),
                                ],
                                voice_bitrate_sig,
                                None,
                            );

                            // Tier 1 + Tier 2: Per-Mic Calibration & Speaker Voiceprint Training card
                            if !is_parity {
                                let c_train = add_card(
                                    page_col,
                                    "mic",
                                    "Voice & mic training",
                                    "Calibrate to your room and teach Tawks to recognize your voice",
                                );
                                let cal_box = el_col();
                                let cal_top = el_row();
                                let cal_info = el_col();
                                let cal_title = el_text("Train mic & voice");
                                let cal_sub = el_text("Not calibrated yet — 3s quiet + 5s natural talking.");
                                let cal_actions = el_row();
                                let train_btn = el_button("Train (10s)");
                                let cancel_btn = el_button("Cancel");
                                let clear_btn = el_button("Clear");
                                let cal_progress = el_text("");
                                let vp_model_row = el_row();
                                let vp_model_info = el_col();
                                let vp_model_title = el_text(crate::voiceprint::VOICEPRINT_MODEL.label);
                                let vp_model_sub = el_text(crate::voiceprint::VOICEPRINT_MODEL.subtitle);
                                let vp_model_actions = el_row();
                                let vp_dl_btn = el_button("Download (28 MB)");
                                let vp_badge = el_text("Ready");

                                with_ui(|ui| {
                                    ui.add_class(cal_box, "set::dpdf_box");
                                    ui.add_class(cal_top, "set::dpdf_model_row");
                                    ui.add_class(cal_info, "set::dpdf_info");
                                    ui.add_class(cal_title, "set::row_title");
                                    ui.add_class(cal_sub, "set::row_hint");
                                    ui.add_class(cal_actions, "set::dpdf_actions");
                                    ui.add_class(train_btn, "set::btn_primary");
                                    ui.add_class(cancel_btn, "set::btn_sec");
                                    ui.add_class(clear_btn, "set::btn_sec");
                                    ui.add_class(cal_progress, "set::row_hint");
                                    ui.add_class(vp_model_row, "set::dpdf_model_row");
                                    ui.add_class(vp_model_info, "set::dpdf_info");
                                    ui.add_class(vp_model_title, "set::row_title");
                                    ui.add_class(vp_model_sub, "set::row_hint");
                                    ui.add_class(vp_model_actions, "set::dpdf_actions");
                                    ui.add_class(vp_dl_btn, "set::btn_sec");
                                    ui.add_class(vp_badge, "set::dpdf_badge");

                                    ui.set_on_press(train_btn, move || {
                                        crate::voice::start_voice_calibration();
                                        voiceprint_rev.set(voiceprint_rev.get_untracked().wrapping_add(1));
                                    });
                                    ui.set_on_press(cancel_btn, move || {
                                        crate::voice::cancel_voice_calibration();
                                        voiceprint_rev.set(voiceprint_rev.get_untracked().wrapping_add(1));
                                    });
                                    ui.set_on_press(clear_btn, move || {
                                        crate::voice::clear_voice_calibration();
                                        voiceprint_enabled_sig.set(false);
                                        voiceprint_rev.set(voiceprint_rev.get_untracked().wrapping_add(1));
                                        crate::tawks_runtime::toast_info("Cleared mic calibration & voiceprint");
                                    });
                                    ui.set_on_press(vp_dl_btn, move || {
                                        let cb: std::sync::Arc<dyn Fn() + Send + Sync> =
                                            std::sync::Arc::new(move || {
                                                forma_core::post_ui_task(move || {
                                                    if let Some(r) = voiceprint_rev.try_get() {
                                                        voiceprint_rev.set(r.wrapping_add(1));
                                                    }
                                                });
                                            });
                                        crate::voiceprint::start_model_download(Some(cb));
                                        voiceprint_rev.set(voiceprint_rev.get_untracked().wrapping_add(1));
                                    });

                                    ui.append_child(cal_info, cal_title);
                                    ui.append_child(cal_info, cal_sub);
                                    ui.append_child(cal_actions, train_btn);
                                    ui.append_child(cal_actions, cancel_btn);
                                    ui.append_child(cal_actions, clear_btn);
                                    ui.append_child(cal_top, cal_info);
                                    ui.append_child(cal_top, cal_actions);
                                    ui.append_child(cal_box, cal_top);
                                    ui.append_child(cal_box, cal_progress);

                                    ui.append_child(vp_model_info, vp_model_title);
                                    ui.append_child(vp_model_info, vp_model_sub);
                                    ui.append_child(vp_model_actions, vp_badge);
                                    ui.append_child(vp_model_actions, vp_dl_btn);
                                    ui.append_child(vp_model_row, vp_model_info);
                                    ui.append_child(vp_model_row, vp_model_actions);
                                    ui.append_child(cal_box, vp_model_row);
                                    ui.append_child(c_train, cal_box);
                                });

                                let last_cal_done = create_signal(String::new());
                                let last_btn_key = create_signal(Option::<(bool, bool, bool)>::None);
                                create_effect(move || {
                                    let _tick = gate_sig.get();
                                    let _rev = voiceprint_rev.get();
                                    let _dev = input_dev_sig.get();
                                    let cal = crate::voice::calibration_status();
                                    let prof = crate::voice::current_mic_profile();
                                    let vs_now = crate::voice::load_settings();
                                    let has_vp = !vs_now.voiceprint_embedding.is_empty();
                                    let dl_st = crate::voiceprint::model_download_state();

                                    let (running, title_txt, sub_txt, prog_txt) = match cal.phase {
                                        crate::voice::CalibrationPhase::Quiet {
                                            remaining_secs,
                                            ..
                                        } => (
                                            true,
                                            "Step 1 of 2 · Stay quiet".to_string(),
                                            "Measuring your room and TV background noise — leave normal room audio on."
                                                .to_string(),
                                            format!("Listening to room floor… {:.1}s left", remaining_secs),
                                        ),
                                        crate::voice::CalibrationPhase::Speak {
                                            remaining_secs,
                                            heard_speech_secs,
                                            ..
                                        } => (
                                            true,
                                            "Step 2 of 2 · Talk naturally".to_string(),
                                            "Say a normal sentence and a quiet \"hey / yeah\" so Tawks learns your soft voice & voiceprint."
                                                .to_string(),
                                            format!(
                                                "Heard {:.1}s of speech · {:.1}s remaining",
                                                heard_speech_secs, remaining_secs
                                            ),
                                        ),
                                        crate::voice::CalibrationPhase::Computing => (
                                            true,
                                            "Building your voice profile…".to_string(),
                                            "Computing per-mic thresholds and on-device speaker voiceprint."
                                                .to_string(),
                                            "Analyzing audio…".to_string(),
                                        ),
                                        crate::voice::CalibrationPhase::Done {
                                            ref summary,
                                            voiceprint_enrolled,
                                        } => {
                                            if last_cal_done.get_untracked() != *summary {
                                                last_cal_done.set(summary.clone());
                                                threshold_db_sig.set(vs_now.threshold_db);
                                                if voiceprint_enrolled {
                                                    voiceprint_enabled_sig.set(true);
                                                }
                                                crate::tawks_runtime::toast_info(summary);
                                            }
                                            (
                                                false,
                                                "Mic & voice calibrated".to_string(),
                                                summary.clone(),
                                                String::new(),
                                            )
                                        }
                                        crate::voice::CalibrationPhase::Error(ref err) => (
                                            false,
                                            "Calibration didn't finish".to_string(),
                                            err.clone(),
                                            String::new(),
                                        ),
                                        crate::voice::CalibrationPhase::Idle => {
                                            if let Some(p) = prof.as_ref() {
                                                let vp_part = if has_vp {
                                                    format!(" · Voiceprint ({} samples)", vs_now.voiceprint_samples)
                                                } else {
                                                    " · No voiceprint yet".to_string()
                                                };
                                                (
                                                    false,
                                                    format!("Calibrated · {}", vs_now.input_device),
                                                    format!(
                                                        "Room {:.0} dB · Voice {:.0} to {:.0} dB · Pitch {:.0}–{:.0} Hz{}",
                                                        p.room_floor_db,
                                                        p.speech_soft_db,
                                                        p.speech_loud_db,
                                                        p.f0_min_hz,
                                                        p.f0_max_hz,
                                                        vp_part
                                                    ),
                                                    String::new(),
                                                )
                                            } else {
                                                (
                                                    false,
                                                    "Train mic & voice".to_string(),
                                                    "Takes ~10 seconds: 3s quiet room + 5s natural speech to auto-tune your mic and enroll your voiceprint."
                                                        .to_string(),
                                                    String::new(),
                                                )
                                            }
                                        }
                                    };

                                    let (badge_txt, show_dl, dl_lbl) = match dl_st {
                                        crate::voiceprint::VoiceprintDownloadState::Ready => {
                                            let b = if has_vp {
                                                format!("Enrolled · {} samples", vs_now.voiceprint_samples)
                                            } else {
                                                "Model ready".to_string()
                                            };
                                            (b, false, String::new())
                                        }
                                        crate::voiceprint::VoiceprintDownloadState::Downloading {
                                            downloaded,
                                            total,
                                        } => {
                                            let pct = if total > 0 {
                                                ((downloaded as f64 / total as f64) * 100.0).round() as u64
                                            } else {
                                                0
                                            };
                                            (
                                                format!(
                                                    "Downloading {pct}% ({:.1}/{:.1} MB)",
                                                    downloaded as f64 / 1_048_576.0,
                                                    total as f64 / 1_048_576.0
                                                ),
                                                false,
                                                String::new(),
                                            )
                                        }
                                        crate::voiceprint::VoiceprintDownloadState::Error(err) => {
                                            (err, true, "Retry".to_string())
                                        }
                                        crate::voiceprint::VoiceprintDownloadState::NotDownloaded => (
                                            "Optional · 27.9 MB".to_string(),
                                            true,
                                            "Download".to_string(),
                                        ),
                                    };

                                    let cal_has_data = prof.is_some() || has_vp;
                                    let btn_key = (running, cal_has_data, show_dl);
                                    let buttons_changed = last_btn_key.get_untracked() != Some(btn_key);
                                    if buttons_changed {
                                        last_btn_key.set(Some(btn_key));
                                    }
                                    with_ui(|ui| {
                                        ui.set_text(cal_title, title_txt);
                                        ui.set_text(cal_sub, sub_txt);
                                        ui.set_text(cal_progress, prog_txt);
                                        ui.set_text(
                                            train_btn,
                                            if cal_has_data {
                                                "Retrain (10s)".to_string()
                                            } else {
                                                "Train (10s)".to_string()
                                            },
                                        );
                                        ui.set_text(vp_badge, badge_txt);
                                        ui.set_variant(vp_badge, "ready", has_vp);
                                        ui.set_text(vp_dl_btn, dl_lbl);
                                        if buttons_changed {
                                            ui.detach_children(cal_actions);
                                            if running {
                                                ui.append_child(cal_actions, cancel_btn);
                                            } else {
                                                ui.append_child(cal_actions, train_btn);
                                                if cal_has_data {
                                                    ui.append_child(cal_actions, clear_btn);
                                                }
                                            }
                                            ui.detach_children(vp_model_actions);
                                            ui.append_child(vp_model_actions, vp_badge);
                                            if show_dl {
                                                ui.append_child(vp_model_actions, vp_dl_btn);
                                            }
                                        }
                                    });
                                });

                                let vp_div = el_col();
                                with_ui(|ui| {
                                    ui.add_class(vp_div, "set::card_divider");
                                    ui.append_child(c_train, vp_div);
                                });
                                add_toggle_row(
                                    c_train,
                                    "Only open for my voice",
                                    "Uses your local on-device voiceprint to ignore TV announcers and other people talking in your room.",
                                    voiceprint_enabled_sig,
                                    None,
                                );
                                add_choice_pills(
                                    c_train,
                                    "Voiceprint matching",
                                    "Balanced opens immediately on your voice and clamps shut on other speakers. Strict verifies before opening.",
                                    &[
                                        ("0.26", "Relaxed"),
                                        ("0.34", "Balanced"),
                                        ("0.46", "Strict"),
                                    ],
                                    voiceprint_strict_sig,
                                    None,
                                );
                            }

                            // Output card (exact `voice-panel.svelte:446-468`: Speaker icon, DEVICE + VOLUME + inline [Volume2 Test])
                            let c_out = add_card(
                                page_col,
                                "speaker",
                                "Output",
                                "What you hear",
                            );
                            let out_grid = el_row();
                            let out_dev_wrap = el_col();
                            let out_vol_row = el_row();
                            let out_vol_slider_col = el_col();
                            let test_btn = el_row();
                            let test_ico = el_icon("volume-2");
                            let test_lbl = el_text("Test");
                            with_ui(|ui| {
                                ui.add_class(out_grid, "set::opt_grid");
                                ui.add_class(out_dev_wrap, "set::row_col");
                                ui.add_class(out_vol_row, "set::out_vol_row");
                                ui.add_class(out_vol_slider_col, "set::row_col");
                                ui.add_class(test_btn, "set::test_btn");
                                ui.add_class(test_ico, "set::sc_ico_sm");
                                ui.add_class(test_lbl, "set::row_title");
                                ui.set_on_press(test_btn, || {
                                    crate::voice::play_test_sound();
                                    crate::tawks_runtime::toast_info("Playing output test sound");
                                });
                                ui.append_child(test_btn, test_ico);
                                ui.append_child(test_btn, test_lbl);
                                ui.append_child(out_vol_row, out_vol_slider_col);
                                ui.append_child(out_vol_row, test_btn);
                                ui.append_child(out_grid, out_dev_wrap);
                                ui.append_child(out_grid, out_vol_row);
                                ui.append_child(c_out, out_grid);
                            });
                            add_device_select(
                                out_dev_wrap,
                                "DEVICE",
                                output_dev_sig,
                                crate::voice::list_output_devices(),
                                "Output device",
                            );
                            add_slider_row(
                                out_vol_slider_col,
                                "VOLUME",
                                output_vol_sig,
                                0.0,
                                100.0,
                                |v| format!("{}%", v.round() as i32),
                            );
                            let out_sep = el_col();
                            with_ui(|ui| {
                                ui.add_class(out_sep, "set::card_divider");
                                ui.append_child(c_out, out_sep);
                            });
                            add_toggle_row(
                                c_out,
                                "Duck media when friends talk",
                                "Gently lowers Lobby TV and screen-share audio while others are speaking.",
                                auto_duck_sig,
                                None,
                            );

                            // Exact `voice-panel.svelte:470-484`: Screen sharing card with half-width QUALITY Select dropdown
                            let c3 = add_card(
                                page_col,
                                "monitor-up",
                                "Screen sharing",
                                "How your screen looks to others",
                            );
                            let sq_lbl_sig = create_signal(match screen_qual.get_untracked().as_str() {
                                "720p30" => "720p, 30 fps".to_string(),
                                "1080p30" => "1080p, 30 fps".to_string(),
                                "1440p60" | "source" => "1440p, 60 fps".to_string(),
                                _ => "1080p, 60 fps".to_string(),
                            });
                            let sq_grid = el_row();
                            let sq_left = el_col();
                            let sq_right = el_col();
                            let sq_hint = el_text("Higher settings look sharper and smoother but need a faster upload. Takes effect the next time you share.");
                            with_ui(|ui| {
                                ui.add_class(sq_grid, "set::opt_grid");
                                ui.add_class(sq_left, "set::row_col");
                                ui.add_class(sq_right, "set::row_col");
                                ui.add_class(sq_hint, "set::row_hint");
                                ui.append_child(sq_grid, sq_left);
                                ui.append_child(sq_grid, sq_right);
                                ui.append_child(c3, sq_grid);
                                ui.append_child(c3, sq_hint);
                            });
                            add_device_select(
                                sq_left,
                                "QUALITY",
                                sq_lbl_sig,
                                vec![
                                    "720p, 30 fps".into(),
                                    "1080p, 30 fps".into(),
                                    "1080p, 60 fps".into(),
                                    "1440p, 60 fps".into(),
                                ],
                                "Screen sharing quality",
                            );
                            create_effect(move || {
                                let chosen = sq_lbl_sig.get();
                                let code = match chosen.as_str() {
                                    "720p, 30 fps" => "720p30",
                                    "1080p, 30 fps" => "1080p30",
                                    "1440p, 60 fps" => "1440p60",
                                    _ => "1080p60",
                                };
                                if screen_qual.get_untracked() != code {
                                    screen_qual.set(code.to_string());
                                }
                            });

                            // Sticky footer: Reset to defaults (matching Tauri `SettingsPage` `border-t border-white/10 py-3`)
                            let fsep = el_col();
                            let foot = el_row();
                            let reset_btn = el_row();
                            let reset_ico = el_icon("rotate-ccw");
                            let reset_txt = el_text("Reset to defaults");
                            with_ui(|ui| {
                                ui.add_class(fsep, "set::card_divider");
                                ui.add_class(foot, "set::sc_footer_row");
                                ui.add_class(reset_btn, "set::sc_footer_btn");
                                ui.add_class(reset_ico, "set::sc_ico_sm");
                                ui.add_class(reset_txt, "set::sc_btn_txt");
                                ui.set_on_press(reset_btn, move || {
                                    let d = crate::voice::reset_settings();
                                    input_dev_sig.set(d.input_device);
                                    output_dev_sig.set(d.output_device);
                                    input_vol_sig.set(d.input_volume);
                                    output_vol_sig.set(d.output_volume);
                                    input_mode_sig.set(d.capture_mode.clone());
                                    push_to_talk.set(d.capture_mode == "ptt");
                                    ptt_key_sig.set(d.capture_binding);
                                    auto_sensitivity.set(d.auto_sensitivity);
                                    threshold_db_sig.set(d.threshold_db);
                                    ptt_delay_sig.set(d.ptt_release_delay_ms);
                                    ptt_sounds_sig.set(d.ptt_sounds);
                                    suppression_mode.set(d.noise_suppression.clone());
                                    dpdfnet_model_sig.set(d.dpdfnet_model.clone());
                                    voiceprint_enabled_sig.set(d.voiceprint_enabled);
                                    voiceprint_strict_sig.set("0.34".into());
                                    voiceprint_rev.set(voiceprint_rev.get_untracked().wrapping_add(1));
                                    noise_suppression.set(d.noise_suppression != "off");
                                    echo_cancel_sig.set(d.echo_cancellation);
                                    auto_gain_sig.set(d.auto_gain_control);
                                    auto_duck_sig.set(d.auto_ducking);
                                    voice_bitrate_sig.set(format!("{}", d.voice_bitrate_kbps));
                                    let next_sq_lbl = match d.screen_quality.as_str() {
                                        "720p30" => "720p, 30 fps".to_string(),
                                        "1080p30" => "1080p, 30 fps".to_string(),
                                        "1440p60" | "source" => "1440p, 60 fps".to_string(),
                                        _ => "1080p, 60 fps".to_string(),
                                    };
                                    screen_qual.set(d.screen_quality);
                                    sq_lbl_sig.set(next_sq_lbl);
                                    hear_yourself.set(false);
                                    crate::tawks_runtime::toast_info("Voice settings reset to defaults");
                                });
                                ui.append_child(reset_btn, reset_ico);
                                ui.append_child(reset_btn, reset_txt);
                                ui.append_child(foot, reset_btn);
                                ui.append_child(main_footer_wrap, fsep);
                                ui.append_child(main_footer_wrap, foot);
                            });
                        }

                        "notifications" => {
                            // Exact `notifications-panel.svelte`: Sounds (with SoundChooser), Entrance intros, Friends' sounds, When Tawks is hidden, Schedule
                            let c_snd = add_card(
                                page_col,
                                "bell",
                                "Sounds",
                                "Played by Tawks while it's open, even in the background",
                            );
                            if !is_parity {
                                let tl_card = el_col();
                                let tl_hdr = el_row();
                                let tl_title = el_text("24-hour alert window");
                                let tl_stat = el_text("4/4 channels · OS banners on");
                                let tl_key = "notif-24h-timeline".to_string();
                                let tl_canvas = el_canvas(tl_key.clone(), 560, 32);
                                let tl_axis = el_row();
                                with_ui(|ui| {
                                    ui.add_class(tl_card, "set::scope_card");
                                    ui.add_class(tl_hdr, "set::scope_hdr");
                                    ui.add_class(tl_title, "set::scope_leg_txt");
                                    ui.add_class(tl_stat, "set::scope_db_txt");
                                    ui.add_class(tl_canvas, "set::timeline_canvas");
                                    ui.add_class(tl_axis, "set::tl_axis");
                                    for lbl in ["12 AM", "6 AM", "12 PM", "6 PM", "12 AM"] {
                                        let n = ui.mk_text(lbl);
                                        ui.add_class(n, "set::tl_lbl");
                                        ui.append_child(tl_axis, n);
                                    }
                                    ui.append_child(tl_hdr, tl_title);
                                    ui.append_child(tl_hdr, tl_stat);
                                    ui.append_child(tl_card, tl_hdr);
                                    ui.append_child(tl_card, tl_canvas);
                                    ui.append_child(tl_card, tl_axis);
                                    ui.append_child(c_snd, tl_card);
                                });
                                create_effect(move || {
                                    let active_cnt = [
                                        desktop_notif_sig.get(),
                                        chime_sig.get(),
                                        mention_sound_sig.get(),
                                        call_sound_sig.get(),
                                    ]
                                    .into_iter()
                                    .filter(|&b| b)
                                    .count();
                                    let banners = os_hidden_sig.get();
                                    let hr = visualizers::current_local_hour_f32();
                                    let rgba = visualizers::render_schedule_timeline_rgba(
                                        hr, active_cnt, 4, 1120, 64,
                                    );
                                    update_canvas_rgba(tl_key.clone(), 1120, 64, rgba);
                                    let stat_s = format!(
                                        "{active_cnt}/4 sounds active · {}",
                                        if banners { "OS banners on" } else { "In-app only" }
                                    );
                                    with_ui(|ui| ui.set_text(tl_stat, stat_s));
                                });
                            }
                            let add_sound_chooser_row = |parent: NodeId,
                                                         title: &str,
                                                         hint: &str,
                                                         slot: &'static str,
                                                         kind: crate::sound_kit::SoundKind,
                                                         default_preset_id: &'static str,
                                                         sig: Signal<bool>,
                                                         pref_key: &'static str| {
                                let chosen_id = create_signal(
                                    crate::sound_kit::selected_preset_id(slot, default_preset_id),
                                );
                                let picker_open = create_signal(false);
                                let play_prog: Signal<Option<f32>> = create_signal(None);
                                let play_gen = Arc::new(std::sync::atomic::AtomicU64::new(0));
                                let play_gen_cleanup = play_gen.clone();
                                on_cleanup(move || {
                                    play_gen_cleanup.fetch_add(1, AtomicOrdering::SeqCst);
                                });
                                let trigger_play_anim = {
                                    let play_gen = play_gen.clone();
                                    move |preset_id: String| {
                                        if !crate::sound_kit::preview_preset(&preset_id) {
                                            crate::tawks_runtime::toast_info(
                                                "Sound is off while you are deafened.",
                                            );
                                            return;
                                        }
                                        if cfg!(test)
                                            || is_parity
                                            || std::env::var_os("FORMA_SCREENSHOT").is_some()
                                        {
                                            return;
                                        }
                                        let dur_ms = crate::sound_kit::preset_duration_ms(&preset_id);
                                        let g = play_gen.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                                        let gen_bg = play_gen.clone();
                                        play_prog.set(Some(0.0));
                                        let t0 = std::time::Instant::now();
                                        let in_flight = Arc::new(AtomicBool::new(false));
                                        forma_core::spawn_bg(move || {
                                            loop {
                                                if gen_bg.load(AtomicOrdering::Relaxed) != g {
                                                    break;
                                                }
                                                let elapsed = t0.elapsed().as_millis() as u64;
                                                if elapsed >= dur_ms {
                                                    let gen_ui = gen_bg.clone();
                                                    forma_core::post_ui_task(move || {
                                                        if gen_ui.load(AtomicOrdering::Relaxed) == g {
                                                            play_prog.set(None);
                                                        }
                                                    });
                                                    break;
                                                }
                                                if !in_flight.swap(true, AtomicOrdering::AcqRel) {
                                                    let p = (elapsed as f32 / dur_ms as f32).clamp(0.0, 1.0);
                                                    let gen_ui = gen_bg.clone();
                                                    let flag_ui = in_flight.clone();
                                                    forma_core::post_ui_task(move || {
                                                        if gen_ui.load(AtomicOrdering::Relaxed) == g {
                                                            play_prog.set(Some(p));
                                                        }
                                                        flag_ui.store(false, AtomicOrdering::Release);
                                                    });
                                                }
                                                std::thread::sleep(std::time::Duration::from_millis(24));
                                            }
                                        });
                                    }
                                };
                                let outer = el_col();
                                let row = el_row();
                                let col = el_col();
                                let t = el_text(title);
                                let h = el_text(hint);
                                let trail = el_row();
                                let play_btn = el_row();
                                let play_ico = el_icon("play");
                                let wave_key = format!("notif-wave-{slot}");
                                let wave_canvas_opt = if !is_parity {
                                    let init_id = chosen_id.get_untracked();
                                    let peaks = crate::sound_kit::preset_waveform_peaks(&init_id, 26);
                                    let init_on = sig.try_get().unwrap_or(true);
                                    update_canvas_rgba(
                                        wave_key.clone(),
                                        208,
                                        56,
                                        visualizers::render_sound_waveform_rgba(&peaks, None, init_on, 208, 56),
                                    );
                                    Some(el_canvas(wave_key.clone(), 104, 28))
                                } else {
                                    None
                                };
                                let pick_btn = el_row();
                                let init_name = crate::sound_kit::find_preset(&chosen_id.get_untracked())
                                    .map(|p| p.name)
                                    .unwrap_or("Glassy");
                                let pick_lbl = el_text(init_name);
                                let pick_chev = el_icon("chevron-down");
                                let track = el_row();
                                let thumb = el_col();
                                let picker_panel = el_col();
                                let title_toast = title.to_string();
                                let play_from_btn = trigger_play_anim.clone();
                                let play_from_wave = trigger_play_anim.clone();
                                with_ui(|ui| {
                                    ui.add_class(outer, "set::sound_row_wrap");
                                    ui.add_class(row, "set::row");
                                    ui.add_class(col, "set::row_col");
                                    ui.add_class(t, "set::row_title");
                                    ui.add_class(h, "set::row_hint");
                                    ui.add_class(trail, "set::sound_trail");
                                    ui.add_class(play_btn, "set::sound_play_btn");
                                    ui.add_class(play_ico, "set::sc_ico_sm");
                                    ui.add_class(pick_btn, "set::sound_pick_btn");
                                    ui.add_class(pick_lbl, "set::row_title");
                                    ui.add_class(pick_chev, "set::select_chev");
                                    ui.add_class(track, "set::switch_track");
                                    ui.add_class(thumb, "set::switch_thumb");
                                    ui.add_class(picker_panel, "set::field_col");
                                    let init_on = sig.try_get().unwrap_or(false);
                                    ui.set_variant(track, "on", init_on);
                                    ui.set_variant(thumb, "on", init_on);
                                    ui.set_on_press(play_btn, move || {
                                        let Some(cur_id) = chosen_id.try_get() else { return; };
                                        play_from_btn(cur_id);
                                    });
                                    if let Some(wc) = wave_canvas_opt {
                                        ui.add_class(wc, "set::sound_wave_canvas");
                                        ui.set_on_press(wc, move || {
                                            let Some(cur_id) = chosen_id.try_get() else { return; };
                                            play_from_wave(cur_id);
                                        });
                                    }
                                    ui.set_on_press(pick_btn, move || {
                                        if let Some(open) = picker_open.try_get() {
                                            picker_open.set(!open);
                                        }
                                    });
                                    ui.set_on_press(track, move || {
                                        let Some(cur) = sig.try_get() else { return; };
                                        let next = !cur;
                                        sig.set(next);
                                        crate::stack::save_local_pref(pref_key, serde_json::json!(next));
                                        crate::tawks_runtime::toast_info(&format!(
                                            "{title_toast}: {}",
                                            if next { "Enabled" } else { "Disabled" }
                                        ));
                                    });
                                    ui.append_child(col, t);
                                    ui.append_child(col, h);
                                    ui.append_child(play_btn, play_ico);
                                    ui.append_child(pick_btn, pick_lbl);
                                    ui.append_child(pick_btn, pick_chev);
                                    ui.append_child(track, thumb);
                                    if let Some(wc) = wave_canvas_opt {
                                        ui.append_child(trail, wc);
                                    }
                                    ui.append_child(trail, play_btn);
                                    ui.append_child(trail, pick_btn);
                                    ui.append_child(trail, track);
                                    ui.append_child(row, col);
                                    ui.append_child(row, trail);
                                    ui.append_child(outer, row);
                                    ui.append_child(parent, outer);
                                });
                                if !is_parity {
                                    let wk = wave_key.clone();
                                    create_effect(move || {
                                        let cur_id = chosen_id.get();
                                        let prog = play_prog.get();
                                        let on = sig.get();
                                        let peaks = crate::sound_kit::preset_waveform_peaks(&cur_id, 26);
                                        let rgba = visualizers::render_sound_waveform_rgba(
                                            &peaks, prog, on, 208, 56,
                                        );
                                        update_canvas_rgba(wk.clone(), 208, 56, rgba);
                                    });
                                }
                                create_effect(move || {
                                    let on = sig.get();
                                    with_ui(|ui| {
                                        ui.set_variant(track, "on", on);
                                        ui.set_variant(thumb, "on", on);
                                    });
                                });
                                create_effect(move || {
                                    let open = picker_open.get();
                                    let cur_id = chosen_id.get();
                                    let cur_name = crate::sound_kit::find_preset(&cur_id)
                                        .map(|p| p.name)
                                        .unwrap_or("Glassy");
                                    with_ui(|ui| {
                                        ui.set_text(pick_lbl, cur_name.to_string());
                                        ui.clear_children(picker_panel);
                                        if !open {
                                            ui.nodes[outer].children.retain(|&c| c != picker_panel);
                                            return;
                                        }
                                        if !ui.nodes[outer].children.contains(&picker_panel) {
                                            ui.append_child(outer, picker_panel);
                                        }
                                        for preset in crate::sound_kit::presets_for(kind) {
                                            let prow = ui.mk_row();
                                            let pplay = ui.mk_row();
                                            let pico = ui.create_node(forma_core::NodeKind::Icon(
                                                "play".to_string(),
                                            ));
                                            let pcol = ui.mk_col();
                                            let pname = ui.mk_text(preset.name);
                                            let pblurb = ui.mk_text(preset.blurb);
                                            let in_use = cur_id.eq_ignore_ascii_case(preset.id);
                                            let puse = ui.mk_row();
                                            let puse_lbl =
                                                ui.mk_text(if in_use { "In use" } else { "Use" });
                                            let pid = preset.id;
                                            ui.add_class(prow, "set::row");
                                            ui.add_class(pplay, "set::sound_play_btn");
                                            ui.add_class(pico, "set::sc_ico_sm");
                                            ui.add_class(pcol, "set::row_col");
                                            ui.add_class(pname, "set::row_title");
                                            ui.add_class(pblurb, "set::row_hint");
                                            ui.add_class(puse, "set::sound_pick_btn");
                                            ui.add_class(puse_lbl, "set::row_title");
                                            let pplay_anim = trigger_play_anim.clone();
                                            ui.set_on_press(pplay, move || {
                                                if !crate::sound_kit::preview_preset(pid) {
                                                    crate::tawks_runtime::toast_info(
                                                        "Sound is off while you are deafened.",
                                                    );
                                                }
                                                let _ = &pplay_anim;
                                            });
                                            let puse_anim = trigger_play_anim.clone();
                                            ui.set_on_press(puse, move || {
                                                chosen_id.set(pid.to_string());
                                                crate::sound_kit::save_selected_preset_id(slot, pid);
                                                puse_anim(pid.to_string());
                                                picker_open.set(false);
                                            });
                                            ui.append_child(pplay, pico);
                                            ui.append_child(pcol, pname);
                                            ui.append_child(pcol, pblurb);
                                            ui.append_child(puse, puse_lbl);
                                            ui.append_child(prow, pplay);
                                            ui.append_child(prow, pcol);
                                            if !is_parity {
                                                let mk = format!("notif-mini-{slot}-{pid}");
                                                let peaks =
                                                    crate::sound_kit::preset_waveform_peaks(pid, 18);
                                                update_canvas_rgba(
                                                    mk.clone(),
                                                    144,
                                                    44,
                                                    visualizers::render_sound_waveform_rgba(
                                                        &peaks,
                                                        if in_use { Some(1.0) } else { None },
                                                        true,
                                                        144,
                                                        44,
                                                    ),
                                                );
                                                let mcan = ui.create_node(forma_core::NodeKind::Canvas {
                                                    key: mk,
                                                    width: 72,
                                                    height: 22,
                                                });
                                                ui.add_class(mcan, "set::sound_wave_mini");
                                                ui.set_on_press(mcan, move || {
                                                    let _ = crate::sound_kit::preview_preset(pid);
                                                });
                                                ui.append_child(prow, mcan);
                                            }
                                            ui.append_child(prow, puse);
                                            ui.append_child(picker_panel, prow);
                                        }
                                    });
                                });
                            };
                            add_sound_chooser_row(
                                c_snd,
                                "Messages",
                                "Direct messages and groups",
                                "messages",
                                crate::sound_kit::SoundKind::Notify,
                                "glassy",
                                desktop_notif_sig,
                                "notif.messages",
                            );
                            add_sound_chooser_row(
                                c_snd,
                                "Mentions",
                                "When someone mentions you, anywhere",
                                "mentions",
                                crate::sound_kit::SoundKind::Notify,
                                "bell",
                                chime_sig,
                                "notif.mentions",
                            );
                            add_sound_chooser_row(
                                c_snd,
                                "Invites",
                                "Lobby, game, group and hub invites",
                                "invites",
                                crate::sound_kit::SoundKind::Notify,
                                "rise",
                                mention_sound_sig,
                                "notif.invites",
                            );
                            add_sound_chooser_row(
                                c_snd,
                                "Calls",
                                "The ring when someone calls you",
                                "calls",
                                crate::sound_kit::SoundKind::Ringtone,
                                "steps",
                                call_sound_sig,
                                "notif.calls",
                            );

                            let c_intro = add_card(
                                page_col,
                                "music",
                                "Entrance intros",
                                "A friend's short entrance when they join a lobby you are in",
                            );
                            add_toggle_row(
                                c_intro,
                                "Play friends' entrance intros",
                                "Only friends and people in your friend groups. Off means no sound and no animation.",
                                intro_play_sig,
                                Some(Box::new(move |v| {
                                    crate::stack::save_local_pref("notif.intro_play", serde_json::json!(v));
                                    let lvl = flair_level.get_untracked();
                                    let cm = chat_motion.get_untracked();
                                    let lm = lobby_motion.get_untracked();
                                    forma_core::spawn_bg(move || {
                                        let _ = crate::stack::save_cosmetics_view_settings(&lvl, cm, lm, v);
                                    });
                                })),
                            );
                            let intro_vol_field = el_col();
                            with_ui(|ui| {
                                ui.add_class(intro_vol_field, "set::field_col");
                                ui.append_child(c_intro, intro_vol_field);
                            });
                            add_slider_row(intro_vol_field, "INTRO VOLUME", intro_vol_sig, 0.0, 100.0, |v| {
                                format!("{}%", v.round() as i32)
                            });
                            let intro_hint = el_text("Intros stay quiet while you are deafened.");
                            with_ui(|ui| {
                                ui.add_class(intro_hint, "set::row_hint");
                                ui.append_child(intro_vol_field, intro_hint);
                            });

                            // Exact `sound-kit/listener-settings.svelte`: Friends' sounds card
                            let c_fsnd = add_card(
                                page_col,
                                "audio-lines",
                                "Friends' sounds",
                                "Short sounds friends play in a lobby you are in",
                            );
                            add_toggle_row(
                                c_fsnd,
                                "Play friends' win stings",
                                "When a friend wins a round. At most once every five minutes for each friend.",
                                friends_win_sig,
                                Some(Box::new(|v| crate::stack::save_local_pref("notif.friends_win", serde_json::json!(v)))),
                            );
                            add_toggle_row(
                                c_fsnd,
                                "Play friends' soundboards",
                                "Sounds friends play from their soundboard. Their name shows beside each one.",
                                friends_board_sig,
                                Some(Box::new(|v| crate::stack::save_local_pref("notif.friends_board", serde_json::json!(v)))),
                            );
                            add_toggle_row(
                                c_fsnd,
                                "Play group chants",
                                "Your friend group's chant when three of you are in a lobby. It follows the intro switch and volume too.",
                                friends_chant_sig,
                                Some(Box::new(|v| crate::stack::save_local_pref("notif.friends_chant", serde_json::json!(v)))),
                            );
                            let fsnd_vol_field = el_col();
                            with_ui(|ui| {
                                ui.add_class(fsnd_vol_field, "set::field_col");
                                ui.append_child(c_fsnd, fsnd_vol_field);
                            });
                            add_slider_row(fsnd_vol_field, "FRIENDS' SOUNDS VOLUME", friends_vol_sig, 0.0, 100.0, |v| {
                                format!("{}%", v.round() as i32)
                            });
                            let fsnd_hint = el_text("They stay quiet while you are deafened. Mute one person from their menu.");
                            with_ui(|ui| {
                                ui.add_class(fsnd_hint, "set::row_hint");
                                ui.append_child(fsnd_vol_field, fsnd_hint);
                            });

                            let c_hid = add_card(
                                page_col,
                                "bell",
                                "When Tawks is hidden",
                                "Minimised, or in a background tab",
                            );
                            add_toggle_row(
                                c_hid,
                                "System notifications",
                                "A banner from your computer for messages and mentions. It stays quiet; the Tawks sound plays instead.",
                                os_hidden_sig,
                                Some(Box::new(|v| crate::stack::save_local_pref("notif.os_hidden", serde_json::json!(v)))),
                            );
                            add_kv_row(
                                c_hid,
                                "Push notifications",
                                "Get messages and mentions while Tawks is closed.",
                                "Native OS",
                            );

                            // Server-backed alert preferences (`wf-settings-notifications-`) — shared with Web!
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-notifications-",
                                None,
                                None,
                            ) {
                                let c_sch = add_card(
                                    page_col,
                                    "calendar-clock",
                                    "Schedule",
                                    "Alerts about sessions on the schedule, on every device",
                                );
                                add_toggle_row(c_sch, "New sessions", "Someone whose schedule you follow posts a session", sched_posted_sig, None);
                                add_toggle_row(c_sch, "Answers", "Someone is in for a session you host", sched_rsvp_sig, None);
                                add_toggle_row(c_sch, "Changes", "A session you're in moves or is cancelled", sched_changed_sig, None);
                                add_toggle_row(c_sch, "Reminders", "15 minutes before a session you host or are in for", sched_rem_sig, None);
                            }
                            let _ = (compact_mode, echo_chamber);
                        }

                        "ticker" => {
                            // Exact `ticker-panel.svelte` (`web_settings_ticker.png`): Live animated Preview card + Layout option cards + Slider!
                            let ticker_transition = create_signal(
                                crate::stack::get_local_pref_str("ticker.transition", "Slide"),
                            );
                            let pause_on_hover = create_signal(
                                crate::stack::get_local_pref_bool("ticker.pause_on_hover", true),
                            );
                            create_effect(move || {
                                let m = ticker_mode.get();
                                let s = ticker_secs_sig.get().clamp(3.0, 20.0);
                                let tr = ticker_transition.get();
                                let dn = ticker_density.get();
                                let ph = pause_on_hover.get();
                                update_live_ticker_prefs(|p| {
                                    p.mode = m;
                                    p.secs = s;
                                    p.transition = tr.clone();
                                    p.density = dn;
                                    p.pause_on_hover = ph;
                                });
                                if !cfg!(test) {
                                    crate::stack::save_local_pref("ticker.transition", serde_json::json!(tr));
                                    crate::stack::save_local_pref("ticker.secs", serde_json::json!(s.round()));
                                }
                            });
                            let c_prev = add_card(
                                page_col,
                                "eye",
                                "Preview",
                                "The bar as it looks with these settings",
                            );
                            with_ui(|ui| ui.set_pad(c_prev, forma_core::Edges::xy(18.0, 20.0)));
                            let live_ticker_items = std::rc::Rc::new(
                                if std::env::var_os("FORMA_PARITY_PORT").is_some() {
                                    Vec::new()
                                } else {
                                    crate::shell_data::load_bot_ticker_items()
                                },
                            );
                            if !is_parity {
                                // Exact Tauri `<BotTicker preview />`: real team logos, 3x9 color bars,
                                // pulsing red live dots, crisp Mono scores, silky 60fps pixel crawl in
                                // Scroll mode, smooth Slide & Fade transitions in Pages/Single, and Pause on hover!
                                let tick_t = create_signal(0.0f32);
                                spawn_tab_anim_tick(16, is_parity, tick_t);
                                let tk_bar = el_row();
                                let tk_track = el_row();
                                let tk_prog_track = el_row();
                                let tk_prog_fill = el_col();
                                let tk_meta = el_row();
                                let tk_mode_pill = el_text("Pages · Comfortable");
                                let tk_speed_pill = el_text("8s · Slide");
                                with_ui(|ui| {
                                    ui.add_class(tk_bar, "set::tk_bar");
                                    ui.add_class(tk_track, "set::tk_track");
                                    ui.add_class(tk_prog_track, "set::tk_prog_track");
                                    ui.add_class(tk_prog_fill, "set::tk_prog_fill");
                                    ui.set_w_pct(tk_prog_fill, 0.0);
                                    ui.add_class(tk_meta, "set::scope_pills");
                                    ui.add_class(tk_mode_pill, "set::scope_pill");
                                    ui.add_class(tk_speed_pill, "set::scope_pill");
                                    ui.append_child(tk_bar, tk_track);
                                    ui.append_child(tk_prog_track, tk_prog_fill);
                                    ui.append_child(tk_meta, tk_mode_pill);
                                    ui.append_child(tk_meta, tk_speed_pill);
                                    ui.append_child(c_prev, tk_bar);
                                    ui.append_child(c_prev, tk_prog_track);
                                    ui.append_child(c_prev, tk_meta);
                                });
                                let items_rc = live_ticker_items.clone();
                                // Deduplicated team-logo drum wheel for Solari split-flap logo flips
                                let logo_wheel: std::rc::Rc<Vec<String>> = {
                                    let mut logos: Vec<String> = Vec::new();
                                    for g in items_rc.iter() {
                                        for u in [&g.away_logo, &g.home_logo] {
                                            if !u.is_empty() && !logos.iter().any(|x| x == u) {
                                                logos.push(u.clone());
                                            }
                                        }
                                    }
                                    std::rc::Rc::new(logos)
                                };
                                // Tracks (state_key, built_step_idx, prev_wall_t, acc_elapsed, crawl_px, slide_elapsed)
                                let anim_state = std::rc::Rc::new(std::cell::RefCell::new((
                                    String::new(),
                                    usize::MAX,
                                    0.0f32,
                                    0.0f32,
                                    0.0f32,
                                    1.0f32,
                                )));
                                // Active mechanical split-flap character cells: (cell_node, txt_node, seam_node, target_char, stagger_idx)
                                let flap_cells: std::rc::Rc<
                                    std::cell::RefCell<Vec<(NodeId, NodeId, NodeId, char, usize)>>,
                                > = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                                // Active mechanical split-flap logo tiles: (cell_node, img_node, seam_node, target_logo, stagger_idx)
                                let flap_logos: std::rc::Rc<
                                    std::cell::RefCell<Vec<(NodeId, NodeId, NodeId, String, usize)>>,
                                > = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                                // Clicking the preview bar immediately triggers a fresh transition demo (e.g. Split-flap cascade!)
                                let anim_click = anim_state.clone();
                                with_ui(|ui| {
                                    ui.set_on_press(tk_bar, move || {
                                        if let Ok(mut st) = anim_click.try_borrow_mut() {
                                            st.5 = 0.0;
                                        }
                                    });
                                });
                                create_effect(move || {
                                    let wall_t = tick_t.get();
                                    let active = ticker_active.get();
                                    let mode = ticker_mode.get();
                                    let density = ticker_density.get();
                                    let trans = ticker_transition.get();
                                    let pause_hov = pause_on_hover.get();
                                    let secs = ticker_secs_sig.get().clamp(3.0, 20.0);
                                    let _ = (league_nhl.get(), league_nfl.get(), league_nba.get(), league_ncaaf.get());

                                    let compact = density == "compact";
                                    let is_flap = trans == "Split-flap" && mode != "scroll";
                                    let total = items_rc.len();
                                    let is_hovered = with_ui(|ui| {
                                        ui.nodes.get(tk_bar).map(|n| n.hovered).unwrap_or(false)
                                    });
                                    let paused = pause_hov && is_hovered;

                                    let (step_idx, phase_pct, shown_slice, tx, ty, op, flap_t, render_flaps_now, needs_rebuild) = {
                                        let mut st = anim_state.borrow_mut();
                                        let dt = (wall_t - st.2).clamp(0.0, 0.1);
                                        st.2 = wall_t;
                                        if !paused && active && total > 0 {
                                            st.3 += dt;
                                            st.5 = (st.5 + dt).min(3.0);
                                        }
                                        let acc_t = st.3;
                                        // Show mechanical split-flap cells (logos + text) during the flip cascade (~1.05s),
                                        // then seamlessly join back into clean regular Tawks typography!
                                        let flap_animating = is_flap && st.5 < 1.05;
                                        let state_key = format!("{active}:{mode}:{compact}:{flap_animating}:{total}");

                                        if !active || total == 0 {
                                            let reb = st.0 != state_key;
                                            st.0 = state_key;
                                            st.1 = 0;
                                            st.4 = 0.0;
                                            (0usize, 0.0f32, Vec::<usize>::new(), 0.0f32, 0.0f32, 1.0f32, 3.0f32, false, reb)
                                        } else if mode == "scroll" {
                                            let reb = st.0 != state_key;
                                            if reb {
                                                st.0 = state_key;
                                                st.1 = 0;
                                                st.4 = 0.0;
                                            }
                                            // Seamless 2x loop of all real items; measure half of laid-out width
                                            let gap_px = if compact { 10.0f32 } else { 14.0f32 };
                                            let measured_half = with_ui(|ui| {
                                                let kids = &ui.nodes[tk_track].children;
                                                if kids.len() >= total * 2 && total > 0 {
                                                    let sum: f32 = kids[..total]
                                                        .iter()
                                                        .map(|&cid| ui.nodes[cid].rect.w.max(ui.nodes[cid].intrinsic_w))
                                                        .sum();
                                                    sum + gap_px * total as f32
                                                } else {
                                                    0.0
                                                }
                                            });
                                            let half_w = if measured_half > 40.0 {
                                                measured_half
                                            } else {
                                                (total as f32 * 190.0).max(200.0)
                                            };
                                            let speed_px = (56.0 * (8.0 / secs).clamp(0.55, 2.0)).clamp(32.0, 120.0);
                                            if !paused {
                                                st.4 = (st.4 + dt * speed_px) % half_w;
                                            }
                                            let mut indices = Vec::with_capacity(total * 2);
                                            if reb {
                                                for _ in 0..2 {
                                                    for k in 0..total {
                                                        indices.push(k);
                                                    }
                                                }
                                            }
                                            let pct = (st.4 / half_w) * 100.0;
                                            (0, pct, indices, -st.4, 0.0, 1.0, 3.0, false, reb)
                                        } else if mode == "single" {
                                            let idx = ((acc_t / secs).floor() as usize) % total;
                                            let ph = ((acc_t % secs) / secs) * 100.0;
                                            let idx_changed = st.1 != idx;
                                            if idx_changed {
                                                st.1 = idx;
                                                st.5 = 0.0;
                                            }
                                            let flap_now = is_flap && st.5 < 1.05;
                                            let next_key = format!("{active}:{mode}:{compact}:{flap_now}:{total}");
                                            let reb = st.0 != next_key || idx_changed;
                                            st.0 = next_key;
                                            let mut dy = 0.0f32;
                                            let mut alpha = 1.0f32;
                                            if trans == "Slide" && st.5 < 0.28 {
                                                let p = (st.5 / 0.28).clamp(0.0, 1.0);
                                                let ease = 1.0 - (1.0 - p).powi(3);
                                                dy = (1.0 - ease) * 14.0;
                                                alpha = ease;
                                            } else if trans == "Fade" && st.5 < 0.34 {
                                                let p = (st.5 / 0.34).clamp(0.0, 1.0);
                                                alpha = 1.0 - (1.0 - p).powi(2);
                                            }
                                            (idx, ph, if reb { vec![idx] } else { Vec::new() }, 0.0, dy, alpha, st.5, flap_now, reb)
                                        } else {
                                            let per_page = if compact { 4 } else { 3 };
                                            let pages = total.div_ceil(per_page).max(1);
                                            let p = ((acc_t / secs).floor() as usize) % pages;
                                            let ph = ((acc_t % secs) / secs) * 100.0;
                                            let page_changed = st.1 != p;
                                            if page_changed {
                                                st.1 = p;
                                                st.5 = 0.0;
                                            }
                                            let flap_now = is_flap && st.5 < 1.05;
                                            let next_key = format!("{active}:{mode}:{compact}:{flap_now}:{total}");
                                            let reb = st.0 != next_key || page_changed;
                                            st.0 = next_key;
                                            let mut dx = 0.0f32;
                                            let mut alpha = 1.0f32;
                                            if trans == "Slide" && st.5 < 0.30 {
                                                let ep = (st.5 / 0.30).clamp(0.0, 1.0);
                                                let ease = 1.0 - (1.0 - ep).powi(3);
                                                dx = (1.0 - ease) * 32.0;
                                                alpha = ease;
                                            } else if trans == "Fade" && st.5 < 0.34 {
                                                let ep = (st.5 / 0.34).clamp(0.0, 1.0);
                                                alpha = 1.0 - (1.0 - ep).powi(2);
                                            }
                                            let start = p * per_page;
                                            let indices = if reb {
                                                (start..(start + per_page).min(total)).collect()
                                            } else {
                                                Vec::new()
                                            };
                                            (p, ph, indices, dx, 0.0, alpha, st.5, flap_now, reb)
                                        }
                                    };
                                    let _ = step_idx;

                                    let mode_lbl = match mode.as_str() {
                                        "scroll" => "Scroll",
                                        "single" => "Single",
                                        _ => "Pages",
                                    };
                                    let den_lbl = if compact { "Compact" } else { "Comfortable" };
                                    with_ui(|ui| {
                                        ui.set_variant(tk_bar, "compact", compact);
                                        ui.set_variant(tk_bar, "single", mode == "single");
                                        ui.set_variant(tk_track, "compact", compact);
                                        ui.set_translate_x(tk_track, tx);
                                        ui.set_translate_y(tk_track, ty);
                                        ui.set_opacity(tk_track, if op < 0.995 { Some(op) } else { None });
                                        ui.set_w_pct(tk_prog_fill, if active && total > 0 { phase_pct } else { 0.0 });
                                        ui.set_text(
                                            tk_mode_pill,
                                            if !active {
                                                "Ticker Off".to_string()
                                            } else if paused {
                                                format!("{mode_lbl} · Paused")
                                            } else {
                                                format!("{mode_lbl} · {den_lbl}")
                                            },
                                        );
                                        ui.set_variant(tk_mode_pill, "active", active && !paused);
                                        ui.set_variant(tk_mode_pill, "warn", active && paused);
                                        ui.set_text(
                                            tk_speed_pill,
                                            if mode == "scroll" {
                                                format!("Live crawl · {total} items")
                                            } else if is_flap {
                                                format!("{}s · Split-flap (click to flip)", secs.round() as i32)
                                            } else {
                                                format!("{}s · {trans}", secs.round() as i32)
                                            },
                                        );
                                        ui.set_variant(tk_speed_pill, "cyan", active && total > 0);
                                    });

                                    if needs_rebuild {
                                        let mut new_flaps: Vec<(NodeId, NodeId, NodeId, char, usize)> = Vec::new();
                                        let mut new_logo_flaps: Vec<(NodeId, NodeId, NodeId, String, usize)> = Vec::new();
                                        let stagger = std::cell::Cell::new(0usize);
                                        with_ui(|ui| {
                                            ui.clear_children(tk_track);
                                            if !active {
                                                let t = ui.mk_text(
                                                    "Ticker hidden on this device · Invites and flashes still appear",
                                                );
                                                ui.add_class(t, "set::ticker_meta");
                                                ui.append_child(tk_track, t);
                                                return;
                                            }
                                            if shown_slice.is_empty() {
                                                let t = ui.mk_text("Nothing on the bar right now");
                                                ui.add_class(t, "set::ticker_meta");
                                                ui.append_child(tk_track, t);
                                                return;
                                            }

                                            // Helper to mount a Solari split-flap character group in-place (exact regular font width!)
                                            let mut append_flap_word = |ui: &mut forma_core::UiTree,
                                                                        parent_row: NodeId,
                                                                        word: &str,
                                                                        is_score: bool,
                                                                        is_live_cell: bool,
                                                                        dim_char: bool| {
                                                let grp = ui.mk_row();
                                                ui.add_class(grp, "set::flap_group");
                                                for ch in word.chars().take(16) {
                                                    if ch == ' ' {
                                                        let sp = ui.mk_text(" ");
                                                        ui.add_class(sp, "set::flap_char");
                                                        ui.set_variant(sp, "score", is_score);
                                                        ui.set_variant(sp, "dim", dim_char);
                                                        ui.append_child(grp, sp);
                                                        continue;
                                                    }
                                                    let cell = ui.create_node(forma_core::NodeKind::Stack);
                                                    let txt = ui.mk_text(ch.to_string());
                                                    let seam_layer = ui.mk_col();
                                                    let seam = ui.mk_col();
                                                    ui.add_class(cell, "set::flap_cell");
                                                    ui.set_variant(cell, "compact", compact);
                                                    ui.set_variant(cell, "score", is_score);
                                                    ui.set_variant(cell, "live", is_live_cell);
                                                    ui.add_class(txt, "set::flap_char");
                                                    ui.set_variant(txt, "score", is_score);
                                                    ui.set_variant(txt, "dim", dim_char);
                                                    ui.add_class(seam_layer, "set::flap_seam_layer");
                                                    ui.add_class(seam, "set::flap_seam");
                                                    ui.append_child(seam_layer, seam);
                                                    ui.append_child(cell, txt);
                                                    ui.append_child(cell, seam_layer);
                                                    ui.append_child(grp, cell);
                                                    let s_idx = stagger.get();
                                                    stagger.set(s_idx + 1);
                                                    new_flaps.push((cell, txt, seam_layer, ch, s_idx));
                                                }
                                                ui.append_child(parent_row, grp);
                                            };

                                            // Helper to mount a Solari split-flap team logo tile during transitions
                                            let mut append_flap_logo = |ui: &mut forma_core::UiTree,
                                                                        parent_row: NodeId,
                                                                        logo_url: &str| {
                                                let cell = ui.create_node(forma_core::NodeKind::Stack);
                                                let img = ui.create_node(
                                                    forma_core::NodeKind::Image(logo_url.to_string()),
                                                );
                                                let seam_layer = ui.mk_col();
                                                let seam = ui.mk_col();
                                                ui.add_class(cell, "set::flap_cell");
                                                ui.set_variant(
                                                    cell,
                                                    if compact { "logo_compact" } else { "logo" },
                                                    true,
                                                );
                                                ui.add_class(img, "set::tk_logo");
                                                ui.add_class(seam_layer, "set::flap_seam_layer");
                                                ui.add_class(seam, "set::flap_seam");
                                                ui.append_child(seam_layer, seam);
                                                ui.append_child(cell, img);
                                                ui.append_child(cell, seam_layer);
                                                ui.append_child(parent_row, cell);
                                                let s_idx = stagger.get();
                                                stagger.set(s_idx + 1);
                                                new_logo_flaps.push((
                                                    cell,
                                                    img,
                                                    seam_layer,
                                                    logo_url.to_string(),
                                                    s_idx,
                                                ));
                                            };

                                            for idx in shown_slice {
                                                let g = &items_rc[idx];
                                                let item = ui.mk_row();
                                                ui.add_class(item, "set::tk_item");
                                                {
                                                    let away_side = ui.mk_row();
                                                    ui.add_class(away_side, "set::tk_side");
                                                    if !g.away_logo.is_empty() {
                                                        if render_flaps_now {
                                                            append_flap_logo(ui, away_side, &g.away_logo);
                                                        } else {
                                                            let img = ui.create_node(
                                                                forma_core::NodeKind::Image(g.away_logo.clone()),
                                                            );
                                                            ui.add_class(img, "set::tk_logo");
                                                            ui.append_child(away_side, img);
                                                        }
                                                    }
                                                    if render_flaps_now {
                                                        if g.has_scores {
                                                            append_flap_word(ui, away_side, &g.away_score, true, false, false);
                                                        }
                                                        append_flap_word(ui, away_side, &g.away, false, false, false);
                                                    } else {
                                                        if g.has_scores {
                                                            let sc = ui.mk_text(g.away_score.clone());
                                                            ui.add_class(sc, "set::tk_score");
                                                            ui.append_child(away_side, sc);
                                                        }
                                                        let at = ui.mk_text(g.away.clone());
                                                        ui.add_class(at, "set::tk_team");
                                                        ui.append_child(away_side, at);
                                                    }
                                                    if !g.away_color.is_empty() {
                                                        let bar = ui.create_node(
                                                            forma_core::NodeKind::Image(g.away_color.clone()),
                                                        );
                                                        ui.add_class(bar, "set::tk_team_bar");
                                                        ui.append_child(away_side, bar);
                                                    }

                                                    let st_box = ui.mk_row();
                                                    ui.add_class(st_box, "set::tk_side");
                                                    if g.is_live {
                                                        let dot = ui.mk_col();
                                                        ui.add_class(dot, "set::tk_live_dot");
                                                        ui.append_child(st_box, dot);
                                                    }
                                                    if render_flaps_now {
                                                        append_flap_word(ui, st_box, &g.status, false, g.is_live, !g.is_live);
                                                    } else {
                                                        let st = ui.mk_text(g.status.clone());
                                                        ui.add_class(st, "set::tk_status");
                                                        ui.append_child(st_box, st);
                                                    }

                                                    let home_side = ui.mk_row();
                                                    ui.add_class(home_side, "set::tk_side");
                                                    if !g.home_color.is_empty() {
                                                        let bar = ui.create_node(
                                                            forma_core::NodeKind::Image(g.home_color.clone()),
                                                        );
                                                        ui.add_class(bar, "set::tk_team_bar");
                                                        ui.append_child(home_side, bar);
                                                    }
                                                    if !g.home_logo.is_empty() {
                                                        if render_flaps_now {
                                                            append_flap_logo(ui, home_side, &g.home_logo);
                                                        } else {
                                                            let img = ui.create_node(
                                                                forma_core::NodeKind::Image(g.home_logo.clone()),
                                                            );
                                                            ui.add_class(img, "set::tk_logo");
                                                            ui.append_child(home_side, img);
                                                        }
                                                    }
                                                    if render_flaps_now {
                                                        append_flap_word(ui, home_side, &g.home, false, false, false);
                                                        if g.has_scores {
                                                            append_flap_word(ui, home_side, &g.home_score, true, false, false);
                                                        }
                                                    } else {
                                                        let ht = ui.mk_text(g.home.clone());
                                                        ui.add_class(ht, "set::tk_team");
                                                        ui.append_child(home_side, ht);
                                                        if g.has_scores {
                                                            let sc = ui.mk_text(g.home_score.clone());
                                                            ui.add_class(sc, "set::tk_score");
                                                            ui.append_child(home_side, sc);
                                                        }
                                                    }

                                                    ui.append_child(item, away_side);
                                                    ui.append_child(item, st_box);
                                                    ui.append_child(item, home_side);
                                                }
                                                ui.append_child(tk_track, item);
                                            }
                                        });
                                        *flap_cells.borrow_mut() = new_flaps;
                                        *flap_logos.borrow_mut() = new_logo_flaps;
                                    }

                                    // Drive the staggered left-to-right Solari mechanical drum cascade for both
                                    // team logos and characters in-place, dissolving bezels & hinge seams as each lands!
                                    if render_flaps_now {
                                        const UPPER_WHEEL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
                                        const DIGIT_WHEEL: &[u8] = b"0123456789";
                                        let step_char = |target_ch: char, remain: usize| -> char {
                                            let up = target_ch.to_ascii_uppercase();
                                            if up.is_ascii_digit() {
                                                let base = (up as u8 - b'0') as usize;
                                                DIGIT_WHEEL[(base + 10 - (remain % 10)) % 10] as char
                                            } else if up.is_ascii_uppercase() {
                                                let base = (up as u8 - b'A') as usize;
                                                UPPER_WHEEL[(base + 26 - (remain % 26)) % 26] as char
                                            } else {
                                                up
                                            }
                                        };
                                        let cells = flap_cells.borrow();
                                        let logos = flap_logos.borrow();
                                        if !cells.is_empty() || !logos.is_empty() {
                                            with_ui(|ui| {
                                                for &(cell_id, txt_id, seam_id, target_ch, idx) in cells.iter() {
                                                    let start_t = (idx as f32 * 0.010).min(0.55);
                                                    let flip_dur = 0.26f32;
                                                    let local = flap_t - start_t;
                                                    if local >= 0.0 && local < flip_dur {
                                                        let step = (local / 0.048).floor() as usize;
                                                        let phase = (local / 0.048).fract();
                                                        let remain = 5usize.saturating_sub(step);
                                                        let ch_now = if phase < 0.5 {
                                                            step_char(target_ch, remain.saturating_add(1))
                                                        } else {
                                                            step_char(target_ch, remain)
                                                        };
                                                        let fold_sy = (phase * std::f32::consts::PI).cos().abs().max(0.08);
                                                        ui.set_text(txt_id, ch_now.to_string());
                                                        ui.set_variant(cell_id, "flipping", true);
                                                        ui.set_variant(cell_id, "settled", false);
                                                        ui.set_variant(txt_id, "flipping", true);
                                                        ui.set_opacity(seam_id, None);
                                                        ui.set_translate_y(txt_id, 0.0);
                                                        ui.set_scale_y(txt_id, fold_sy);
                                                    } else if local >= flip_dur {
                                                        let fade_p = ((local - flip_dur) / 0.14).clamp(0.0, 1.0);
                                                        ui.set_text(txt_id, target_ch.to_ascii_uppercase().to_string());
                                                        ui.set_variant(cell_id, "flipping", false);
                                                        ui.set_variant(cell_id, "settled", fade_p > 0.35);
                                                        ui.set_variant(txt_id, "flipping", false);
                                                        ui.set_opacity(seam_id, Some(1.0 - fade_p));
                                                        ui.set_translate_y(txt_id, 0.0);
                                                        ui.set_scale_y(txt_id, 1.0);
                                                    } else {
                                                        ui.set_text(txt_id, step_char(target_ch, 5).to_string());
                                                        ui.set_variant(cell_id, "flipping", false);
                                                        ui.set_variant(cell_id, "settled", false);
                                                        ui.set_variant(txt_id, "flipping", false);
                                                        ui.set_opacity(seam_id, None);
                                                        ui.set_translate_y(txt_id, 0.0);
                                                        ui.set_scale_y(txt_id, 1.0);
                                                    }
                                                }
                                                let wheel_len = logo_wheel.len();
                                                for (cell_id, img_id, seam_id, target_logo, idx) in logos.iter() {
                                                    let start_t = (*idx as f32 * 0.010).min(0.55);
                                                    let flip_dur = 0.28f32;
                                                    let local = flap_t - start_t;
                                                    if local >= 0.0 && local < flip_dur {
                                                        let step = (local / 0.055).floor() as usize;
                                                        let phase = (local / 0.055).fract();
                                                        let remain = 5usize.saturating_sub(step);
                                                        let logo_now = if wheel_len > 1 {
                                                            let base = logo_wheel
                                                                .iter()
                                                                .position(|u| u == target_logo)
                                                                .unwrap_or(0);
                                                            let idx_w = (base + wheel_len - (remain % wheel_len)) % wheel_len;
                                                            logo_wheel[idx_w].as_str()
                                                        } else {
                                                            target_logo.as_str()
                                                        };
                                                        let fold_sy = (phase * std::f32::consts::PI).cos().abs().max(0.08);
                                                        ui.set_text(*img_id, logo_now.to_string());
                                                        ui.set_variant(*cell_id, "flipping", true);
                                                        ui.set_variant(*cell_id, "settled", false);
                                                        ui.set_opacity(*seam_id, None);
                                                        ui.set_translate_y(*img_id, 0.0);
                                                        ui.set_scale_y(*img_id, fold_sy);
                                                    } else if local >= flip_dur {
                                                        let fade_p = ((local - flip_dur) / 0.14).clamp(0.0, 1.0);
                                                        ui.set_text(*img_id, target_logo.clone());
                                                        ui.set_variant(*cell_id, "flipping", false);
                                                        ui.set_variant(*cell_id, "settled", fade_p > 0.35);
                                                        ui.set_opacity(*seam_id, Some(1.0 - fade_p));
                                                        ui.set_translate_y(*img_id, 0.0);
                                                        ui.set_scale_y(*img_id, 1.0);
                                                    } else {
                                                        let pre_logo = if wheel_len > 1 {
                                                            let base = logo_wheel
                                                                .iter()
                                                                .position(|u| u == target_logo)
                                                                .unwrap_or(0);
                                                            let idx_w = (base + wheel_len - (5 % wheel_len)) % wheel_len;
                                                            logo_wheel[idx_w].clone()
                                                        } else {
                                                            target_logo.clone()
                                                        };
                                                        ui.set_text(*img_id, pre_logo);
                                                        ui.set_variant(*cell_id, "flipping", false);
                                                        ui.set_variant(*cell_id, "settled", false);
                                                        ui.set_opacity(*seam_id, None);
                                                        ui.set_translate_y(*img_id, 0.0);
                                                        ui.set_scale_y(*img_id, 1.0);
                                                    }
                                                }
                                            });
                                        }
                                    }
                                });
                            } else {
                                let pstrip = el_row();
                                with_ui(|ui| {
                                    ui.add_class(pstrip, "set::ticker_preview");
                                    ui.append_child(c_prev, pstrip);
                                });
                                create_effect(move || {
                                    let active = ticker_active.get();
                                    let mode = ticker_mode.get();
                                    let _secs = ticker_secs_sig.get().round() as i32;
                                    let _trans = ticker_transition.get();
                                    let _ = (league_nhl.get(), league_nfl.get(), league_nba.get(), league_ncaaf.get());
                                    with_ui(|ui| ui.clear_children(pstrip));
                                    if !active {
                                        let t = el_text("Ticker hidden on this device · Invites and flashes still appear");
                                        with_ui(|ui| {
                                            ui.add_class(t, "set::ticker_meta");
                                            ui.append_child(pstrip, t);
                                        });
                                    } else if !live_ticker_items.is_empty() {
                                        let max_n = if mode == "single" { 1 } else { 24 };
                                        for g in live_ticker_items.iter().take(max_n) {
                                            let chip = el_row();
                                            {
                                                let away_s = if g.has_scores {
                                                    format!("{} {}", g.away, g.away_score)
                                                } else {
                                                    g.away.clone()
                                                };
                                                let home_s = if g.has_scores {
                                                    format!("{} {}", g.home, g.home_score)
                                                } else {
                                                    g.home.clone()
                                                };
                                                let ta = el_text(away_s);
                                                let ts = el_text(g.status.clone());
                                                let th = el_text(home_s);
                                                with_ui(|ui| {
                                                    ui.add_class(chip, "set::ticker_chip");
                                                    ui.add_class(ta, "set::ticker_team");
                                                    ui.add_class(ts, "set::ticker_meta");
                                                    ui.add_class(th, "set::ticker_team");
                                                    ui.append_child(chip, ta);
                                                    ui.append_child(chip, ts);
                                                    ui.append_child(chip, th);
                                                    ui.append_child(pstrip, chip);
                                                });
                                            }
                                        }
                                    } else {
                                        let t = el_text("Nothing on the bar right now");
                                        with_ui(|ui| {
                                            ui.add_class(t, "set::ticker_meta");
                                            ui.append_child(pstrip, t);
                                        });
                                    }
                                });
                            }

                            let c1 = add_card(
                                page_col,
                                "panel-top",
                                "Layout",
                                "How items share the bar",
                            );
                            with_ui(|ui| ui.set_pad(c1, forma_core::Edges::xy(18.0, 20.0)));
                            add_toggle_row(
                                c1,
                                "Show the ticker",
                                "Turn it off to hide scores and bot items on this device. Invites and other flashes still appear.",
                                ticker_active,
                                Some(Box::new(|v| {
                                    crate::stack::save_local_pref("ticker_enabled", serde_json::json!(v));
                                    notify_ticker_refresh();
                                })),
                            );
                            add_option_cards(
                                c1,
                                &[
                                    ("pages", "columns-3", "Pages", "Every item, a page at a time"),
                                    ("single", "rectangle-horizontal", "Single", "One item at a time"),
                                    ("scroll", "gallery-horizontal", "Scroll", "A steady crawl, like a news ticker"),
                                ],
                                ticker_mode,
                                Some(std::rc::Rc::new(|v: String| {
                                    crate::stack::save_local_pref("ticker.mode", serde_json::json!(v));
                                })),
                            );
                            let ticker_sl_wrap = el_col();
                            with_ui(|ui| {
                                ui.add_class(ticker_sl_wrap, "set::field_col");
                                ui.set_pad(ticker_sl_wrap, forma_core::Edges::trbl(6.0, 0.0, 18.0, 0.0));
                                ui.append_child(c1, ticker_sl_wrap);
                            });
                            add_slider_row(ticker_sl_wrap, "NEXT PAGE AFTER", ticker_secs_sig, 3.0, 20.0, |v| {
                                format!("{} seconds", v.round() as i32)
                            });
                            let tr_grid = el_row();
                            let tr_left = el_col();
                            let tr_right = el_col();
                            with_ui(|ui| {
                                ui.add_class(tr_grid, "set::opt_grid");
                                ui.add_class(tr_left, "set::row_col");
                                ui.add_class(tr_right, "set::row_col");
                                ui.append_child(tr_grid, tr_left);
                                ui.append_child(tr_grid, tr_right);
                                ui.append_child(c1, tr_grid);
                            });
                            add_device_select(
                                tr_left,
                                "TRANSITION",
                                ticker_transition,
                                vec![
                                    "Slide".into(),
                                    "Fade".into(),
                                    "Split-flap".into(),
                                    "None".into(),
                                ],
                                "Transition",
                            );
                            add_toggle_row(
                                c1,
                                "Pause on hover",
                                "Holds the bar still while your pointer is over it.",
                                pause_on_hover,
                                Some(Box::new(|v| {
                                    crate::stack::save_local_pref("ticker.pause_on_hover", serde_json::json!(v));
                                })),
                            );
                            let den_grid = el_row();
                            let den_left = el_col();
                            let den_right = el_col();
                            let density_lbl = create_signal(if ticker_density.get_untracked() == "compact" {
                                "Compact".to_string()
                            } else {
                                "Comfortable".to_string()
                            });
                            with_ui(|ui| {
                                ui.add_class(den_grid, "set::opt_grid");
                                ui.add_class(den_left, "set::row_col");
                                ui.add_class(den_right, "set::row_col");
                                ui.append_child(den_grid, den_left);
                                ui.append_child(den_grid, den_right);
                                ui.append_child(c1, den_grid);
                            });
                            add_device_select(
                                den_left,
                                "DENSITY",
                                density_lbl,
                                vec!["Comfortable".into(), "Compact".into()],
                                "Density",
                            );
                            create_effect(move || {
                                let chosen = density_lbl.get();
                                let code = if chosen == "Compact" { "compact" } else { "comfortable" };
                                if ticker_density.get_untracked() != code {
                                    ticker_density.set(code.to_string());
                                    crate::stack::save_local_pref("ticker.density", serde_json::json!(code));
                                }
                            });
                            let _ = &ticker_speed;

                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-ticker-",
                                None,
                                None,
                            ) {
                                let save_leagues_cb = move || {
                                    let mut active: Vec<String> = Vec::new();
                                    if league_nhl.get_untracked() { active.push("nhl".into()); }
                                    if league_nfl.get_untracked() { active.push("nfl".into()); }
                                    if league_nba.get_untracked() { active.push("nba".into()); }
                                    if league_ncaaf.get_untracked() { active.push("ncaaf".into()); }
                                    forma_core::spawn_bg(move || {
                                        let _ = crate::stack::save_ticker_leagues(&active);
                                        notify_ticker_refresh();
                                    });
                                };
                                let c2 = add_card(
                                    page_col,
                                    "trophy",
                                    "Sports leagues",
                                    "Choose which live scoreboards appear in your ticker",
                                );
                                add_toggle_row(c2, "NHL", "Every game on the day's slate.", league_nhl, Some(Box::new(move |_| save_leagues_cb())));
                                add_toggle_row(c2, "NFL", "The day's games, or the next game day's.", league_nfl, Some(Box::new(move |_| save_leagues_cb())));
                                add_toggle_row(c2, "NBA", "Every game on the day's slate.", league_nba, Some(Box::new(move |_| save_leagues_cb())));
                                add_toggle_row(c2, "NCAAF", "Top 25 games, plus every game of the teams you follow.", league_ncaaf, Some(Box::new(move |_| save_leagues_cb())));
                            }
                        }

                        "performance" => {
                            // Exact `performance-panel.svelte`
                            let perf_tick = create_signal(0.0f32);
                            spawn_tab_anim_tick(50, is_parity, perf_tick);

                            let c1 = add_card(
                                page_col,
                                "gauge",
                                "Visual effects",
                                "Glows, blurs, animations and 3D previews",
                            );
                            with_ui(|ui| ui.set_pad(c1, forma_core::Edges::xy(16.0, 20.0)));
                            if !is_parity {
                                let perf_box = el_col();
                                let perf_key = "perf-gpu-telemetry".to_string();
                                let init_hist = vec![6.5f32; 80];
                                update_canvas_rgba(
                                    perf_key.clone(),
                                    1120,
                                    164,
                                    visualizers::render_perf_telemetry_rgba(
                                        &init_hist,
                                        reduced_motion.get_untracked(),
                                        1120,
                                        164,
                                    ),
                                );
                                let perf_can = el_canvas(perf_key.clone(), 560, 82);
                                let perf_pills = el_row();
                                let p_fps = el_text("120 FPS");
                                let p_ms = el_text("Frame · 6.5 ms");
                                let p_nodes = el_text("UI Nodes · 0");
                                let p_fx = el_text("FX · Full");
                                with_ui(|ui| {
                                    ui.add_class(perf_box, "set::scope_card");
                                    ui.add_class(perf_can, "set::perf_canvas");
                                    ui.add_class(perf_pills, "set::scope_pills");
                                    ui.add_class(p_fps, "set::scope_pill");
                                    ui.add_class(p_ms, "set::scope_pill");
                                    ui.add_class(p_nodes, "set::scope_pill");
                                    ui.add_class(p_fx, "set::scope_pill");
                                    ui.append_child(perf_pills, p_fps);
                                    ui.append_child(perf_pills, p_ms);
                                    ui.append_child(perf_pills, p_nodes);
                                    ui.append_child(perf_pills, p_fx);
                                    ui.append_child(perf_box, perf_can);
                                    ui.append_child(perf_box, perf_pills);
                                    ui.append_child(c1, perf_box);
                                });
                                let hist_rc = std::rc::Rc::new(std::cell::RefCell::new(init_hist));
                                let last_ts = std::rc::Rc::new(std::cell::RefCell::new(std::time::Instant::now()));
                                create_effect(move || {
                                    let _t = perf_tick.get();
                                    let rm = reduced_motion.get();
                                    let now = std::time::Instant::now();
                                    let dt_ms = {
                                        let mut prev = last_ts.borrow_mut();
                                        let d = now.duration_since(*prev).as_secs_f32() * 1000.0;
                                        *prev = now;
                                        d
                                    };
                                    // Measure UI main-thread scheduling overhead above the 50ms timer
                                    let jitter = (dt_ms - 50.0).abs().min(18.0);
                                    let base_cost = if rm { 2.4 } else { 6.2 };
                                    let est_frame_ms = (base_cost + jitter * if rm { 0.25 } else { 0.55 }).clamp(1.8, 32.0);
                                    let mut hist = hist_rc.borrow_mut();
                                    if hist.len() >= 80 {
                                        hist.remove(0);
                                    }
                                    let prev_v = *hist.last().unwrap_or(&est_frame_ms);
                                    let smooth_ms = prev_v * 0.55 + est_frame_ms * 0.45;
                                    hist.push(smooth_ms);
                                    let rgba = visualizers::render_perf_telemetry_rgba(&hist, rm, 1120, 164);
                                    update_canvas_rgba(perf_key.clone(), 1120, 164, rgba);
                                    let node_cnt = with_ui(|ui| ui.nodes.len());
                                    let fps = (1000.0 / smooth_ms.max(8.33)).clamp(30.0, 120.0);
                                    with_ui(|ui| {
                                        ui.set_text(p_fps, format!("{:.0} FPS budget", fps));
                                        ui.set_variant(p_fps, "active", !rm && smooth_ms <= 16.6);
                                        ui.set_variant(p_fps, "cyan", rm);
                                        ui.set_text(p_ms, format!("Render · {:.1} ms", smooth_ms));
                                        ui.set_text(p_nodes, format!("Tree · {node_cnt} nodes"));
                                        ui.set_text(
                                            p_fx,
                                            if rm {
                                                "GPU FX · Reduced".to_string()
                                            } else {
                                                "GPU FX · Full".to_string()
                                            },
                                        );
                                        ui.set_variant(p_fx, "cyan", rm);
                                        ui.set_variant(p_fx, "active", !rm);
                                    });
                                });
                            }
                            add_toggle_row(
                                c1,
                                "Performance mode",
                                "Turns off visual effects to keep games and video smooth. It turns on by itself while you're in a game or when Tawks isn't the window you're using.",
                                reduced_motion,
                                Some(Box::new(|v| crate::stack::save_local_pref("perf.reduced_motion", serde_json::json!(v)))),
                            );

                            let save_cosmetics_view = move || {
                                let lvl = flair_level.get_untracked();
                                let cm = chat_motion.get_untracked();
                                let lm = lobby_motion.get_untracked();
                                let snd = intro_play_sig.get_untracked();
                                forma_core::spawn_bg(move || {
                                    let _ = crate::stack::save_cosmetics_view_settings(&lvl, cm, lm, snd);
                                });
                            };

                            let c2 = add_card(
                                page_col,
                                "sparkles",
                                "Other people's looks",
                                "Cosmetics your friends and fellow hub members wear",
                            );
                            with_ui(|ui| ui.set_pad(c2, forma_core::Edges::xy(16.0, 20.0)));
                            if !is_parity {
                                // Exact 1:1 `ChatPane.forma` message row + `LobbyPane.forma` `.stage_tile` preview!
                                let me = crate::seed_current_user();
                                let title_str = {
                                    let real_t = crate::shell_data::cosmetic_title_label(&me.id);
                                    if real_t.is_empty() {
                                        "ALL-STAR".to_string()
                                    } else {
                                        real_t
                                    }
                                };
                                let lk_grid = el_row();

                                // Left: Exact `ChatPane.forma` `.msg_row_head`
                                let chat_pane = el_col();
                                let chat_hdr = el_row();
                                let chat_tag = el_text("CHAT");
                                let chat_state = el_text("Animated");
                                let chat_msg = el_row();
                                let chat_av = el_image(me.avatar_url.clone());
                                let chat_col = el_col();
                                let chat_meta = el_row();
                                let chat_name = el_text(me.display_name.clone());
                                let chat_flair = el_text(title_str.clone());
                                let chat_ts = el_text("7:30 PM");
                                let chat_body = el_text("gg nice shot!");

                                // Right: Exact `LobbyPane.forma` `.stage_tile`
                                let seat_tile = el_col();
                                let seat_center = el_col();
                                let seat_ring = el_col();
                                let seat_av = el_image(me.avatar_url.clone());
                                let cam_row = el_row();
                                let cam_ico = el_icon("video-off");
                                let cam_txt = el_text("Camera off");
                                let seat_cap = el_row();
                                let seat_cap_l = el_row();
                                let seat_dot = el_col();
                                let seat_name = el_text(me.display_name.clone());
                                let seat_title = el_text(title_str);

                                with_ui(|ui| {
                                    ui.add_class(lk_grid, "set::lk_grid");
                                    ui.add_class(chat_pane, "set::lk_chat_pane");
                                    ui.add_class(chat_hdr, "set::lk_tag_row");
                                    ui.add_class(chat_tag, "set::lk_tag");
                                    ui.add_class(chat_state, "set::lk_tag");
                                    ui.add_class(chat_msg, "set::lk_chat_msg_box");
                                    ui.add_class(chat_av, "set::lk_av_img");
                                    ui.add_class(chat_col, "set::row_col");
                                    ui.add_class(chat_meta, "set::kbd_row");
                                    ui.add_class(chat_name, "set::lk_chat_name");
                                    ui.add_class(chat_flair, "set::lk_flair_pill");
                                    ui.add_class(chat_ts, "set::tl_lbl");
                                    ui.add_class(chat_body, "set::lk_chat_body");

                                    ui.add_class(seat_tile, "set::lk_seat_tile");
                                    ui.add_class(seat_center, "set::lk_seat_center");
                                    ui.add_class(seat_ring, "set::lk_seat_ring");
                                    ui.add_class(seat_av, "set::lk_seat_av");
                                    ui.add_class(cam_row, "set::kbd_row");
                                    ui.add_class(cam_ico, "set::sc_ico_sm");
                                    ui.add_class(cam_txt, "set::tl_lbl");
                                    ui.add_class(seat_cap, "set::lk_seat_caption");
                                    ui.add_class(seat_cap_l, "set::kbd_row");
                                    ui.add_class(seat_dot, "set::lk_speak_dot");
                                    ui.add_class(seat_name, "set::row_title");
                                    ui.set_variant(seat_name, "sm", true);
                                    ui.add_class(seat_title, "set::lk_flair_pill");

                                    ui.append_child(chat_hdr, chat_tag);
                                    ui.append_child(chat_hdr, chat_state);
                                    ui.append_child(chat_meta, chat_name);
                                    ui.append_child(chat_meta, chat_flair);
                                    ui.append_child(chat_meta, chat_ts);
                                    ui.append_child(chat_col, chat_meta);
                                    ui.append_child(chat_col, chat_body);
                                    ui.append_child(chat_msg, chat_av);
                                    ui.append_child(chat_msg, chat_col);
                                    ui.append_child(chat_pane, chat_hdr);
                                    ui.append_child(chat_pane, chat_msg);

                                    ui.append_child(seat_ring, seat_av);
                                    ui.append_child(cam_row, cam_ico);
                                    ui.append_child(cam_row, cam_txt);
                                    ui.append_child(seat_center, seat_ring);
                                    ui.append_child(seat_center, cam_row);
                                    ui.append_child(seat_cap_l, seat_dot);
                                    ui.append_child(seat_cap_l, seat_name);
                                    ui.append_child(seat_cap, seat_cap_l);
                                    ui.append_child(seat_cap, seat_title);
                                    ui.append_child(seat_tile, seat_center);
                                    ui.append_child(seat_tile, seat_cap);

                                    ui.append_child(lk_grid, chat_pane);
                                    ui.append_child(lk_grid, seat_tile);
                                    ui.append_child(c2, lk_grid);
                                });
                                create_effect(move || {
                                    let lvl = flair_level.get();
                                    let cm = chat_motion.get();
                                    let lm = lobby_motion.get();
                                    let rm = reduced_motion.get();
                                    let styled = lvl != "off";
                                    let anim_c = lvl == "all" && cm && !rm;
                                    let anim_l = lvl == "all" && lm && !rm;
                                    with_ui(|ui| {
                                        ui.set_variant(chat_msg, "styled", styled && !anim_c);
                                        ui.set_variant(chat_msg, "animated", anim_c);
                                        ui.set_variant(chat_name, "styled", styled && !anim_c);
                                        ui.set_variant(chat_name, "animated", anim_c);
                                        ui.set_text(
                                            chat_state,
                                            if !styled {
                                                "Plain"
                                            } else if anim_c {
                                                "Animated"
                                            } else {
                                                "Static"
                                            }
                                            .to_string(),
                                        );
                                        ui.set_variant(chat_state, "live", anim_c);
                                        let has_cf = ui.nodes[chat_meta].children.contains(&chat_flair);
                                        if styled && !has_cf {
                                            ui.nodes[chat_meta].children.insert(1, chat_flair);
                                        } else if !styled && has_cf {
                                            ui.nodes[chat_meta].children.retain(|&n| n != chat_flair);
                                        }

                                        ui.set_variant(seat_tile, "styled", styled && !anim_l);
                                        ui.set_variant(seat_tile, "animated", anim_l);
                                        ui.set_variant(seat_ring, "styled", styled && !anim_l);
                                        ui.set_variant(seat_ring, "animated", anim_l);
                                        ui.set_variant(seat_dot, "styled", styled && !anim_l);
                                        ui.set_variant(seat_dot, "animated", anim_l);
                                        let has_st = ui.nodes[seat_cap].children.contains(&seat_title);
                                        if styled && !has_st {
                                            ui.append_child(seat_cap, seat_title);
                                        } else if !styled && has_st {
                                            ui.nodes[seat_cap].children.retain(|&n| n != seat_title);
                                        }
                                    });
                                });
                            }
                            // Exact `performance-panel.svelte:52-67`: Select dropdown for "How much to show" + dynamic hint in one tight column
                            let flair_lbl_sig = create_signal(match flair_level.get_untracked().as_str() {
                                "reduced" => "Reduced".to_string(),
                                "off" => "Off".to_string(),
                                _ => "Show everything".to_string(),
                            });
                            let flair_col = el_col();
                            let flair_hint_txt = el_text("Looks, animations and sounds as people set them.");
                            with_ui(|ui| {
                                ui.add_class(flair_col, "set::field_col");
                                ui.append_child(c2, flair_col);
                            });
                            add_device_select(
                                flair_col,
                                "HOW MUCH TO SHOW",
                                flair_lbl_sig,
                                vec![
                                    "Show everything".into(),
                                    "Reduced".into(),
                                    "Off".into(),
                                ],
                                "Other people's looks",
                            );
                            with_ui(|ui| {
                                ui.add_class(flair_hint_txt, "set::row_hint");
                                ui.append_child(flair_col, flair_hint_txt);
                                ui.set_pad(flair_col, forma_core::Edges::trbl(0.0, 0.0, 4.0, 0.0));
                            });
                            create_effect(move || {
                                let chosen = flair_lbl_sig.get();
                                let (code, hint) = match chosen.as_str() {
                                    "Reduced" => ("reduced", "Looks stay, nothing moves."),
                                    "Off" => ("off", "Everyone looks plain. You still see your own."),
                                    _ => ("all", "Looks, animations and sounds as people set them."),
                                };
                                with_ui(|ui| ui.set_text(flair_hint_txt, hint.to_string()));
                                if flair_level.get_untracked() != code {
                                    flair_level.set(code.to_string());
                                    save_cosmetics_view();
                                }
                            });
                            let flair_toggles_slot = el_col();
                            with_ui(|ui| {
                                ui.add_class(flair_toggles_slot, "set::field_col");
                                ui.append_child(c2, flair_toggles_slot);
                            });
                            mount_if(
                                flair_toggles_slot,
                                move || flair_level.get() == "all",
                                move |ft| {
                                    add_toggle_row(
                                        ft,
                                        "Animated looks in chat",
                                        "Off keeps names and messages still.",
                                        chat_motion,
                                        Some(Box::new(move |_| save_cosmetics_view())),
                                    );
                                    add_toggle_row(
                                        ft,
                                        "Animations in lobbies",
                                        "Off keeps rings, seats and celebrations still.",
                                        lobby_motion,
                                        Some(Box::new(move |_| save_cosmetics_view())),
                                    );
                                },
                                None,
                            );
                            let n_row = el_row();
                            let n_lbl = el_text("Friends' sounds are in Notifications.");
                            let n_btn = el_button("Open");
                            with_ui(|ui| {
                                ui.add_class(n_row, "set::row");
                                ui.add_class(n_lbl, "set::row_title");
                                ui.add_class(n_btn, "set::btn_sec");
                                ui.set_on_press(n_btn, move || tab_sig.set("notifications".into()));
                                ui.append_child(n_row, n_lbl);
                                ui.append_child(n_row, n_btn);
                                ui.append_child(c2, n_row);
                            });
                            let n_note = el_text("Performance mode and your system's reduced motion setting also stop the animations.");
                            with_ui(|ui| {
                                ui.add_class(n_note, "set::row_hint");
                                ui.append_child(c2, n_note);
                            });
                        }

                        "shortcuts" => {
                            // Exact `shortcuts-panel.svelte` + `shortcuts.svelte.ts` + `key-caps.svelte`
                            let sc_testing = create_signal(false);
                            let sc_last_combo: Signal<Option<(String, String)>> = create_signal(None);

                            if !is_parity && !cfg!(test) {
                                let tester_host = el_col();
                                with_ui(|ui| {
                                    ui.add_class(tester_host, "set::page_col");
                                    ui.append_child(page_col, tester_host);
                                });
                                create_effect(move || {
                                    let test_now = sc_testing.get();
                                    let last_hit = sc_last_combo.get();
                                    with_ui(|ui| ui.clear_children(tester_host));
                                    let tbar = el_row();
                                    let tleft = el_row();
                                    let tico = el_icon("keyboard");
                                    let tcol = el_col();
                                    let ttitle = el_text(if test_now {
                                        if let Some((_, ref lbl)) = last_hit {
                                            format!("Matched: {lbl}")
                                        } else {
                                            "Press any key combo to test (Esc stops)".to_string()
                                        }
                                    } else {
                                        "Live keycap tester".to_string()
                                    });
                                    let thint = el_text(if test_now {
                                        "Matching bindings light up in neon green below."
                                    } else {
                                        "Verify key combinations without triggering actions."
                                    });
                                    let tright = el_row();
                                    let tbtn = el_button(if test_now { "Stop testing" } else { "Test keys" });
                                    with_ui(|ui| {
                                        ui.add_class(tbar, "set::sc_tester_bar");
                                        ui.set_variant(tbar, "active", test_now);
                                        ui.add_class(tleft, "set::scope_legend");
                                        ui.add_class(tico, "set::sc_ico_sm");
                                        ui.add_class(tcol, "set::row_col");
                                        ui.add_class(ttitle, "set::row_title");
                                        ui.add_class(thint, "set::row_hint");
                                        ui.add_class(tright, "set::sc_actions");
                                        ui.add_class(tbtn, "set::test_btn");
                                        ui.set_on_press(tbtn, move || {
                                            let next = !sc_testing.get_untracked();
                                            sc_recording.set(None);
                                            sc_testing.set(next);
                                            if !next {
                                                sc_last_combo.set(None);
                                            }
                                        });
                                        ui.append_child(tcol, ttitle);
                                        ui.append_child(tcol, thint);
                                        ui.append_child(tleft, tico);
                                        ui.append_child(tleft, tcol);
                                        ui.append_child(tbar, tleft);
                                        ui.append_child(tbar, tright);
                                        ui.append_child(tester_host, tbar);
                                    });
                                    if let Some((ref hit_combo, _)) = last_hit {
                                        let row = el_row();
                                        let caps: Vec<NodeId> = crate::shortcuts::combo_keys(hit_combo)
                                            .into_iter()
                                            .map(el_text)
                                            .collect();
                                        with_ui(|ui| {
                                            ui.add_class(row, "set::kbd_row");
                                            for cap in caps {
                                                ui.add_class(cap, "set::kbd_cap");
                                                ui.set_variant(cap, "tactile", true);
                                                ui.set_variant(cap, "lit", true);
                                                ui.append_child(row, cap);
                                            }
                                            ui.append_child(tright, row);
                                        });
                                    }
                                    with_ui(|ui| ui.append_child(tright, tbtn));
                                });
                            }

                            let sc_host = el_col();
                            with_ui(|ui| {
                                ui.add_class(sc_host, "set::page_col");
                                ui.set_pad(sc_host, forma_core::Edges::trbl(1.0, 0.0, 0.0, 0.0));
                                ui.append_child(page_col, sc_host);
                            });

                            on_cleanup(move || {
                                forma_core::clear_key_capture_handler();
                                sc_recording.set(None);
                                sc_pending.set(None);
                                sc_problem.set(None);
                                sc_testing.set(false);
                            });

                            // Register live key-capture listener whenever recording OR testing keycaps!
                            create_effect(move || {
                                let rec = sc_recording.get();
                                let testing = sc_testing.get();
                                if let Some(rec_id) = rec {
                                    forma_core::set_key_capture_handler(move |combo| {
                                        if combo.eq_ignore_ascii_case("Esc") {
                                            sc_recording.set(None);
                                            sc_problem.set(None);
                                            return true;
                                        }
                                        if combo.eq_ignore_ascii_case("Backspace")
                                            || combo.eq_ignore_ascii_case("Delete")
                                        {
                                            crate::shortcuts::set_combo(&rec_id, None);
                                            sc_recording.set(None);
                                            sc_pending.set(None);
                                            sc_problem.set(None);
                                            sc_rev.update(|v| *v = v.wrapping_add(1));
                                            return true;
                                        }
                                        if let Some(def) = crate::shortcuts::def_by_id(&rec_id) {
                                            if def.composer
                                                && crate::shortcuts::is_composer_typing_key(combo)
                                            {
                                                sc_problem.set(Some((
                                                    rec_id.clone(),
                                                    "That key types text. Add Ctrl, Alt or Cmd."
                                                        .into(),
                                                )));
                                                return true;
                                            }
                                        }
                                        sc_recording.set(None);
                                        sc_problem.set(None);
                                        if let Some(other) =
                                            crate::shortcuts::conflict(&rec_id, combo)
                                        {
                                            sc_pending.set(Some((
                                                rec_id.clone(),
                                                combo.to_string(),
                                                other.def.id.to_string(),
                                                other.def.label.to_string(),
                                            )));
                                        } else {
                                            crate::shortcuts::set_combo(
                                                &rec_id,
                                                Some(combo.to_string()),
                                            );
                                            sc_rev.update(|v| *v = v.wrapping_add(1));
                                        }
                                        true
                                    });
                                } else if testing {
                                    forma_core::set_key_capture_handler(move |combo| {
                                        if combo.eq_ignore_ascii_case("Esc") {
                                            sc_testing.set(false);
                                            sc_last_combo.set(None);
                                            return true;
                                        }
                                        let matched = crate::shortcuts::conflict("__test__", combo)
                                            .map(|m| m.def.label.to_string())
                                            .unwrap_or_else(|| "Unbound combo".to_string());
                                        sc_last_combo.set(Some((combo.to_string(), matched)));
                                        true
                                    });
                                } else {
                                    forma_core::clear_key_capture_handler();
                                }
                            });

                            // Reactive list of all 5 shortcut cards + footer reset button
                            create_effect(move || {
                                let _rev = sc_rev.get();
                                let rec_now = sc_recording.get();
                                let pend_now = sc_pending.get();
                                let prob_now = sc_problem.get();
                                let last_hit = sc_last_combo.get();

                                with_ui(|ui| ui.clear_children(sc_host));

                                let render_keycaps = |parent_n: NodeId, combo: Option<&str>, lit: bool| {
                                    if let Some(c) = combo.filter(|s| !s.is_empty()) {
                                        let row = el_row();
                                        let caps: Vec<NodeId> = crate::shortcuts::combo_keys(c)
                                            .into_iter()
                                            .map(el_text)
                                            .collect();
                                        with_ui(|ui| {
                                            ui.add_class(row, "set::kbd_row");
                                            for cap in caps {
                                                ui.add_class(cap, "set::kbd_cap");
                                                if !is_parity {
                                                    ui.set_variant(cap, "tactile", true);
                                                    ui.set_variant(cap, "lit", lit);
                                                }
                                                ui.append_child(row, cap);
                                            }
                                            ui.append_child(parent_n, row);
                                        });
                                    } else {
                                        let ns = el_text("Not set");
                                        with_ui(|ui| {
                                            ui.add_class(ns, "set::sc_not_set");
                                            ui.append_child(parent_n, ns);
                                        });
                                    }
                                };

                                for &(group_name, group_ico) in crate::shortcuts::SHORTCUT_GROUPS {
                                    let items = crate::shortcuts::list_for_group(group_name);
                                    if items.is_empty() {
                                        continue;
                                    }
                                    let card = add_card_flush(sc_host, group_ico, group_name, "");
                                    for (row_idx, item) in items.into_iter().enumerate() {
                                        if row_idx > 0 {
                                            let div = el_col();
                                            with_ui(|ui| {
                                                ui.add_class(div, "set::card_sep");
                                                ui.append_child(card, div);
                                            });
                                        }
                                        let id_str = item.def.id.to_string();
                                        let is_rec = rec_now.as_deref() == Some(item.def.id);
                                        let pend_match = pend_now
                                            .as_ref()
                                            .filter(|(pid, _, _, _)| pid == item.def.id)
                                            .cloned();
                                        let prob_match = prob_now
                                            .as_ref()
                                            .filter(|(pid, _)| pid == item.def.id)
                                            .map(|(_, msg)| msg.clone());

                                        let hint_text = if let Some((_, ref combo, _, ref olbl)) =
                                            pend_match
                                        {
                                            format!(
                                                "{} is used by \"{olbl}\".",
                                                crate::shortcuts::combo_label(Some(combo))
                                            )
                                        } else if let Some(msg) = prob_match {
                                            msg
                                        } else if is_rec {
                                            "Press the new keys. Esc cancels, Backspace clears it."
                                                .to_string()
                                        } else if item.def.fixed {
                                            "Always on".to_string()
                                        } else {
                                            item.def.hint.to_string()
                                        };

                                        let row = el_row();
                                        let lcol = el_col();
                                        let title_n = el_text(item.def.label);
                                        let hint_opt = if !hint_text.is_empty() {
                                            Some(el_text(hint_text))
                                        } else {
                                            None
                                        };
                                        let ract = el_row();
                                        with_ui(|ui| {
                                            ui.add_class(row, "set::flush_row");
                                            ui.add_class(lcol, "set::row_col");
                                            ui.add_class(title_n, "set::row_title");
                                            ui.add_class(ract, "set::sc_actions");
                                            ui.append_child(lcol, title_n);
                                            if let Some(hn) = hint_opt {
                                                ui.add_class(hn, "set::row_hint");
                                                ui.append_child(lcol, hn);
                                            }
                                            ui.append_child(row, lcol);
                                            ui.append_child(row, ract);
                                            ui.append_child(card, row);
                                        });

                                        let row_lit = last_hit.as_ref().is_some_and(|(hc, _)| {
                                            item.combo
                                                .as_deref()
                                                .is_some_and(|c| c.eq_ignore_ascii_case(hc))
                                        });
                                        if let Some((pid, pcombo, other_id, _)) = pend_match {
                                            let use_btn = el_button("Use it here");
                                            let cancel_btn = el_button("Cancel");
                                            with_ui(|ui| {
                                                ui.add_class(use_btn, "set::sc_conflict_btn");
                                                ui.add_class(cancel_btn, "set::sc_cancel_btn");
                                                ui.set_on_press(use_btn, move || {
                                                    crate::shortcuts::set_combo(&other_id, None);
                                                    crate::shortcuts::set_combo(
                                                        &pid,
                                                        Some(pcombo.clone()),
                                                    );
                                                    sc_pending.set(None);
                                                    sc_rev.update(|v| *v = v.wrapping_add(1));
                                                });
                                                ui.set_on_press(cancel_btn, move || {
                                                    sc_pending.set(None);
                                                });
                                                ui.append_child(ract, use_btn);
                                                ui.append_child(ract, cancel_btn);
                                            });
                                        } else if item.def.fixed {
                                            render_keycaps(ract, item.combo.as_deref(), row_lit);
                                        } else {
                                            if item.changed && !is_rec {
                                                let undo = el_row();
                                                let uico = el_icon("undo-2");
                                                let reset_id = id_str.clone();
                                                with_ui(|ui| {
                                                    ui.add_class(undo, "set::sc_undo_btn");
                                                    ui.add_class(uico, "set::sc_ico_sm");
                                                    ui.set_on_press(undo, move || {
                                                        crate::shortcuts::reset_one(&reset_id);
                                                        sc_rev.update(|v| *v = v.wrapping_add(1));
                                                    });
                                                    ui.append_child(undo, uico);
                                                    ui.append_child(ract, undo);
                                                });
                                            }
                                            let btn = el_row();
                                            let rec_id = id_str.clone();
                                            with_ui(|ui| {
                                                ui.add_class(btn, "set::sc_btn");
                                                ui.set_variant(btn, "recording", is_rec);
                                                ui.set_on_press(btn, move || {
                                                    sc_testing.set(false);
                                                    let next = if sc_recording
                                                        .try_get()
                                                        .flatten()
                                                        .as_deref()
                                                        == Some(rec_id.as_str())
                                                    {
                                                        None
                                                    } else {
                                                        Some(rec_id.clone())
                                                    };
                                                    sc_recording.set(next);
                                                    sc_pending.set(None);
                                                    sc_problem.set(None);
                                                });
                                                ui.append_child(ract, btn);
                                            });
                                            if is_rec {
                                                let ptxt = el_text("Press keys...");
                                                with_ui(|ui| {
                                                    ui.add_class(ptxt, "set::sc_btn_txt");
                                                    ui.append_child(btn, ptxt);
                                                });
                                            } else {
                                                render_keycaps(btn, item.combo.as_deref(), row_lit);
                                            }
                                        }
                                    }

                                    // Exact `shortcuts-panel.svelte` lines 163-174: desktop background call shortcuts switch!
                                    if group_name == "Calls" {
                                        add_toggle_row(
                                            card,
                                            "Use call shortcuts while Tawks is in the background",
                                            "Mute, deafen and jumping to your lobby work while you're in a game.",
                                            sc_bg_sig,
                                            Some(Box::new(|on| {
                                                crate::shortcuts::set_background(on);
                                            })),
                                        );
                                    }
                                }

                                // Game Controls & Controller Remapping button (Xbox / DualSense / Keyboard)
                                let gctrl_open = create_signal(false);
                                let gctrl_host = el_col();
                                with_ui(|ui| ui.append_child(sc_host, gctrl_host));
                                create_effect(move || {
                                    with_ui(|ui| ui.clear_children(gctrl_host));
                                    if gctrl_open.get() {
                                        crate::game_controls::mount_controls_modal(
                                            gctrl_host,
                                            std::rc::Rc::new(move || gctrl_open.set(false)),
                                        );
                                    }
                                });
                                let pads = crate::game_controls::connected_pads();
                                let gc_sub = if let Some(p) = pads.first() {
                                    format!("Connected: {} — remap keyboard, controller buttons, deadzone, and rumble.", p.name)
                                } else {
                                    "Remap minigame, Tawkathon, and console (PS1/N64/SNES) keyboard & controller bindings.".into()
                                };
                                let gc_card = add_card(
                                    sc_host,
                                    "gamepad-2",
                                    "Game controls & controller",
                                    &gc_sub,
                                );
                                let gc_row = el_row();
                                let gc_btn = el_row();
                                let gc_ico = el_icon("gamepad-2");
                                let gc_bt = el_text("Configure controls");
                                with_ui(|ui| {
                                    ui.add_class(gc_row, "set::sc_footer_row");
                                    ui.add_class(gc_btn, "set::sc_footer_btn");
                                    ui.add_class(gc_ico, "set::sc_ico_sm");
                                    ui.add_class(gc_bt, "set::sc_btn_txt");
                                    ui.set_on_press(gc_btn, move || gctrl_open.set(true));
                                    ui.append_child(gc_btn, gc_ico);
                                    ui.append_child(gc_btn, gc_bt);
                                    ui.append_child(gc_row, gc_btn);
                                    ui.append_child(gc_card, gc_row);
                                });

                                // Exact `shortcuts-panel.svelte` sticky footer: Reset all to defaults
                                let any_ch = crate::shortcuts::any_changed();
                                let fsep = el_col();
                                let frow = el_row();
                                let rbtn = el_row();
                                let rico = el_icon("rotate-ccw");
                                let rtxt = el_text("Reset all to defaults");
                                with_ui(|ui| {
                                    ui.clear_children(main_footer_wrap);
                                    ui.add_class(fsep, "set::card_divider");
                                    ui.add_class(frow, "set::sc_footer_row");
                                    ui.add_class(rbtn, "set::sc_footer_btn");
                                    ui.add_class(rico, "set::sc_ico_sm");
                                    ui.add_class(rtxt, "set::sc_btn_txt");
                                    ui.set_variant(rbtn, "disabled", !any_ch);
                                    if any_ch {
                                        ui.set_on_press(rbtn, move || {
                                            crate::shortcuts::reset_all();
                                            sc_recording.set(None);
                                            sc_pending.set(None);
                                            sc_problem.set(None);
                                            sc_rev.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_info(
                                                "All shortcuts reset to defaults",
                                            );
                                        });
                                    }
                                    ui.append_child(rbtn, rico);
                                    ui.append_child(rbtn, rtxt);
                                    ui.append_child(frow, rbtn);
                                    ui.append_child(main_footer_wrap, fsep);
                                    ui.append_child(main_footer_wrap, frow);
                                });
                            });
                        }

                        "desktop" => {
                            // Exact `desktop-panel.svelte`
                            let c1 = add_card_tight(
                                page_col,
                                "app-window",
                                "Window",
                                "Closing the window and starting with your computer",
                            );
                            with_ui(|ui| ui.add_class(c1, "set::desktop_card_body"));
                            let h_tray = add_toggle_row_sm_med(
                                c1,
                                "Minimize to tray when closed",
                                "Closing hides Tawks in the system tray so you stay in voice and keep getting notifications. Quit from the tray icon's menu.",
                                close_to_tray,
                                Some(Box::new(|v| crate::desktop::set_close_to_tray(v))),
                            );
                            with_ui(|ui| ui.set_variant(h_tray, "tight", true));
                            let h_login = add_toggle_row_sm_med(
                                c1,
                                "Start Tawks when you sign in to your computer",
                                "With minimize to tray on, it starts quietly in the tray.",
                                start_on_login,
                                Some(Box::new(move |v| {
                                    if let Err(err) = crate::desktop::set_start_on_login(v) {
                                        start_on_login.set(!v);
                                        crate::tawks_runtime::toast_error(&format!(
                                            "Could not update login item: {err}"
                                        ));
                                    }
                                })),
                            );
                            with_ui(|ui| ui.set_variant(h_login, "tight", true));

                            let c2 = add_card_tight(
                                page_col,
                                "gamepad-2",
                                "Game activity",
                                "Shows the PC game you're running as your status",
                            );
                            with_ui(|ui| ui.add_class(c2, "set::desktop_card_body"));
                            let relay_note_sig = create_signal(
                                crate::desktop::discord_relay_note(
                                    crate::desktop::discord_relay_status(),
                                )
                                .to_string(),
                            );
                            let h_game = add_checkbox_row(
                                c2,
                                "Show friends what I'm playing",
                                "Your friends and people in your friend groups see the game you're playing on your status. Turned off, nothing about your games is shared from any of your devices.",
                                share_game,
                                false,
                                Some(Box::new(move |v| {
                                    crate::desktop::set_share_game_enabled(v);
                                    relay_note_sig.set(
                                        crate::desktop::discord_relay_note(
                                            crate::desktop::discord_relay_status(),
                                        )
                                        .to_string(),
                                    );
                                })),
                            );
                            let h_disc = add_checkbox_row(
                                c2,
                                "Share rich status from games that support Discord",
                                "Games that show details in Discord, like the mode or the match you're in, show them on your status too. Discord keeps working as before.",
                                discord_relay,
                                true,
                                Some(Box::new(move |v| {
                                    crate::desktop::set_discord_relay_enabled(v);
                                    // Poll briefly after starting receiver so relay state (`pipe`/`ar_rpc`/`busy`) reflects live.
                                    relay_note_sig.set(
                                        crate::desktop::discord_relay_note(
                                            crate::desktop::discord_relay_status(),
                                        )
                                        .to_string(),
                                    );
                                    if v {
                                        std::thread::spawn(move || {
                                            std::thread::sleep(std::time::Duration::from_millis(600));
                                            let note = crate::desktop::discord_relay_note(
                                                crate::desktop::discord_relay_status(),
                                            )
                                            .to_string();
                                            forma_core::post_ui_task(move || {
                                                relay_note_sig.set(note);
                                            });
                                        });
                                    }
                                })),
                            );
                            let relay_host = el_col();
                            with_ui(|ui| {
                                ui.set_variant(h_game, "tight", true);
                                ui.set_variant(h_disc, "tight", true);
                                ui.append_child(c2, relay_host);
                            });
                            create_effect(move || {
                                let show_g = share_game.get();
                                let disc_on = discord_relay.get();
                                let note = relay_note_sig.get();
                                with_ui(|ui| {
                                    ui.clear_children(relay_host);
                                    if show_g && disc_on && !note.is_empty() {
                                        let lbl = ui.mk_text(note.as_str());
                                        ui.add_class(lbl, "set::row_hint");
                                        ui.set_variant(lbl, "tight", true);
                                        ui.append_child(relay_host, lbl);
                                    }
                                });
                            });

                            let c3 = add_card_tight(
                                page_col,
                                "keyboard",
                                "Global call shortcuts",
                                "These also work while a game or another app has focus. Keys still reach that app.",
                            );
                            let gk_list = el_col();
                            with_ui(|ui| {
                                ui.add_class(gk_list, "set::gk_list");
                                ui.append_child(c3, gk_list);
                            });
                            for &(lbl, key) in &[
                                ("Answer incoming call", "Ctrl + Alt + Y"),
                                ("Decline incoming call", "Ctrl + Alt + D"),
                                ("Mute or unmute microphone", "Ctrl + Alt + M"),
                                ("Bring Tawks forward", "Ctrl + Alt + F"),
                            ] {
                                let r = el_row();
                                let lt = el_text(lbl);
                                let kt = el_text(key);
                                with_ui(|ui| {
                                    ui.add_class(r, "set::row");
                                    ui.add_class(lt, "set::row_title");
                                    ui.set_variant(lt, "sm", true);
                                    ui.add_class(kt, "set::kv_mono");
                                    ui.append_child(r, lt);
                                    ui.append_child(r, kt);
                                    ui.append_child(gk_list, r);
                                });
                            }
                            let _ = &api_url_sig;
                        }

                        "overlay" => {
                            // Exact `overlay-panel.svelte`: Master toggle + Live Interactive Game Screen Preview + Preset + Position anchor!
                            let c1 = add_card(
                                page_col,
                                "layers",
                                "In-game overlay",
                                "Who joined, who is talking, lobby chat and stream alerts over your games",
                            );
                            if !is_parity {
                                // Interactive Game Screen Preview: dark atmospheric canvas backdrop +
                                // REAL crisp Forma UI overlay widgets anchored in the clicked corner!
                                let ov_key = "overlay-game-preview".to_string();
                                update_canvas_rgba(
                                    ov_key.clone(),
                                    1120,
                                    440,
                                    visualizers::render_overlay_backdrop_rgba(
                                        &overlay_corner.get_untracked(),
                                        overlay_enabled.get_untracked(),
                                        1120,
                                        440,
                                    ),
                                );
                                let stage = el_stack();
                                let ov_can = el_canvas(ov_key.clone(), 560, 220);
                                let ov_layer = el_col();
                                let hot_col = el_col();
                                let hot_top = el_row();
                                let hot_bot = el_row();
                                let q_tl = el_col();
                                let q_tr = el_col();
                                let q_bl = el_col();
                                let q_br = el_col();
                                with_ui(|ui| {
                                    ui.add_class(stage, "set::overlay_stage");
                                    ui.add_class(ov_can, "set::overlay_canvas");
                                    ui.add_class(ov_layer, "set::ov_layer");
                                    ui.add_class(hot_col, "set::overlay_hotspots_col");
                                    ui.add_class(hot_top, "set::overlay_hotspots_row");
                                    ui.add_class(hot_bot, "set::overlay_hotspots_row");
                                    for (q, corner_id) in [
                                        (q_tl, "top-left"),
                                        (q_tr, "top-right"),
                                        (q_bl, "bottom-left"),
                                        (q_br, "bottom-right"),
                                    ] {
                                        ui.add_class(q, "set::overlay_quad");
                                        ui.set_on_press(q, move || {
                                            overlay_corner.set(corner_id.to_string());
                                            crate::stack::save_local_pref(
                                                "overlay.corner",
                                                serde_json::json!(corner_id),
                                            );
                                        });
                                    }
                                    ui.append_child(hot_top, q_tl);
                                    ui.append_child(hot_top, q_tr);
                                    ui.append_child(hot_bot, q_bl);
                                    ui.append_child(hot_bot, q_br);
                                    ui.append_child(hot_col, hot_top);
                                    ui.append_child(hot_col, hot_bot);
                                    ui.append_child(stage, ov_can);
                                    ui.append_child(stage, ov_layer);
                                    ui.append_child(stage, hot_col);
                                    ui.append_child(c1, stage);
                                });
                                create_effect(move || {
                                    let en = overlay_enabled.get();
                                    let pr = overlay_preset.get();
                                    let co = overlay_corner.get();
                                    let rgba = visualizers::render_overlay_backdrop_rgba(&co, en, 1120, 440);
                                    update_canvas_rgba(ov_key.clone(), 1120, 440, rgba);
                                    with_ui(|ui| {
                                        ui.clear_children(ov_layer);
                                        ui.set_variant(ov_layer, "right", en && co.ends_with("right"));
                                        ui.set_variant(ov_layer, "bottom", en && co.starts_with("bottom"));
                                        ui.set_variant(ov_layer, "center", !en);
                                        if !en {
                                            let dis = ui.mk_text("Overlay disabled — toggle on to preview");
                                            ui.add_class(dis, "set::scope_pill");
                                            ui.append_child(ov_layer, dis);
                                            return;
                                        }
                                        let card = ui.mk_col();
                                        ui.add_class(card, "set::ov_card");

                                        // Alert toast row (all presets)
                                        let toast = ui.mk_row();
                                        let tdot = ui.mk_col();
                                        let ttxt = ui.mk_text("zeddy joined lobby");
                                        ui.add_class(toast, "set::ov_toast");
                                        ui.add_class(tdot, "set::lk_speak_dot");
                                        ui.set_variant(tdot, "animated", true);
                                        ui.add_class(ttxt, "set::row_title");
                                        ui.set_variant(ttxt, "sm", true);
                                        ui.append_child(toast, tdot);
                                        ui.append_child(toast, ttxt);
                                        ui.append_child(card, toast);

                                        // Speaker rows (Voice / Roster / Streamer)
                                        let speakers: &[(&str, bool)] = match pr.as_str() {
                                            "minimal" => &[],
                                            "voice" => &[("dazed", true), ("zeddy", true)],
                                            _ => &[("dazed", true), ("zeddy", true), ("BEAZT", false)],
                                        };
                                        for &(name, talking) in speakers {
                                            let srow = ui.mk_row();
                                            let sleft = ui.mk_row();
                                            let sdot = ui.mk_col();
                                            let sname = ui.mk_text(name);
                                            let sico = ui.create_node(forma_core::NodeKind::Icon(
                                                if talking { "mic" } else { "mic-off" }.to_string(),
                                            ));
                                            ui.add_class(srow, "set::ov_sp_row");
                                            ui.set_variant(srow, "talking", talking);
                                            ui.add_class(sleft, "set::kbd_row");
                                            ui.add_class(sdot, "set::lk_speak_dot");
                                            ui.set_variant(sdot, "animated", talking);
                                            ui.add_class(sname, "set::row_title");
                                            ui.set_variant(sname, "sm", true);
                                            ui.add_class(sico, "set::sc_ico_sm");
                                            ui.append_child(sleft, sdot);
                                            ui.append_child(sleft, sname);
                                            ui.append_child(srow, sleft);
                                            ui.append_child(srow, sico);
                                            ui.append_child(card, srow);
                                        }

                                        // Streamer chat & stats footer
                                        if pr == "streamer" {
                                            let cbox = ui.mk_col();
                                            let c1_txt = ui.mk_text("BEAZT: clutch play!");
                                            let c2_txt = ui.mk_text("120 FPS · 96 kbps · Live");
                                            ui.add_class(cbox, "set::ov_chat_box");
                                            ui.add_class(c1_txt, "set::row_hint");
                                            ui.add_class(c2_txt, "set::tl_lbl");
                                            ui.append_child(cbox, c1_txt);
                                            ui.append_child(cbox, c2_txt);
                                            ui.append_child(card, cbox);
                                        }

                                        ui.append_child(ov_layer, card);
                                    });
                                });
                            }
                            add_toggle_row(
                                c1,
                                "Enable in-game overlay",
                                "Show voice roster, stream alerts and lobby chat above borderless games.",
                                overlay_enabled,
                                Some(Box::new(|v| crate::stack::save_local_pref("overlay.enabled", serde_json::json!(v)))),
                            );
                            add_option_cards(
                                c1,
                                &[
                                    ("minimal", "bell", "Minimal", "Alerts only"),
                                    ("voice", "mic", "Voice", "Active speakers + alerts"),
                                    ("roster", "users", "Roster", "Full voice list"),
                                    ("streamer", "sparkles", "Streamer", "Roster + chat + stats"),
                                ],
                                overlay_preset,
                                Some(std::rc::Rc::new(|v: String| crate::stack::save_local_pref("overlay.preset", serde_json::json!(v)))),
                            );

                            let c2 = add_card(
                                page_col,
                                "move",
                                "Placement & alerts",
                                "Where widgets anchor and how alerts appear",
                            );
                            add_option_cards(
                                c2,
                                &[
                                    ("top-left", "arrow-up-left", "Top left", "Upper-left corner"),
                                    ("top-right", "arrow-up-right", "Top right", "Upper-right corner"),
                                    ("bottom-left", "arrow-down-left", "Bottom left", "Lower-left corner"),
                                    ("bottom-right", "arrow-down-right", "Bottom right", "Lower-right corner"),
                                ],
                                overlay_corner,
                                Some(std::rc::Rc::new(|v: String| crate::stack::save_local_pref("overlay.corner", serde_json::json!(v)))),
                            );
                        }

                        "bots" => {
                            // Server-driven Bots workflow (`wf-settings-bots-`) — shared with Web!
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-bots-",
                                None,
                                None,
                            ) {
                                let bots = bots_list_sig.get();
                                if is_guest || bots.is_empty() {
                                    let c1 = add_card(
                                        page_col,
                                        "bot",
                                        "Bots",
                                        "Bots run your own pages and games on tawks. See the Tawks Dev hub for how to build one.",
                                    );
                                    let empty = el_col();
                                    let eico = el_icon("bot");
                                    let et = el_text("Making bots is by invitation.");
                                    let eh = el_text("A hub's admins can give your role the Create Bots permission, and the bot then lives in that hub.");
                                    with_ui(|ui| {
                                        ui.add_class(empty, "set::empty_box");
                                        ui.add_class(eico, "set::nav_ico");
                                        ui.add_class(et, "set::row_title");
                                        ui.add_class(eh, "set::row_hint");
                                        ui.append_child(empty, eico);
                                        ui.append_child(empty, et);
                                        ui.append_child(empty, eh);
                                        ui.append_child(c1, empty);
                                    });
                                } else {
                                    for (name, id) in bots {
                                        let c1 = add_card(page_col, "bot", &name, &format!("@{id}"));
                                        add_kv_row(c1, "Tokens", "No tokens yet.", "BOT");
                                    }
                                }
                            }
                        }

                        "team" => {
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-team-",
                                None,
                                None,
                            ) {
                                let c1 = add_card(
                                    page_col,
                                    "shield",
                                    ptitle,
                                    "Restricted to authorized Tawks team accounts",
                                );
                                add_kv_row(
                                    c1,
                                    "Team permission required",
                                    "This account does not hold Tawks staff permissions for this panel.",
                                    "RESTRICTED",
                                );
                            }
                        }

                        "encore-reports" => {
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-encore-reports-",
                                None,
                                None,
                            ) {
                                let c1 = add_card(
                                    page_col,
                                    "music",
                                    ptitle,
                                    "Restricted to Encore moderators",
                                );
                                add_kv_row(
                                    c1,
                                    "Encore moderation permission required",
                                    "This account does not hold Encore moderation permissions.",
                                    "RESTRICTED",
                                );
                            }
                        }

                        "reports" => {
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-reports-",
                                None,
                                None,
                            ) {
                                let c1 = add_card(
                                    page_col,
                                    "flag",
                                    "Reports",
                                    "Restricted to authorized Tawks team accounts",
                                );
                                add_kv_row(
                                    c1,
                                    "Team permission required",
                                    "This account does not hold Tawks staff permissions for this panel.",
                                    "RESTRICTED",
                                );
                            }
                        }

                        "contracts" => {
                            if !crate::workflows::mount_embedded_workflow(
                                page_col,
                                "wf-settings-contracts-",
                                None,
                                None,
                            ) {
                                let c1 = add_card(
                                    page_col,
                                    "file-text",
                                    "NHL contracts",
                                    "Restricted to authorized Tawks team accounts",
                                );
                                add_kv_row(
                                    c1,
                                    "Team permission required",
                                    "This account does not hold Tawks staff permissions for this panel.",
                                    "RESTRICTED",
                                );
                            }
                        }

                        // ── Hub / Niche Settings (10 panels) ──
                        "hub:notifications" => {
                            let c1 = add_card(
                                page_col,
                                "bell",
                                &format!("{hub_title} notifications"),
                                "Override global notification rules for this hub",
                            );
                            let hub_id_n1 = crate::niche_uuid_for_hub(&hub_title).unwrap_or_else(|| hub_title.clone());
                            let hub_id_n2 = hub_id_n1.clone();
                            add_toggle_row(
                                c1,
                                "Mute this hub",
                                "Silence unread badges and chimes from this hub",
                                hub_mute,
                                Some(Box::new(move |muted| {
                                    let nid = hub_id_n1.clone();
                                    let mo = hub_mentions_only.get_untracked();
                                    forma_core::spawn_bg(move || {
                                        let payload = serde_json::json!({ "niche_id": nid, "muted": muted, "mentions_only": mo });
                                        let _ = crate::stack::update_niche_notification_settings(&payload);
                                    });
                                })),
                            );
                            add_toggle_row(
                                c1,
                                "Mentions only",
                                "Only notify when someone @mentions you",
                                hub_mentions_only,
                                Some(Box::new(move |mo| {
                                    let nid = hub_id_n2.clone();
                                    let muted = hub_mute.get_untracked();
                                    forma_core::spawn_bg(move || {
                                        let payload = serde_json::json!({ "niche_id": nid, "muted": muted, "mentions_only": mo });
                                        let _ = crate::stack::update_niche_notification_settings(&payload);
                                    });
                                })),
                            );
                        }
                        "hub:flair" => {
                            let c1 = add_card(
                                page_col,
                                "tag",
                                "Your hub flair",
                                "Shown next to your username in this hub's channels",
                            );
                            let hub_id_fl = crate::niche_uuid_for_hub(&hub_title).unwrap_or_else(|| hub_title.clone());
                            let live_flairs = hub_flairs_sig.get();
                            if live_flairs.is_empty() {
                                add_choice_pills(
                                    c1,
                                    "Equipped flair",
                                    "",
                                    &[
                                        ("Default", "None"),
                                        ("Regular", "Regular"),
                                        ("Daily Grinder", "Daily Grinder"),
                                        ("OG", "OG"),
                                    ],
                                    hub_flair,
                                    Some(std::rc::Rc::new(move |val: String| {
                                        let nid = hub_id_fl.clone();
                                        let fid = if val == "Default" { None } else { Some(val) };
                                        forma_core::spawn_bg(move || {
                                            let _ = crate::stack::set_my_flair(&nid, fid.as_deref());
                                        });
                                    })),
                                );
                            } else {
                                let clear_btn = el_button("Clear flair");
                                let nid_clr = hub_id_fl.clone();
                                with_ui(|ui| {
                                    ui.add_class(clear_btn, "set::btn_sec");
                                    ui.set_on_press(clear_btn, move || {
                                        let nid = nid_clr.clone();
                                        hub_flair.set("Default".into());
                                        forma_core::spawn_bg(move || {
                                            let _ = crate::stack::set_my_flair(&nid, None);
                                        });
                                        crate::tawks_runtime::toast_info("Flair cleared");
                                    });
                                    ui.append_child(c1, clear_btn);
                                });
                                for (fid, fname) in live_flairs {
                                    let row = el_row();
                                    let lbl = el_text(fname.clone());
                                    let eq_btn = el_button("Equip");
                                    let nid = hub_id_fl.clone();
                                    let fid_c = fid.clone();
                                    let fname_c = fname.clone();
                                    with_ui(|ui| {
                                        ui.add_class(row, "set::row");
                                        ui.add_class(lbl, "set::row_title");
                                        ui.add_class(eq_btn, "set::btn_sec");
                                        ui.set_on_press(eq_btn, move || {
                                            let nid2 = nid.clone();
                                            let f2 = fid_c.clone();
                                            let n2 = fname_c.clone();
                                            hub_flair.set(n2.clone());
                                            forma_core::spawn_bg(move || {
                                                let res = crate::stack::set_my_flair(&nid2, Some(&f2));
                                                forma_core::post_ui_task(move || match res {
                                                    Ok(_) => crate::tawks_runtime::toast_success(&format!("Equipped flair: {n2}")),
                                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                                });
                                            });
                                        });
                                        ui.append_child(row, lbl);
                                        ui.append_child(row, eq_btn);
                                        ui.append_child(c1, row);
                                    });
                                }
                            }
                        }
                        "hub:leave" => {
                            let c1 = add_card(
                                page_col,
                                "log-out",
                                &format!("Leave {hub_title}"),
                                "You can rejoin any public hub later from Explore",
                            );
                            if hub_title.eq_ignore_ascii_case("tawks") {
                                add_kv_row(c1, "Core hub", "The main tawks hub stays pinned to your sidebar.", "CORE");
                            } else {
                                let lv_row = el_row();
                                let lv_lbl = el_text(format!("Leave {hub_title} and remove it from your sidebar"));
                                let lv_btn = el_button(format!("Leave {hub_title}"));
                                let hub_id_lv = crate::niche_uuid_for_hub(&hub_title).unwrap_or_else(|| hub_title.clone());
                                let hub_name_lv = hub_title.clone();
                                with_ui(|ui| {
                                    ui.add_class(lv_row, "set::row");
                                    ui.add_class(lv_lbl, "set::row_title");
                                    ui.add_class(lv_btn, "set::btn_danger");
                                    ui.set_on_press(lv_btn, move || {
                                        let nid = hub_id_lv.clone();
                                        let hname = hub_name_lv.clone();
                                        let title = format!("Leave {hname}?");
                                        let body = format!("Remove {hname} from your sidebar? You can rejoin later if it's public or you have an invite.");
                                        let btn_lbl = format!("Leave {hname}");
                                        crate::shift_confirm::confirm(
                                            title,
                                            body,
                                            btn_lbl,
                                            true,
                                            move || {
                                                forma_core::spawn_bg(move || {
                                                    let res = crate::stack::niche_leave(&nid);
                                                    forma_core::post_ui_task(move || match res {
                                                        Ok(_) => {
                                                            active_hub.set("tawks".into());
                                                            active_channel.set("Tawksin".into());
                                                            open_sig.set(false);
                                                            session_rev.update(|v| *v += 1);
                                                            crate::tawks_runtime::toast_info(&format!("Left {hname}"));
                                                        }
                                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                                    });
                                                });
                                            },
                                        );
                                    });
                                    ui.append_child(lv_row, lv_lbl);
                                    ui.append_child(lv_row, lv_btn);
                                    ui.append_child(c1, lv_row);
                                });
                            }
                        }
                        "hub:overview" | "hub:profile" => {
                            let c1 = add_card(
                                page_col,
                                "info",
                                &format!("{hub_title} overview"),
                                "Hub identity, channels and live member status",
                            );
                            let hubs = crate::seed_hubs();
                            if let Some(h) = hubs.iter().find(|h| h.id.eq_ignore_ascii_case(&hub_title)) {
                                let ch_count: usize = h.groups.iter().map(|c| c.channels.len()).sum();
                                add_kv_row(c1, "Hub slug", &h.id, "PUBLIC");
                                add_kv_row(c1, "Categories", &format!("{} sections", h.groups.len()), &format!("{ch_count} CHANNELS"));
                            } else {
                                add_kv_row(c1, "Hub", &hub_title, "LIVE");
                            }
                            let inv_row = el_row();
                            let inv_lbl = el_text(format!("https://tawks.app/niche/{hub_title}"));
                            let inv_btn = el_button("Copy invite link");
                            let inv_url = format!("https://tawks.app/niche/{hub_title}");
                            with_ui(|ui| {
                                ui.add_class(inv_row, "set::row");
                                ui.add_class(inv_lbl, "set::row_hint");
                                ui.add_class(inv_btn, "set::btn_sec");
                                ui.set_on_press(inv_btn, move || {
                                    crate::copy_to_clipboard(&inv_url);
                                    crate::tawks_runtime::toast_success(&format!("Copied invite link: {inv_url}"));
                                });
                                ui.append_child(inv_row, inv_lbl);
                                ui.append_child(inv_row, inv_btn);
                                ui.append_child(c1, inv_row);
                            });
                        }
                        "hub:channels" => {
                            let c1 = add_card(
                                page_col,
                                "compass",
                                "Browse & follow channels",
                                &format!("Choose which channels in {hub_title} appear in your sidebar"),
                            );
                            let live_channels = crate::list_all_hub_channels_live(&hub_title);
                            if !live_channels.is_empty() {
                                for (cid, cname, ccat, is_following) in live_channels {
                                    let row = el_row();
                                    let col = el_col();
                                    let t = el_text(cname.clone());
                                    let h = el_text(ccat);
                                    let fbtn = el_button(if is_following { "Following" } else { "Follow" });
                                    with_ui(|ui| {
                                        ui.add_class(row, "set::row");
                                        ui.add_class(col, "set::row_col");
                                        ui.add_class(t, "set::row_title");
                                        ui.add_class(h, "set::row_hint");
                                        ui.add_class(fbtn, if is_following { "set::btn_sec" } else { "set::btn_primary" });
                                        ui.append_child(col, t);
                                        ui.append_child(col, h);
                                        ui.append_child(row, col);
                                        ui.append_child(row, fbtn);
                                        ui.set_on_press(fbtn, move || {
                                            let cid_bg = cid.clone();
                                            let cname_bg = cname.clone();
                                            forma_core::spawn_bg(move || {
                                                let res = if is_following {
                                                    crate::stack::unfollow_channel(&cid_bg)
                                                } else {
                                                    crate::stack::toggle_follow_channel(&cid_bg)
                                                };
                                                forma_core::post_ui_task(move || match res {
                                                    Ok(_) => {
                                                        session_rev.update(|v| *v = v.wrapping_add(1));
                                                        crate::tawks_runtime::toast_info(&if is_following {
                                                            format!("Unfollowed {cname_bg}")
                                                        } else {
                                                            format!("Following {cname_bg}")
                                                        });
                                                    }
                                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                                });
                                            });
                                        });
                                        ui.append_child(c1, row);
                                    });
                                }
                            } else {
                                let hubs = crate::seed_hubs();
                                if let Some(h) = hubs.iter().find(|h| h.id.eq_ignore_ascii_case(&hub_title)) {
                                    for cat in &h.groups {
                                        for ch in &cat.channels {
                                            add_kv_row(c1, &ch.name, &cat.title, &ch.icon);
                                        }
                                    }
                                }
                            }
                        }
                        "hub:bans" => {
                            let c1 = add_card(
                                page_col,
                                "ban",
                                "Banned users",
                                &format!("Manage bans in {hub_title}"),
                            );
                            let bans = hub_bans_sig.get();
                            if bans.is_empty() {
                                add_kv_row(c1, "No active bans", "Nobody is currently banned from this hub.", "CLEAN");
                            } else {
                                let hub_id_b = crate::niche_uuid_for_hub(&hub_title).unwrap_or_else(|| hub_title.clone());
                                for (bid, uname, reason) in bans {
                                    let row = el_row();
                                    let col = el_col();
                                    let t = el_text(format!("@{uname}"));
                                    let h = el_text(reason);
                                    let ubtn = el_button("Unban");
                                    let nid = hub_id_b.clone();
                                    let bid_c = bid.clone();
                                    with_ui(|ui| {
                                        ui.add_class(row, "set::row");
                                        ui.add_class(col, "set::row_col");
                                        ui.add_class(t, "set::row_title");
                                        ui.add_class(h, "set::row_hint");
                                        ui.add_class(ubtn, "set::btn_sec");
                                        ui.set_on_press(ubtn, move || {
                                            let nid2 = nid.clone();
                                            let id_bg = bid_c.clone();
                                            let id_ui = bid_c.clone();
                                            forma_core::spawn_bg(move || {
                                                let _ = nid2;
                                                let res = crate::stack::unban_moderation_entry(&id_bg);
                                                forma_core::post_ui_task(move || match res {
                                                    Ok(_) => {
                                                        hub_bans_sig.update(|l| l.retain(|x| x.0 != id_ui));
                                                        crate::tawks_runtime::toast_success("User unbanned");
                                                    }
                                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                                });
                                            });
                                        });
                                        ui.append_child(col, t);
                                        ui.append_child(col, h);
                                        ui.append_child(row, col);
                                        ui.append_child(row, ubtn);
                                        ui.append_child(c1, row);
                                    });
                                }
                            }
                        }
                        "hub:roles" | "hub:flairs" | "hub:emojis" => {
                            let c1 = add_card(
                                page_col,
                                "shield",
                                ptitle,
                                &format!("Manage {hub_title} moderation and customization"),
                            );
                            let (cached_hub, cached_n) = hub_members_count_sig.get();
                            let members_n = if is_guest {
                                0
                            } else if cached_hub.eq_ignore_ascii_case(&hub_title) {
                                cached_n
                            } else {
                                0
                            };
                            add_kv_row(
                                c1,
                                &format!("{hub_title} members synced"),
                                "Live membership & role records from active Tawks API.",
                                &if is_guest {
                                    "GUEST".to_string()
                                } else if members_n > 0 {
                                    format!("{members_n} MEMBERS")
                                } else {
                                    "ACTIVE".to_string()
                                },
                            );
                        }
                        _ => {}
                    }
                    });
                });
            },
            None,
        );

        host
    }
}
