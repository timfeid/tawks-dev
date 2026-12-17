//! Native GPU `Canvas` Arcade Host for all 6 production Tawks Arcade channels:
//! `Skyline`, `Drift`, `Gale`, `Lantern`, `Observatory`, `Foundry`.
//! Powered live by `rspc/arcade_today`, `rspc/arcade_board`, and `rspc/arcade_submit`
//! with exact 1:1 Rust game engines in `arcade_engines.rs`.

use crate::arcade_engines::ArcadeEngine;
use forma_core::{
    clear_scoped_key_handler, create_effect, create_signal, el_canvas, el_col, el_row,
    el_scroll, el_stack, el_text, on_cleanup, post_ui_task, set_scoped_key_handler, spawn_bg,
    update_canvas_rgba, with_ui, Align, Color, Corners, Edges, Justify, NodeId, Overflow, Size,
    StylePatch, StyleRule, StyleSheet,
};
use serde_json::Value;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn next_arcade_canvas_key(_game: &str) -> String {
    // Reuse a single GPU atlas slot across all 6 arcade games (all share the 700x430 stage)
    // so switching games repeatedly never exhausts the ImageAtlas!
    "arcade-3d-stage".to_string()
}

fn game_key_for_channel(channel: &str) -> String {
    channel.trim().to_ascii_lowercase()
}

fn ensure_arcade_styles() {
    if with_ui(|ui| ui.has_rule("arc::pane")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "arc::pane",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: forma_core::resolve_token("tawks.bg"),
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
                    class: "arc::titlebar",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(46.0)),
                        pad: Some(Edges::xy(6.0, 12.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        bg: forma_core::resolve_token("tawks.bg"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::divider",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(1.0)),
                        bg: forma_core::resolve_token("tawks.border"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::scroll",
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
                    class: "arc::body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(0.0, 4.0, 10.0, 4.0)),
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
                    class: "arc::card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(680.0),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        pad: Some(Edges::all(0.0)),
                        gap: Some(8.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::row_center",
                    base: StylePatch {
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        gap: Some(6.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::tools_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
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
                    class: "arc::title",
                    base: StylePatch {
                        font_size: Some(17.0),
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
                    class: "arc::sub",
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
                StyleRule {
                    class: "arc::status",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(228, 228, 231)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::tab",
                    base: StylePatch {
                        pad: Some(Edges::xy(6.0, 14.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(212, 212, 216)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 28)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::tab_on",
                    base: StylePatch {
                        bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                        color: Some(Color::rgb(9, 9, 11)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::btn",
                    base: StylePatch {
                        pad: Some(Edges::xy(5.0, 11.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        border_color: Some(Color::rgba(255, 255, 255, 28)),
                        border_width: Some(1.0),
                        font_size: Some(11.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(244, 244, 245)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 28)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::btn_on",
                    base: StylePatch {
                        bg: Some(Color::rgba(0x39, 0xff, 0x14, 42)),
                        border_color: Some(Color::rgb(0x39, 0xff, 0x14)),
                        color: Some(Color::rgb(0x39, 0xff, 0x14)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::btn_primary",
                    base: StylePatch {
                        pad: Some(Edges::xy(6.0, 16.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                        font_size: Some(12.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(9, 9, 11)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(0x52, 0xff, 0x33)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::canvas_frame",
                    base: StylePatch {
                        radius: Some(Corners::all(12.0)),
                        border_color: Some(Color::rgba(255, 255, 255, 26)),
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
                    class: "arc::stat_pill",
                    base: StylePatch {
                        pad: Some(Edges::xy(5.0, 10.0)),
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgba(255, 255, 255, 10)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(228, 228, 231)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::lb_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(8.0, 12.0)),
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgba(255, 255, 255, 6)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::ico",
                    base: StylePatch {
                        w: Some(Size::Px(16.0)),
                        h: Some(Size::Px(16.0)),
                        color: Some(Color::rgb(0x39, 0xff, 0x14)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        pad: Some(Edges::all(0.0)),
                        gap: Some(0.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        max_w: Some(2400.0),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        pad: Some(Edges::all(0.0)),
                        gap: Some(0.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_frame",
                    base: StylePatch {
                        radius: Some(Corners::new(10.0, 10.0, 0.0, 0.0)),
                        border_width: Some(0.0),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_hud_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        pad: Some(Edges::trbl(12.0, 14.0, 44.0, 14.0)),
                        justify: Some(Justify::Between),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_hud_top",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        justify: Some(Justify::Between),
                        align: Some(Align::Start),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_hud_pill",
                    base: StylePatch {
                        pad: Some(Edges::trbl(7.0, 13.0, 7.0, 13.0)),
                        radius: Some(Corners::all(10.0)),
                        bg: Some(Color::rgba(14, 12, 20, 158)),
                        gap: Some(4.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_hud_title",
                    base: StylePatch {
                        font_size: Some(12.0),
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
                    class: "arc::drift_hud_sub",
                    base: StylePatch {
                        font_size: Some(11.0),
                        font_weight: Some(500),
                        color: Some(Color::rgba(220, 220, 228, 210)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_hud_stat",
                    base: StylePatch {
                        font_size: Some(11.5),
                        font_weight: Some(600),
                        color: Some(Color::rgb(240, 240, 244)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_prompt_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        justify: Some(Justify::Center),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_prompt",
                    base: StylePatch {
                        pad: Some(Edges::xy(9.0, 20.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(14, 12, 20, 175)),
                        font_size: Some(13.0),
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
                    class: "arc::drift_icon_btn",
                    base: StylePatch {
                        pad: Some(Edges::xy(4.0, 7.0)),
                        radius: Some(Corners::all(6.0)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgba(235, 235, 242, 225)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 28)),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_help_card",
                    base: StylePatch {
                        w: Some(Size::Px(320.0)),
                        pad: Some(Edges::all(16.0)),
                        radius: Some(Corners::all(14.0)),
                        bg: Some(Color::rgba(14, 12, 20, 228)),
                        border_color: Some(Color::rgba(255, 255, 255, 36)),
                        border_width: Some(1.0),
                        gap: Some(8.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "arc::drift_hidden",
                    base: StylePatch {
                        w: Some(Size::Px(0.0)),
                        h: Some(Size::Px(0.0)),
                        overflow: Some(Overflow::Clip),
                        opacity: Some(0.0),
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

struct ArcadeRuntime {
    game: String,
    day: String,
    engine: ArcadeEngine,
}

pub struct ArcadePane;

pub struct ArcadePaneProps {
    pub active_channel: forma_core::Signal<String>,
    pub show_userlist: forma_core::Signal<bool>,
}

impl ArcadePane {
    #[allow(dead_code)]
    pub fn mount(props: ArcadePaneProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: ArcadePaneProps) -> NodeId {
        ensure_arcade_styles();

        let pane = el_col();
        let titlebar = el_row();
        let tb_title = el_text(props.active_channel.get());
        let tb_tabs = el_row();
        let tab_play = el_row();
        let tab_play_txt = el_text("Play");
        let tab_board = el_row();
        let tab_board_txt = el_text("Leaderboard");
        let scroll = el_scroll();
        let body = el_col();

        let view_sig = create_signal("play".to_string());
        let rev_sig = create_signal(0u64);
        let submit_msg_sig = create_signal(String::new());

        let initial_game = game_key_for_channel(&props.active_channel.get());
        let is_initial_drift = initial_game == "drift";
        let (vw, vh) = forma_core::viewport_size();
        let cw = if forma_core::is_mobile_viewport() {
            (vw - 12.0).clamp(320.0, 640.0).round() as u32
        } else if is_initial_drift {
            // Full-bleed edge-to-edge center column (644px at 720p, 1924px at 1440p!) matching tawks.app!
            (vw - 636.0).clamp(480.0, 1960.0).round() as u32
        } else {
            (vw - 636.0).clamp(620.0, 960.0).round() as u32
        };
        let ch = if is_initial_drift {
            if forma_core::is_mobile_viewport() {
                (vh - 110.0).clamp(440.0, 760.0).round() as u32
            } else {
                // Full-bleed Drift canyon filling the entire stage below Play/Leaderboard header (666px at 720p, 1386px at 1440p!)
                (vh - 54.0).clamp(520.0, 1400.0).round() as u32
            }
        } else if forma_core::is_mobile_viewport() {
            (vh - 230.0).clamp(340.0, 540.0).round() as u32
        } else {
            (vh - 185.0).clamp(460.0, 720.0).round() as u32
        };
        let canvas_key = next_arcade_canvas_key(&initial_game);

        let rt = Arc::new(Mutex::new(ArcadeRuntime {
            game: initial_game.clone(),
            day: String::new(),
            engine: ArcadeEngine::Empty("Loading today's live puzzle from tawks.app...".into()),
        }));

        let card = el_col();
        let head_row = el_row();
        let day_lbl = el_text("Daily Arcade");
        let par_lbl = el_text("Live Production Puzzle");
        let canvas_frame = el_col();
        let canvas_stack = el_stack();
        let canvas_node = el_canvas(canvas_key.clone(), cw, ch);
        // Native frosted glass Drift HUD overlaid cleanly atop the Bevy GPU canvas
        let drift_hud_wrap = el_col();
        let drift_hud_top = el_row();
        let drift_hud_left = el_col();
        let drift_hud_row1 = el_row();
        let drift_hud_day = el_text("Monday");
        let drift_hud_sub = el_text("Gentle, Last light");
        let drift_hud_row2 = el_row();
        let drift_hud_stats = el_text("0:00   ○ 0 / 8   0 km/h");
        let drift_hud_right = el_row();
        let drift_btn_help = el_row();
        let drift_btn_help_lbl = el_text("?");
        let drift_btn_pause = el_row();
        let drift_btn_pause_lbl = el_text("||");
        let drift_btn_mute = el_row();
        let drift_btn_mute_lbl = el_text("🔊");
        let drift_btn_full = el_row();
        let drift_btn_full_lbl = el_text("⛶");
        let drift_help_wrap = el_row();
        let drift_help_card = el_col();
        let drift_help_title = el_text("How to Fly Drift");
        let drift_help_body = el_text("Hold mouse or Space to climb · Release to dive · Fly through golden rings · Press R to reset");
        let drift_help_close = el_row();
        let drift_help_close_lbl = el_text("Got it");
        let drift_help_open = create_signal(false);
        let drift_muted = create_signal(false);
        let drift_prompt_wrap = el_row();
        let drift_prompt_pill = el_text("Hold to climb, let go to dive");
        let tools_row = el_row();
        let footer_row = el_row();
        let status_node = el_text("Loading...");
        let submit_btn = el_row();
        let submit_txt = el_text("Submit Play");
        let board_col = el_col();

        // Real-time 30fps loop controller (active when Drift/Gale/Foundry sim runs)
        let alive = Arc::new(AtomicBool::new(true));
        let rt_running_flag = Arc::new(AtomicBool::new(false));
        {
            let alive_cleanup = alive.clone();
            on_cleanup(move || alive_cleanup.store(false, Ordering::Relaxed));
        }

        // Helper to refresh canvas + status + toolbar
        let rt_for_refresh = rt.clone();
        let ck_for_refresh = canvas_key.clone();
        let rt_flag_refresh = rt_running_flag.clone();
        let sync_realtime_loop = {
            let alive_loop = alive.clone();
            let rt_loop = rt.clone();
            let ck_loop = canvas_key.clone();
            let rt_flag = rt_running_flag.clone();
            Rc::new(move || {
                let needs = rt_loop.lock().unwrap().engine.is_realtime_running();
                if !needs || rt_flag.swap(true, Ordering::SeqCst) {
                    return;
                }
                let alive_bg = alive_loop.clone();
                let flag_bg = rt_flag.clone();
                let rt_ui = rt_loop.clone();
                let ck_ui = ck_loop.clone();
                let rev_ui = rev_sig;
                spawn_bg(move || {
                    while alive_bg.load(Ordering::Relaxed) && flag_bg.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(33));
                        if !alive_bg.load(Ordering::Relaxed) {
                            break;
                        }
                        let rt_step = rt_ui.clone();
                        let ck_step = ck_ui.clone();
                        let flag_step = flag_bg.clone();
                        post_ui_task(move || {
                            let (changed, still, rgba_opt, st_opt, hud_opt) = {
                                let mut guard = rt_step.lock().unwrap();
                                let chg = guard.engine.tick_frame();
                                let stl = guard.engine.is_realtime_running();
                                let day_s = guard.day.clone();
                                if chg {
                                    (
                                        true,
                                        stl,
                                        Some(guard.engine.render(cw, ch)),
                                        Some(guard.engine.status_line()),
                                        guard.engine.drift_hud(&day_s),
                                    )
                                } else {
                                    (false, stl, None, None, None)
                                }
                            };
                            if changed {
                                if let Some(rgba) = rgba_opt {
                                    update_canvas_rgba(ck_step.clone(), cw, ch, rgba);
                                }
                                if let Some(st) = st_opt {
                                    with_ui(|ui| ui.set_text(status_node, st));
                                }
                                if let Some(hud) = hud_opt {
                                    with_ui(|ui| {
                                        ui.set_text(
                                            drift_hud_stats,
                                            format!("{}   ○ {}   {}", hud.timer, hud.rings, hud.speed),
                                        );
                                        ui.toggle_class(drift_prompt_wrap, "arc::drift_hidden", !hud.is_idle);
                                    });
                                }
                            }
                            if !still {
                                flag_step.store(false, Ordering::SeqCst);
                                rev_ui.update(|r| *r += 1);
                            }
                        });
                    }
                    flag_bg.store(false, Ordering::SeqCst);
                });
            })
        };

        let rt_ptr = rt.clone();
        let ck_ptr = canvas_key.clone();
        let sync_ptr = sync_realtime_loop.clone();

        let rt_submit = rt.clone();
        with_ui(|ui| {
            ui.add_class(pane, "arc::pane");
            ui.add_class(titlebar, "arc::titlebar");
            ui.add_class(tb_tabs, "arc::row_center");
            ui.add_class(tab_play, "arc::tab");
            ui.add_class(tab_board, "arc::tab");
            ui.add_class(scroll, "arc::scroll");
            ui.add_class(body, "arc::body");
            ui.add_class(card, "arc::card");
            ui.add_class(head_row, "arc::row");
            ui.add_class(day_lbl, "arc::stat_pill");
            ui.add_class(par_lbl, "arc::sub");
            ui.add_class(canvas_frame, "arc::canvas_frame");
            ui.add_class(drift_hud_wrap, "arc::drift_hud_wrap");
            ui.add_class(drift_hud_top, "arc::drift_hud_top");
            ui.add_class(drift_hud_left, "arc::drift_hud_pill");
            ui.add_class(drift_hud_row1, "arc::row_center");
            ui.add_class(drift_hud_day, "arc::drift_hud_title");
            ui.add_class(drift_hud_sub, "arc::drift_hud_sub");
            ui.add_class(drift_hud_row2, "arc::row_center");
            ui.add_class(drift_hud_stats, "arc::drift_hud_stat");
            ui.add_class(drift_hud_right, "arc::drift_hud_pill");
            ui.add_class(drift_btn_help, "arc::drift_icon_btn");
            ui.add_class(drift_btn_pause, "arc::drift_icon_btn");
            ui.add_class(drift_btn_mute, "arc::drift_icon_btn");
            ui.add_class(drift_btn_full, "arc::drift_icon_btn");
            ui.add_class(drift_help_wrap, "arc::drift_prompt_wrap");
            ui.add_class(drift_help_wrap, "arc::drift_hidden");
            ui.add_class(drift_help_card, "arc::drift_help_card");
            ui.add_class(drift_help_title, "arc::title");
            ui.add_class(drift_help_body, "arc::sub");
            ui.add_class(drift_help_close, "arc::btn_primary");
            ui.add_class(drift_prompt_wrap, "arc::drift_prompt_wrap");
            ui.add_class(drift_prompt_pill, "arc::drift_prompt");
            ui.add_class(tools_row, "arc::tools_wrap");
            ui.add_class(footer_row, "arc::row");
            ui.add_class(status_node, "arc::status");
            ui.add_class(submit_btn, "arc::btn_primary");
            ui.add_class(board_col, "arc::card");
            if is_initial_drift {
                ui.add_class(body, "arc::drift_body");
                ui.add_class(card, "arc::drift_card");
                ui.add_class(canvas_frame, "arc::drift_frame");
            } else {
                ui.add_class(drift_hud_wrap, "arc::drift_hidden");
            }

            ui.set_on_press(tab_play, move || view_sig.set("play".into()));
            ui.set_on_press(tab_board, move || view_sig.set("board".into()));

            // Direct GPU Canvas pointer-drag & click handler!
            ui.set_on_pointer(canvas_node, move |kind, x, y| {
                let (changed, needs_tools_rebuild) = {
                    let mut guard = rt_ptr.lock().unwrap();
                    let chg = guard.engine.on_pointer(kind, x, y, cw, ch);
                    if chg {
                        let rgba = guard.engine.render(cw, ch);
                        update_canvas_rgba(ck_ptr.clone(), cw, ch, rgba);
                    }
                    let rebuild = chg && kind != forma_core::PointerEventKind::Move;
                    (chg, rebuild)
                };
                if changed {
                    submit_msg_sig.set(String::new());
                    let st = rt_ptr.lock().unwrap().engine.status_line();
                    with_ui(|ui| ui.set_text(status_node, st));
                    if needs_tools_rebuild {
                        rev_sig.update(|r| *r += 1);
                    }
                    sync_ptr();
                }
            });

            // Real server-verified `arcade_submit`!
            let active_ch_for_submit = props.active_channel;
            ui.set_on_press(submit_btn, move || {
                let (game, day, play_opt, solved) = {
                    let guard = rt_submit.lock().unwrap();
                    (
                        guard.game.clone(),
                        guard.day.clone(),
                        guard.engine.build_play_json(),
                        guard.engine.is_solved(),
                    )
                };
                if day.is_empty() {
                    return;
                }
                let Some(play_json) = play_opt else {
                    submit_msg_sig.set(if solved {
                        "Ready to submit!".into()
                    } else {
                        format!("Complete today's {game} puzzle first before submitting to the leaderboard.")
                    });
                    return;
                };
                if crate::stack::is_guest_session() {
                    let msg = "Sign in to save Arcade scores to the global leaderboard.".to_string();
                    crate::tawks_runtime::toast_info(&msg);
                    submit_msg_sig.set(msg);
                    return;
                }
                submit_msg_sig.set(format!("Submitting verified {game} play to tawks.app..."));
                let gkey_b = game.clone();
                let ch_b = active_ch_for_submit.get_untracked();
                spawn_bg(move || {
                    let res = crate::stack::submit_arcade_play_result(&game, &day, play_json);
                    let (ok, msg) = match res {
                        Ok(val) => {
                            let score = val
                                .pointer("/entry/score")
                                .or_else(|| val.pointer("/verdict/score"))
                                .or_else(|| val.get("score"))
                                .and_then(|v| v.as_i64())
                                .unwrap_or(0);
                            let streak = val.get("streak").and_then(|v| v.as_i64()).unwrap_or(0);
                            let text = if streak > 1 {
                                format!("Verified & submitted! Score: {score} pts · {streak}-day streak")
                            } else {
                                format!("Verified & submitted! Score: {score} pts")
                            };
                            (true, text)
                        }
                        Err(err) => (false, err),
                    };
                    let refreshed_board = if ok {
                        crate::stack::fetch_arcade_board(&gkey_b)
                    } else {
                        None
                    };
                    post_ui_task(move || {
                        if ok {
                            crate::tawks_runtime::toast_success(&msg);
                            if let Some(board) = refreshed_board {
                                let players = board.get("players").and_then(|v| v.as_u64()).unwrap_or(0);
                                let top = board.get("top").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                                let bh = el_text(format!("Today's {} Leaderboard ({players} players)", ch_b));
                                let lb_rows: Vec<(NodeId, NodeId, NodeId)> = top
                                    .iter()
                                    .take(10)
                                    .enumerate()
                                    .map(|(i, entry)| {
                                        let row = el_row();
                                        let name = entry
                                            .pointer("/user/display_name")
                                            .or_else(|| entry.pointer("/user/username"))
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("Player");
                                        let score = entry.get("score").and_then(|v| v.as_i64()).unwrap_or(0);
                                        (row, el_text(format!("#{}  {name}", i + 1)), el_text(format!("{score} pts")))
                                    })
                                    .collect();
                                with_ui(|ui| {
                                    ui.clear_children(board_col);
                                    ui.add_class(bh, "arc::title");
                                    ui.append_child(board_col, bh);
                                    for (row, l, r) in lb_rows {
                                        ui.add_class(row, "arc::lb_row");
                                        ui.add_class(l, "arc::stat_pill");
                                        ui.add_class(r, "arc::sub");
                                        ui.append_child(row, l);
                                        ui.append_child(row, r);
                                        ui.append_child(board_col, row);
                                    }
                                });
                            }
                        } else {
                            crate::tawks_runtime::toast_error(&msg);
                        }
                        submit_msg_sig.set(msg);
                    });
                });
            });

            ui.append_child(tab_play, tab_play_txt);
            ui.append_child(tab_board, tab_board_txt);
            ui.append_child(tb_tabs, tab_play);
            ui.append_child(tb_tabs, tab_board);
            ui.append_child(titlebar, tb_tabs);
            ui.append_child(pane, titlebar);

            // Interactive Drift HUD buttons (? Help, || Pause/Play, 🔊 Mute, ⛶ Expand stage)
            ui.set_on_press(drift_btn_help, move || drift_help_open.update(|v| *v = !*v));
            ui.set_on_press(drift_help_close, move || drift_help_open.set(false));
            {
                let rt_pause = rt.clone();
                let ck_pause = canvas_key.clone();
                let sync_pause = sync_realtime_loop.clone();
                ui.set_on_press(drift_btn_pause, move || {
                    let changed = {
                        let mut guard = rt_pause.lock().unwrap();
                        let chg = guard.engine.on_tool("toggle_run");
                        if chg {
                            let rgba = guard.engine.render(cw, ch);
                            update_canvas_rgba(ck_pause.clone(), cw, ch, rgba);
                        }
                        chg
                    };
                    if changed {
                        rev_sig.update(|r| *r += 1);
                        sync_pause();
                    }
                });
            }
            ui.set_on_press(drift_btn_mute, move || {
                drift_muted.update(|m| *m = !*m);
                let muted = drift_muted.get();
                with_ui(|ui| {
                    ui.set_text(drift_btn_mute_lbl, if muted { "🔇" } else { "🔊" }.to_string());
                });
            });
            {
                let show_ul = props.show_userlist;
                ui.set_on_press(drift_btn_full, move || {
                    show_ul.update(|v| *v = !*v);
                });
            }

            ui.append_child(drift_hud_row1, drift_hud_day);
            ui.append_child(drift_hud_row1, drift_hud_sub);
            ui.append_child(drift_hud_row2, drift_hud_stats);
            ui.append_child(drift_hud_left, drift_hud_row1);
            ui.append_child(drift_hud_left, drift_hud_row2);
            ui.append_child(drift_btn_help, drift_btn_help_lbl);
            ui.append_child(drift_btn_pause, drift_btn_pause_lbl);
            ui.append_child(drift_btn_mute, drift_btn_mute_lbl);
            ui.append_child(drift_btn_full, drift_btn_full_lbl);
            ui.append_child(drift_hud_right, drift_btn_help);
            ui.append_child(drift_hud_right, drift_btn_pause);
            ui.append_child(drift_hud_right, drift_btn_mute);
            ui.append_child(drift_hud_right, drift_btn_full);
            ui.append_child(drift_hud_top, drift_hud_left);
            ui.append_child(drift_hud_top, drift_hud_right);
            ui.append_child(drift_help_close, drift_help_close_lbl);
            ui.append_child(drift_help_card, drift_help_title);
            ui.append_child(drift_help_card, drift_help_body);
            ui.append_child(drift_help_card, drift_help_close);
            ui.append_child(drift_help_wrap, drift_help_card);
            ui.append_child(drift_prompt_wrap, drift_prompt_pill);
            ui.append_child(drift_hud_wrap, drift_hud_top);
            ui.append_child(drift_hud_wrap, drift_help_wrap);
            ui.append_child(drift_hud_wrap, drift_prompt_wrap);
            ui.append_child(canvas_stack, canvas_node);
            ui.append_child(canvas_stack, drift_hud_wrap);
            ui.append_child(canvas_frame, canvas_stack);
            ui.append_child(card, canvas_frame);
            ui.append_child(card, tools_row);
            ui.append_child(submit_btn, submit_txt);
            ui.append_child(footer_row, status_node);
            ui.append_child(footer_row, submit_btn);
            ui.append_child(card, footer_row);
            ui.append_child(body, card);
            ui.append_child(scroll, body);
            ui.append_child(pane, scroll);
            ui.append_child(parent, pane);
        });
        let _ = (head_row, day_lbl, par_lbl);

        let _ = props.show_userlist;

        // Keyboard controls routed straight to active ArcadeEngine
        let rt_key = rt.clone();
        let ck_key = canvas_key.clone();
        let sync_key = sync_realtime_loop.clone();
        set_scoped_key_handler(move |k| {
            let changed = {
                let mut guard = rt_key.lock().unwrap();
                let chg = guard.engine.on_key(k);
                if chg {
                    let rgba = guard.engine.render(cw, ch);
                    update_canvas_rgba(ck_key.clone(), cw, ch, rgba);
                }
                chg
            };
            if changed {
                submit_msg_sig.set(String::new());
                rev_sig.update(|r| *r += 1);
                sync_key();
                return true;
            }
            false
        });
        on_cleanup(clear_scoped_key_handler);

        // Load live puzzle & leaderboard whenever active_channel changes
        let rt_load = rt.clone();
        let ck_load = canvas_key.clone();
        let active_ch_sig = props.active_channel;
        create_effect(move || {
            let ch_name = active_ch_sig.get();
            let gkey = game_key_for_channel(&ch_name);
            rt_flag_refresh.store(false, Ordering::SeqCst);
            with_ui(|ui| ui.set_text(tb_title, ch_name.clone()));

            let today = crate::stack::fetch_arcade_today(&gkey).unwrap_or(Value::Null);
            let board = crate::stack::fetch_arcade_board(&gkey).unwrap_or(Value::Null);
            let day = today
                .get("day")
                .and_then(|v| v.as_str())
                .unwrap_or("2026-11-23")
                .to_string();
            let puzzle = today.get("puzzle").cloned().unwrap_or(Value::Null);
            let par_moves = puzzle
                .get("par_moves")
                .or_else(|| puzzle.get("par_cost"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let par_ms = puzzle.get("par_ms").and_then(|v| v.as_i64()).unwrap_or(0);
            let level = puzzle.get("level").and_then(|v| v.as_i64()).unwrap_or(1);

            let engine = ArcadeEngine::from_puzzle(&gkey, &puzzle, &day);
            let rgba = engine.render(cw, ch);
            update_canvas_rgba(ck_load.clone(), cw, ch, rgba);

            *rt_load.lock().unwrap() = ArcadeRuntime {
                game: gkey.clone(),
                day: day.clone(),
                engine,
            };

            let players = board.get("players").and_then(|v| v.as_u64()).unwrap_or(0);
            let top = board
                .get("top")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            let bh = el_text(format!("Today's {} Leaderboard ({players} players)", ch_name));
            let empty_msg = if top.is_empty() {
                Some(el_text("No scores recorded yet today — be the first!"))
            } else {
                None
            };
            let lb_rows: Vec<(NodeId, NodeId, NodeId)> = top
                .iter()
                .take(10)
                .enumerate()
                .map(|(i, entry)| {
                    let row = el_row();
                    let name = entry
                        .pointer("/user/display_name")
                        .or_else(|| entry.pointer("/user/username"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Player");
                    let score = entry.get("score").and_then(|v| v.as_i64()).unwrap_or(0);
                    let l = el_text(format!("#{}  {name}", i + 1));
                    let r = el_text(format!("{score} pts"));
                    (row, l, r)
                })
                .collect();

            let par_text = if par_ms > 0 {
                format!("Par {:.1}s · {players} players today", par_ms as f64 / 1000.0)
            } else if par_moves > 0 {
                format!("Par {par_moves} · {players} players today")
            } else {
                format!("{players} players today")
            };

            with_ui(|ui| {
                ui.set_text(day_lbl, format!("{} · {} · Lvl {}", ch_name, day, level));
                ui.set_text(par_lbl, par_text);
                ui.clear_children(board_col);
                ui.add_class(bh, "arc::title");
                ui.append_child(board_col, bh);
                if let Some(em) = empty_msg {
                    ui.add_class(em, "arc::sub");
                    ui.append_child(board_col, em);
                } else {
                    for (row, l, r) in lb_rows {
                        ui.add_class(row, "arc::lb_row");
                        ui.add_class(l, "arc::stat_pill");
                        ui.add_class(r, "arc::sub");
                        ui.append_child(row, l);
                        ui.append_child(row, r);
                        ui.append_child(board_col, row);
                    }
                }
            });

            submit_msg_sig.set(String::new());
            rev_sig.update(|r| *r += 1);
        });

        // Rebuild dynamic tool buttons + status line whenever rev_sig or submit_msg_sig updates
        let sync_tool = sync_realtime_loop.clone();
        create_effect(move || {
            let _ = rev_sig.get();
            let smsg = submit_msg_sig.get();
            let (tools, status, hud_opt) = {
                let guard = rt_for_refresh.lock().unwrap();
                let st = if smsg.is_empty() {
                    guard.engine.status_line()
                } else {
                    smsg
                };
                let hud = guard.engine.drift_hud(&guard.day);
                (guard.engine.tools(), st, hud)
            };

            if let Some(hud) = hud_opt {
                with_ui(|ui| {
                    ui.toggle_class(drift_hud_wrap, "arc::drift_hidden", false);
                    ui.toggle_class(body, "arc::drift_body", true);
                    ui.toggle_class(card, "arc::drift_card", true);
                    ui.toggle_class(canvas_frame, "arc::drift_frame", true);
                    ui.toggle_class(tools_row, "arc::drift_hidden", true);
                    ui.toggle_class(footer_row, "arc::drift_hidden", !hud.is_finished);
                    ui.set_text(drift_hud_day, hud.day_name);
                    ui.set_text(drift_hud_sub, hud.subtitle);
                    ui.set_text(
                        drift_hud_stats,
                        format!("{}   ○ {}   {}", hud.timer, hud.rings, hud.speed),
                    );
                    ui.set_text(drift_btn_pause_lbl, if hud.is_idle { "▶" } else { "||" }.to_string());
                    ui.toggle_class(drift_prompt_wrap, "arc::drift_hidden", !hud.is_idle);
                });
            } else {
                with_ui(|ui| {
                    ui.toggle_class(drift_hud_wrap, "arc::drift_hidden", true);
                    ui.toggle_class(body, "arc::drift_body", false);
                    ui.toggle_class(card, "arc::drift_card", false);
                    ui.toggle_class(canvas_frame, "arc::drift_frame", false);
                    ui.toggle_class(tools_row, "arc::drift_hidden", false);
                    ui.toggle_class(footer_row, "arc::drift_hidden", false);
                });
            }

            // Allocate tool button nodes OUTSIDE `with_ui`!
            let btn_nodes: Vec<(NodeId, NodeId, String, bool)> = tools
                .into_iter()
                .map(|t| (el_row(), el_text(t.label), t.id, t.active))
                .collect();

            let rt_btn_base = rt_for_refresh.clone();
            let ck_btn_base = ck_for_refresh.clone();
            let sync_btn_base = sync_tool.clone();

            with_ui(|ui| {
                ui.set_text(status_node, status);
                ui.clear_children(tools_row);
                for (btn, lbl, tid, active) in btn_nodes {
                    ui.add_class(btn, "arc::btn");
                    if active {
                        ui.add_class(btn, "arc::btn_on");
                    }
                    let rt_c = rt_btn_base.clone();
                    let ck_c = ck_btn_base.clone();
                    let sync_c = sync_btn_base.clone();
                    ui.set_on_press(btn, move || {
                        let changed = {
                            let mut guard = rt_c.lock().unwrap();
                            let chg = guard.engine.on_tool(&tid);
                            if chg {
                                let rgba = guard.engine.render(cw, ch);
                                update_canvas_rgba(ck_c.clone(), cw, ch, rgba);
                            }
                            chg
                        };
                        if changed {
                            submit_msg_sig.set(String::new());
                            rev_sig.update(|r| *r += 1);
                            sync_c();
                        }
                    });
                    ui.append_child(btn, lbl);
                    ui.append_child(tools_row, btn);
                }
            });
        });

        // Toggle Drift help overlay visibility
        create_effect(move || {
            let open = drift_help_open.get();
            with_ui(|ui| ui.toggle_class(drift_help_wrap, "arc::drift_hidden", !open));
        });

        // Tab highlight + active section toggle (`Play` shows game + board; `Today's Board` focuses leaderboard)
        // Detach without destroying `card`/`board_col` subtrees!
        create_effect(move || {
            let v = view_sig.get();
            with_ui(|ui| {
                ui.toggle_class(tab_play, "arc::tab_on", v == "play");
                ui.toggle_class(tab_board, "arc::tab_on", v == "board");
                if let Some(b) = ui.nodes.get_mut(body) {
                    b.children.clear();
                }
                if let Some(c) = ui.nodes.get_mut(card) {
                    c.parent = None;
                }
                if let Some(bc) = ui.nodes.get_mut(board_col) {
                    bc.parent = None;
                }
                if v == "play" {
                    ui.append_child(body, card);
                } else {
                    ui.append_child(body, board_col);
                }
            });
        });

        pane
    }
}
