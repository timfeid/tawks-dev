//! Unified Hardware Gamepad (`gilrs`) + Remappable Keyboard/Controller Controls Engine.
//!
//! Matches Web's `open/games/canvases/src/party/settings.ts`, `settings-panel.svelte`,
//! `open/sdk/made-kit/client/src/controls.ts`, and `libs/game-displays/src/lib/displays/remote-play/input.ts`.
//!
//! Features:
//! - Real native controller support via `gilrs` (Xbox Series S|X, DualSense, Switch Pro, 8BitDo, etc.)
//! - Hot-plugging, multi-controller P1 + P2 assignment, analog sticks + triggers + d-pad + rumble FF
//! - Persistent `~/.config/forma-tawks/game_controls.json` with 2 keyboard slots per action,
//!   remappable controller buttons, stick deadzone, sound levels, and camera sensitivity/invertY
//! - Reusable native `mount_controls_modal(...)` UI (Controls / Controller / Sound / Camera tabs)

use forma_core::{
    clear_physical_key_capture, create_effect, create_signal, el_button, el_col, el_icon,
    el_overlay, el_row, el_scroll, el_text, is_physical_key_held, is_text_input_focused,
    on_cleanup, post_ui_task, set_physical_key_capture, with_ui, Align, Color, Corners, Edges,
    Justify, NodeId, Overflow, Size, StylePatch, StyleRule, StyleSheet, VariantBlock,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Standard-mapping Web Gamepad API snapshot (4 axes, 17 buttons, 0..=1 button values).
#[derive(Clone, Debug, Default)]
pub struct ConnectedPad {
    pub index: usize,
    pub name: String,
    pub axes: [f32; 4],
    pub buttons: [f32; 17],
}

/// Output sent over Remote Play WebRTC DataChannel `"pad"` (`{type:"input", axes, buttons, seq}`).
#[derive(Clone, Debug)]
pub struct RemotePadState {
    pub axes: [f32; 4],
    pub buttons: [f32; 17],
}

impl Default for RemotePadState {
    fn default() -> Self {
        Self {
            axes: [0.0; 4],
            buttons: [0.0; 17],
        }
    }
}

impl RemotePadState {
    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.buttons.iter().any(|&b| b > 0.5) || self.axes.iter().any(|&a| a.abs() > 0.3)
    }
}

/// Unified action input read by `MadeCanvas` and `PartyCanvas` (keyboard + mouse + gamepad).
#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct GameActionInput {
    pub move_x: f32,
    pub move_z: f32,
    pub look_x: f32,
    pub look_y: f32,
    pub action: bool,
    pub alt: bool,
    pub jump: bool,
    pub crouch: bool,
    pub shoulder: bool,
    pub vacuum: bool,
    pub blow: bool,
    pub interact: bool,
    pub up_held: bool,
    pub down_held: bool,
    pub left_held: bool,
    pub right_held: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PadBindings {
    pub action: usize,
    pub jump: usize,
    pub shoulder: usize,
    pub blow: usize,
    pub deadzone: f32,
    /// Optional 17-entry button remap table for Remote Play (index = virtual pad button -> physical button).
    pub remote_map: [usize; 17],
}

impl Default for PadBindings {
    fn default() -> Self {
        Self {
            action: 0,   // A / Cross
            jump: 1,     // B / Circle
            shoulder: 5, // Right bumper
            blow: 2,     // X / Square
            deadzone: 0.18,
            remote_map: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SoundControlSettings {
    pub master: f32,
    pub effects: f32,
    pub jingles: f32,
    pub ambience: f32,
}

impl Default for SoundControlSettings {
    fn default() -> Self {
        Self {
            master: 0.9,
            effects: 1.0,
            jingles: 0.8,
            ambience: 0.7,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CameraControlSettings {
    pub sensitivity: f32,
    pub invert_y: bool,
    pub throw_fov: f32,
}

impl Default for CameraControlSettings {
    fn default() -> Self {
        Self {
            sensitivity: 1.0,
            invert_y: false,
            throw_fov: 74.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GameControlSettings {
    pub keys: HashMap<String, Vec<String>>,
    pub pad: PadBindings,
    pub sound: SoundControlSettings,
    pub camera: CameraControlSettings,
}

impl Default for GameControlSettings {
    fn default() -> Self {
        let mut keys = HashMap::new();
        // Party / Minigames standard bindings (`party/settings.ts`)
        keys.insert("up".into(), vec!["KeyW".into(), "ArrowUp".into()]);
        keys.insert("down".into(), vec!["KeyS".into(), "ArrowDown".into()]);
        keys.insert("left".into(), vec!["KeyA".into(), "ArrowLeft".into()]);
        keys.insert("right".into(), vec!["KeyD".into(), "ArrowRight".into()]);
        keys.insert("action".into(), vec!["Space".into()]);
        keys.insert("jump".into(), vec!["Space".into()]);
        keys.insert("crouch".into(), vec!["ControlLeft".into(), "KeyC".into()]);
        keys.insert("shoulder".into(), vec!["KeyQ".into()]);
        keys.insert("vacuum".into(), vec!["KeyV".into()]);
        keys.insert("blow".into(), vec!["KeyF".into()]);
        keys.insert("interact".into(), vec!["KeyE".into()]);
        // Remote Play keyboard bindings (`remote-play/input.ts`)
        keys.insert("rp_a".into(), vec!["Space".into()]);
        keys.insert("rp_b".into(), vec!["KeyK".into()]);
        keys.insert("rp_x".into(), vec!["KeyJ".into()]);
        keys.insert("rp_y".into(), vec!["KeyI".into()]);
        keys.insert("rp_l1".into(), vec!["KeyQ".into()]);
        keys.insert("rp_r1".into(), vec!["KeyE".into()]);
        keys.insert("rp_l2".into(), vec!["KeyZ".into()]);
        keys.insert("rp_r2".into(), vec!["KeyC".into()]);
        keys.insert("rp_select".into(), vec!["ShiftLeft".into()]);
        keys.insert("rp_start".into(), vec!["Enter".into()]);
        keys.insert("rp_dpad_up".into(), vec!["ArrowUp".into()]);
        keys.insert("rp_dpad_down".into(), vec!["ArrowDown".into()]);
        keys.insert("rp_dpad_left".into(), vec!["ArrowLeft".into()]);
        keys.insert("rp_dpad_right".into(), vec!["ArrowRight".into()]);
        Self {
            keys,
            pad: PadBindings::default(),
            sound: SoundControlSettings::default(),
            camera: CameraControlSettings::default(),
        }
    }
}

pub const ACTION_ROWS: &[(&str, &str, &str)] = &[
    ("up", "Up / forward", "Move"),
    ("down", "Down / back", "Move"),
    ("left", "Left / turn left", "Move"),
    ("right", "Right / turn right", "Move"),
    ("action", "Action, throw, swing, stop", "Act"),
    ("jump", "Jump", "Act"),
    ("crouch", "Crouch", "Act"),
    ("shoulder", "Swap shoulder / L1", "Act"),
    ("vacuum", "Take out vacuum", "Act"),
    ("interact", "Use / interact / R1", "Act"),
    ("blow", "Blow / fire", "Act"),
    ("rp_a", "Console A / Cross", "Console (PS1/N64/SNES)"),
    ("rp_b", "Console B / Circle", "Console (PS1/N64/SNES)"),
    ("rp_x", "Console X / Square", "Console (PS1/N64/SNES)"),
    ("rp_y", "Console Y / Triangle", "Console (PS1/N64/SNES)"),
    ("rp_l1", "Console L1 / LB", "Console (PS1/N64/SNES)"),
    ("rp_r1", "Console R1 / RB", "Console (PS1/N64/SNES)"),
    ("rp_l2", "Console L2 / LT", "Console (PS1/N64/SNES)"),
    ("rp_r2", "Console R2 / RT", "Console (PS1/N64/SNES)"),
    ("rp_start", "Console Start", "Console (PS1/N64/SNES)"),
    ("rp_select", "Console Select", "Console (PS1/N64/SNES)"),
];

pub fn pad_button_name(index: usize) -> String {
    match index {
        0 => "A / Cross".into(),
        1 => "B / Circle".into(),
        2 => "X / Square".into(),
        3 => "Y / Triangle".into(),
        4 => "Left bumper (L1)".into(),
        5 => "Right bumper (R1)".into(),
        6 => "Left trigger (L2)".into(),
        7 => "Right trigger (R2)".into(),
        8 => "Select / View".into(),
        9 => "Start / Menu".into(),
        10 => "Left stick (L3)".into(),
        11 => "Right stick (R3)".into(),
        12 => "D-Pad Up".into(),
        13 => "D-Pad Down".into(),
        14 => "D-Pad Left".into(),
        15 => "D-Pad Right".into(),
        16 => "Guide / Home".into(),
        other => format!("Button {}", other + 1),
    }
}

pub fn key_display_name(code: &str) -> String {
    if let Some(rest) = code.strip_prefix("Key") {
        return rest.to_string();
    }
    if let Some(rest) = code.strip_prefix("Digit") {
        return rest.to_string();
    }
    match code {
        "Space" => "Space".into(),
        "ShiftLeft" => "Left Shift".into(),
        "ShiftRight" => "Right Shift".into(),
        "ControlLeft" => "Left Ctrl".into(),
        "ControlRight" => "Right Ctrl".into(),
        "AltLeft" => "Left Alt".into(),
        "AltRight" => "Right Alt".into(),
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        "Enter" => "Enter".into(),
        "Tab" => "Tab".into(),
        other => other.to_string(),
    }
}

fn config_path() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("FORMA_DATA_DIR") {
        if !dir.trim().is_empty() {
            return Some(PathBuf::from(dir).join("game_controls.json"));
        }
    }
    let home = std::env::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".config/forma-tawks/game_controls.json"))
}

static SETTINGS: OnceLock<Mutex<GameControlSettings>> = OnceLock::new();
static PADS: OnceLock<Mutex<Vec<ConnectedPad>>> = OnceLock::new();
static RUMBLE_QUEUE: OnceLock<Mutex<Vec<(usize, f32, f32)>>> = OnceLock::new();
static POLLER_STARTED: AtomicBool = AtomicBool::new(false);

fn load_settings_from_disk() -> GameControlSettings {
    let defaults = GameControlSettings::default();
    let Some(path) = config_path() else {
        return defaults;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return defaults;
    };
    let Ok(mut loaded) = serde_json::from_str::<GameControlSettings>(&raw) else {
        return defaults;
    };
    for (k, v) in defaults.keys {
        loaded.keys.entry(k).or_insert(v);
    }
    loaded
}

fn save_settings_to_disk(s: &GameControlSettings) {
    if cfg!(test) {
        return;
    }
    if let Some(path) = config_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_string_pretty(s) {
            let _ = std::fs::write(path, data);
        }
    }
}

pub fn get_settings() -> GameControlSettings {
    SETTINGS
        .get_or_init(|| Mutex::new(load_settings_from_disk()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn update_settings(f: impl FnOnce(&mut GameControlSettings)) -> GameControlSettings {
    let lock = SETTINGS.get_or_init(|| Mutex::new(load_settings_from_disk()));
    let mut g = lock.lock().unwrap();
    f(&mut g);
    let cloned = g.clone();
    drop(g);
    save_settings_to_disk(&cloned);
    cloned
}

pub fn reset_settings() -> GameControlSettings {
    update_settings(|s| *s = GameControlSettings::default())
}

pub fn set_key_binding(action: &str, slot: usize, code: String) -> GameControlSettings {
    update_settings(|s| {
        let entry = s.keys.entry(action.to_string()).or_default();
        if slot < entry.len() {
            entry[slot] = code;
        } else {
            entry.push(code);
        }
        entry.retain(|c| !c.is_empty());
    })
}

pub fn clear_key_binding(action: &str, slot: usize) -> GameControlSettings {
    update_settings(|s| {
        if let Some(entry) = s.keys.get_mut(action) {
            if slot < entry.len() {
                entry.remove(slot);
            }
        }
    })
}

/// Start background `gilrs` (+ macOS Xbox 360 wireless USB) hardware controller poller thread (idempotent).
pub fn ensure_gamepad_poller() {
    if POLLER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::x360w_macos::ensure_started();
    crate::hid_instruments_macos::ensure_started();
    std::thread::Builder::new()
        .name("forma-gamepad".into())
        .spawn(move || {
            let mut gilrs = gilrs::Gilrs::new().ok();
            let mut active_effects: HashMap<usize, gilrs::ff::Effect> = HashMap::new();
            loop {
                let focused = forma_core::is_window_focused();
                crate::x360w_macos::set_active(focused);

                let mut pads_scored: Vec<(bool, gilrs::GamepadId, ConnectedPad)> = Vec::new();
                if let Some(ref mut gilrs) = gilrs {
                    while gilrs.next_event().is_some() {}

                    for (id, pad) in gilrs.gamepads() {
                        if !pad.is_connected() {
                            continue;
                        }
                        let is_sdl_mapped = pad.mapping_source() == gilrs::MappingSource::SdlMappings;
                        let name_lower = pad.name().to_ascii_lowercase();
                        let is_non_gamepad_hid = !is_sdl_mapped
                            && (name_lower.contains("system control")
                                || name_lower.contains("consumer control")
                                || name_lower.contains("keyboard")
                                || name_lower.contains("trackpad")
                                || name_lower.contains("touchpad")
                                || name_lower.contains("mouse")
                                || pad.button_code(gilrs::Button::South).is_none());
                        if is_non_gamepad_hid {
                            continue;
                        }
                        let axis = |a: gilrs::Axis| {
                            pad.axis_data(a).map(|d| d.value()).unwrap_or(0.0).clamp(-1.0, 1.0)
                        };
                        let btn = |b: gilrs::Button| {
                            if let Some(d) = pad.button_data(b) {
                                if d.is_pressed() {
                                    d.value().max(1.0).clamp(0.0, 1.0)
                                } else {
                                    d.value().clamp(0.0, 1.0)
                                }
                            } else if pad.is_pressed(b) {
                                1.0
                            } else {
                                0.0
                            }
                        };
                        let mut axes = [
                            axis(gilrs::Axis::LeftStickX),
                            -axis(gilrs::Axis::LeftStickY),
                            axis(gilrs::Axis::RightStickX),
                            -axis(gilrs::Axis::RightStickY),
                        ];
                        // Map triggers if reported as axes on some Linux drivers (only when the axis actually exists;
                        // otherwise a missing axis would read 0.0 and map to 0.5!).
                        let lt_axis = pad
                            .axis_data(gilrs::Axis::LeftZ)
                            .map(|d| ((d.value() + 1.0) * 0.5).clamp(0.0, 1.0))
                            .unwrap_or(0.0);
                        let rt_axis = pad
                            .axis_data(gilrs::Axis::RightZ)
                            .map(|d| ((d.value() + 1.0) * 0.5).clamp(0.0, 1.0))
                            .unwrap_or(0.0);
                        let lt_val = btn(gilrs::Button::LeftTrigger2).max(lt_axis);
                        let rt_val = btn(gilrs::Button::RightTrigger2).max(rt_axis);
                        // Also read hat D-Pad axes (`ABS_HAT0X` / `ABS_HAT0Y`) used by Xbox/Linux xpad
                        let dpad_x = axis(gilrs::Axis::DPadX);
                        let dpad_y = axis(gilrs::Axis::DPadY);
                        let mut buttons = [0.0f32; 17];
                        buttons[0] = btn(gilrs::Button::South);
                        buttons[1] = btn(gilrs::Button::East);
                        buttons[2] = btn(gilrs::Button::West);
                        buttons[3] = btn(gilrs::Button::North);
                        buttons[4] = btn(gilrs::Button::LeftTrigger);
                        buttons[5] = btn(gilrs::Button::RightTrigger);
                        buttons[6] = lt_val;
                        buttons[7] = rt_val;
                        buttons[8] = btn(gilrs::Button::Select);
                        buttons[9] = btn(gilrs::Button::Start);
                        buttons[10] = btn(gilrs::Button::LeftThumb);
                        buttons[11] = btn(gilrs::Button::RightThumb);
                        buttons[12] = btn(gilrs::Button::DPadUp).max(if dpad_y > 0.5 { 1.0 } else { 0.0 });
                        buttons[13] = btn(gilrs::Button::DPadDown).max(if dpad_y < -0.5 { 1.0 } else { 0.0 });
                        buttons[14] = btn(gilrs::Button::DPadLeft).max(if dpad_x < -0.5 { 1.0 } else { 0.0 });
                        buttons[15] = btn(gilrs::Button::DPadRight).max(if dpad_x > 0.5 { 1.0 } else { 0.0 });
                        buttons[16] = btn(gilrs::Button::Mode);
                        for a in &mut axes {
                            if !a.is_finite() {
                                *a = 0.0;
                            }
                        }
                        pads_scored.push((
                            is_sdl_mapped,
                            id,
                            ConnectedPad {
                                index: 0,
                                name: pad.name().to_string(),
                                axes,
                                buttons,
                            },
                        ));
                    }
                }
                // Always place SDL-mapped real controllers before fallback driver devices
                pads_scored.sort_by_key(|(is_sdl, _, _)| !*is_sdl);
                let mut pads = Vec::with_capacity(pads_scored.len() + crate::x360w_macos::MAX_SLOTS);
                let mut ids = Vec::with_capacity(pads_scored.len());
                for (idx, (_, id, mut cp)) in pads_scored.into_iter().enumerate() {
                    cp.index = idx;
                    ids.push((idx, id));
                    pads.push(cp);
                }

                // Append any macOS Xbox 360 Wireless Receiver controllers (045e:0291/0719/02a9).
                let mut x360_slots: Vec<(usize, usize)> = Vec::new();
                for (slot, st) in crate::x360w_macos::snapshot().into_iter().enumerate() {
                    if !st.connected {
                        continue;
                    }
                    let idx = pads.len();
                    let (axes, buttons) = st.to_web_gamepad();
                    x360_slots.push((idx, slot));
                    pads.push(ConnectedPad {
                        index: idx,
                        name: format!("Xbox 360 Wireless Controller (P{})", slot + 1),
                        axes,
                        buttons,
                    });
                }

                // Append any macOS USB HID rhythm instruments (Harmonix PS3 Drum Kit/Guitar, RedOctane).
                for inst in crate::hid_instruments_macos::snapshot() {
                    let idx = pads.len();
                    pads.push(ConnectedPad {
                        index: idx,
                        name: inst.id,
                        axes: inst.axes,
                        buttons: inst.buttons,
                    });
                }

                let has_pads = !pads.is_empty();
                if let Ok(mut guard) = PADS.get_or_init(|| Mutex::new(Vec::new())).lock() {
                    if has_pads || !guard.is_empty() {
                        *guard = pads;
                    }
                }

                // Process any queued force-feedback rumble commands
                let rumbles: Vec<(usize, f32, f32)> = if has_pads {
                    RUMBLE_QUEUE
                        .get_or_init(|| Mutex::new(Vec::new()))
                        .lock()
                        .map(|mut q| q.drain(..).collect())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                for (pad_idx, strong, weak) in rumbles {
                    if let Some(&(_, slot)) = x360_slots.iter().find(|(i, _)| *i == pad_idx) {
                        crate::x360w_macos::set_rumble(slot, strong, weak);
                        continue;
                    }
                    if let Some(ref mut gilrs) = gilrs {
                        if let Some(&(_, gid)) = ids.iter().find(|(i, _)| *i == pad_idx) {
                            if let Some(old) = active_effects.remove(&pad_idx) {
                                let _ = old.stop();
                            }
                            if strong > 0.01 || weak > 0.01 {
                                use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Replay, Ticks};
                                let s_mag = (strong.clamp(0.0, 1.0) * 65535.0) as u16;
                                let w_mag = (weak.clamp(0.0, 1.0) * 65535.0) as u16;
                                let dur = Ticks::from_ms(400);
                                if let Ok(eff) = EffectBuilder::new()
                                    .add_effect(BaseEffect {
                                        kind: BaseEffectType::Strong { magnitude: s_mag },
                                        scheduling: Replay {
                                            play_for: dur,
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    })
                                    .add_effect(BaseEffect {
                                        kind: BaseEffectType::Weak { magnitude: w_mag },
                                        scheduling: Replay {
                                            play_for: dur,
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    })
                                    .gamepads(&[gid])
                                    .finish(gilrs)
                                {
                                    let _ = eff.play();
                                    active_effects.insert(pad_idx, eff);
                                }
                            }
                        }
                    }
                }

                // Adaptive poll cadence: 8ms (~125Hz) only when a controller is connected & focused;
                // 500ms-1500ms when idle with no controller so we never cause idle wakeups.
                let sleep_ms = match (has_pads, focused) {
                    (true, true) => 8,
                    (true, false) => 200,
                    (false, true) => 500,
                    (false, false) => 1500,
                };
                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        })
        .ok();
}

pub fn connected_pads() -> Vec<ConnectedPad> {
    ensure_gamepad_poller();
    PADS.get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn rumble_pad(pad_index: usize, strong: f32, weak: f32) {
    if let Ok(mut q) = RUMBLE_QUEUE.get_or_init(|| Mutex::new(Vec::new())).lock() {
        q.push((pad_index, strong, weak));
    }
}

/// Diagnostic lines matching Web's `PadReader::describe()`.
pub fn describe_pads() -> Vec<String> {
    let pads = connected_pads();
    if pads.is_empty() {
        return vec!["no controllers detected — plug one in and press any button".into()];
    }
    pads.iter()
        .map(|p| {
            let pressed: Vec<String> = p
                .buttons
                .iter()
                .enumerate()
                .filter(|(_, &v)| v > 0.5)
                .map(|(i, _)| i.to_string())
                .collect();
            let axes = p
                .axes
                .iter()
                .map(|a| format!("{a:.1}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!(
                "{}: {} [standard, 17 buttons, 4 axes] pressed {} axes {}",
                p.index,
                p.name,
                if pressed.is_empty() {
                    "-".to_string()
                } else {
                    pressed.join(",")
                },
                axes
            )
        })
        .collect()
}

fn action_key_held(settings: &GameControlSettings, action: &str) -> bool {
    if is_text_input_focused() {
        return false;
    }
    settings
        .keys
        .get(action)
        .map(|codes| codes.iter().any(|c| is_physical_key_held(c)))
        .unwrap_or(false)
}

fn apply_deadzone(v: f32, dz: f32) -> f32 {
    if v.abs() < dz {
        0.0
    } else {
        ((v.abs() - dz) / (1.0 - dz).max(0.01)).clamp(0.0, 1.0) * v.signum()
    }
}

/// Read combined Keyboard + Hardware Controller input for Builder Minigames (`MadeCanvas`)
/// and Tawkathon Classics (`PartyCanvas`).
pub fn read_game_action_input() -> GameActionInput {
    let s = get_settings();
    let pads = connected_pads();
    let pad = pads.first();

    let up_k = action_key_held(&s, "up");
    let down_k = action_key_held(&s, "down");
    let left_k = action_key_held(&s, "left");
    let right_k = action_key_held(&s, "right");

    let mut mx = (if right_k { 1.0 } else { 0.0 }) - (if left_k { 1.0 } else { 0.0 });
    let mut mz = (if down_k { 1.0 } else { 0.0 }) - (if up_k { 1.0 } else { 0.0 });
    let mut lx = 0.0f32;
    let mut ly = 0.0f32;

    let mut action = action_key_held(&s, "action");
    let mut jump = action_key_held(&s, "jump");
    let mut crouch = action_key_held(&s, "crouch");
    let mut shoulder = action_key_held(&s, "shoulder");
    let mut vacuum = action_key_held(&s, "vacuum");
    let mut blow = action_key_held(&s, "blow");
    let mut interact = action_key_held(&s, "interact");
    let mut alt = !is_text_input_focused()
        && (is_physical_key_held("ShiftLeft")
            || is_physical_key_held("ShiftRight")
            || interact);

    if let Some(p) = pad {
        let dz = s.pad.deadzone.clamp(0.05, 0.5);
        let px = apply_deadzone(p.axes[0], dz);
        let pz = apply_deadzone(p.axes[1], dz);
        if px.abs() > 0.01 || pz.abs() > 0.01 {
            mx = px;
            mz = pz;
        } else {
            if p.buttons[14] > 0.5 {
                mx = -1.0;
            }
            if p.buttons[15] > 0.5 {
                mx = 1.0;
            }
            if p.buttons[12] > 0.5 {
                mz = -1.0;
            }
            if p.buttons[13] > 0.5 {
                mz = 1.0;
            }
        }
        lx = apply_deadzone(p.axes[2], dz) * s.camera.sensitivity;
        ly = apply_deadzone(p.axes[3], dz)
            * s.camera.sensitivity
            * if s.camera.invert_y { -1.0 } else { 1.0 };

        let b_at = |idx: usize| p.buttons.get(idx).copied().unwrap_or(0.0) > 0.5;
        if b_at(s.pad.action) || b_at(7) {
            action = true;
        }
        if b_at(s.pad.jump) || b_at(0) {
            jump = true;
        }
        if b_at(1) || b_at(10) {
            crouch = true;
            alt = true;
        }
        if b_at(s.pad.shoulder) {
            shoulder = true;
        }
        if b_at(s.pad.blow) {
            blow = true;
        }
        if b_at(3) {
            vacuum = true;
        }
        if b_at(2) {
            interact = true;
        }
    }

    let len = (mx * mx + mz * mz).hypot(0.0).max((mx * mx + mz * mz).sqrt());
    if len > 1.0 {
        mx /= len;
        mz /= len;
    }

    GameActionInput {
        move_x: mx,
        move_z: mz,
        look_x: lx,
        look_y: ly,
        action,
        alt,
        jump,
        crouch,
        shoulder,
        vacuum,
        blow,
        interact,
        up_held: up_k || mz < -0.4,
        down_held: down_k || mz > 0.4,
        left_held: left_k || mx < -0.4,
        right_held: right_k || mx > 0.4,
    }
}

/// Read Remote Play pad state (`axes: [4], buttons: [17]`) for player slot 0 or 1.
/// Uses physical controller if connected (respecting `swapped` and `pad.remote_map`),
/// falling back to remapped keyboard bindings (`rp_*` + WASD/Arrows) for the keyboard seat.
pub fn read_remote_play_pad(slot: usize, swapped: bool) -> (RemotePadState, String) {
    let s = get_settings();
    let pads = connected_pads();

    // Assign devices matching `libs/game-displays/src/lib/displays/remote-play/assign.ts`:
    // 0 pads -> slot 0 = Keyboard, slot 1 = None
    // 1 pad  -> unswapped: slot 0 = Pad 0, slot 1 = Keyboard; swapped: slot 0 = Keyboard, slot 1 = Pad 0
    // 2+ pads-> unswapped: slot 0 = Pad 0, slot 1 = Pad 1; swapped: slot 0 = Pad 1, slot 1 = Pad 0
    enum Dev<'a> {
        Pad(&'a ConnectedPad),
        Keyboard,
        None,
    }
    let dev = match pads.len() {
        0 => {
            if slot == 0 {
                Dev::Keyboard
            } else {
                Dev::None
            }
        }
        1 => match (slot, swapped) {
            (0, false) | (1, true) => Dev::Pad(&pads[0]),
            (1, false) | (0, true) => Dev::Keyboard,
            _ => Dev::None,
        },
        _ => match (slot, swapped) {
            (0, false) | (1, true) => Dev::Pad(&pads[0]),
            (1, false) | (0, true) => Dev::Pad(&pads[1]),
            (n, _) if n < pads.len() => Dev::Pad(&pads[n]),
            (n, _) if n == pads.len() && n < 4 => Dev::Keyboard,
            _ => Dev::None,
        },
    };

    match dev {
        Dev::Pad(p) => {
            let dz = s.pad.deadzone.clamp(0.05, 0.5);
            let mut st = RemotePadState::default();
            for i in 0..4 {
                st.axes[i] = apply_deadzone(p.axes[i], dz);
            }
            for virt in 0..17 {
                let phys = s.pad.remote_map[virt].min(16);
                st.buttons[virt] = p.buttons[phys];
            }
            (st, format!("Controller {} ({})", p.index + 1, p.name))
        }
        Dev::Keyboard => {
            let mut st = RemotePadState::default();
            if !is_text_input_focused() {
                if action_key_held(&s, "up") {
                    st.axes[1] = (st.axes[1] - 1.0).clamp(-1.0, 1.0);
                }
                if action_key_held(&s, "down") {
                    st.axes[1] = (st.axes[1] + 1.0).clamp(-1.0, 1.0);
                }
                if action_key_held(&s, "left") {
                    st.axes[0] = (st.axes[0] - 1.0).clamp(-1.0, 1.0);
                }
                if action_key_held(&s, "right") {
                    st.axes[0] = (st.axes[0] + 1.0).clamp(-1.0, 1.0);
                }
                let btn_actions = [
                    ("rp_a", 0),
                    ("rp_b", 1),
                    ("rp_x", 2),
                    ("rp_y", 3),
                    ("rp_l1", 4),
                    ("rp_r1", 5),
                    ("rp_l2", 6),
                    ("rp_r2", 7),
                    ("rp_select", 8),
                    ("rp_start", 9),
                    ("rp_dpad_up", 12),
                    ("rp_dpad_down", 13),
                    ("rp_dpad_left", 14),
                    ("rp_dpad_right", 15),
                ];
                for (act, idx) in btn_actions {
                    if action_key_held(&s, act) {
                        st.buttons[idx] = 1.0;
                    }
                }
            }
            (st, "Keyboard".into())
        }
        Dev::None => (RemotePadState::default(), "Unassigned".into()),
    }
}

// ── Reusable Native Controls & Controller Remapping Modal (`settings-panel.svelte`) ──

fn ensure_controls_modal_styles() {
    if with_ui(|ui| ui.has_rule("gctrl::backdrop")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "gctrl::backdrop",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgba(0, 0, 0, 160)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        pad: Some(Edges::all(20.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::dialog",
                    base: StylePatch {
                        w: Some(Size::Px(600.0)),
                        max_h: Some(640.0),
                        bg: Some(Color::rgba(15, 20, 32, 248)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 28)),
                        radius: Some(Corners::all(16.0)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::hdr",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(14.0, 18.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 16)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::title",
                    base: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(245, 247, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::close",
                    base: StylePatch {
                        w: Some(Size::Px(28.0)),
                        h: Some(Size::Px(28.0)),
                        radius: Some(Corners::all(8.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 22)),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::tabs",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(8.0, 14.0)),
                        gap: Some(6.0),
                        align: Some(Align::Center),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 14)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::tab",
                    base: StylePatch {
                        pad: Some(Edges::xy(6.0, 12.0)),
                        radius: Some(Corners::all(8.0)),
                        color: Some(Color::rgb(190, 196, 210)),
                        font_size: Some(13.0),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 18)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "active",
                        patch: StylePatch {
                            bg: Some(Color::rgb(251, 191, 36)),
                            color: Some(Color::rgb(15, 23, 42)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "gctrl::scroll",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(430.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(14.0, 18.0)),
                        gap: Some(6.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::group",
                    base: StylePatch {
                        font_size: Some(11.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(148, 163, 184)),
                        pad: Some(Edges::trbl(8.0, 0.0, 2.0, 0.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        pad: Some(Edges::xy(4.0, 0.0)),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::lbl",
                    base: StylePatch {
                        font_size: Some(13.0),
                        color: Some(Color::rgb(226, 232, 240)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::sub",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: Some(Color::rgb(148, 163, 184)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::slots",
                    base: StylePatch {
                        gap: Some(6.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::keybtn",
                    base: StylePatch {
                        min_w: Some(92.0),
                        h: Some(Size::Px(28.0)),
                        pad: Some(Edges::xy(4.0, 10.0)),
                        radius: Some(Corners::all(7.0)),
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 28)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(241, 245, 249)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 28)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "listening",
                        patch: StylePatch {
                            bg: Some(Color::rgba(251, 191, 36, 48)),
                            border_color: Some(Color::rgb(252, 211, 77)),
                            color: Some(Color::rgb(253, 230, 138)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "gctrl::padcard",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgba(255, 255, 255, 12)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        gap: Some(4.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "connected",
                        patch: StylePatch {
                            bg: Some(Color::rgba(16, 185, 129, 28)),
                            border_color: Some(Color::rgba(52, 211, 153, 80)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "gctrl::foot",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(12.0, 18.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 16)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::reset",
                    base: StylePatch {
                        pad: Some(Edges::xy(6.0, 12.0)),
                        radius: Some(Corners::all(8.0)),
                        color: Some(Color::rgb(161, 161, 170)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 18)),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "gctrl::done",
                    base: StylePatch {
                        pad: Some(Edges::xy(7.0, 18.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(251, 191, 36)),
                        color: Some(Color::rgb(15, 23, 42)),
                        font_size: Some(13.0),
                        font_weight: Some(700),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(252, 211, 77)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
            ],
        });
    });
}

/// Mount the interactive Controls & Controller Settings modal (`Controls` | `Controller` | `Sound` | `Camera`).
pub fn mount_controls_modal(parent: NodeId, on_close: std::rc::Rc<dyn Fn()>) -> NodeId {
    ensure_controls_modal_styles();
    ensure_gamepad_poller();

    let tab = create_signal("controls".to_string());
    let cfg = create_signal(get_settings());
    let listening_key = create_signal::<Option<(String, usize)>>(None);
    let listening_pad = create_signal::<Option<String>>(None);
    let pad_rev = create_signal(0u64);
    let alive = Arc::new(AtomicBool::new(true));

    // Poll connected controller & capture controller button rebind at 30 Hz while modal is open!
    let alive_bg = alive.clone();
    let pad_target: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let pad_target_eff = pad_target.clone();
    create_effect(move || {
        let lp = listening_pad.get();
        if let Ok(mut g) = pad_target_eff.lock() {
            *g = lp;
        }
    });
    let pad_target_bg = pad_target.clone();
    forma_core::spawn_bg(move || {
        let mut prev_down: Vec<usize> = Vec::new();
        let mut last_sig = String::new();
        while alive_bg.load(Ordering::Relaxed) {
            let pads = connected_pads();
            let down: Vec<usize> = pads
                .first()
                .map(|p| {
                    p.buttons
                        .iter()
                        .enumerate()
                        .filter(|(_, &v)| v > 0.5)
                        .map(|(i, _)| i)
                        .collect()
                })
                .unwrap_or_default();

            let waiting_which = pad_target_bg.lock().ok().and_then(|g| g.clone());
            if let Some(which) = waiting_which {
                if let Some(&first_btn) = down.first() {
                    if prev_down.is_empty() {
                        if let Ok(mut g) = pad_target_bg.lock() {
                            *g = None;
                        }
                        let updated = update_settings(|s| match which.as_str() {
                            "action" => s.pad.action = first_btn,
                            "jump" => s.pad.jump = first_btn,
                            "shoulder" => s.pad.shoulder = first_btn,
                            "blow" => s.pad.blow = first_btn,
                            other => {
                                if let Some(idx) = other.strip_prefix("rp_").and_then(|n| n.parse::<usize>().ok()) {
                                    if idx < 17 {
                                        s.pad.remote_map[idx] = first_btn;
                                    }
                                }
                            }
                        });
                        post_ui_task(move || {
                            listening_pad.set(None);
                            cfg.set(updated);
                            pad_rev.update(|v| *v = v.wrapping_add(1));
                        });
                    }
                }
            }
            prev_down = down.clone();

            let sig = format!(
                "{}:{:?}:{:?}",
                pads.len(),
                pads.first().map(|p| &p.name),
                down
            );
            if sig != last_sig {
                last_sig = sig;
                post_ui_task(move || {
                    pad_rev.update(|v| *v = v.wrapping_add(1));
                });
            }
            std::thread::sleep(Duration::from_millis(33));
        }
    });

    let alive_clean = alive.clone();
    on_cleanup(move || {
        alive_clean.store(false, Ordering::Relaxed);
        clear_physical_key_capture();
    });

    let overlay = el_overlay();
    let dialog = el_col();
    let hdr = el_row();
    let title = el_text("GAME CONTROLS & CONTROLLER");
    let close_btn = el_row();
    let close_ico = el_icon("x");
    let tabs_row = el_row();
    let scroll = el_scroll();
    let body = el_col();
    let foot = el_row();
    let reset_btn = el_button("Reset to defaults");
    let done_btn = el_button("Done");

    let on_close_ov = on_close.clone();
    let on_close_x = on_close.clone();
    let on_close_done = on_close.clone();

    with_ui(|ui| {
        ui.add_class(overlay, "gctrl::backdrop");
        ui.add_class(dialog, "gctrl::dialog");
        ui.add_class(hdr, "gctrl::hdr");
        ui.add_class(title, "gctrl::title");
        ui.add_class(close_btn, "gctrl::close");
        ui.add_class(tabs_row, "gctrl::tabs");
        ui.add_class(scroll, "gctrl::scroll");
        ui.add_class(body, "gctrl::body");
        ui.add_class(foot, "gctrl::foot");
        ui.add_class(reset_btn, "gctrl::reset");
        ui.add_class(done_btn, "gctrl::done");

        ui.set_on_dismiss(overlay, move || {
            clear_physical_key_capture();
            on_close_ov();
        });
        ui.set_on_press(close_btn, move || {
            clear_physical_key_capture();
            on_close_x();
        });
        ui.set_on_press(done_btn, move || {
            clear_physical_key_capture();
            on_close_done();
        });
        ui.set_on_press(reset_btn, move || {
            clear_physical_key_capture();
            listening_key.set(None);
            listening_pad.set(None);
            cfg.set(reset_settings());
        });

        ui.append_child(close_btn, close_ico);
        ui.append_child(hdr, title);
        ui.append_child(hdr, close_btn);
        ui.append_child(scroll, body);
        ui.append_child(foot, reset_btn);
        ui.append_child(foot, done_btn);
        ui.append_child(dialog, hdr);
        ui.append_child(dialog, tabs_row);
        ui.append_child(dialog, scroll);
        ui.append_child(dialog, foot);
        ui.append_child(overlay, dialog);
        ui.append_child(parent, overlay);
    });

    // Build tab buttons
    let tab_defs = [
        ("controls", "Controls"),
        ("controller", "Controller"),
        ("sound", "Sound"),
        ("camera", "Camera"),
    ];
    let mut tab_nodes = Vec::new();
    for (id, label) in tab_defs {
        let btn = el_button(label);
        let id_s = id.to_string();
        with_ui(|ui| {
            ui.add_class(btn, "gctrl::tab");
            ui.set_on_press(btn, move || {
                clear_physical_key_capture();
                listening_key.set(None);
                listening_pad.set(None);
                tab.set(id_s.clone());
            });
            ui.append_child(tabs_row, btn);
        });
        tab_nodes.push((id.to_string(), btn));
    }

    // Reactive body render
    create_effect(move || {
        let cur_tab = tab.get();
        let cur_cfg = cfg.get();
        let cur_lk = listening_key.get();
        let cur_lp = listening_pad.get();
        let _rev = pad_rev.get();

        with_ui(|ui| {
            for (id, node) in &tab_nodes {
                ui.set_variant(*node, "active", *id == cur_tab);
            }
            ui.clear_children(body);
        });

        match cur_tab.as_str() {
            "controls" => {
                let groups = ["Move", "Act", "Console (PS1/N64/SNES)"];
                for grp in groups {
                    let g_txt = el_text(grp.to_ascii_uppercase());
                    with_ui(|ui| {
                        ui.add_class(g_txt, "gctrl::group");
                        ui.append_child(body, g_txt);
                    });
                    for &(act, label, g) in ACTION_ROWS {
                        if g != grp {
                            continue;
                        }
                        let row = el_row();
                        let lbl = el_text(label);
                        let slots = el_row();
                        with_ui(|ui| {
                            ui.add_class(row, "gctrl::row");
                            ui.add_class(lbl, "gctrl::lbl");
                            ui.add_class(slots, "gctrl::slots");
                            ui.append_child(row, lbl);
                            ui.append_child(row, slots);
                            ui.append_child(body, row);
                        });
                        let codes = cur_cfg.keys.get(act).cloned().unwrap_or_default();
                        for slot in 0..2 {
                            let is_listening = cur_lk
                                .as_ref()
                                .is_some_and(|(a, s)| a == act && *s == slot);
                            let code = codes.get(slot).cloned();
                            let text = if is_listening {
                                "Press a key...".to_string()
                            } else if let Some(c) = &code {
                                key_display_name(c)
                            } else {
                                "—".to_string()
                            };
                            let btn = el_button(text);
                            let act_s = act.to_string();
                            let act_ctx = act.to_string();
                            with_ui(|ui| {
                                ui.add_class(btn, "gctrl::keybtn");
                                ui.set_variant(btn, "listening", is_listening);
                                ui.set_on_press(btn, move || {
                                    let a = act_s.clone();
                                    listening_key.set(Some((a.clone(), slot)));
                                    set_physical_key_capture(move |captured_code| {
                                        if captured_code == "Escape" {
                                            post_ui_task(move || listening_key.set(None));
                                            return true;
                                        }
                                        let next = set_key_binding(&a, slot, captured_code.to_string());
                                        post_ui_task(move || {
                                            listening_key.set(None);
                                            cfg.set(next);
                                        });
                                        true
                                    });
                                });
                                ui.set_on_context_menu(btn, move || {
                                    let next = clear_key_binding(&act_ctx, slot);
                                    cfg.set(next);
                                });
                                ui.append_child(slots, btn);
                            });
                        }
                    }
                }
                let hint = el_text("Click any key to rebind, then press a new key. Right-click clears it. Escape cancels.");
                with_ui(|ui| {
                    ui.add_class(hint, "gctrl::sub");
                    ui.append_child(body, hint);
                });
            }
            "controller" => {
                let pads = connected_pads();
                let card = el_col();
                let status_line = if pads.is_empty() {
                    "No controller found. Plug in an Xbox, PlayStation, or USB/Bluetooth gamepad and press any button.".to_string()
                } else {
                    pads.iter()
                        .map(|p| format!("Controller {}: {}", p.index + 1, p.name))
                        .collect::<Vec<_>>()
                        .join("  •  ")
                };
                let status_txt = el_text(status_line);
                with_ui(|ui| {
                    ui.add_class(card, "gctrl::padcard");
                    ui.set_variant(card, "connected", !pads.is_empty());
                    ui.add_class(status_txt, "gctrl::lbl");
                    ui.append_child(card, status_txt);
                    if let Some(p) = pads.first() {
                        let down: Vec<String> = p
                            .buttons
                            .iter()
                            .enumerate()
                            .filter(|(_, &v)| v > 0.5)
                            .map(|(i, _)| pad_button_name(i))
                            .collect();
                        let live_txt = ui.mk_text(format!(
                            "L-Stick ({:.2}, {:.2})  R-Stick ({:.2}, {:.2})  Pressed: {}",
                            p.axes[0],
                            p.axes[1],
                            p.axes[2],
                            p.axes[3],
                            if down.is_empty() {
                                "none".to_string()
                            } else {
                                down.join(", ")
                            }
                        ));
                        ui.add_class(live_txt, "gctrl::sub");
                        ui.append_child(card, live_txt);
                    }
                    ui.append_child(body, card);
                });

                // Test rumble button if controller is connected
                if !pads.is_empty() {
                    let r_row = el_row();
                    let r_lbl = el_text("Haptic feedback / rumble test");
                    let r_btn = el_button("Test Rumble");
                    with_ui(|ui| {
                        ui.add_class(r_row, "gctrl::row");
                        ui.add_class(r_lbl, "gctrl::lbl");
                        ui.add_class(r_btn, "gctrl::keybtn");
                        ui.set_on_press(r_btn, || rumble_pad(0, 0.75, 0.5));
                        ui.append_child(r_row, r_lbl);
                        ui.append_child(r_row, r_btn);
                        ui.append_child(body, r_row);
                    });
                }

                let pad_rows: &[(&str, &str, usize)] = &[
                    ("action", "Minigame Action / Throw / Swing", cur_cfg.pad.action),
                    ("jump", "Minigame Jump", cur_cfg.pad.jump),
                    ("shoulder", "Swap Shoulder / Camera", cur_cfg.pad.shoulder),
                    ("blow", "Blow / Fire", cur_cfg.pad.blow),
                    ("rp_0", "Console South (A / Cross)", cur_cfg.pad.remote_map[0]),
                    ("rp_1", "Console East (B / Circle)", cur_cfg.pad.remote_map[1]),
                    ("rp_2", "Console West (X / Square)", cur_cfg.pad.remote_map[2]),
                    ("rp_3", "Console North (Y / Triangle)", cur_cfg.pad.remote_map[3]),
                    ("rp_4", "Console L1 / LB", cur_cfg.pad.remote_map[4]),
                    ("rp_5", "Console R1 / RB", cur_cfg.pad.remote_map[5]),
                    ("rp_6", "Console L2 / LT", cur_cfg.pad.remote_map[6]),
                    ("rp_7", "Console R2 / RT", cur_cfg.pad.remote_map[7]),
                ];
                for &(which, label, bound_idx) in pad_rows {
                    let row = el_row();
                    let lbl = el_text(label);
                    let is_wait = cur_lp.as_deref() == Some(which);
                    let btn = el_button(if is_wait {
                        "Press controller button...".to_string()
                    } else {
                        pad_button_name(bound_idx)
                    });
                    let w_s = which.to_string();
                    with_ui(|ui| {
                        ui.add_class(row, "gctrl::row");
                        ui.add_class(lbl, "gctrl::lbl");
                        ui.add_class(btn, "gctrl::keybtn");
                        ui.set_variant(btn, "listening", is_wait);
                        ui.set_on_press(btn, move || {
                            listening_pad.set(Some(w_s.clone()));
                        });
                        ui.append_child(row, lbl);
                        ui.append_child(row, btn);
                        ui.append_child(body, row);
                    });
                }

                // Stick deadzone stepper
                let dz_row = el_row();
                let dz_lbl = el_text(format!("Stick dead zone: {:.2}", cur_cfg.pad.deadzone));
                let dz_btns = el_row();
                let dz_minus = el_button("- 0.03");
                let dz_plus = el_button("+ 0.03");
                with_ui(|ui| {
                    ui.add_class(dz_row, "gctrl::row");
                    ui.add_class(dz_lbl, "gctrl::lbl");
                    ui.add_class(dz_btns, "gctrl::slots");
                    ui.add_class(dz_minus, "gctrl::keybtn");
                    ui.add_class(dz_plus, "gctrl::keybtn");
                    ui.set_on_press(dz_minus, move || {
                        cfg.set(update_settings(|s| {
                            s.pad.deadzone = (s.pad.deadzone - 0.03).clamp(0.05, 0.5);
                        }));
                    });
                    ui.set_on_press(dz_plus, move || {
                        cfg.set(update_settings(|s| {
                            s.pad.deadzone = (s.pad.deadzone + 0.03).clamp(0.05, 0.5);
                        }));
                    });
                    ui.append_child(dz_btns, dz_minus);
                    ui.append_child(dz_btns, dz_plus);
                    ui.append_child(dz_row, dz_lbl);
                    ui.append_child(dz_row, dz_btns);
                    ui.append_child(body, dz_row);
                });
            }
            "sound" => {
                let s_rows: &[(&str, &str, f32)] = &[
                    ("master", "Master volume", cur_cfg.sound.master),
                    ("effects", "Sound effects", cur_cfg.sound.effects),
                    ("jingles", "Jingles & stings", cur_cfg.sound.jingles),
                    ("ambience", "Ambience", cur_cfg.sound.ambience),
                ];
                for &(key, label, val) in s_rows {
                    let row = el_row();
                    let lbl = el_text(format!("{label}: {}%", (val * 100.0).round() as i32));
                    let btns = el_row();
                    let minus = el_button("-10%");
                    let plus = el_button("+10%");
                    let k1 = key.to_string();
                    let k2 = key.to_string();
                    with_ui(|ui| {
                        ui.add_class(row, "gctrl::row");
                        ui.add_class(lbl, "gctrl::lbl");
                        ui.add_class(btns, "gctrl::slots");
                        ui.add_class(minus, "gctrl::keybtn");
                        ui.add_class(plus, "gctrl::keybtn");
                        ui.set_on_press(minus, move || {
                            cfg.set(update_settings(|s| match k1.as_str() {
                                "master" => s.sound.master = (s.sound.master - 0.1).clamp(0.0, 1.0),
                                "effects" => s.sound.effects = (s.sound.effects - 0.1).clamp(0.0, 1.0),
                                "jingles" => s.sound.jingles = (s.sound.jingles - 0.1).clamp(0.0, 1.0),
                                _ => s.sound.ambience = (s.sound.ambience - 0.1).clamp(0.0, 1.0),
                            }));
                        });
                        ui.set_on_press(plus, move || {
                            cfg.set(update_settings(|s| match k2.as_str() {
                                "master" => s.sound.master = (s.sound.master + 0.1).clamp(0.0, 1.0),
                                "effects" => s.sound.effects = (s.sound.effects + 0.1).clamp(0.0, 1.0),
                                "jingles" => s.sound.jingles = (s.sound.jingles + 0.1).clamp(0.0, 1.0),
                                _ => s.sound.ambience = (s.sound.ambience + 0.1).clamp(0.0, 1.0),
                            }));
                        });
                        ui.append_child(btns, minus);
                        ui.append_child(btns, plus);
                        ui.append_child(row, lbl);
                        ui.append_child(row, btns);
                        ui.append_child(body, row);
                    });
                }
            }
            _ => {
                let row1 = el_row();
                let lbl1 = el_text(format!("Look sensitivity: {:.1}×", cur_cfg.camera.sensitivity));
                let btns1 = el_row();
                let m1 = el_button("-0.2×");
                let p1 = el_button("+0.2×");
                let row2 = el_row();
                let lbl2 = el_text(format!("Throw camera FOV: {:.0}°", cur_cfg.camera.throw_fov));
                let btns2 = el_row();
                let m2 = el_button("-4°");
                let p2 = el_button("+4°");
                let row3 = el_row();
                let lbl3 = el_text("Invert looking up and down");
                let inv_btn = el_button(if cur_cfg.camera.invert_y { "On" } else { "Off" });
                with_ui(|ui| {
                    ui.add_class(row1, "gctrl::row");
                    ui.add_class(lbl1, "gctrl::lbl");
                    ui.add_class(btns1, "gctrl::slots");
                    ui.add_class(m1, "gctrl::keybtn");
                    ui.add_class(p1, "gctrl::keybtn");
                    ui.set_on_press(m1, move || {
                        cfg.set(update_settings(|s| {
                            s.camera.sensitivity = (s.camera.sensitivity - 0.2).clamp(0.3, 2.5);
                        }));
                    });
                    ui.set_on_press(p1, move || {
                        cfg.set(update_settings(|s| {
                            s.camera.sensitivity = (s.camera.sensitivity + 0.2).clamp(0.3, 2.5);
                        }));
                    });
                    ui.append_child(btns1, m1);
                    ui.append_child(btns1, p1);
                    ui.append_child(row1, lbl1);
                    ui.append_child(row1, btns1);
                    ui.append_child(body, row1);

                    ui.add_class(row2, "gctrl::row");
                    ui.add_class(lbl2, "gctrl::lbl");
                    ui.add_class(btns2, "gctrl::slots");
                    ui.add_class(m2, "gctrl::keybtn");
                    ui.add_class(p2, "gctrl::keybtn");
                    ui.set_on_press(m2, move || {
                        cfg.set(update_settings(|s| {
                            s.camera.throw_fov = (s.camera.throw_fov - 4.0).clamp(50.0, 100.0);
                        }));
                    });
                    ui.set_on_press(p2, move || {
                        cfg.set(update_settings(|s| {
                            s.camera.throw_fov = (s.camera.throw_fov + 4.0).clamp(50.0, 100.0);
                        }));
                    });
                    ui.append_child(btns2, m2);
                    ui.append_child(btns2, p2);
                    ui.append_child(row2, lbl2);
                    ui.append_child(row2, btns2);
                    ui.append_child(body, row2);

                    ui.add_class(row3, "gctrl::row");
                    ui.add_class(lbl3, "gctrl::lbl");
                    ui.add_class(inv_btn, "gctrl::keybtn");
                    ui.set_variant(inv_btn, "listening", cur_cfg.camera.invert_y);
                    ui.set_on_press(inv_btn, move || {
                        cfg.set(update_settings(|s| {
                            s.camera.invert_y = !s.camera.invert_y;
                        }));
                    });
                    ui.append_child(row3, lbl3);
                    ui.append_child(row3, inv_btn);
                    ui.append_child(body, row3);
                });
            }
        }
    });

    // Keep last render instant helper referenced cleanly
    let _ = Instant::now();
    overlay
}

/// Drop-in Forma component `<ControlsModalDialog bind open: ... />` usable from `.forma` files.
pub struct ControlsModalDialog;

pub struct ControlsModalDialogProps {
    pub open: forma_core::Signal<bool>,
}

impl ControlsModalDialog {
    pub fn mount(props: ControlsModalDialogProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: ControlsModalDialogProps) -> NodeId {
        let open_sig = props.open;
        mount_controls_modal(parent, std::rc::Rc::new(move || open_sig.set(false)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_pads_filters_non_gamepad_hid_devices() {
        let _ = connected_pads();
        std::thread::sleep(Duration::from_millis(30));
        let pads = connected_pads();
        for p in &pads {
            let low = p.name.to_ascii_lowercase();
            assert!(
                !low.contains("system control") && !low.contains("consumer control"),
                "phantom HID device leaked into connected_pads: {}",
                p.name
            );
        }
        eprintln!("[game_controls-test] filtered pads = {:?}", pads.iter().map(|p| (&p.index, &p.name)).collect::<Vec<_>>());
    }
}
