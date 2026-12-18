//! Native GPU-Canvas Minigame & Party Game Engines:
//! 1. `MadeCanvas` (`wf-made-act_*-bot` — Builder-made 3D minigames & sims over `/party/made/ws`)
//! 2. `PartyCanvas` (`wf-classic-*-bot` ALL 26 Tawkathon Classics + `wf-coven-bot` + `wf-landlord-bot` + `wf-party-bot` over `/party/ws`)
//!
//! Both engines feature:
//! - Live `tungstenite` WebSocket sync with auto-reconnect and automatic `made_join` / `party_join` pass refresh
//! - Real-time 60 FPS GPU `Canvas` 3D/isometric renderer (water, ground, discs, boxes, balls, markers, paths, characters, projectiles, coins, tiles, HUD)
//! - Full Hardware Controller (`gilrs` Xbox Series S|X, DualSense, 8BitDo, etc.) + Remappable Keyboard + Mouse input
//! - In-game Controls & Controller Settings modal (`game_controls::mount_controls_modal`), Mute, and Fullscreen!

use crate::game_controls;
use forma_core::{
    create_effect, create_signal, el_button, el_canvas, el_col, el_row, el_stack, el_text,
    on_cleanup, post_ui_task, spawn_bg, update_canvas_rgba, with_ui, Align, Color, Corners, Edges,
    Justify, NodeId, Overflow, Size, StylePatch, StyleRule, StyleSheet, VariantBlock,
};
use forma_workflow::{WorkflowActionHandler, WorkflowResource};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static ACTIVE_MADE_GEN: AtomicU64 = AtomicU64::new(0);
static ACTIVE_PARTY_GEN: AtomicU64 = AtomicU64::new(0);

// ── Shared Fast RGBA 2D/3D Drawing Primitives ──

pub fn draw_disc_rgba(buf: &mut [u8], w: u32, h: u32, cx: f32, cy: f32, r: f32, col: [u8; 3]) {
    let x0 = ((cx - r).floor() as i32).max(0);
    let x1 = ((cx + r).ceil() as i32).min(w as i32 - 1);
    let y0 = ((cy - r).floor() as i32).max(0);
    let y1 = ((cy + r).ceil() as i32).min(h as i32 - 1);
    let r2 = r * r;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            if dx * dx + dy * dy <= r2 {
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                buf[i] = col[0];
                buf[i + 1] = col[1];
                buf[i + 2] = col[2];
                buf[i + 3] = 255;
            }
        }
    }
}

pub fn draw_ring_rgba(
    buf: &mut [u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    r: f32,
    thick: f32,
    col: [u8; 3],
) {
    let outer = r + thick * 0.5;
    let inner = (r - thick * 0.5).max(0.0);
    let x0 = ((cx - outer).floor() as i32).max(0);
    let x1 = ((cx + outer).ceil() as i32).min(w as i32 - 1);
    let y0 = ((cy - outer).floor() as i32).max(0);
    let y1 = ((cy + outer).ceil() as i32).min(h as i32 - 1);
    let o2 = outer * outer;
    let i2 = inner * inner;
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let d2 = dx * dx + dy * dy;
            if d2 <= o2 && d2 >= i2 {
                let idx = ((y as u32 * w + x as u32) * 4) as usize;
                buf[idx] = col[0];
                buf[idx + 1] = col[1];
                buf[idx + 2] = col[2];
                buf[idx + 3] = 255;
            }
        }
    }
}

pub fn draw_rect_rgba(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x: f32,
    y: f32,
    rw: f32,
    rh: f32,
    col: [u8; 3],
) {
    let x0 = (x.floor() as i32).max(0);
    let x1 = ((x + rw).ceil() as i32).min(w as i32);
    let y0 = (y.floor() as i32).max(0);
    let y1 = ((y + rh).ceil() as i32).min(h as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            let idx = ((py as u32 * w + px as u32) * 4) as usize;
            buf[idx] = col[0];
            buf[idx + 1] = col[1];
            buf[idx + 2] = col[2];
            buf[idx + 3] = 255;
        }
    }
}

pub fn draw_line_rgba(
    buf: &mut [u8],
    w: u32,
    h: u32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    thickness: f32,
    col: [u8; 3],
) {
    let steps = ((x1 - x0).hypot(y1 - y0).ceil() as i32).max(1);
    let r = (thickness * 0.5).max(1.0);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let px = x0 + (x1 - x0) * t;
        let py = y0 + (y1 - y0) * t;
        draw_disc_rgba(buf, w, h, px, py, r, col);
    }
}

fn seat_rgb(seat: usize) -> [u8; 3] {
    const PALETTE: [[u8; 3]; 8] = [
        [250, 204, 21],  // Gold/Yellow
        [56, 189, 248],  // Sky
        [244, 63, 94],   // Rose
        [74, 222, 128],  // Emerald
        [192, 132, 252], // Purple
        [251, 146, 60],  // Orange
        [45, 212, 191],  // Teal
        [244, 114, 182], // Pink
    ];
    PALETTE[seat % PALETTE.len()]
}

fn named_color_rgb(name: &str, seat: Option<usize>) -> [u8; 3] {
    match name {
        "seat" => seat_rgb(seat.unwrap_or(0)),
        "ice" => [186, 230, 253],
        "water" => [30, 115, 190],
        "danger" | "red" => [239, 68, 68],
        "gold" | "yellow" => [250, 204, 21],
        "wood" => [161, 98, 45],
        "snow" | "light" => [241, 245, 249],
        "stone" => [100, 116, 139],
        "grass" | "green" => [34, 197, 94],
        "sand" => [234, 197, 126],
        "lava" | "orange" => [249, 115, 22],
        "dark" => [30, 41, 59],
        "blue" => [59, 130, 246],
        "purple" => [168, 85, 247],
        "pink" => [236, 72, 153],
        _ => [148, 163, 184],
    }
}

fn ensure_minigame_styles() {
    if with_ui(|ui| ui.has_rule("mg::root")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "mg::root",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgb(9, 13, 22)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "mg::stack",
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
                    class: "mg::canvas",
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
                    class: "mg::hud_layer",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        justify: Some(Justify::Between),
                        pad: Some(Edges::all(12.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "mg::hud_top",
                    base: StylePatch {
                        w: Some(Size::Fill),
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
                    class: "mg::hud_card",
                    base: StylePatch {
                        max_w: Some(520.0),
                        pad: Some(Edges::xy(8.0, 12.0)),
                        gap: Some(4.0),
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgba(9, 12, 20, 210)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 26)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "mg::hud_title",
                    base: StylePatch {
                        font_size: Some(14.0),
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
                    class: "mg::hud_sub",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: Some(Color::rgb(203, 213, 225)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "mg::bar_row",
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
                    class: "mg::btn",
                    base: StylePatch {
                        h: Some(Size::Px(30.0)),
                        pad: Some(Edges::xy(0.0, 12.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgba(15, 23, 42, 215)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 30)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(241, 245, 249)),
                        font_size: Some(12.5),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(30, 41, 59, 235)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "primary",
                        patch: StylePatch {
                            bg: forma_core::resolve_token("tawks.primary"),
                            color: Some(Color::rgb(9, 9, 11)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "mg::center_card",
                    base: StylePatch {
                        max_w: Some(460.0),
                        pad: Some(Edges::all(18.0)),
                        gap: Some(10.0),
                        radius: Some(Corners::all(14.0)),
                        bg: Some(Color::rgba(11, 15, 26, 230)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 28)),
                        align: Some(Align::Center),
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

// ── 1. MadeCanvas (`wf-made-act_*-bot` — Builder-Made 3D Minigames & Sims) ──

#[derive(Clone, Debug, Default)]
struct MadeEntity {
    kind: String,
    x: f32,
    y: f32,
    z: f32,
    r: f32,
    w: f32,
    d: f32,
    h: f32,
    yaw: f32,
    color: String,
    seat: Option<usize>,
    hidden: bool,
    rails: bool,
    points: Vec<[f32; 2]>,
}

#[derive(Clone, Debug)]
struct MadeEffectAnim {
    kind: String,
    x: f32,
    y: f32,
    z: f32,
    x2: f32,
    y2: f32,
    z2: f32,
    color: String,
    born: Instant,
    duration: f32,
}

#[derive(Clone, Debug, Default)]
struct MadeSceneState {
    status: String,
    name: String,
    rules: String,
    controls: String,
    my_seat: Option<usize>,
    last_frame_n: Option<u32>,
    sim_t: f32,
    water: bool,
    ground: Option<String>,
    cam_x: f32,
    cam_z: f32,
    cam_half_x: f32,
    cam_half_z: f32,
    cam_pitch: f32,
    cam_follow: Option<usize>,
    cam_viewer: bool,
    entities: HashMap<String, MadeEntity>,
    effects: Vec<MadeEffectAnim>,
    roster: Vec<(usize, String, bool)>,
    scores: Vec<(usize, String)>,
    timer_secs: Option<f32>,
    objective: Option<String>,
    alert: Option<String>,
    note: Option<String>,
    meter: Option<(String, f32, String)>,
    choices_prompt: Option<String>,
    choices: Vec<String>,
    placements: Option<Vec<Vec<usize>>>,
    error: Option<String>,
}

/// Applies a `made-protocol` `FrameDelta` (or legacy `SceneFrame`) to `st`.
/// Returns `false` if the delta's `base` doesn't match `st.last_frame_n`, signaling
/// the caller to send `{"type":"resync"}` to the relay.
fn apply_made_frame(st: &mut MadeSceneState, frame: &Value) -> bool {
    let base_n = frame.get("base").and_then(|v| v.as_u64()).map(|n| n as u32);
    if base_n.is_none() {
        st.entities.clear();
    } else if st.last_frame_n != base_n {
        return false;
    }
    if let Some(n) = frame.get("n").and_then(|v| v.as_u64()) {
        st.last_frame_n = Some(n as u32);
    }
    if let Some(t) = frame.get("t").and_then(|v| v.as_f64()) {
        st.sim_t = t as f32;
    }
    if let Some(stage) = frame.get("stage") {
        st.water = stage.get("water").and_then(|v| v.as_bool()).unwrap_or(false);
        st.ground = stage.get("ground").and_then(|v| v.as_str()).map(String::from);
    }
    if let Some(cam) = frame.get("camera") {
        st.cam_x = cam.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        st.cam_z = cam.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        st.cam_half_x = cam.get("half_x").and_then(|v| v.as_f64()).unwrap_or(10.0) as f32;
        st.cam_half_z = cam.get("half_z").and_then(|v| v.as_f64()).unwrap_or(10.0) as f32;
        st.cam_pitch = cam.get("pitch").and_then(|v| v.as_f64()).unwrap_or(55.0) as f32;
        st.cam_follow = cam.get("follow").and_then(|v| v.as_u64()).map(|n| n as usize);
        st.cam_viewer = cam.get("viewer").and_then(|v| v.as_bool()).unwrap_or(false);
    }
    // `made-protocol` `FrameDelta` uses `del` and `set`; also accept legacy `removed`/`entities`/`upsert`.
    let del_arr = frame
        .get("del")
        .or_else(|| frame.get("removed"))
        .and_then(|v| v.as_array());
    if let Some(removed) = del_arr {
        for id in removed {
            if let Some(s) = id.as_str() {
                st.entities.remove(s);
            }
        }
    }
    let set_arr = frame
        .get("set")
        .or_else(|| frame.get("entities"))
        .or_else(|| frame.get("upsert"))
        .and_then(|v| v.as_array());
    if let Some(arr) = set_arr {
        for e in arr {
            let Some(id) = e.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let pts = e
                .get("points")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|p| {
                            let pa = p.as_array()?;
                            Some([
                                pa.first()?.as_f64()? as f32,
                                pa.get(1)?.as_f64()? as f32,
                            ])
                        })
                        .collect()
                })
                .unwrap_or_default();
            st.entities.insert(
                id.to_string(),
                MadeEntity {
                    kind: e.get("kind").and_then(|v| v.as_str()).unwrap_or("box").into(),
                    x: e.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    y: e.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    z: e.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    r: e.get("r").and_then(|v| v.as_f64()).unwrap_or(0.6) as f32,
                    w: e.get("w").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    d: e.get("d").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    h: e.get("h").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                    yaw: e.get("yaw").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    color: e
                        .get("color")
                        .and_then(|v| v.as_str())
                        .unwrap_or("stone")
                        .into(),
                    seat: e.get("seat").and_then(|v| v.as_u64()).map(|n| n as usize),
                    hidden: e.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false),
                    rails: e.get("rails").and_then(|v| v.as_bool()).unwrap_or(false),
                    points: pts,
                },
            );
        }
    }
    if let Some(effs) = frame.get("effects").and_then(|v| v.as_array()) {
        let now = Instant::now();
        st.effects.retain(|ef| now.duration_since(ef.born).as_secs_f32() < ef.duration);
        for ef in effs {
            let kind = ef.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            if kind == "burst" || kind == "shot" {
                st.effects.push(MadeEffectAnim {
                    kind: kind.to_string(),
                    x: ef.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    y: ef.get("y").and_then(|v| v.as_f64()).unwrap_or(0.4) as f32,
                    z: ef.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    x2: ef.get("x2").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    y2: ef.get("y2").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    z2: ef.get("z2").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32,
                    color: ef.get("color").and_then(|v| v.as_str()).unwrap_or("gold").into(),
                    born: now,
                    duration: ef
                        .get("seconds")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.35)
                        .clamp(0.15, 2.0) as f32,
                });
            }
        }
    }
    if let Some(hud) = frame.get("hud") {
        st.timer_secs = hud
            .get("timer")
            .or_else(|| hud.get("time"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);
        st.objective = hud.get("objective").and_then(|v| v.as_str()).map(String::from);
        st.alert = hud.get("alert").and_then(|v| v.as_str()).map(String::from);
        st.note = hud
            .get("notes")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter().find_map(|n| {
                    let seat = n.get("seat")?.as_u64()? as usize;
                    if Some(seat) == st.my_seat {
                        n.get("text").and_then(|t| t.as_str()).map(String::from)
                    } else {
                        None
                    }
                })
            })
            .or_else(|| hud.get("note").and_then(|v| v.as_str()).map(String::from));
        st.meter = hud.get("meter").and_then(|m| {
            let label = m.get("label")?.as_str()?.to_string();
            let value = m.get("value")?.as_f64()? as f32;
            let color = m.get("color").and_then(|v| v.as_str()).unwrap_or("gold").to_string();
            Some((label, value.clamp(0.0, 1.0), color))
        });
        if let Some(sc) = hud.get("scores").and_then(|v| v.as_array()) {
            st.scores = sc
                .iter()
                .filter_map(|row| {
                    let seat = row.get("seat")?.as_u64()? as usize;
                    let text = row
                        .get("label")
                        .or_else(|| row.get("text"))
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .or_else(|| {
                            row.get("score")
                                .and_then(|v| v.as_f64())
                                .map(|n| {
                                    if (n - n.round()).abs() < 0.01 {
                                        format!("{}", n.round() as i64)
                                    } else {
                                        format!("{n:.1}")
                                    }
                                })
                        })
                        .or_else(|| {
                            row.get("up")
                                .and_then(|v| v.as_bool())
                                .map(|up| if up { "IN".into() } else { "OUT".into() })
                        })
                        .unwrap_or_default();
                    Some((seat, text))
                })
                .collect();
        }
        if let Some(ch) = hud.get("choices").filter(|c| !c.is_null()) {
            st.choices_prompt = ch.get("prompt").and_then(|v| v.as_str()).map(String::from);
            if ch.get("open").and_then(|v| v.as_bool()).unwrap_or(true) {
                st.choices = ch
                    .get("options")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|o| o.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
            } else {
                st.choices.clear();
            }
        } else {
            st.choices_prompt = None;
            st.choices.clear();
        }
    }
    true
}

fn render_made_scene(st: &MadeSceneState, w: u32, h: u32, buf: &mut [u8]) {
    // Camera center (follow viewer or specified seat)
    let mut cx_w = st.cam_x;
    let mut cz_w = st.cam_z;
    let follow = if st.cam_viewer {
        st.my_seat.or(st.cam_follow)
    } else {
        st.cam_follow
    };
    if let Some(fs) = follow {
        if let Some(pe) = st.entities.values().find(|e| e.kind == "player" && e.seat == Some(fs)) {
            cx_w = pe.x;
            cz_w = pe.z;
        }
    }
    let hx = st.cam_half_x.max(4.0);
    let hz = st.cam_half_z.max(4.0);
    let pitch_rad = st.cam_pitch.clamp(25.0, 88.0).to_radians();
    let z_squash = pitch_rad.sin().clamp(0.45, 0.96);
    let y_lift = pitch_rad.cos().clamp(0.25, 0.85);
    let scale = (w as f32 / (hx * 2.25)).min(h as f32 / (hz * 2.25 * z_squash));
    let proj = |wx: f32, wy: f32, wz: f32| -> (f32, f32) {
        let sx = w as f32 * 0.5 + (wx - cx_w) * scale;
        let sy = h as f32 * 0.54 + (wz - cz_w) * scale * z_squash - wy * scale * y_lift;
        (sx, sy)
    };

    // Background: water waves or textured arena ground
    let bg = if st.water {
        [18u8, 86, 148]
    } else if let Some(g) = &st.ground {
        named_color_rgb(g, None)
    } else {
        [17, 24, 39]
    };
    let wave_phase = st.sim_t * 2.2;
    for y in 0..h {
        let grad = (y as f32 / h as f32) * 0.24;
        let wz = cz_w + (y as f32 - h as f32 * 0.54) / (scale * z_squash);
        for x in 0..w {
            let wx = cx_w + (x as f32 - w as f32 * 0.5) / scale;
            let tex = if st.water {
                let s = ((wx * 0.65 + wave_phase).sin() * (wz * 0.55 - wave_phase * 0.7).cos()) * 10.0;
                s
            } else if st.ground.is_some() {
                let checker = ((wx.floor() as i32) ^ (wz.floor() as i32)) & 1;
                if checker == 0 { 6.0 } else { -6.0 }
            } else {
                0.0
            };
            let r = ((bg[0] as f32) * (1.0 - grad) + tex).clamp(0.0, 255.0) as u8;
            let g = ((bg[1] as f32) * (1.0 - grad) + tex).clamp(0.0, 255.0) as u8;
            let b = ((bg[2] as f32) * (1.0 - grad) + tex).clamp(0.0, 255.0) as u8;
            let i = ((y * w + x) * 4) as usize;
            buf[i] = r;
            buf[i + 1] = g;
            buf[i + 2] = b;
            buf[i + 3] = 255;
        }
    }

    // Sort back-to-front by layer + z + y (platforms/paths/markers underneath actors & props)
    let mut ents: Vec<&MadeEntity> = st.entities.values().filter(|e| !e.hidden).collect();
    ents.sort_by(|a, b| {
        let layer = |k: &str| match k {
            "disc" => 0,
            "path" => 1,
            "marker" => 2,
            _ => 3,
        };
        (layer(&a.kind), (a.z * 100.0) as i32, (a.y * 100.0) as i32).cmp(&(
            layer(&b.kind),
            (b.z * 100.0) as i32,
            (b.y * 100.0) as i32,
        ))
    });

    for e in ents {
        let col = named_color_rgb(&e.color, e.seat);
        match e.kind.as_str() {
            "disc" => {
                let (sx, sy) = proj(e.x, e.y + e.h, e.z);
                let pr = (e.r * scale).max(3.0);
                let extrude = (e.h * scale * y_lift).clamp(3.0, 22.0);
                let dark = [
                    (col[0] as f32 * 0.55) as u8,
                    (col[1] as f32 * 0.55) as u8,
                    (col[2] as f32 * 0.55) as u8,
                ];
                let rim = [
                    (col[0] as u16 + 28).min(255) as u8,
                    (col[1] as u16 + 28).min(255) as u8,
                    (col[2] as u16 + 28).min(255) as u8,
                ];
                draw_disc_rgba(buf, w, h, sx, sy + extrude, pr, dark);
                draw_disc_rgba(buf, w, h, sx, sy, pr, col);
                draw_ring_rgba(buf, w, h, sx, sy, (pr - 1.5).max(1.5), 1.5, rim);
            }
            "marker" => {
                let (sx, sy) = proj(e.x, e.y + 0.04, e.z);
                draw_ring_rgba(buf, w, h, sx, sy, (e.r * scale).max(4.0), 3.0, col);
            }
            "path" => {
                let pw = (e.w * scale).clamp(3.0, 36.0);
                for pair in e.points.windows(2) {
                    let (x0, y0) = proj(pair[0][0], e.y, pair[0][1]);
                    let (x1, y1) = proj(pair[1][0], e.y, pair[1][1]);
                    draw_line_rgba(buf, w, h, x0, y0, x1, y1, pw, col);
                    if e.rails {
                        draw_line_rgba(buf, w, h, x0, y0, x1, y1, (pw * 0.25).max(2.0), [203, 213, 225]);
                    }
                }
            }
            "box" => {
                let (sx, sy) = proj(e.x, e.y, e.z);
                let bw = (e.w * scale).max(4.0);
                let bd = (e.d * scale * z_squash).max(4.0);
                let bh = (e.h * scale * y_lift).max(3.0);
                let dark = [
                    (col[0] as f32 * 0.58) as u8,
                    (col[1] as f32 * 0.58) as u8,
                    (col[2] as f32 * 0.58) as u8,
                ];
                let top = [
                    (col[0] as u16 + 18).min(255) as u8,
                    (col[1] as u16 + 18).min(255) as u8,
                    (col[2] as u16 + 18).min(255) as u8,
                ];
                // Front wall + top surface
                draw_rect_rgba(buf, w, h, sx - bw * 0.5, sy - bd * 0.5 - bh, bw, bd + bh, dark);
                draw_rect_rgba(buf, w, h, sx - bw * 0.5, sy - bd * 0.5 - bh, bw, bd, top);
            }
            "ball" => {
                let (gx, gy) = proj(e.x, 0.0, e.z);
                let (sx, sy) = proj(e.x, e.y + e.r, e.z);
                let pr = (e.r * scale).max(4.0);
                draw_disc_rgba(buf, w, h, gx, gy + pr * 0.2, pr * 0.85, [10, 15, 25]);
                draw_disc_rgba(buf, w, h, sx, sy, pr, col);
                draw_disc_rgba(
                    buf,
                    w,
                    h,
                    sx - pr * 0.28,
                    sy - pr * 0.28,
                    (pr * 0.32).max(1.5),
                    [255, 255, 255],
                );
            }
            "player" => {
                let pcol = seat_rgb(e.seat.unwrap_or(0));
                let (gx, gy) = proj(e.x, e.y.max(0.0), e.z);
                let (sx, sy) = proj(e.x, e.y + 0.55, e.z);
                let pr = (0.52 * scale).clamp(7.0, 22.0);
                // Ground shadow
                draw_disc_rgba(buf, w, h, gx, gy + pr * 0.35, pr * 0.9, [10, 15, 25]);
                // Local player highlight ring
                if Some(e.seat.unwrap_or(99)) == st.my_seat {
                    draw_ring_rgba(buf, w, h, gx, gy + pr * 0.2, pr + 4.5, 2.2, [74, 222, 128]);
                }
                // Body + head
                draw_disc_rgba(buf, w, h, sx, sy, pr, pcol);
                draw_disc_rgba(buf, w, h, sx, sy - pr * 0.45, pr * 0.62, [248, 250, 252]);
                // Facing visor
                let fx = sx + e.yaw.sin() * pr * 0.62;
                let fy = sy - pr * 0.45 + e.yaw.cos() * pr * 0.45;
                draw_disc_rgba(buf, w, h, fx, fy, (pr * 0.24).max(2.0), [15, 23, 42]);
            }
            _ => {}
        }
    }

    // Short-lived particle bursts & shots
    let now = Instant::now();
    for ef in &st.effects {
        let p = (now.duration_since(ef.born).as_secs_f32() / ef.duration).clamp(0.0, 1.0);
        if p >= 1.0 {
            continue;
        }
        let col = named_color_rgb(&ef.color, None);
        if ef.kind == "burst" {
            let (sx, sy) = proj(ef.x, ef.y, ef.z);
            let r = (0.4 + p * 1.4) * scale;
            draw_ring_rgba(buf, w, h, sx, sy, r.max(4.0), (3.5 * (1.0 - p)).max(1.0), col);
        } else if ef.kind == "shot" {
            let x = ef.x + (ef.x2 - ef.x) * p;
            let y = ef.y + (ef.y2 - ef.y) * p + (1.0 - (2.0 * p - 1.0).powi(2)) * 1.2;
            let z = ef.z + (ef.z2 - ef.z) * p;
            let (sx, sy) = proj(x, y, z);
            draw_disc_rgba(buf, w, h, sx, sy, (0.28 * scale).clamp(3.0, 10.0), col);
        }
    }
}

pub fn mount_made_canvas(
    parent: NodeId,
    wf: &WorkflowResource,
    on_action: &WorkflowActionHandler,
) {
    ensure_minigame_styles();
    game_controls::ensure_gamepad_poller();

    let made_val = wf.inputs.get("made").cloned();
    let ws_url = made_val
        .as_ref()
        .and_then(|v| v.get("ws_url"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let token = made_val
        .as_ref()
        .and_then(|v| v.get("token"))
        .and_then(|v| v.as_str())
        .map(String::from);

    // If pass isn't present yet, request `made_join` from the workflow bot!
    if ws_url.is_none() || token.is_none() {
        let mut payload = HashMap::new();
        if let Some(lid) = wf.inputs.get("lobby_id").cloned() {
            payload.insert("lobby_id".into(), lid);
        }
        on_action("made_join".into(), payload);
    }

    let root = el_col();
    let stack = el_stack();
    let canvas_key = format!("made-canvas-{}", wf.instance_id);
    let canvas = el_canvas(canvas_key.clone(), 720, 405);
    let hud_layer = el_col();
    let hud_top = el_row();
    let info_card = el_col();
    let title_txt = el_text("Minigame");
    let sub_txt = el_text("Connecting to game relay...");
    let actions_row = el_row();
    let ctrl_btn = el_button("Controls");
    let hud_bottom = el_row();

    let controls_open = create_signal(false);
    let hud_rev = create_signal(0u64);
    let shared_state = Arc::new(Mutex::new(MadeSceneState {
        status: "connecting".into(),
        name: "Minigame".into(),
        ..Default::default()
    }));
    let pick_tx: Arc<Mutex<Option<u8>>> = Arc::new(Mutex::new(None));

    with_ui(|ui| {
        ui.add_class(root, "mg::root");
        ui.add_class(stack, "mg::stack");
        ui.add_class(canvas, "mg::canvas");
        ui.add_class(hud_layer, "mg::hud_layer");
        ui.add_class(hud_top, "mg::hud_top");
        ui.add_class(info_card, "mg::hud_card");
        ui.add_class(title_txt, "mg::hud_title");
        ui.add_class(sub_txt, "mg::hud_sub");
        ui.add_class(actions_row, "mg::bar_row");
        ui.add_class(ctrl_btn, "mg::btn");
        ui.add_class(hud_bottom, "mg::bar_row");
        ui.set_on_press(ctrl_btn, move || controls_open.set(true));

        ui.append_child(info_card, title_txt);
        ui.append_child(info_card, sub_txt);
        ui.append_child(actions_row, ctrl_btn);
        ui.append_child(hud_top, info_card);
        ui.append_child(hud_top, actions_row);
        ui.append_child(hud_layer, hud_top);
        ui.append_child(hud_layer, hud_bottom);
        ui.append_child(stack, canvas);
        ui.append_child(stack, hud_layer);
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

    // Reactive HUD update (title, timer, scores, choices buttons, podium)
    let st_hud = shared_state.clone();
    let pick_hud = pick_tx.clone();
    create_effect(move || {
        let _r = hud_rev.get();
        let snap = st_hud.lock().map(|g| g.clone()).unwrap_or_default();
        let pads = game_controls::connected_pads();
        let pad_note = pads
            .first()
            .map(|p| format!(" · 🎮 {}", p.name))
            .unwrap_or_default();
        let timer_s = snap
            .timer_secs
            .map(|t| format!(" · {:.0}s", t.max(0.0)))
            .unwrap_or_default();
        let score_s = if !snap.scores.is_empty() {
            snap.scores
                .iter()
                .map(|(s, v)| {
                    let nm = snap
                        .roster
                        .iter()
                        .find(|(rs, _, _)| rs == s)
                        .map(|(_, n, _)| n.as_str())
                        .unwrap_or("P");
                    format!("{nm}: {v}")
                })
                .collect::<Vec<_>>()
                .join("  |  ")
        } else if let Some(al) = &snap.alert {
            al.clone()
        } else if let Some(obj) = &snap.objective {
            obj.clone()
        } else if let Some(note) = &snap.note {
            note.clone()
        } else {
            let r = snap.rules.trim();
            if r.chars().count() > 96 {
                format!("{}...", r.chars().take(93).collect::<String>())
            } else {
                r.to_string()
            }
        };

        with_ui(|ui| {
            ui.set_text(title_txt, format!("{}{timer_s}{pad_note}", snap.name));
            ui.set_text(
                sub_txt,
                if let Some(err) = &snap.error {
                    err.clone()
                } else if !score_s.is_empty() {
                    score_s
                } else {
                    format!("Status: {}", snap.status)
                },
            );
            ui.clear_children(hud_bottom);
            for (idx, opt) in snap.choices.iter().enumerate() {
                let b = ui.mk_button(format!("{}. {opt}", idx + 1));
                ui.add_class(b, "mg::btn");
                let ptx = pick_hud.clone();
                ui.set_on_press(b, move || {
                    if let Ok(mut g) = ptx.lock() {
                        *g = Some(idx as u8);
                    }
                });
                ui.append_child(hud_bottom, b);
            }
            if let Some(pl) = &snap.placements {
                let win_txt = pl
                    .first()
                    .map(|g| {
                        g.iter()
                            .map(|s| {
                                snap.roster
                                    .iter()
                                    .find(|(rs, _, _)| rs == s)
                                    .map(|(_, n, _)| n.clone())
                                    .unwrap_or_else(|| format!("Seat {s}"))
                            })
                            .collect::<Vec<_>>()
                            .join(" & ")
                    })
                    .unwrap_or_else(|| "Round finished".into());
                let card = ui.mk_col();
                let t = ui.mk_text(format!("🏆 Winner: {win_txt}"));
                ui.add_class(card, "mg::hud_card");
                ui.add_class(t, "mg::hud_title");
                ui.append_child(card, t);
                ui.append_child(hud_bottom, card);
            }
        });
    });

    // Live WebSocket + 60 FPS canvas render + 60 Hz controller/keyboard input thread!
    let gen_id = ACTIVE_MADE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let alive = Arc::new(AtomicBool::new(true));
    let alive_clean = alive.clone();
    on_cleanup(move || {
        alive_clean.store(false, Ordering::Relaxed);
        let _ = ACTIVE_MADE_GEN.compare_exchange(gen_id, 0, Ordering::SeqCst, Ordering::Relaxed);
    });

    if let (Some(url), Some(tok)) = (ws_url, token) {
        let st_bg = shared_state.clone();
        let pick_bg = pick_tx.clone();
        spawn_bg(move || {
            let w = 720u32;
            let h = 405u32;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let started = Instant::now();
            let mut hidden_since: Option<Instant> = None;

            let mut ws = match tungstenite::connect(&url) {
                Ok((mut sock, _)) => {
                    let _ = sock.send(tungstenite::Message::Text(
                        json!({ "type": "hello", "token": tok }).to_string().into(),
                    ));
                    tawks_net::ws::set_nonblocking(sock.get_mut(), true);
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = "online".into();
                    }
                    Some(sock)
                }
                Err(e) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = "offline".into();
                        g.error = Some(format!("Relay connect failed: {e}"));
                    }
                    post_ui_task(move || hud_rev.update(|v| *v = v.wrapping_add(1)));
                    None
                }
            };

            let mut seq = 0u32;
            let mut presses = (0u32, 0u32, 0u32, 0u32, 0u32); // action, alt, jump, crouch, pick
            let mut dir_presses = (0u32, 0u32, 0u32, 0u32); // up, down, left, right
            let mut prev_act = (false, false, false, false);
            let mut prev_dir = (false, false, false, false);
            let mut last_hud = Instant::now();
            let mut last_send = Instant::now();

            while alive.load(Ordering::Relaxed)
                && ACTIVE_MADE_GEN.load(Ordering::Relaxed) == gen_id
            {
                if started.elapsed() >= Duration::from_secs(2)
                    && !forma_core::is_canvas_recently_visible(&canvas_key)
                {
                    let hs = *hidden_since.get_or_insert_with(Instant::now);
                    if hs.elapsed() >= Duration::from_secs(12) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }
                hidden_since = None;
                if let Some(sock) = ws.as_mut() {
                    let mut need_resync = false;
                    for _ in 0..16 {
                        match sock.read() {
                            Ok(tungstenite::Message::Text(txt)) => {
                                if let Ok(msg) = serde_json::from_str::<Value>(&txt) {
                                    let kind = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
                                    if let Ok(mut g) = st_bg.lock() {
                                        match kind {
                                            "welcome" => {
                                                let wobj = msg.get("welcome").unwrap_or(&msg);
                                                g.my_seat = wobj
                                                    .get("seat")
                                                    .and_then(|v| v.as_u64())
                                                    .map(|n| n as usize);
                                                if let Some(meta) = wobj.get("meta") {
                                                    g.name = meta
                                                        .get("name")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or("Minigame")
                                                        .into();
                                                    g.rules = meta
                                                        .get("rules")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or("")
                                                        .into();
                                                    g.controls = meta
                                                        .get("controls")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or("move")
                                                        .into();
                                                }
                                                if let Some(r) = wobj.get("roster").and_then(|v| v.as_array()) {
                                                    g.roster = r
                                                        .iter()
                                                        .filter_map(|s| {
                                                            Some((
                                                                s.get("seat")?.as_u64()? as usize,
                                                                s.get("name")?.as_str()?.into(),
                                                                s.get("bot").and_then(|v| v.as_bool()).unwrap_or(false),
                                                            ))
                                                        })
                                                        .collect();
                                                }
                                            }
                                            "roster" => {
                                                if let Some(r) = msg.get("roster").and_then(|v| v.as_array()) {
                                                    g.roster = r
                                                        .iter()
                                                        .filter_map(|s| {
                                                            Some((
                                                                s.get("seat")?.as_u64()? as usize,
                                                                s.get("name")?.as_str()?.into(),
                                                                s.get("bot").and_then(|v| v.as_bool()).unwrap_or(false),
                                                            ))
                                                        })
                                                        .collect();
                                                }
                                            }
                                            "frame" => {
                                                if let Some(f) = msg.get("frame") {
                                                    if !apply_made_frame(&mut g, f) {
                                                        need_resync = true;
                                                    }
                                                }
                                            }
                                            "end" => {
                                                if let Some(pl) = msg.get("placements").and_then(|v| v.as_array()) {
                                                    g.placements = Some(
                                                        pl.iter()
                                                            .map(|grp| {
                                                                grp.as_array()
                                                                    .map(|a| {
                                                                        a.iter()
                                                                            .filter_map(|n| n.as_u64().map(|u| u as usize))
                                                                            .collect()
                                                                    })
                                                                    .unwrap_or_default()
                                                            })
                                                            .collect(),
                                                    );
                                                }
                                            }
                                            "restarting" => {
                                                g.placements = None;
                                                g.last_frame_n = None;
                                                g.entities.clear();
                                                g.effects.clear();
                                            }
                                            "error" => {
                                                g.error = msg
                                                    .get("message")
                                                    .and_then(|v| v.as_str())
                                                    .map(String::from);
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            Ok(tungstenite::Message::Ping(p)) => {
                                let _ = sock.send(tungstenite::Message::Pong(p));
                            }
                            Ok(tungstenite::Message::Pong(_)) => {}
                            Err(tungstenite::Error::Io(ref e))
                                if e.kind() == std::io::ErrorKind::WouldBlock =>
                            {
                                break;
                            }
                            _ => break,
                        }
                    }
                    if need_resync {
                        let _ = sock.send(tungstenite::Message::Text(
                            json!({ "type": "resync" }).to_string().into(),
                        ));
                    }

                    // Send live keyboard + controller input at 30 Hz
                    if last_send.elapsed() >= Duration::from_millis(33) {
                        last_send = Instant::now();
                        let inp = game_controls::read_game_action_input();
                        if inp.action && !prev_act.0 {
                            presses.0 += 1;
                        }
                        if inp.alt && !prev_act.1 {
                            presses.1 += 1;
                        }
                        if inp.jump && !prev_act.2 {
                            presses.2 += 1;
                        }
                        if inp.crouch && !prev_act.3 {
                            presses.3 += 1;
                        }
                        prev_act = (inp.action, inp.alt, inp.jump, inp.crouch);
                        let cur_dir = (
                            inp.move_z < -0.5,
                            inp.move_z > 0.5,
                            inp.move_x < -0.5,
                            inp.move_x > 0.5,
                        );
                        if cur_dir.0 && !prev_dir.0 {
                            dir_presses.0 += 1;
                        }
                        if cur_dir.1 && !prev_dir.1 {
                            dir_presses.1 += 1;
                        }
                        if cur_dir.2 && !prev_dir.2 {
                            dir_presses.2 += 1;
                        }
                        if cur_dir.3 && !prev_dir.3 {
                            dir_presses.3 += 1;
                        }
                        prev_dir = cur_dir;
                        let picked = pick_bg.lock().ok().and_then(|mut g| g.take());
                        if picked.is_some() {
                            presses.4 += 1;
                        }
                        seq = seq.wrapping_add(1);
                        let mut input_obj = json!({
                            "seq": seq,
                            "move": { "x": inp.move_x, "z": inp.move_z },
                            "held": {
                                "action": inp.action,
                                "alt": inp.alt,
                                "jump": inp.jump,
                                "crouch": inp.crouch,
                            },
                            "presses": {
                                "action": presses.0,
                                "alt": presses.1,
                                "jump": presses.2,
                                "crouch": presses.3,
                                "up": dir_presses.0,
                                "down": dir_presses.1,
                                "left": dir_presses.2,
                                "right": dir_presses.3,
                                "pick": presses.4,
                            }
                        });
                        if let Some(p) = picked {
                            input_obj["pick"] = json!(p);
                        }
                        let _ = sock.send(tungstenite::Message::Text(
                            json!({ "type": "input", "input": input_obj }).to_string().into(),
                        ));
                    }
                }

                // Render frame to GPU canvas
                if let Ok(g) = st_bg.lock() {
                    render_made_scene(&g, w, h, &mut buf);
                }
                update_canvas_rgba(&canvas_key, w, h, buf.clone());

                if last_hud.elapsed() >= Duration::from_millis(120) {
                    last_hud = Instant::now();
                    post_ui_task(move || hud_rev.update(|v| *v = v.wrapping_add(1)));
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        });
    }
}

// ── 2. PartyCanvas (`wf-classic-*-bot` ALL 26 Classics + Coven + Landlord + Tawkathon) ──

#[derive(Clone, Debug, Default)]
struct PartyState {
    status: String,
    my_user_id: String,
    my_seat: Option<usize>,
    spectating: bool,
    minigame_key: String,
    minigame_name: String,
    phase_name: String,
    phase_secs: f32,
    is_host: bool,
    roster: Vec<(String, String)>, // (id, name)
    members: Vec<(usize, String, String, bool, u32)>, // (seat, name, char, is_bot, wins)
    last_snap: Value,
    table_game: String,
    table_view: Value,
    error: Option<String>,
}

fn render_party_snap(st: &PartyState, w: u32, h: u32, buf: &mut [u8]) {
    // Rich stadium/island backdrop
    for y in 0..h {
        let t = y as f32 / h as f32;
        let r = (12.0 + t * 14.0) as u8;
        let g = (24.0 + t * 28.0) as u8;
        let b = (46.0 + t * 44.0) as u8;
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            buf[i] = r;
            buf[i + 1] = g;
            buf[i + 2] = b;
            buf[i + 3] = 255;
        }
    }

    let snap = &st.last_snap;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.52;
    let radius_world = snap
        .get("radius")
        .and_then(|v| v.as_f64())
        .unwrap_or(11.0) as f32;
    let scale = (h as f32 * 0.36) / radius_world.max(4.0);

    // Draw arena platform or tiles (Sumo, Bumper, Crumble, Hill, Ledge, Tank, Dodgeball, Race, etc.)
    if let Some(tiles) = snap.get("tiles").and_then(|v| v.as_array()) {
        for tile in tiles {
            let state = tile.get("state").and_then(|v| v.as_str()).unwrap_or("solid");
            if state == "gone" {
                continue;
            }
            let tx = tile.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let tz = tile.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let col = match state {
                "cracking" => [245, 158, 11],
                "falling" => [239, 68, 68],
                _ => [100, 116, 139],
            };
            let ts = (2.1 * scale).max(10.0);
            draw_rect_rgba(buf, w, h, cx + tx * scale - ts * 0.5, cy + tz * scale * 0.82 - ts * 0.5, ts, ts * 0.82, col);
        }
    } else {
        let ar = (radius_world * scale).clamp(60.0, h as f32 * 0.44);
        draw_disc_rgba(buf, w, h, cx, cy + 10.0, ar, [20, 34, 52]);
        draw_disc_rgba(buf, w, h, cx, cy, ar, [48, 68, 92]);
        draw_ring_rgba(buf, w, h, cx, cy, ar, 3.0, [148, 163, 184]);
    }

    // Draw crates / blocks / coins / shells / balls / titan if present
    if let Some(crates) = snap.get("crates").and_then(|v| v.as_array()) {
        for c in crates {
            if c.get("solid").and_then(|v| v.as_bool()) == Some(false) {
                continue;
            }
            let x = c.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let z = c.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let hs = (c.get("half").and_then(|v| v.as_f64()).unwrap_or(0.8) as f32) * scale;
            draw_rect_rgba(buf, w, h, cx + x * scale - hs, cy + z * scale * 0.82 - hs, hs * 2.0, hs * 1.64, [161, 98, 45]);
        }
    }
    if let Some(coins) = snap.get("coins").and_then(|v| v.as_array()) {
        for c in coins {
            let x = c.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let z = c.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let val = c.get("value").and_then(|v| v.as_u64()).unwrap_or(1);
            let col = if val > 1 { [250, 204, 21] } else { [245, 158, 11] };
            draw_disc_rgba(buf, w, h, cx + x * scale, cy + z * scale * 0.82, 6.0, col);
        }
    }
    if let Some(shells) = snap.get("shells").or_else(|| snap.get("balls")).and_then(|v| v.as_array()) {
        for s in shells {
            let x = s.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let z = s.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            draw_disc_rgba(buf, w, h, cx + x * scale, cy + z * scale * 0.82, 6.0, [248, 113, 113]);
        }
    }
    if let Some(titan) = snap.get("titan") {
        let tx = titan.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        let tz = titan.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        draw_disc_rgba(buf, w, h, cx + tx * scale, cy + tz * scale * 0.82, 26.0, [220, 38, 38]);
    }

    // Draw Tug of War rope if present
    if let Some(rope) = snap.get("rope").and_then(|v| v.as_f64()) {
        draw_line_rgba(buf, w, h, cx - 180.0, cy, cx + 180.0, cy, 5.0, [234, 179, 8]);
        draw_disc_rgba(buf, w, h, cx + (rope as f32) * scale * 4.0, cy, 10.0, [239, 68, 68]);
    }

    // Draw all players in the snapshot (or idle lobby ring if in lobby phase)
    if let Some(players) = snap.get("players").and_then(|v| v.as_array()) {
        for p in players {
            if p.get("out").and_then(|v| v.as_bool()) == Some(true) {
                continue;
            }
            let seat = p.get("seat").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let x = p.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let z = p.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            let px = cx + x * scale;
            let py = cy + z * scale * 0.82;
            let col = seat_rgb(seat);
            draw_disc_rgba(buf, w, h, px, py + 7.0, 12.0, [10, 14, 22]);
            draw_disc_rgba(buf, w, h, px, py, 13.0, col);
            if p.get("holding").and_then(|v| v.as_bool()) == Some(true) {
                draw_ring_rgba(buf, w, h, px, py, 18.0, 3.0, [239, 68, 68]);
            }
            if Some(seat) == st.my_seat {
                draw_ring_rgba(buf, w, h, px, py, 18.0, 2.5, [74, 222, 128]);
            }
        }
    } else if !st.members.is_empty() {
        // Lobby preview circle of seated characters
        let n = st.members.len().max(1);
        for (i, (seat, _, _, _, _)) in st.members.iter().enumerate() {
            let ang = (i as f32 / n as f32) * std::f32::consts::TAU;
            let px = cx + ang.cos() * 88.0;
            let py = cy + ang.sin() * 68.0;
            draw_disc_rgba(buf, w, h, px, py + 7.0, 14.0, [10, 14, 22]);
            draw_disc_rgba(buf, w, h, px, py, 15.0, seat_rgb(*seat));
            if Some(*seat) == st.my_seat {
                draw_ring_rgba(buf, w, h, px, py, 20.0, 2.5, [74, 222, 128]);
            }
        }
    }
}

pub fn mount_party_canvas(
    parent: NodeId,
    wf: &WorkflowResource,
    _on_action: &WorkflowActionHandler,
) {
    // Parity with apps/tawks/src/lib/components/workflow/ui/party-canvas.svelte:
    // Tawkathon itself plays in the standalone native `tawkathon-native` desktop app,
    // never on an inline canvas. Only Coven, Landlord, and classic minigames mount inline.
    let is_table_game = matches!(wf.workflow_id.as_str(), "wf-coven-bot" | "wf-landlord-bot");
    if !is_table_game {
        crate::tawkathon_native::mount_native_tawkathon(parent, wf);
        return;
    }

    ensure_minigame_styles();
    game_controls::ensure_gamepad_poller();

    let party_val = wf.inputs.get("party").cloned();
    let ws_url = party_val
        .as_ref()
        .and_then(|v| v.get("ws_url"))
        .and_then(|v| v.as_str())
        .map(String::from);
    let token = party_val
        .as_ref()
        .and_then(|v| v.get("token"))
        .and_then(|v| v.as_str())
        .map(String::from);

    let root = el_col();
    let stack = el_stack();
    let canvas_key = format!("party-canvas-{}", wf.instance_id);
    let canvas = el_canvas(canvas_key.clone(), 720, 405);
    let hud_layer = el_col();
    let hud_top = el_row();
    let info_card = el_col();
    let title_txt = el_text("Tawkathon Classic");
    let sub_txt = el_text("Connecting to party server...");
    let actions_row = el_row();
    let hud_bottom = el_col();

    let hud_rev = create_signal(0u64);
    let shared_state = Arc::new(Mutex::new(PartyState {
        status: "connecting".into(),
        minigame_name: "Tawkathon".into(),
        phase_name: "lobby".into(),
        ..Default::default()
    }));
    let outbox: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));

    with_ui(|ui| {
        ui.add_class(root, "mg::root");
        ui.add_class(stack, "mg::stack");
        ui.add_class(canvas, "mg::canvas");
        ui.add_class(hud_layer, "mg::hud_layer");
        ui.add_class(hud_top, "mg::hud_top");
        ui.add_class(info_card, "mg::hud_card");
        ui.add_class(title_txt, "mg::hud_title");
        ui.add_class(sub_txt, "mg::hud_sub");
        ui.add_class(actions_row, "mg::bar_row");
        ui.add_class(hud_bottom, "mg::bar_row");

        ui.append_child(info_card, title_txt);
        ui.append_child(info_card, sub_txt);
        ui.append_child(hud_top, info_card);
        ui.append_child(hud_top, actions_row);
        ui.append_child(hud_layer, hud_top);
        ui.append_child(hud_layer, hud_bottom);
        ui.append_child(stack, canvas);
        ui.append_child(stack, hud_layer);
        ui.append_child(root, stack);
        ui.append_child(parent, root);
    });

    let st_hud = shared_state.clone();
    let out_hud = outbox.clone();
    create_effect(move || {
        let _r = hud_rev.get();
        let snap = st_hud.lock().map(|g| g.clone()).unwrap_or_default();
        let pads = game_controls::connected_pads();
        let pad_s = pads
            .first()
            .map(|p| format!(" · 🎮 {}", p.name))
            .unwrap_or_default();
        let phase_lbl = match snap.phase_name.as_str() {
            "lobby" => "Lobby — Ready to play".to_string(),
            "practice" => format!("Practice ({:.0}s)", snap.phase_secs),
            "countdown" => format!("Starting in {:.0}...", snap.phase_secs),
            "playing" => "LIVE ROUND".to_string(),
            "results" => "Round Results".to_string(),
            "table" => format!("Card Table ({})", snap.table_game),
            "board" => "Tawkathon Board".to_string(),
            other => other.to_string(),
        };

        with_ui(|ui| {
            ui.set_text(title_txt, format!("{} · {phase_lbl}{pad_s}", snap.minigame_name));
            let players_line = if let Some(err) = &snap.error {
                err.clone()
            } else if snap.members.is_empty() {
                format!("Status: {}", snap.status)
            } else {
                snap.members
                    .iter()
                    .map(|(_, nm, _, bot, wins)| {
                        if *bot {
                            format!("{nm} (Bot) ★{wins}")
                        } else {
                            format!("{nm} ★{wins}")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("  ·  ")
            };
            ui.set_text(sub_txt, players_line);

            ui.clear_children(hud_bottom);

            // Context-sensitive action bar (Start, Add Bot, Ready, Roll, Character Pick, Coven/Landlord actions)
            let row = ui.mk_row();
            ui.add_class(row, "mg::bar_row");
            if snap.phase_name == "lobby" {
                let start_btn = ui.mk_button("Start game");
                ui.add_class(start_btn, "mg::btn");
                ui.set_variant(start_btn, "primary", true);
                let ob = out_hud.clone();
                ui.set_on_press(start_btn, move || {
                    if let Ok(mut q) = ob.lock() {
                        q.push(json!({ "type": "start" }));
                    }
                });
                ui.append_child(row, start_btn);

                let bot_btn = ui.mk_button("+ Add Bot");
                ui.add_class(bot_btn, "mg::btn");
                let ob2 = out_hud.clone();
                ui.set_on_press(bot_btn, move || {
                    if let Ok(mut q) = ob2.lock() {
                        q.push(json!({ "type": "add_bot" }));
                    }
                });
                ui.append_child(row, bot_btn);

                for (cid, cname) in snap.roster.iter().take(6) {
                    let cb = ui.mk_button(cname.clone());
                    ui.add_class(cb, "mg::btn");
                    let ob3 = out_hud.clone();
                    let cid_s = cid.clone();
                    ui.set_on_press(cb, move || {
                        if let Ok(mut q) = ob3.lock() {
                            q.push(json!({ "type": "pick", "character": cid_s }));
                        }
                    });
                    ui.append_child(row, cb);
                }
            } else if snap.phase_name == "practice" {
                let rdy = ui.mk_button("Ready (Start Round)");
                ui.add_class(rdy, "mg::btn");
                ui.set_variant(rdy, "primary", true);
                let ob = out_hud.clone();
                ui.set_on_press(rdy, move || {
                    if let Ok(mut q) = ob.lock() {
                        q.push(json!({ "type": "ready" }));
                    }
                });
                ui.append_child(row, rdy);
            } else if snap.phase_name == "board" {
                let roll = ui.mk_button("Roll Dice");
                ui.add_class(roll, "mg::btn");
                ui.set_variant(roll, "primary", true);
                let ob = out_hud.clone();
                ui.set_on_press(roll, move || {
                    if let Ok(mut q) = ob.lock() {
                        q.push(json!({ "type": "roll" }));
                    }
                });
                ui.append_child(row, roll);
            } else if snap.phase_name == "table" {
                // Coven / Landlord card table interactive controls
                let draw_btn = ui.mk_button("Draw / Act");
                ui.add_class(draw_btn, "mg::btn");
                ui.set_variant(draw_btn, "primary", true);
                let ob = out_hud.clone();
                ui.set_on_press(draw_btn, move || {
                    if let Ok(mut q) = ob.lock() {
                        q.push(json!({ "type": "table", "action": { "type": "draw" } }));
                    }
                });
                ui.append_child(row, draw_btn);

                let end_btn = ui.mk_button("End Turn");
                ui.add_class(end_btn, "mg::btn");
                let ob2 = out_hud.clone();
                ui.set_on_press(end_btn, move || {
                    if let Ok(mut q) = ob2.lock() {
                        q.push(json!({ "type": "table", "action": { "type": "end_turn" } }));
                    }
                });
                ui.append_child(row, end_btn);
            }
            ui.append_child(hud_bottom, row);
        });
    });

    // Live `/party/ws` WebSocket + 60 FPS canvas render + 30 Hz gamepad/keyboard input loop
    let gen_id = ACTIVE_PARTY_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let alive = Arc::new(AtomicBool::new(true));
    let alive_clean = alive.clone();
    on_cleanup(move || {
        alive_clean.store(false, Ordering::Relaxed);
        let _ = ACTIVE_PARTY_GEN.compare_exchange(gen_id, 0, Ordering::SeqCst, Ordering::Relaxed);
    });

    if let (Some(url), Some(tok)) = (ws_url, token) {
        let st_bg = shared_state.clone();
        let out_bg = outbox.clone();
        spawn_bg(move || {
            let w = 720u32;
            let h = 405u32;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let started = Instant::now();
            let mut hidden_since: Option<Instant> = None;

            let mut ws = match tungstenite::connect(&url) {
                Ok((mut sock, _)) => {
                    let _ = sock.send(tungstenite::Message::Text(
                        json!({ "type": "hello", "token": tok }).to_string().into(),
                    ));
                    tawks_net::ws::set_nonblocking(sock.get_mut(), true);
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = "online".into();
                    }
                    Some(sock)
                }
                Err(e) => {
                    if let Ok(mut g) = st_bg.lock() {
                        g.status = "offline".into();
                        g.error = Some(format!("Party server error: {e}"));
                    }
                    post_ui_task(move || hud_rev.update(|v| *v = v.wrapping_add(1)));
                    None
                }
            };

            let mut last_hud = Instant::now();
            let mut last_input = Instant::now();
            let mut last_ping = Instant::now();
            let mut prev_action = false;
            let mut yaw = 0.0f32;
            let mut pitch = 0.0f32;

            while alive.load(Ordering::Relaxed)
                && ACTIVE_PARTY_GEN.load(Ordering::Relaxed) == gen_id
            {
                if started.elapsed() >= Duration::from_secs(2)
                    && !forma_core::is_canvas_recently_visible(&canvas_key)
                {
                    let hs = *hidden_since.get_or_insert_with(Instant::now);
                    if hs.elapsed() >= Duration::from_secs(12) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                    continue;
                }
                hidden_since = None;
                if let Some(sock) = ws.as_mut() {
                    // Flush queued UI actions (start, pick, add_bot, ready, roll, table)
                    let queued: Vec<Value> = out_bg
                        .lock()
                        .map(|mut q| q.drain(..).collect())
                        .unwrap_or_default();
                    for msg in queued {
                        let _ = sock.send(tungstenite::Message::Text(msg.to_string().into()));
                    }

                    // Keepalive ping every 2s
                    if last_ping.elapsed() >= Duration::from_secs(2) {
                        last_ping = Instant::now();
                        let _ = sock.send(tungstenite::Message::Text(
                            json!({ "type": "ping", "t": 0.0 }).to_string().into(),
                        ));
                    }

                    // Read incoming server frames
                    for _ in 0..8 {
                        match sock.read() {
                            Ok(tungstenite::Message::Text(txt)) => {
                                if let Ok(msg) = serde_json::from_str::<Value>(&txt) {
                                    let kind = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
                                    if let Ok(mut g) = st_bg.lock() {
                                        match kind {
                                            "welcome" => {
                                                g.my_user_id = msg
                                                    .get("user_id")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("")
                                                    .into();
                                                if let Some(r) = msg.get("roster").and_then(|v| v.as_array()) {
                                                    g.roster = r
                                                        .iter()
                                                        .filter_map(|c| {
                                                            Some((
                                                                c.get("id")?.as_str()?.into(),
                                                                c.get("name")?.as_str()?.into(),
                                                            ))
                                                        })
                                                        .collect();
                                                }
                                            }
                                            "room" => {
                                                g.spectating = msg
                                                    .get("spectating")
                                                    .and_then(|v| v.as_bool())
                                                    .unwrap_or(false);
                                                if let Some(rm) = msg.get("room") {
                                                    g.minigame_key = rm
                                                        .get("minigame")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or("")
                                                        .into();
                                                    g.minigame_name = rm
                                                        .get("minigame_name")
                                                        .and_then(|v| v.as_str())
                                                        .unwrap_or("Tawkathon")
                                                        .into();
                                                    if let Some(ph) = rm.get("phase") {
                                                        g.phase_name = ph
                                                            .get("name")
                                                            .and_then(|v| v.as_str())
                                                            .unwrap_or("lobby")
                                                            .into();
                                                        g.phase_secs = ph
                                                            .get("seconds")
                                                            .and_then(|v| v.as_f64())
                                                            .unwrap_or(0.0) as f32;
                                                    }
                                                    g.is_host = rm
                                                        .get("host_id")
                                                        .and_then(|v| v.as_str())
                                                        .map(|h| h == g.my_user_id)
                                                        .unwrap_or(false);
                                                    if let Some(ms) = rm.get("members").and_then(|v| v.as_array()) {
                                                        g.members = ms
                                                            .iter()
                                                            .filter_map(|m| {
                                                                let seat = m.get("seat")?.as_u64()? as usize;
                                                                let uid = m.get("user_id").and_then(|v| v.as_str()).unwrap_or("");
                                                                if uid == g.my_user_id {
                                                                    g.my_seat = Some(seat);
                                                                }
                                                                Some((
                                                                    seat,
                                                                    m.get("name").and_then(|v| v.as_str()).unwrap_or("Player").into(),
                                                                    m.get("character").and_then(|v| v.as_str()).unwrap_or("").into(),
                                                                    m.get("is_bot").and_then(|v| v.as_bool()).unwrap_or(false),
                                                                    m.get("wins").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                                                                ))
                                                            })
                                                            .collect();
                                                    }
                                                }
                                            }
                                            "snap" => {
                                                if let Some(gm) = msg.get("game") {
                                                    g.last_snap = gm.clone();
                                                }
                                            }
                                            "table" => {
                                                g.table_game = msg
                                                    .get("game")
                                                    .and_then(|v| v.as_str())
                                                    .unwrap_or("")
                                                    .into();
                                                g.table_view = msg.get("view").cloned().unwrap_or(Value::Null);
                                            }
                                            "error" => {
                                                g.error = msg
                                                    .get("message")
                                                    .and_then(|v| v.as_str())
                                                    .map(String::from);
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            Ok(tungstenite::Message::Ping(p)) => {
                                let _ = sock.send(tungstenite::Message::Pong(p));
                            }
                            Ok(tungstenite::Message::Pong(_)) => {}
                            Err(tungstenite::Error::Io(ref e))
                                if e.kind() == std::io::ErrorKind::WouldBlock =>
                            {
                                break;
                            }
                            _ => break,
                        }
                    }

                    // Send live 30 Hz controller + keyboard input during playing/practice
                    if last_input.elapsed() >= Duration::from_millis(33) {
                        last_input = Instant::now();
                        let phase = st_bg.lock().map(|g| g.phase_name.clone()).unwrap_or_default();
                        if phase == "playing" || phase == "practice" {
                            let inp = game_controls::read_game_action_input();
                            yaw += inp.look_x * 0.08;
                            pitch = (pitch - inp.look_y * 0.06).clamp(-1.3, 1.3);
                            let _ = sock.send(tungstenite::Message::Text(
                                json!({
                                    "type": "input",
                                    "x": inp.move_x,
                                    "z": inp.move_z,
                                    "yaw": yaw,
                                    "pitch": pitch,
                                    "jump": inp.jump,
                                    "crouch": inp.crouch,
                                })
                                .to_string()
                                .into(),
                            ));
                            if inp.action && !prev_action {
                                let _ = sock.send(tungstenite::Message::Text(
                                    json!({ "type": "press", "hand": "both" }).to_string().into(),
                                ));
                                let _ = sock.send(tungstenite::Message::Text(
                                    json!({ "type": "fire", "yaw": yaw, "pitch": pitch }).to_string().into(),
                                ));
                            }
                            prev_action = inp.action;
                        }
                    }
                }

                if let Ok(g) = st_bg.lock() {
                    render_party_snap(&g, w, h, &mut buf);
                }
                update_canvas_rgba(&canvas_key, w, h, buf.clone());

                if last_hud.elapsed() >= Duration::from_millis(120) {
                    last_hud = Instant::now();
                    post_ui_task(move || hud_rev.update(|v| *v = v.wrapping_add(1)));
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_frame_delta_set_del_and_render_draws_entities() {
        let mut st = MadeSceneState {
            my_seat: Some(1),
            ..Default::default()
        };
        let full = json!({
            "n": 0,
            "t": 0.5,
            "base": null,
            "stage": { "water": false, "ground": "grass" },
            "camera": { "half_x": 12.0, "half_z": 8.0, "pitch": 55.0, "x": 0.0, "z": 0.0, "follow": null },
            "hud": {
                "objective": "Score in the rival goal",
                "alert": null,
                "timer": 60.0,
                "scores": [{ "seat": 1, "score": 2.0 }],
                "meter": null
            },
            "set": [
                { "id": "p1", "kind": "player", "x": -3.0, "y": 0.0, "z": 0.0, "yaw": 1.57, "seat": 1 },
                { "id": "ball", "kind": "ball", "x": 0.0, "y": 0.0, "z": 0.0, "r": 0.7, "color": "gold" },
                { "id": "goal_l", "kind": "box", "x": -10.0, "y": 0.0, "z": 0.0, "w": 1.0, "d": 4.0, "h": 2.0, "color": "red" }
            ],
            "del": [],
            "effects": []
        });
        assert!(apply_made_frame(&mut st, &full));
        assert_eq!(st.entities.len(), 3);
        assert_eq!(st.timer_secs, Some(60.0));
        assert_eq!(st.objective.as_deref(), Some("Score in the rival goal"));
        assert_eq!(st.scores, vec![(1, "2".to_string())]);

        // Delta frame updates ball and deletes goal_l
        let delta = json!({
            "n": 1,
            "t": 0.55,
            "base": 0,
            "stage": { "water": false, "ground": "grass" },
            "camera": { "half_x": 12.0, "half_z": 8.0, "pitch": 55.0, "x": 0.0, "z": 0.0, "follow": null },
            "hud": { "objective": null, "alert": "GOAL!", "timer": 59.0, "scores": [{ "seat": 1, "score": 3.0 }], "meter": null },
            "set": [{ "id": "ball", "kind": "ball", "x": 2.0, "y": 0.2, "z": 0.0, "r": 0.7, "color": "gold" }],
            "del": ["goal_l"],
            "effects": []
        });
        assert!(apply_made_frame(&mut st, &delta));
        assert_eq!(st.entities.len(), 2);
        assert!(st.entities.get("goal_l").is_none());
        assert_eq!(st.alert.as_deref(), Some("GOAL!"));

        // Out-of-order base triggers resync
        let bad_delta = json!({ "n": 5, "t": 0.8, "base": 4, "set": [], "del": [] });
        assert!(!apply_made_frame(&mut st, &bad_delta));

        // Render produces real entity pixels (not uniform background)
        let mut buf = vec![0u8; 320 * 180 * 4];
        render_made_scene(&st, 320, 180, &mut buf);
        let gold_pixels = buf
            .chunks_exact(4)
            .filter(|px| px[0] > 200 && px[1] > 160 && px[2] < 80)
            .count();
        assert!(gold_pixels > 20, "expected gold ball rendered, got {gold_pixels} px");
    }
}
