//! Native interactive GPU `Canvas` Charts & 1:1 production-parity Tawks Game Boards:
//!   - `Chart` (Bar / Line / Area)
//!   - `DotsBoard` (pointer-drag GPU Canvas + glowing polyline + closed-loop clear + `"r,c;r,c"`)
//!   - `WordWheel` (crossword grid + circular pointer-drag letter wheel + keyboard typing + lowercase `word`)
//!   - `SnakeRun` (pointer-drag & keyboard Snake-vs-Block SplitMix64 sim + RLE `inputs`)
//!   - `RailyardBoard` (pointer-drag curved/straight steel rails + live animated `sim.ts` train engine + `save`/`run`)

use crate::eval::{interpolate_scope, value_to_display_string, EvalScope};
use crate::renderer::WorkflowActionHandler;
use crate::schema::{ChartConfig, ChartType, ChartYFormat};
use forma_core::{
    clear_scoped_key_handler, create_effect, create_signal, el_canvas, el_col, el_icon, el_row,
    el_stack, el_text, on_cleanup, set_scoped_key_handler, spawn_bg, update_canvas_rgba, with_ui,
    Color, Corners, Edges, NodeId, Overflow, PointerEventKind, Size, StylePatch, StyleRule,
    StyleSheet,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static CANVAS_SEQ: AtomicU64 = AtomicU64::new(1);

fn stable_canvas_key(prefix: &str) -> String {
    format!("wf-canvas-{prefix}")
}

fn next_canvas_key(prefix: &str) -> String {
    let n = CANVAS_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("wf-canvas-{prefix}-{n}")
}

fn parse_hex_rgba(hex: &str) -> [u8; 4] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return [r, g, b, 255];
        }
    }
    [0x88, 0x88, 0x88, 255]
}

fn ensure_game_styles() {
    if with_ui(|ui| ui.has_rule("wfg::card")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "wfg::game_col",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(10.0),
                        align: Some(forma_core::Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        bg: Some(Color::rgba(255, 255, 255, 6)),
                        border_color: Some(Color::rgba(255, 255, 255, 22)),
                        border_width: Some(1.0),
                        radius: Some(Corners::all(16.0)),
                        pad: Some(Edges::all(14.0)),
                        gap: Some(10.0),
                        align: Some(forma_core::Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Between),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::row_center",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        gap: Some(6.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::title",
                    base: StylePatch {
                        font_size: Some(16.0),
                        font_weight: Some(800),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::word_pill",
                    base: StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 0)),
                        radius: Some(Corners::all(8.0)),
                        pad: Some(Edges::xy(5.0, 14.0)),
                        font_size: Some(18.0),
                        font_weight: Some(900),
                        tracking: Some(1.6),
                        color: Some(Color::rgb(255, 255, 255)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![forma_core::VariantBlock {
                        name: "shown",
                        patch: StylePatch {
                            bg: Some(Color::rgba(255, 255, 255, 24)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "wfg::meta",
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
                    class: "wfg::btn",
                    base: StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 16)),
                        border_color: Some(Color::rgba(255, 255, 255, 32)),
                        border_width: Some(1.0),
                        radius: Some(Corners::all(999.0)),
                        pad: Some(Edges::xy(6.0, 14.0)),
                        font_size: Some(12.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(244, 244, 245)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        gap: Some(6.0),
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
                    class: "wfg::btn_primary",
                    base: StylePatch {
                        bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                        radius: Some(Corners::all(999.0)),
                        pad: Some(Edges::xy(8.0, 20.0)),
                        font_size: Some(16.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(20, 20, 20)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        gap: Some(6.0),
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
                    class: "wfg::wheel_stack",
                    base: StylePatch {
                        w: Some(Size::Px(260.0)),
                        h: Some(Size::Px(260.0)),
                        align: Some(forma_core::Align::Start),
                        justify: Some(forma_core::Justify::Start),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![forma_core::VariantBlock {
                        name: "mobile",
                        patch: StylePatch {
                            w: Some(Size::Px(240.0)),
                            h: Some(Size::Px(240.0)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "wfg::wheel_center",
                    base: StylePatch {
                        w: Some(Size::Px(260.0)),
                        h: Some(Size::Px(260.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![forma_core::VariantBlock {
                        name: "mobile",
                        patch: StylePatch {
                            w: Some(Size::Px(240.0)),
                            h: Some(Size::Px(240.0)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "wfg::wheel_letter_box",
                    base: StylePatch {
                        w: Some(Size::Px(56.0)),
                        h: Some(Size::Px(56.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::wheel_letter_txt",
                    base: StylePatch {
                        font_size: Some(26.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![forma_core::VariantBlock {
                        name: "on",
                        patch: StylePatch {
                            color: Some(Color::rgb(9, 9, 11)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "wfg::snake_stack",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(420.0),
                        radius: Some(Corners::all(16.0)),
                        overflow: Some(Overflow::Clip),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Start),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::snake_overlay",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgba(0, 0, 0, 148)),
                        radius: Some(Corners::all(16.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        gap: Some(10.0),
                        pad: Some(Edges::all(20.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::snake_hud",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(12.0, 16.0, 0.0, 16.0)),
                        justify: Some(forma_core::Justify::Between),
                        align: Some(forma_core::Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::snake_score",
                    base: StylePatch {
                        font_size: Some(15.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::snake_big_score",
                    base: StylePatch {
                        font_size: Some(38.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_go_btn",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(44.0)),
                        bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                        radius: Some(Corners::all(10.0)),
                        pad: Some(Edges::xy(0.0, 16.0)),
                        font_size: Some(15.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(9, 9, 11)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        gap: Some(6.0),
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
                    class: "wfg::ry_clear_btn",
                    base: StylePatch {
                        h: Some(Size::Px(42.0)),
                        bg: Some(Color::rgba(255, 255, 255, 8)),
                        border_color: Some(Color::rgba(255, 255, 255, 38)),
                        border_width: Some(1.0),
                        radius: Some(Corners::all(10.0)),
                        pad: Some(Edges::xy(0.0, 16.0)),
                        font_size: Some(14.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(212, 212, 216)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 20)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_foot",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(420.0),
                        gap: Some(8.0),
                        align: Some(forma_core::Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_ok",
                    base: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(110, 231, 183)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_legend_box",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(forma_core::Align::Center),
                        gap: Some(4.0),
                        pad: Some(Edges::trbl(4.0, 0.0, 6.0, 0.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_legend_txt",
                    base: StylePatch {
                        font_size: Some(11.35),
                        line_height: Some(16.0),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_legend_keys",
                    base: StylePatch {
                        h: Some(Size::Px(24.0)),
                        pad: Some(Edges::trbl(0.0, 0.0, 0.0, 0.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_dot_start",
                    base: StylePatch {
                        w: Some(Size::Px(8.0)),
                        h: Some(Size::Px(8.0)),
                        radius: Some(Corners::all(2.0)),
                        bg: Some(Color::rgb(204, 121, 167)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_dot_stn",
                    base: StylePatch {
                        w: Some(Size::Px(8.0)),
                        h: Some(Size::Px(8.0)),
                        radius: Some(Corners::all(4.0)),
                        bg: Some(Color::rgb(204, 121, 167)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::ry_err",
                    base: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(700),
                        color: Some(Color::rgb(253, 164, 175)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::word_pill_idle",
                    base: StylePatch {
                        h: Some(Size::Px(34.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![forma_core::VariantBlock {
                        name: "mobile",
                        patch: StylePatch {
                            h: Some(Size::Px(25.0)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "wfg::shuffle_hub",
                    base: StylePatch {
                        w: Some(Size::Px(42.0)),
                        h: Some(Size::Px(42.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(255, 255, 255, 12)),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        border_width: Some(1.0),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        color: Some(Color::rgb(212, 212, 216)),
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
                    class: "wfg::cw_grid",
                    base: StylePatch {
                        gap: Some(4.0),
                        align: Some(forma_core::Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::cw_row",
                    base: StylePatch {
                        gap: Some(4.0),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::cw_empty",
                    base: StylePatch {
                        w: Some(Size::Px(31.0)),
                        h: Some(Size::Px(31.0)),
                        bg: Some(Color::rgba(255, 255, 255, 25)),
                        radius: Some(Corners::all(6.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        font_size: Some(15.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::cw_found",
                    base: StylePatch {
                        w: Some(Size::Px(31.0)),
                        h: Some(Size::Px(31.0)),
                        bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                        radius: Some(Corners::all(6.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        font_size: Some(15.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(9, 9, 11)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::cw_hint",
                    base: StylePatch {
                        w: Some(Size::Px(31.0)),
                        h: Some(Size::Px(31.0)),
                        bg: Some(Color::rgb(0xfb, 0xbf, 0x24)),
                        radius: Some(Corners::all(6.0)),
                        align: Some(forma_core::Align::Center),
                        justify: Some(forma_core::Justify::Center),
                        font_size: Some(15.0),
                        font_weight: Some(900),
                        color: Some(Color::rgb(9, 9, 11)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::cw_blank",
                    base: StylePatch {
                        w: Some(Size::Px(31.0)),
                        h: Some(Size::Px(31.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wfg::canvas_box",
                    base: StylePatch {
                        radius: Some(Corners::all(12.0)),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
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
                    class: "wfg::canvas_plain",
                    base: StylePatch {
                        radius: Some(Corners::all(12.0)),
                        overflow: Some(Overflow::Clip),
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

// ── Software RGBA8 Drawing + Crisp 5x7 Alphanumeric Bitmap Renderer ──

struct CanvasBuf {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl CanvasBuf {
    fn new(w: u32, h: u32, bg: [u8; 4]) -> Self {
        let mut px = vec![0u8; (w * h * 4) as usize];
        for c in px.chunks_exact_mut(4) {
            c.copy_from_slice(&bg);
        }
        Self { w, h, px }
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, col: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || col[3] == 0 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        let sa = col[3] as f32 / 255.0;
        let da = self.px[idx + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 0.0001 {
            return;
        }
        let inv = 1.0 - sa;
        self.px[idx] = ((col[0] as f32 * sa + self.px[idx] as f32 * da * inv) / out_a).clamp(0.0, 255.0) as u8;
        self.px[idx + 1] = ((col[1] as f32 * sa + self.px[idx + 1] as f32 * da * inv) / out_a).clamp(0.0, 255.0) as u8;
        self.px[idx + 2] = ((col[2] as f32 * sa + self.px[idx + 2] as f32 * da * inv) / out_a).clamp(0.0, 255.0) as u8;
        self.px[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
    }

    fn fill_rect(&mut self, x: i32, y: i32, rw: i32, rh: i32, col: [u8; 4]) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + rw).min(self.w as i32);
        let y1 = (y + rh).min(self.h as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_px(px, py, col);
            }
        }
    }

    fn fill_rounded_rect(&mut self, x: i32, y: i32, rw: i32, rh: i32, rad: i32, col: [u8; 4]) {
        let r = rad.min(rw / 2).min(rh / 2);
        for dy in 0..rh {
            for dx in 0..rw {
                let mut inside = true;
                if dx < r && dy < r {
                    let cx = r - dx;
                    let cy = r - dy;
                    inside = cx * cx + cy * cy <= r * r;
                } else if dx >= rw - r && dy < r {
                    let cx = dx - (rw - r - 1);
                    let cy = r - dy;
                    inside = cx * cx + cy * cy <= r * r;
                } else if dx < r && dy >= rh - r {
                    let cx = r - dx;
                    let cy = dy - (rh - r - 1);
                    inside = cx * cx + cy * cy <= r * r;
                } else if dx >= rw - r && dy >= rh - r {
                    let cx = dx - (rw - r - 1);
                    let cy = dy - (rh - r - 1);
                    inside = cx * cx + cy * cy <= r * r;
                }
                if inside {
                    self.blend_px(x + dx, y + dy, col);
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
        let x0 = (cx - r - 1.0).floor() as i32;
        let x1 = (cx + r + 1.0).ceil() as i32;
        let y0 = (cy - r - 1.0).floor() as i32;
        let y1 = (cy + r + 1.0).ceil() as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
                if d <= r + 0.5 {
                    let aa = (r + 0.5 - d).clamp(0.0, 1.0);
                    self.blend_px(px, py, [col[0], col[1], col[2], (col[3] as f32 * aa) as u8]);
                }
            }
        }
    }

    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, thick: f32, col: [u8; 4]) {
        let half = thick * 0.5;
        let outer = r + half + 1.0;
        let x0 = (cx - outer).floor() as i32;
        let x1 = (cx + outer).ceil() as i32;
        let y0 = (cy - outer).floor() as i32;
        let y1 = (cy + outer).ceil() as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
                let dist = (d - r).abs();
                if dist <= half + 0.5 {
                    let aa = (half + 0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, [col[0], col[1], col[2], (col[3] as f32 * aa) as u8]);
                }
            }
        }
    }

    fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, col: [u8; 4]) {
        let steps = ((x1 - x0).hypot(y1 - y0) * 1.5).ceil().max(1.0) as i32;
        let rad = (thickness * 0.5).max(0.75);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.fill_circle(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, rad, col);
        }
    }

    fn stroke_rounded_rect(&mut self, x: i32, y: i32, rw: i32, rh: i32, rad: i32, thick: f32, col: [u8; 4]) {
        let r = rad.min(rw / 2).min(rh / 2) as f32;
        let x0 = x as f32;
        let y0 = y as f32;
        let x1 = (x + rw) as f32;
        let y1 = (y + rh) as f32;
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hx = (rw as f32 * 0.5 - r).max(0.0);
        let hy = (rh as f32 * 0.5 - r).max(0.0);
        let half = thick * 0.5;
        let pad = (half + 2.0).ceil() as i32;
        for py in (y - pad).max(0)..(y + rh + pad).min(self.h as i32) {
            for px in (x - pad).max(0)..(x + rw + pad).min(self.w as i32) {
                let qx = (px as f32 + 0.5 - cx).abs() - hx;
                let qy = (py as f32 + 0.5 - cy).abs() - hy;
                let sdf = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let dist = sdf.abs();
                if dist <= half + 0.5 {
                    let aa = (half + 0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, [col[0], col[1], col[2], (col[3] as f32 * aa) as u8]);
                }
            }
        }
    }

    fn stroke_dashed_circle(&mut self, cx: f32, cy: f32, r: f32, thick: f32, dash_px: f32, gap_px: f32, col: [u8; 4]) {
        let circ = (std::f32::consts::TAU * r).max(1.0);
        let period = (dash_px + gap_px).max(1.0);
        let half = thick * 0.5;
        let outer = r + half + 1.0;
        let x0 = (cx - outer).floor() as i32;
        let x1 = (cx + outer).ceil() as i32;
        let y0 = (cy - outer).floor() as i32;
        let y1 = (cy + outer).ceil() as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 - cx;
                let dy = py as f32 - cy;
                let d = dx.hypot(dy);
                let dist = (d - r).abs();
                if dist <= half + 0.5 {
                    let ang = dy.atan2(dx) + std::f32::consts::PI;
                    let arc = (ang / std::f32::consts::TAU) * circ;
                    if (arc % period) <= dash_px {
                        let aa = (half + 0.5 - dist).clamp(0.0, 1.0);
                        self.blend_px(px, py, [col[0], col[1], col[2], (col[3] as f32 * aa) as u8]);
                    }
                }
            }
        }
    }

    fn draw_dashed_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, dash: f32, gap: f32, col: [u8; 4]) {
        let total = (x1 - x0).hypot(y1 - y0);
        let steps = (total * 2.0).ceil().max(1.0) as i32;
        let rad = (thickness * 0.5).max(0.75);
        let period = (dash + gap).max(1.0);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let s = t * total;
            if (s % period) <= dash {
                self.fill_circle(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, rad, col);
            }
        }
    }

    fn draw_dashed_quad_bezier(
        &mut self,
        x0: f32,
        y0: f32,
        cx: f32,
        cy: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        dash: f32,
        gap: f32,
        col: [u8; 4],
    ) {
        let steps = 64;
        let rad = (thickness * 0.5).max(0.75);
        let period = (dash + gap).max(1.0);
        let mut arc = 0.0f32;
        let mut prev = (x0, y0);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let mt = 1.0 - t;
            let px = mt * mt * x0 + 2.0 * mt * t * cx + t * t * x1;
            let py = mt * mt * y0 + 2.0 * mt * t * cy + t * t * y1;
            if i > 0 {
                arc += (px - prev.0).hypot(py - prev.1);
            }
            prev = (px, py);
            if (arc % period) <= dash {
                self.fill_circle(px, py, rad, col);
            }
        }
    }

    fn fill_polygon(&mut self, pts: &[(f32, f32)], col: [u8; 4]) {
        if pts.len() < 3 {
            return;
        }
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for &(x, y) in pts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let x0 = (min_x.floor() as i32).max(0);
        let x1 = (max_x.ceil() as i32).min(self.w as i32 - 1);
        let y0 = (min_y.floor() as i32).max(0);
        let y1 = (max_y.ceil() as i32).min(self.h as i32 - 1);
        let n = pts.len();
        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let mut inside = false;
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = pts[i];
                    let (xj, yj) = pts[j];
                    if ((yi > fy) != (yj > fy)) && (fx < (xj - xi) * (fy - yi) / (yj - yi) + xi) {
                        inside = !inside;
                    }
                    j = i;
                }
                if inside {
                    self.blend_px(px, py, col);
                }
            }
        }
    }

    fn stroke_polygon(&mut self, pts: &[(f32, f32)], thick: f32, col: [u8; 4]) {
        if pts.len() < 2 {
            return;
        }
        for i in 0..pts.len() {
            let (x0, y0) = pts[i];
            let (x1, y1) = pts[(i + 1) % pts.len()];
            self.draw_line(x0, y0, x1, y1, thick, col);
        }
    }

    fn draw_quad_bezier(
        &mut self,
        x0: f32,
        y0: f32,
        cx: f32,
        cy: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        col: [u8; 4],
    ) {
        let steps = 28;
        let rad = (thickness * 0.5).max(0.75);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let mt = 1.0 - t;
            let px = mt * mt * x0 + 2.0 * mt * t * cx + t * t * x1;
            let py = mt * mt * y0 + 2.0 * mt * t * cy + t * t * y1;
            self.fill_circle(px, py, rad, col);
        }
    }

    fn glyph_5x7(ch: char) -> [u8; 7] {
        match ch.to_ascii_uppercase() {
            '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
            '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
            '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
            '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
            '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
            '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
            '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
            '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
            '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
            'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
            'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
            'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
            'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
            'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
            'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
            'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
            'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
            'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
            'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
            'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
            'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
            'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
            'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
            'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
            'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
            'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
            'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
            'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
            'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
            'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
            'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
            'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
            _ => [0; 7],
        }
    }

    fn draw_text_centered(&mut self, cx: i32, cy: i32, text: &str, scale: i32, col: [u8; 4]) {
        let char_w = 6 * scale;
        let total_w = (text.chars().count() as i32 * char_w - scale).max(0);
        let start_x = cx - total_w / 2;
        let start_y = cy - (7 * scale) / 2;
        for (idx, ch) in text.chars().enumerate() {
            let bmp = Self::glyph_5x7(ch);
            let ox = start_x + idx as i32 * char_w;
            for (row, &bits) in bmp.iter().enumerate() {
                for col_i in 0..5 {
                    if (bits >> (4 - col_i)) & 1 != 0 {
                        self.fill_rect(
                            ox + col_i * scale,
                            start_y + row as i32 * scale,
                            scale,
                            scale,
                            col,
                        );
                    }
                }
            }
        }
    }

    fn draw_number_centered(&mut self, cx: i32, cy: i32, num: i32, scale: i32, col: [u8; 4]) {
        let s = num.max(0).to_string();
        self.draw_text_centered(cx, cy, &s, scale, col);
    }
}

fn hsl_to_rgba(h_deg: f32, s: f32, l: f32) -> [u8; 4] {
    let h = ((h_deg % 360.0) + 360.0) % 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
        255,
    ]
}

// ── 1. Native GPU `Chart` (Bar / Line / Area) ──

pub fn mount_chart(
    parent: NodeId,
    chart_type: ChartType,
    data_key: &str,
    config: &ChartConfig,
    x_field: &str,
    y_field: &str,
    scope: &EvalScope<'_>,
) {
    ensure_game_styles();
    let Some(Value::Array(rows)) = scope.get_nested(data_key) else {
        return;
    };
    if rows.is_empty() {
        return;
    }

    let series_defs: Vec<(String, String)> = if !config.series.is_empty() {
        config
            .series
            .iter()
            .map(|s| {
                (
                    s.key.clone(),
                    s.label.clone().unwrap_or_else(|| s.key.clone()),
                )
            })
            .collect()
    } else {
        vec![(
            y_field.to_string(),
            config
                .y_label
                .clone()
                .unwrap_or_else(|| y_field.to_string()),
        )]
    };

    let palette: [[u8; 4]; 6] = [
        [0x39, 0xff, 0x14, 255],
        [0x38, 0xbd, 0xf8, 255],
        [0xf5, 0x9e, 0x0b, 255],
        [0xa8, 0x55, 0xf7, 255],
        [0xf4, 0x3f, 0x5e, 255],
        [0x14, 0xb8, 0xa6, 255],
    ];

    let mut max_y = 0.0_f64;
    let mut series_vals: Vec<Vec<f64>> = vec![Vec::with_capacity(rows.len()); series_defs.len()];
    let mut x_labels: Vec<String> = Vec::with_capacity(rows.len());
    for row in rows {
        let xl = row
            .get(x_field)
            .map(value_to_display_string)
            .unwrap_or_default();
        x_labels.push(xl);
        for (si, (key, _)) in series_defs.iter().enumerate() {
            let v = row
                .get(key)
                .and_then(|val| val.as_f64().or_else(|| val.as_str()?.parse().ok()))
                .unwrap_or(0.0);
            if v > max_y {
                max_y = v;
            }
            series_vals[si].push(v);
        }
    }
    if max_y <= 0.0 {
        max_y = 1.0;
    }

    let cw: u32 = 560;
    let ch: u32 = 210;
    let mut buf = CanvasBuf::new(cw, ch, [18, 18, 22, 255]);
    let pad_l = 24.0_f32;
    let pad_r = 16.0_f32;
    let pad_t = 18.0_f32;
    let pad_b = 22.0_f32;
    let plot_w = cw as f32 - pad_l - pad_r;
    let plot_h = ch as f32 - pad_t - pad_b;

    for g in 0..=4 {
        let gy = (pad_t + plot_h * (g as f32 / 4.0)) as i32;
        buf.fill_rect(pad_l as i32, gy, plot_w as i32, 1, [255, 255, 255, 20]);
    }

    let n = rows.len().max(1);
    let sn = series_defs.len().max(1);
    match chart_type {
        ChartType::Bar => {
            let group_w = plot_w / n as f32;
            let bar_w = ((group_w * 0.72) / sn as f32).clamp(4.0, 42.0);
            let group_span = bar_w * sn as f32;
            for i in 0..n {
                let gx = pad_l + i as f32 * group_w + (group_w - group_span) * 0.5;
                for (si, vals) in series_vals.iter().enumerate() {
                    let frac = (vals[i] / max_y).clamp(0.0, 1.0) as f32;
                    let bh = (frac * plot_h).max(2.0);
                    let bx = gx + si as f32 * bar_w;
                    let by = pad_t + plot_h - bh;
                    let col = palette[si % palette.len()];
                    buf.fill_rect(
                        bx as i32,
                        by as i32,
                        (bar_w - 2.0).max(2.0) as i32,
                        bh as i32,
                        col,
                    );
                }
            }
        }
        ChartType::Line | ChartType::Area => {
            for (si, vals) in series_vals.iter().enumerate() {
                let col = palette[si % palette.len()];
                let pts: Vec<(f32, f32)> = vals
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let tx = if n > 1 {
                            i as f32 / (n - 1) as f32
                        } else {
                            0.5
                        };
                        let px = pad_l + tx * plot_w;
                        let py = pad_t + plot_h * (1.0 - (*v / max_y).clamp(0.0, 1.0) as f32);
                        (px, py)
                    })
                    .collect();

                if matches!(chart_type, ChartType::Area) && pts.len() >= 2 {
                    let base_y = (pad_t + plot_h) as i32;
                    let fill_col = [col[0], col[1], col[2], 44];
                    for pair in pts.windows(2) {
                        let (x0, y0) = pair[0];
                        let (x1, y1) = pair[1];
                        let span = (x1 - x0).ceil().max(1.0) as i32;
                        for dx in 0..span {
                            let t = dx as f32 / span as f32;
                            let sy = (y0 + (y1 - y0) * t) as i32;
                            buf.fill_rect(x0 as i32 + dx, sy, 1, (base_y - sy).max(0), fill_col);
                        }
                    }
                }
                for pair in pts.windows(2) {
                    buf.draw_line(pair[0].0, pair[0].1, pair[1].0, pair[1].1, 2.5, col);
                }
                for &(px, py) in &pts {
                    buf.fill_circle(px, py, 3.5, col);
                }
            }
        }
    }

    let key = next_canvas_key("chart");
    update_canvas_rgba(key.clone(), cw, ch, buf.px);

    let card = el_col();
    let header = el_row();
    let title_str = config
        .y_label
        .clone()
        .or_else(|| series_defs.first().map(|(_, l)| l.clone()))
        .unwrap_or_else(|| "Chart".into());
    let max_label = match config.y_format {
        ChartYFormat::Percent => format!("max {:.0}%", max_y),
        ChartYFormat::Compact if max_y >= 1000.0 => format!("max {:.1}k", max_y / 1000.0),
        _ => format!("max {:.1}", max_y),
    };
    let title_node = el_text(title_str);
    let max_node = el_text(max_label);
    let canvas_wrap = el_col();
    let canvas_node = el_canvas(key, cw, ch);
    let x_row = el_row();
    let mut x_nodes: Vec<NodeId> = Vec::new();
    let step = (x_labels.len() / 6).max(1);
    for (i, xl) in x_labels.iter().enumerate() {
        if i % step == 0 || i + 1 == x_labels.len() {
            x_nodes.push(el_text(xl.clone()));
        }
    }

    with_ui(|ui| {
        ui.add_class(card, "wfg::card");
        ui.add_class(header, "wfg::row");
        ui.add_class(title_node, "wfg::title");
        ui.add_class(max_node, "wfg::meta");
        ui.add_class(canvas_wrap, "wfg::canvas_box");
        ui.add_class(x_row, "wfg::row");
        ui.append_child(header, title_node);
        ui.append_child(header, max_node);
        ui.append_child(card, header);
        ui.append_child(canvas_wrap, canvas_node);
        ui.append_child(card, canvas_wrap);
        for lbl in x_nodes {
            ui.add_class(lbl, "wfg::meta");
            ui.append_child(x_row, lbl);
        }
        ui.append_child(card, x_row);
        ui.append_child(parent, card);
    });
}

// ── 2. 1:1 Pointer-Drag `DotsBoard` (`dots-board.svelte` parity!) ──

fn render_dots_rgba(
    cw: u32,
    ch: u32,
    rows: usize,
    cols: usize,
    cells: &[usize],
    palette: &[[u8; 4]],
    path: &[(usize, usize)],
    closed: bool,
    pointer: Option<(f32, f32)>,
) -> Vec<u8> {
    let mut buf = CanvasBuf::new(cw, ch, [0, 0, 0, 0]);
    let gap_x = cw as f32 / cols as f32;
    let gap_y = ch as f32 / rows as f32;
    let radius = gap_x.min(gap_y) * 0.25;
    let center = |r: usize, c: usize| ((c as f32 + 0.5) * gap_x, (r as f32 + 0.5) * gap_y);

    let loop_color = if closed && !path.is_empty() {
        Some(cells[path[0].0 * cols + path[0].1])
    } else {
        None
    };

    if let Some(lc) = loop_color {
        let pcol = palette[lc % palette.len()];
        buf.fill_rect(0, 0, cw as i32, ch as i32, [pcol[0], pcol[1], pcol[2], 24]);
    }

    if !path.is_empty() {
        let cidx = cells[path[0].0 * cols + path[0].1];
        let stroke = palette[cidx % palette.len()];
        for win in path.windows(2) {
            let (x0, y0) = center(win[0].0, win[0].1);
            let (x1, y1) = center(win[1].0, win[1].1);
            buf.draw_line(x0, y0, x1, y1, 9.0, stroke);
        }
        if !closed {
            if let (Some(&(lr, lc)), Some((px, py))) = (path.last(), pointer) {
                let (x0, y0) = center(lr, lc);
                buf.draw_line(x0, y0, px, py, 7.0, [stroke[0], stroke[1], stroke[2], 180]);
            }
        }
    }

    for r in 0..rows {
        for c in 0..cols {
            let cidx = cells[r * cols + c];
            let col = palette[cidx % palette.len()];
            let (cx, cy) = center(r, c);
            let lit = loop_color == Some(cidx) || path.contains(&(r, c));
            if lit {
                buf.fill_circle(cx, cy, radius * 1.48, [col[0], col[1], col[2], 64]);
            }
            buf.fill_circle(cx, cy, if lit { radius * 1.25 } else { radius }, col);
        }
    }

    buf.px
}

pub fn mount_dots_board(
    parent: NodeId,
    board_key: &str,
    action_id: &str,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    ensure_game_styles();
    let Some(b) = scope.get_nested(board_key) else {
        return;
    };
    let rows = b.get("rows").and_then(|v| v.as_u64()).unwrap_or(6).clamp(2, 12) as usize;
    let cols = b.get("cols").and_then(|v| v.as_u64()).unwrap_or(6).clamp(2, 12) as usize;
    let disabled = b.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false);
    let cells: Vec<usize> = b
        .get("cells")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().map(|c| c.as_u64().unwrap_or(0) as usize).collect())
        .unwrap_or_default();
    let palette: Vec<[u8; 4]> = b
        .get("palette")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(parse_hex_rgba))
                .collect()
        })
        .filter(|v: &Vec<[u8; 4]>| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                parse_hex_rgba("#ef4444"),
                parse_hex_rgba("#3b82f6"),
                parse_hex_rgba("#22c55e"),
                parse_hex_rgba("#eab308"),
                parse_hex_rgba("#a855f7"),
            ]
        });
    if cells.len() < rows * cols {
        return;
    }

    let cw: u32 = if forma_core::is_mobile_viewport() { 320 } else { 448 };
    let ch: u32 = ((cw as f32) * (rows as f32 / cols as f32)).round() as u32;
    let canvas_key = stable_canvas_key("dots");
    update_canvas_rgba(
        canvas_key.clone(),
        cw,
        ch,
        render_dots_rgba(cw, ch, rows, cols, &cells, &palette, &[], false, None),
    );

    let card = el_col();
    let canvas_wrap = el_col();
    let canvas_node = el_canvas(canvas_key.clone(), cw, ch);

    let cells_rc = Rc::new(cells);
    let palette_rc = Rc::new(palette);
    let drag_state: Rc<RefCell<(Vec<(usize, usize)>, bool)>> =
        Rc::new(RefCell::new((Vec::new(), false)));
    let action_owned = interpolate_scope(scope, action_id);
    let handler = on_action.clone();

    with_ui(|ui| {
        ui.add_class(card, "wfg::game_col");
        ui.add_class(canvas_wrap, "wfg::canvas_plain");
        if !disabled {
            let ck = canvas_key.clone();
            ui.set_on_pointer(canvas_node, move |kind, lx, ly| {
                let gap_x = cw as f32 / cols as f32;
                let gap_y = ch as f32 / rows as f32;
                let cell_at = |x: f32, y: f32, loose: bool| -> Option<(usize, usize)> {
                    let c = (x / gap_x).floor() as isize;
                    let r = (y / gap_y).floor() as isize;
                    if r < 0 || c < 0 || r >= rows as isize || c >= cols as isize {
                        return None;
                    }
                    let (ru, cu) = (r as usize, c as usize);
                    if loose {
                        return Some((ru, cu));
                    }
                    let dx = x - (cu as f32 + 0.5) * gap_x;
                    let dy = y - (ru as f32 + 0.5) * gap_y;
                    let lim = gap_x.min(gap_y) * 0.42;
                    if dx * dx + dy * dy <= lim * lim {
                        Some((ru, cu))
                    } else {
                        None
                    }
                };

                let step_cell = |path: &mut Vec<(usize, usize)>, closed: &mut bool, cell: (usize, usize)| {
                    let Some(&last) = path.last() else {
                        return;
                    };
                    if cell == last {
                        return;
                    }
                    if path.len() >= 2 && path[path.len() - 2] == cell {
                        path.pop();
                        *closed = false;
                        return;
                    }
                    if *closed {
                        return;
                    }
                    let touching = cell.0.abs_diff(last.0) + cell.1.abs_diff(last.1) == 1;
                    let same_col =
                        cells_rc[cell.0 * cols + cell.1] == cells_rc[path[0].0 * cols + path[0].1];
                    if !touching || !same_col {
                        return;
                    }
                    if path.contains(&cell) {
                        if path.len() >= 4 {
                            path.push(cell);
                            *closed = true;
                        }
                        return;
                    }
                    path.push(cell);
                };

                let mut submit_encoded: Option<String> = None;
                {
                    let mut st = drag_state.borrow_mut();
                    match kind {
                        PointerEventKind::Down => {
                            st.0.clear();
                            st.1 = false;
                            if let Some(cell) = cell_at(lx, ly, true) {
                                st.0.push(cell);
                            }
                            update_canvas_rgba(
                                ck.clone(),
                                cw,
                                ch,
                                render_dots_rgba(
                                    cw,
                                    ch,
                                    rows,
                                    cols,
                                    &cells_rc,
                                    &palette_rc,
                                    &st.0,
                                    st.1,
                                    Some((lx, ly)),
                                ),
                            );
                        }
                        PointerEventKind::Move => {
                            if st.0.is_empty() {
                                return;
                            }
                            if let Some(cell) = cell_at(lx, ly, false) {
                                let last = *st.0.last().unwrap();
                                let dr = cell.0 as isize - last.0 as isize;
                                let dc = cell.1 as isize - last.1 as isize;
                                if (dr == 0) != (dc == 0) && (dr + dc).abs() > 1 {
                                    let steps = (dr + dc).abs();
                                    for i in 1..steps {
                                        let nr = (last.0 as isize + dr.signum() * i) as usize;
                                        let nc = (last.1 as isize + dc.signum() * i) as usize;
                                        let (ref mut p, ref mut cl) = *st;
                                        step_cell(p, cl, (nr, nc));
                                    }
                                }
                                let (ref mut p, ref mut cl) = *st;
                                step_cell(p, cl, cell);
                            }
                            update_canvas_rgba(
                                ck.clone(),
                                cw,
                                ch,
                                render_dots_rgba(
                                    cw,
                                    ch,
                                    rows,
                                    cols,
                                    &cells_rc,
                                    &palette_rc,
                                    &st.0,
                                    st.1,
                                    Some((lx, ly)),
                                ),
                            );
                        }
                        PointerEventKind::Up => {
                            let played = std::mem::take(&mut st.0);
                            st.1 = false;
                            update_canvas_rgba(
                                ck.clone(),
                                cw,
                                ch,
                                render_dots_rgba(
                                    cw,
                                    ch,
                                    rows,
                                    cols,
                                    &cells_rc,
                                    &palette_rc,
                                    &[],
                                    false,
                                    None,
                                ),
                            );
                            if played.len() >= 2 && !action_owned.is_empty() {
                                submit_encoded = Some(
                                    played
                                        .iter()
                                        .map(|(r, c)| format!("{r},{c}"))
                                        .collect::<Vec<_>>()
                                        .join(";"),
                                );
                            }
                        }
                    }
                }
                if let Some(encoded) = submit_encoded {
                    let mut m = HashMap::new();
                    m.insert("path".into(), Value::String(encoded));
                    handler(action_owned.clone(), m);
                }
            });
        }
        ui.append_child(canvas_wrap, canvas_node);
        ui.append_child(card, canvas_wrap);
        ui.append_child(parent, card);
    });
}

// ── 3. 1:1 Circular Pointer-Drag `WordWheel` (`word-wheel.svelte` parity!) ──

fn wheel_slot_pos(size: f32, ring: f32, slot: usize, total: usize) -> (f32, f32) {
    let n = total.max(1) as f32;
    let angle = (slot as f32 / n) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    (size * 0.5 + angle.cos() * ring, size * 0.5 + angle.sin() * ring)
}

fn render_word_wheel_rgba(
    size: u32,
    _letters: &[String],
    order: &[usize],
    picked: &[usize],
    pointer: Option<(f32, f32)>,
) -> Vec<u8> {
    let mut buf = CanvasBuf::new(size, size, [0, 0, 0, 0]);
    let s = size as f32;
    let ring = s * 0.33;
    let letter_r = s * 0.108;

    // Outer circular wheel backing (exact word-wheel.svelte `fill-white/[0.04] stroke-white/10`)
    buf.fill_circle(s * 0.5, s * 0.5, ring + letter_r + 7.0, [255, 255, 255, 11]);
    buf.stroke_circle(s * 0.5, s * 0.5, ring + letter_r + 7.0, 1.2, [255, 255, 255, 28]);

    let slot_of = |lidx: usize| order.iter().position(|&x| x == lidx).unwrap_or(0);

    // Neon connecting polyline while dragging
    if !picked.is_empty() {
        let mut pts: Vec<(f32, f32)> = picked
            .iter()
            .map(|&l| wheel_slot_pos(s, ring, slot_of(l), order.len()))
            .collect();
        if let Some(p) = pointer {
            pts.push(p);
        }
        for win in pts.windows(2) {
            buf.draw_line(win[0].0, win[0].1, win[1].0, win[1].1, 8.0, [0x39, 0xff, 0x14, 215]);
        }
    }

    // Circular letter nodes around the ring (crisp native GPU text is overlaid via Forma nodes!)
    for (slot, &lidx) in order.iter().enumerate() {
        let (lx, ly) = wheel_slot_pos(s, ring, slot, order.len());
        let on = picked.contains(&lidx);
        let fill = if on {
            [0x39, 0xff, 0x14, 255]
        } else {
            [255, 255, 255, 26]
        };
        buf.fill_circle(lx, ly, letter_r, fill);
    }

    buf.px
}

fn ensure_wheel_slot_class(size: u32, slot: usize, total: usize) -> &'static str {
    let name: &'static str = match (size, total, slot) {
        (260, 5, 0) => "wfg::ww_260_5_0", (260, 5, 1) => "wfg::ww_260_5_1", (260, 5, 2) => "wfg::ww_260_5_2", (260, 5, 3) => "wfg::ww_260_5_3", (260, 5, 4) => "wfg::ww_260_5_4",
        (260, 6, 0) => "wfg::ww_260_6_0", (260, 6, 1) => "wfg::ww_260_6_1", (260, 6, 2) => "wfg::ww_260_6_2", (260, 6, 3) => "wfg::ww_260_6_3", (260, 6, 4) => "wfg::ww_260_6_4", (260, 6, 5) => "wfg::ww_260_6_5",
        (260, 7, 0) => "wfg::ww_260_7_0", (260, 7, 1) => "wfg::ww_260_7_1", (260, 7, 2) => "wfg::ww_260_7_2", (260, 7, 3) => "wfg::ww_260_7_3", (260, 7, 4) => "wfg::ww_260_7_4", (260, 7, 5) => "wfg::ww_260_7_5", (260, 7, 6) => "wfg::ww_260_7_6",
        (260, 8, 0) => "wfg::ww_260_8_0", (260, 8, 1) => "wfg::ww_260_8_1", (260, 8, 2) => "wfg::ww_260_8_2", (260, 8, 3) => "wfg::ww_260_8_3", (260, 8, 4) => "wfg::ww_260_8_4", (260, 8, 5) => "wfg::ww_260_8_5", (260, 8, 6) => "wfg::ww_260_8_6", (260, 8, 7) => "wfg::ww_260_8_7",
        (240, 5, 0) => "wfg::ww_240_5_0", (240, 5, 1) => "wfg::ww_240_5_1", (240, 5, 2) => "wfg::ww_240_5_2", (240, 5, 3) => "wfg::ww_240_5_3", (240, 5, 4) => "wfg::ww_240_5_4",
        (240, 6, 0) => "wfg::ww_240_6_0", (240, 6, 1) => "wfg::ww_240_6_1", (240, 6, 2) => "wfg::ww_240_6_2", (240, 6, 3) => "wfg::ww_240_6_3", (240, 6, 4) => "wfg::ww_240_6_4", (240, 6, 5) => "wfg::ww_240_6_5",
        (240, 7, 0) => "wfg::ww_240_7_0", (240, 7, 1) => "wfg::ww_240_7_1", (240, 7, 2) => "wfg::ww_240_7_2", (240, 7, 3) => "wfg::ww_240_7_3", (240, 7, 4) => "wfg::ww_240_7_4", (240, 7, 5) => "wfg::ww_240_7_5", (240, 7, 6) => "wfg::ww_240_7_6",
        (240, 8, 0) => "wfg::ww_240_8_0", (240, 8, 1) => "wfg::ww_240_8_1", (240, 8, 2) => "wfg::ww_240_8_2", (240, 8, 3) => "wfg::ww_240_8_3", (240, 8, 4) => "wfg::ww_240_8_4", (240, 8, 5) => "wfg::ww_240_8_5", (240, 8, 6) => "wfg::ww_240_8_6", (240, 8, 7) => "wfg::ww_240_8_7",
        _ => Box::leak(format!("wfg::ww_{size}_{total}_{slot}").into_boxed_str()),
    };
    if !with_ui(|ui| ui.has_rule(name)) {
        let s = size as f32;
        let (lx, ly) = wheel_slot_pos(s, s * 0.33, slot, total);
        let pad_l = (lx - 28.0).max(0.0);
        let pad_t = (ly - 28.0).max(0.0);
        with_ui(|ui| {
            ui.register_sheet(StyleSheet {
                rules: vec![StyleRule {
                    class: name,
                    base: StylePatch {
                        w: Some(Size::Px(s)),
                        h: Some(Size::Px(s)),
                        pad: Some(Edges::trbl(pad_t, 0.0, 0.0, pad_l)),
                        align: Some(forma_core::Align::Start),
                        justify: Some(forma_core::Justify::Start),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                }],
            });
        });
    }
    name
}

pub fn mount_word_wheel(
    parent: NodeId,
    puzzle_key: &str,
    action_id: &str,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    ensure_game_styles();
    let Some(puz) = scope.get_nested(puzzle_key) else {
        return;
    };
    let rows = puz.get("rows").and_then(|v| v.as_u64()).unwrap_or(6) as usize;
    let cols = puz.get("cols").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
    let disabled = puz.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false);
    let letters: Vec<String> = puz
        .get("letters")
        .and_then(|v| v.as_str())
        .map(|s| s.chars().map(|c| c.to_uppercase().to_string()).collect())
        .unwrap_or_default();
    if letters.is_empty() {
        return;
    }

    let mut cell_map: HashMap<(usize, usize), (String, bool)> = HashMap::new();
    if let Some(arr) = puz.get("cells").and_then(|v| v.as_array()) {
        for c in arr {
            let r = c.get("r").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let col = c.get("c").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let letter = c
                .get("letter")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_uppercase();
            let hint = c.get("hint").and_then(|v| v.as_bool()).unwrap_or(false);
            cell_map.insert((r, col), (letter, hint));
        }
    }

    let flash_text = puz
        .get("flash")
        .and_then(|f| {
            let w = f.get("word").and_then(|v| v.as_str()).unwrap_or("");
            let k = f.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            if w.is_empty() {
                None
            } else {
                let note = match k {
                    "found" => "found!",
                    "bonus" => "bonus!",
                    "again" => "already found",
                    "miss" => "not a word",
                    _ => "",
                };
                Some(format!("{} {}", w.to_uppercase(), note).trim().to_string())
            }
        })
        .unwrap_or_default();

    let is_mob_wheel = forma_core::is_mobile_viewport();
    let wheel_size = if is_mob_wheel { 240u32 } else { 260u32 };
    let canvas_key = stable_canvas_key("wordwheel");
    let order_sig = create_signal((0..letters.len()).collect::<Vec<usize>>());
    let picked_sig = create_signal(Vec::<usize>::new());
    let letters_rc = Rc::new(letters);
    let action_owned = interpolate_scope(scope, action_id);
    let handler = on_action.clone();

    update_canvas_rgba(
        canvas_key.clone(),
        wheel_size,
        wheel_size,
        render_word_wheel_rgba(wheel_size, &letters_rc, &order_sig.get_untracked(), &[], None),
    );

    let card = el_col();
    let grid_col = el_col();
    let word_preview_wrap = el_row();
    let word_preview = el_text(flash_text.clone());
    let wheel_stack = el_stack();
    let wheel_canvas = el_canvas(canvas_key.clone(), wheel_size, wheel_size);
    let shuf_wrap = el_col();
    let shuf_btn = el_row();
    let shuf_ico = el_icon("shuffle");

    // Mount crisp native GPU font overlays for every wheel letter slot!
    let slot_count = letters_rc.len();
    let mut slot_labels: Vec<NodeId> = Vec::with_capacity(slot_count);
    let mut slot_wrappers: Vec<(NodeId, NodeId, NodeId, &'static str)> = Vec::with_capacity(slot_count);
    for slot in 0..slot_count {
        let pos_cls = ensure_wheel_slot_class(wheel_size, slot, slot_count);
        let pos_wrap = el_col();
        let box_el = el_row();
        let txt_el = el_text(letters_rc.get(slot).cloned().unwrap_or_default());
        slot_labels.push(txt_el);
        slot_wrappers.push((pos_wrap, box_el, txt_el, pos_cls));
    }

    let letters_for_submit = letters_rc.clone();
    let submit_word_fn = Rc::new(move |idxs: Vec<usize>| {
        if idxs.len() < 3 {
            return;
        }
        let word: String = idxs
            .iter()
            .filter_map(|&i| letters_for_submit.get(i))
            .cloned()
            .collect::<String>()
            .to_ascii_lowercase();
        let mut m = HashMap::new();
        m.insert("word".into(), Value::String(word));
        if !action_owned.is_empty() {
            handler(action_owned.clone(), m);
        }
    });

    let pointer_rc: Rc<RefCell<Option<(f32, f32)>>> = Rc::new(RefCell::new(None));
    let letters_for_ptr = letters_rc.clone();
    let submit_for_ptr = submit_word_fn.clone();
    let ck_for_ptr = canvas_key.clone();
    let ptr_for_handler = pointer_rc.clone();

    with_ui(|ui| {
        ui.add_class(card, "wfg::game_col");
        ui.add_class(grid_col, "wfg::cw_grid");
        ui.add_class(word_preview_wrap, "wfg::word_pill_idle");
        ui.set_variant(word_preview_wrap, "mobile", is_mob_wheel);
        ui.add_class(word_preview, "wfg::word_pill");
        ui.set_variant(word_preview, "shown", !flash_text.is_empty());
        ui.add_class(wheel_stack, "wfg::wheel_stack");
        ui.set_variant(wheel_stack, "mobile", is_mob_wheel);
        ui.add_class(shuf_wrap, "wfg::wheel_center");
        ui.set_variant(shuf_wrap, "mobile", is_mob_wheel);
        ui.add_class(shuf_btn, "wfg::shuffle_hub");

        ui.set_on_press(shuf_btn, move || {
            let mut ord = order_sig.get();
            if ord.len() > 1 {
                ord.rotate_left(1);
            }
            order_sig.set(ord);
        });

        if !disabled {
            ui.set_on_pointer(wheel_canvas, move |kind, lx, ly| {
                let s = wheel_size as f32;
                let ring = s * 0.33;
                let letter_r = s * 0.108;
                let ord = order_sig.get_untracked();
                let letter_at = |px: f32, py: f32, reach: f32| -> Option<usize> {
                    let mut best = None;
                    let mut best_d2 = (letter_r * reach).powi(2);
                    for (slot, &lidx) in ord.iter().enumerate() {
                        let (cx, cy) = wheel_slot_pos(s, ring, slot, ord.len());
                        let d2 = (cx - px).powi(2) + (cy - py).powi(2);
                        if d2 <= best_d2 {
                            best = Some(lidx);
                            best_d2 = d2;
                        }
                    }
                    best
                };

                match kind {
                    PointerEventKind::Down => {
                        if let Some(l) = letter_at(lx, ly, 1.55) {
                            *ptr_for_handler.borrow_mut() = Some((lx, ly));
                            picked_sig.set(vec![l]);
                            update_canvas_rgba(
                                ck_for_ptr.clone(),
                                wheel_size,
                                wheel_size,
                                render_word_wheel_rgba(
                                    wheel_size,
                                    &letters_for_ptr,
                                    &ord,
                                    &[l],
                                    Some((lx, ly)),
                                ),
                            );
                        }
                    }
                    PointerEventKind::Move => {
                        let mut cur = picked_sig.get_untracked();
                        if cur.is_empty() {
                            return;
                        }
                        *ptr_for_handler.borrow_mut() = Some((lx, ly));
                        if let Some(l) = letter_at(lx, ly, 1.05) {
                            if cur.len() >= 2 && cur[cur.len() - 2] == l {
                                cur.pop();
                                picked_sig.set(cur.clone());
                            } else if !cur.contains(&l) {
                                cur.push(l);
                                picked_sig.set(cur.clone());
                            }
                        }
                        update_canvas_rgba(
                            ck_for_ptr.clone(),
                            wheel_size,
                            wheel_size,
                            render_word_wheel_rgba(
                                wheel_size,
                                &letters_for_ptr,
                                &ord,
                                &cur,
                                Some((lx, ly)),
                            ),
                        );
                    }
                    PointerEventKind::Up => {
                        *ptr_for_handler.borrow_mut() = None;
                        let cur = picked_sig.get_untracked();
                        picked_sig.set(Vec::new());
                        update_canvas_rgba(
                            ck_for_ptr.clone(),
                            wheel_size,
                            wheel_size,
                            render_word_wheel_rgba(wheel_size, &letters_for_ptr, &ord, &[], None),
                        );
                        submit_for_ptr(cur);
                    }
                }
            });
        }

        ui.append_child(card, grid_col);
        ui.append_child(word_preview_wrap, word_preview);
        ui.append_child(card, word_preview_wrap);
        ui.append_child(wheel_stack, wheel_canvas);
        for (pos_wrap, box_el, txt_el, pos_cls) in slot_wrappers {
            ui.add_class(pos_wrap, pos_cls);
            ui.add_class(box_el, "wfg::wheel_letter_box");
            ui.add_class(txt_el, "wfg::wheel_letter_txt");
            ui.append_child(box_el, txt_el);
            ui.append_child(pos_wrap, box_el);
            ui.append_child(wheel_stack, pos_wrap);
        }
        ui.append_child(shuf_btn, shuf_ico);
        ui.append_child(shuf_wrap, shuf_btn);
        ui.append_child(wheel_stack, shuf_wrap);
        ui.append_child(card, wheel_stack);
        ui.append_child(parent, card);
    });

    // Mount the REAL `rows x cols` crossword grid (`gap-1` 4px uniform vertical & horizontal spacing!)
    for r in 0..rows {
        let rnode = el_row();
        with_ui(|ui| {
            ui.add_class(rnode, "wfg::cw_row");
            ui.append_child(grid_col, rnode);
        });
        for c in 0..cols {
            let cell_el = el_row();
            if let Some((letter, hint)) = cell_map.get(&(r, c)) {
                let txt = el_text(letter.clone());
                let cls = if letter.is_empty() {
                    "wfg::cw_empty"
                } else if *hint {
                    "wfg::cw_hint"
                } else {
                    "wfg::cw_found"
                };
                with_ui(|ui| {
                    ui.add_class(cell_el, cls);
                    ui.append_child(cell_el, txt);
                    ui.append_child(rnode, cell_el);
                });
            } else {
                with_ui(|ui| {
                    ui.add_class(cell_el, "wfg::cw_blank");
                    ui.append_child(rnode, cell_el);
                });
            }
        }
    }

    // Keyboard typing (`A-Z`, `Backspace`, `Enter`, `Space` to shuffle)
    if !disabled {
        let letters_for_keys = letters_rc.clone();
        let submit_for_keys = submit_word_fn.clone();
        set_scoped_key_handler(move |k| match k {
            "backspace" => {
                let mut cur = picked_sig.get();
                if cur.pop().is_some() {
                    picked_sig.set(cur);
                    return true;
                }
                false
            }
            "enter" => {
                let cur = picked_sig.get();
                picked_sig.set(Vec::new());
                submit_for_keys(cur);
                true
            }
            "space" => {
                let mut ord = order_sig.get();
                if ord.len() > 1 {
                    ord.rotate_left(1);
                }
                order_sig.set(ord);
                true
            }
            s if s.len() == 1
                && s.chars()
                    .next()
                    .map(|c| c.is_ascii_alphabetic())
                    .unwrap_or(false) =>
            {
                let up = s.to_ascii_uppercase();
                let cur = picked_sig.get();
                if let Some(idx) = letters_for_keys
                    .iter()
                    .enumerate()
                    .find(|(i, ch)| **ch == up && !cur.contains(i))
                    .map(|(i, _)| i)
                {
                    let mut next = cur;
                    next.push(idx);
                    picked_sig.set(next);
                    return true;
                }
                false
            }
            _ => false,
        });
        on_cleanup(clear_scoped_key_handler);
    }

    let letters_for_eff = letters_rc.clone();
    let ck_for_eff = canvas_key;
    create_effect(move || {
        let ord = order_sig.get();
        let cur = picked_sig.get();
        let ptr = *pointer_rc.borrow();
        let word: String = cur
            .iter()
            .filter_map(|&i| letters_for_eff.get(i))
            .cloned()
            .collect();
        let display = if !word.is_empty() {
            word
        } else {
            flash_text.clone()
        };
        update_canvas_rgba(
            ck_for_eff.clone(),
            wheel_size,
            wheel_size,
            render_word_wheel_rgba(wheel_size, &letters_for_eff, &ord, &cur, ptr),
        );
        with_ui(|ui| {
            ui.set_variant(word_preview, "shown", !display.is_empty());
            ui.set_text(word_preview, display);
            for (slot, &lbl_node) in slot_labels.iter().enumerate() {
                if let Some(&lidx) = ord.get(slot) {
                    let ch = letters_for_eff.get(lidx).cloned().unwrap_or_default();
                    ui.set_text(lbl_node, ch);
                    ui.set_variant(lbl_node, "on", cur.contains(&lidx));
                }
            }
        });
    });
}

// ── 4. 1:1 Pointer-Drag + Keyboard `SnakeRun` (Exact `libs/snakebite/src/sim.rs`) ──

const SB_WIDTH: i32 = 500;
const SB_LANES: usize = 5;
const SB_LANE: i32 = SB_WIDTH / SB_LANES as i32;
const SB_ROW_GAP: i32 = 400;
const SB_FIRST_ROW: i32 = 600;
const SB_PELLET_OFFSET: i32 = 200;
const SB_HEAD: i32 = 18;
const SB_LATERAL: i32 = 24;
const SB_START_LENGTH: i32 = 4;
const SB_CHEW_TICKS: i32 = 3;
const SB_TICKS_PER_SEC: u64 = 30;
const SB_MAX_TICKS: i32 = 20 * 60 * 30;
const SB_GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

#[derive(Clone, Copy)]
struct SnakeRules {
    max_base: i32,
    max_per_row_num: i32,
    max_per_row_den: i32,
    max_cap: i32,
    full_every: i32,
    full_percent: i32,
    soft_base: i32,
    soft_rows: i32,
    pellet_max: i32,
    speed_base: i32,
    speed_every: i32,
    speed_cap: i32,
}

impl Default for SnakeRules {
    fn default() -> Self {
        Self {
            max_base: 2,
            max_per_row_num: 1,
            max_per_row_den: 1,
            max_cap: 60,
            full_every: 3,
            full_percent: 40,
            soft_base: 3,
            soft_rows: 20,
            pellet_max: 4,
            speed_base: 7,
            speed_every: 6000,
            speed_cap: 16,
        }
    }
}

impl SnakeRules {
    fn from_value(v: Option<&Value>) -> Self {
        let mut r = Self::default();
        if let Some(o) = v {
            let get = |k: &str, d: i32| o.get(k).and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(d);
            r.max_base = get("max_base", r.max_base);
            r.max_per_row_num = get("max_per_row_num", r.max_per_row_num);
            r.max_per_row_den = get("max_per_row_den", r.max_per_row_den).max(1);
            r.max_cap = get("max_cap", r.max_cap);
            r.full_every = get("full_every", r.full_every).max(1);
            r.full_percent = get("full_percent", r.full_percent);
            r.soft_base = get("soft_base", r.soft_base);
            r.soft_rows = get("soft_rows", r.soft_rows).max(1);
            r.pellet_max = get("pellet_max", r.pellet_max).max(1);
            r.speed_base = get("speed_base", r.speed_base);
            r.speed_every = get("speed_every", r.speed_every).max(1);
            r.speed_cap = get("speed_cap", r.speed_cap);
        }
        r
    }
}

#[derive(Clone)]
struct SnakeRow {
    y: i32,
    blocks: [i32; SB_LANES],
    pellets: [i32; SB_LANES],
}

fn sb_next(s: &mut u64) -> u64 {
    *s = s.wrapping_add(SB_GOLDEN);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn sb_below(s: &mut u64, n: i32) -> i32 {
    (sb_next(s) % (n.max(1) as u64)) as i32
}

fn sb_row(seed: u64, k: i32, rules: SnakeRules) -> SnakeRow {
    let mut s = seed ^ ((k as u64).wrapping_add(1).wrapping_mul(SB_GOLDEN));
    let max = (rules.max_base + (k * rules.max_per_row_num) / rules.max_per_row_den)
        .min(rules.max_cap)
        .max(1);
    let mut blocks = [0i32; SB_LANES];
    if k % rules.full_every == rules.full_every - 1 || sb_below(&mut s, 100) < rules.full_percent {
        for b in &mut blocks {
            *b = 1 + sb_below(&mut s, max);
        }
        let soft = sb_below(&mut s, SB_LANES as i32) as usize;
        let soft_cap = max.min(rules.soft_base + k / rules.soft_rows).max(1);
        blocks[soft] = 1 + sb_below(&mut s, soft_cap);
    } else {
        let count = 1 + sb_below(&mut s, 3);
        for _ in 0..count {
            let lane = sb_below(&mut s, SB_LANES as i32) as usize;
            blocks[lane] = 1 + sb_below(&mut s, max);
        }
    }
    let mut pellets = [0i32; SB_LANES];
    let pcount = sb_below(&mut s, 3);
    for _ in 0..pcount {
        let lane = sb_below(&mut s, SB_LANES as i32) as usize;
        pellets[lane] = 1 + sb_below(&mut s, rules.pellet_max);
    }
    SnakeRow {
        y: SB_FIRST_ROW + k * SB_ROW_GAP,
        blocks,
        pellets,
    }
}

fn sb_speed(y: i32, rules: SnakeRules) -> i32 {
    (rules.speed_base + y / rules.speed_every).min(rules.speed_cap)
}

fn sb_encode_inputs(inputs: &[i32]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < inputs.len() {
        let mut j = i;
        while j < inputs.len() && inputs[j] == inputs[i] {
            j += 1;
        }
        parts.push(format!("{}*{}", inputs[i], j - i));
        i = j;
    }
    parts.join(",")
}

struct SnakebiteRun {
    seed: u64,
    rules: SnakeRules,
    x: i32,
    y: i32,
    target_x: i32,
    length: i32,
    score: i32,
    ticks: i32,
    dead: bool,
    running: bool,
    k: i32,
    row: SnakeRow,
    passed: Option<SnakeRow>,
    chew: i32,
    steering: Vec<i32>,
    trail: Vec<(f32, f32)>,
}

impl SnakebiteRun {
    fn new(seed: u64, rules: SnakeRules) -> Self {
        Self {
            seed,
            rules,
            x: SB_WIDTH / 2,
            y: 0,
            target_x: SB_WIDTH / 2,
            length: SB_START_LENGTH,
            score: 0,
            ticks: 0,
            dead: false,
            running: false,
            k: 0,
            row: sb_row(seed, 0, rules),
            passed: None,
            chew: 0,
            steering: Vec::new(),
            trail: vec![(SB_WIDTH as f32 / 2.0, 0.0)],
        }
    }

    fn reset_and_start(&mut self) {
        let mut fresh = Self::new(self.seed, self.rules);
        fresh.running = true;
        *self = fresh;
    }

    fn step_tick(&mut self) -> bool {
        if self.dead || !self.running || self.ticks >= SB_MAX_TICKS {
            return false;
        }
        let tgt = self.target_x.clamp(0, SB_WIDTH);
        self.steering.push(tgt);
        self.ticks += 1;
        let clamped_t = tgt.clamp(SB_HEAD, SB_WIDTH - SB_HEAD);
        self.x += (clamped_t - self.x).clamp(-SB_LATERAL, SB_LATERAL);
        let lane = (self.x / SB_LANE).clamp(0, (SB_LANES - 1) as i32) as usize;

        if self.y == self.row.y && self.row.blocks[lane] > 0 {
            self.chew += 1;
            if self.chew >= SB_CHEW_TICKS {
                self.chew = 0;
                self.row.blocks[lane] -= 1;
                self.length -= 1;
                self.score += 1;
                if self.length <= 0 {
                    self.dead = true;
                    self.running = false;
                    return true;
                }
            }
            return false;
        }
        self.chew = 0;

        let mut ny = self.y + sb_speed(self.y, self.rules);
        let pellet_y = self.row.y - SB_PELLET_OFFSET;
        if self.y < pellet_y && ny >= pellet_y && self.row.pellets[lane] > 0 {
            self.length += self.row.pellets[lane];
            self.row.pellets[lane] = 0;
        }
        if ny >= self.row.y && self.y < self.row.y && self.row.blocks[lane] > 0 {
            ny = self.row.y;
        }
        self.y = ny;
        if self.y > self.row.y {
            self.passed = Some(self.row.clone());
            self.k += 1;
            self.row = sb_row(self.seed, self.k, self.rules);
        }
        let last = self
            .trail
            .last()
            .copied()
            .unwrap_or((self.x as f32, self.y as f32));
        if (last.0 - self.x as f32).abs() > 0.5 || (last.1 - self.y as f32).abs() > 0.5 {
            self.trail.push((self.x as f32, self.y as f32));
            if self.trail.len() > 1200 {
                self.trail.drain(0..600);
            }
        }
        if self.ticks >= SB_MAX_TICKS {
            self.dead = true;
            self.running = false;
            return true;
        }
        false
    }

    fn render_rgba(&self, cw: u32, ch: u32) -> Vec<u8> {
        let mut buf = CanvasBuf::new(cw, ch, [11, 13, 18, 255]);
        let scale = cw as f32 / SB_WIDTH as f32;
        let baseline = ch as f32 * 0.72;
        let head_y = self.y as f32;
        let sx = |x: f32| x * scale;
        let sy = |y: f32| baseline - (y - head_y) * scale;

        for l in 1..SB_LANES {
            buf.fill_rect(
                sx((l as i32 * SB_LANE) as f32) as i32,
                0,
                1,
                ch as i32,
                [255, 255, 255, 13],
            );
        }

        let block_h = 92.0;
        let mut rows = Vec::new();
        if let Some(p) = &self.passed {
            rows.push(p.clone());
        }
        rows.push(self.row.clone());
        let top_world = head_y + baseline / scale + block_h;
        let mut k = self.k + 1;
        while (SB_FIRST_ROW + k * SB_ROW_GAP - SB_PELLET_OFFSET) as f32 <= top_world
            && rows.len() < 8
        {
            rows.push(sb_row(self.seed, k, self.rules));
            k += 1;
        }

        for rw in &rows {
            for l in 0..SB_LANES {
                let v = rw.blocks[l];
                if v > 0 {
                    let bx = (sx((l as i32 * SB_LANE) as f32) + 3.0) as i32;
                    let by = sy(rw.y as f32 + block_h) as i32;
                    let bw = (sx(SB_LANE as f32) - 6.0) as i32;
                    let bh = (block_h * scale) as i32;
                    let hue = (140.0 - v as f32 * 14.0).max(0.0);
                    let col = hsl_to_rgba(hue, 0.75, 0.52);
                    buf.fill_rounded_rect(bx, by, bw, bh, 8, col);
                    buf.draw_number_centered(bx + bw / 2, by + bh / 2, v, 3, [11, 13, 18, 255]);
                }
                let p = rw.pellets[l];
                if p > 0 {
                    let px = sx((l as i32 * SB_LANE + SB_LANE / 2) as f32);
                    let py = sy((rw.y - SB_PELLET_OFFSET) as f32);
                    buf.fill_circle(px, py, 11.0 * scale, [250, 204, 21, 255]);
                    buf.draw_number_centered(
                        px as i32,
                        (py - 24.0 * scale) as i32,
                        p,
                        2,
                        [253, 230, 138, 255],
                    );
                }
            }
        }

        let count = self.length.clamp(1, 60) as usize;
        let spacing = 24.0_f32;
        let mut balls: Vec<(f32, f32)> = Vec::with_capacity(count);
        let mut want = 0.0_f32;
        let mut travelled = 0.0_f32;
        for i in (1..self.trail.len()).rev() {
            if balls.len() >= count {
                break;
            }
            let a = self.trail[i];
            let b = self.trail[i - 1];
            let seg = (a.0 - b.0).hypot(a.1 - b.1);
            while want <= travelled + seg && balls.len() < count {
                let t = if seg == 0.0 {
                    0.0
                } else {
                    (want - travelled) / seg
                };
                balls.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                want += spacing;
            }
            travelled += seg;
        }
        let first = self
            .trail
            .first()
            .copied()
            .unwrap_or((self.x as f32, self.y as f32));
        while balls.len() < count {
            let idx = balls.len() as f32;
            balls.push((first.0, first.1 - idx * spacing));
        }

        for (i, &(bx, by)) in balls.iter().enumerate().rev() {
            let col = if i == 0 {
                [255, 255, 255, 255]
            } else {
                hsl_to_rgba(
                    200.0 + (i % 6) as f32 * 6.0,
                    0.85,
                    0.70 - (i.min(30) as f32) * 0.01,
                )
            };
            buf.fill_circle(sx(bx), sy(by), 13.0 * scale, col);
        }
        buf.draw_number_centered(
            sx(self.x as f32) as i32,
            (sy(self.y as f32) - 34.0 * scale) as i32,
            self.length,
            3,
            [255, 255, 255, 255],
        );

        buf.px
    }
}

thread_local! {
    static SNAKE_SUBMIT_HOOK: RefCell<Option<(String, WorkflowActionHandler)>> =
        const { RefCell::new(None) };
}

pub fn mount_snake_run(
    parent: NodeId,
    level_key: &str,
    action_id: &str,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    ensure_game_styles();
    let lvl = scope.get_nested(level_key);
    let seed: u64 = lvl
        .and_then(|l| l.get("seed"))
        .and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| v.as_u64())
        })
        .unwrap_or(17232349017634535297);
    let rules = SnakeRules::from_value(lvl.and_then(|l| l.get("rules")));
    let disabled = lvl
        .and_then(|l| l.get("disabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let attempts = lvl
        .and_then(|l| l.get("attempts"))
        .and_then(|v| v.as_i64())
        .unwrap_or(3)
        .max(1);
    let attempts_left = lvl
        .and_then(|l| l.get("attempts_left"))
        .and_then(|v| v.as_i64())
        .unwrap_or(attempts);
    let best_score = lvl
        .and_then(|l| l.get("best"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    // Match snakebite.svelte (`max-w-md` x `h-[min(62vh,36rem)]`) + clamp cleanly on mobile (< 768px)
    let (vw, _) = forma_core::viewport_size();
    let cw = if forma_core::is_mobile_viewport() {
        (vw - 24.0).clamp(280.0, 420.0).round() as u32
    } else {
        420u32
    };
    let ch = if forma_core::is_mobile_viewport() {
        ((cw as f32) * 500.0 / 420.0).round() as u32
    } else {
        500u32
    };
    let canvas_key = stable_canvas_key("snakebite");
    let state = Arc::new(Mutex::new(SnakebiteRun::new(seed, rules)));
    let alive_flag = Arc::new(AtomicBool::new(true));

    let action_owned = interpolate_scope(scope, action_id);
    SNAKE_SUBMIT_HOOK.with(|slot| {
        *slot.borrow_mut() = Some((action_owned, on_action.clone()));
    });

    if let Ok(st) = state.lock() {
        update_canvas_rgba(canvas_key.clone(), cw, ch, st.render_rgba(cw, ch));
    }

    // phase: 0 = ready, 1 = playing, 2 = over
    let phase_sig = create_signal(0u8);
    let score_sig = create_signal(0i32);
    let depth_sig = create_signal(0i32);

    let outer = el_col();
    let stack = el_stack();
    let canvas_node = el_canvas(canvas_key.clone(), cw, ch);

    let st_ptr = state.clone();
    let ck_ptr = canvas_key.clone();
    let drag_anchor: Rc<RefCell<Option<(f32, i32)>>> = Rc::new(RefCell::new(None));

    with_ui(|ui| {
        ui.add_class(outer, "wfg::game_col");
        ui.add_class(stack, "wfg::snake_stack");
        if !disabled {
            let drag_c = drag_anchor.clone();
            ui.set_on_pointer(canvas_node, move |kind, lx, _ly| {
                let scale = cw as f32 / SB_WIDTH as f32;
                if let Ok(mut st) = st_ptr.lock() {
                    match kind {
                        PointerEventKind::Down => {
                            if !st.running {
                                st.reset_and_start();
                                phase_sig.set(1);
                                score_sig.set(0);
                                depth_sig.set(0);
                                update_canvas_rgba(ck_ptr.clone(), cw, ch, st.render_rgba(cw, ch));
                            }
                            *drag_c.borrow_mut() = Some((lx, st.target_x));
                        }
                        PointerEventKind::Move => {
                            if let Some((px, start_target)) = *drag_c.borrow() {
                                let next = start_target + ((lx - px) / scale).round() as i32;
                                st.target_x = next.clamp(0, SB_WIDTH);
                            }
                        }
                        PointerEventKind::Up => {
                            *drag_c.borrow_mut() = None;
                        }
                    }
                }
            });
        }
        ui.append_child(stack, canvas_node);
        ui.append_child(outer, stack);
        ui.append_child(parent, outer);
    });

    // Playing top-bar HUD (`score` on left, `row N` on right)
    forma_core::mount_if(
        stack,
        move || phase_sig.get() == 1,
        move |p| {
            let hud_row = el_row();
            let sc_txt = el_text("0");
            let row_txt = el_text("row 0");
            with_ui(|ui| {
                ui.add_class(hud_row, "wfg::snake_hud");
                ui.add_class(sc_txt, "wfg::snake_score");
                ui.add_class(row_txt, "wfg::meta");
                ui.append_child(hud_row, sc_txt);
                ui.append_child(hud_row, row_txt);
                ui.append_child(p, hud_row);
            });
            create_effect(move || {
                let sc = score_sig.get();
                let dp = depth_sig.get();
                with_ui(|ui| {
                    ui.set_text(sc_txt, sc.to_string());
                    ui.set_text(row_txt, format!("row {dp}"));
                });
            });
        },
        None,
    );

    // Ready / Over translucent overlay centered over canvas (exact snakebite.svelte look!)
    let st_ov = state.clone();
    let ck_ov = canvas_key.clone();
    forma_core::mount_if(
        stack,
        move || phase_sig.get() != 1,
        move |p| {
            let phase = phase_sig.get_untracked();
            let ov = el_col();
            with_ui(|ui| {
                ui.add_class(ov, "wfg::snake_overlay");
            });
            if phase == 2 {
                let big_sc = el_text(score_sig.get_untracked().to_string());
                let dp_lbl = el_text(format!("{} rows deep", depth_sig.get_untracked()));
                with_ui(|ui| {
                    ui.add_class(big_sc, "wfg::snake_big_score");
                    ui.add_class(dp_lbl, "wfg::meta");
                    ui.append_child(ov, big_sc);
                    ui.append_child(ov, dp_lbl);
                });
            }
            if disabled {
                let done_lbl = el_text(format!("No runs left today. Best {best_score}."));
                with_ui(|ui| {
                    ui.add_class(done_lbl, "wfg::meta");
                    ui.append_child(ov, done_lbl);
                });
            } else {
                let start_pill = el_row();
                let start_lbl = el_text(if phase == 2 { "Run again" } else { "Start" });
                let run_num = (attempts - attempts_left + 1).clamp(1, attempts);
                let hint_lbl = el_text(format!(
                    "Run {run_num} of {attempts}. Drag or use the arrow keys to steer."
                ));
                let st_click = st_ov.clone();
                let ck_click = ck_ov.clone();
                with_ui(|ui| {
                    ui.add_class(start_pill, "wfg::btn_primary");
                    ui.add_class(hint_lbl, "wfg::meta");
                    ui.append_child(start_pill, start_lbl);
                    ui.append_child(ov, start_pill);
                    ui.append_child(ov, hint_lbl);
                    ui.set_on_press(ov, move || {
                        if let Ok(mut st) = st_click.lock() {
                            st.reset_and_start();
                            update_canvas_rgba(ck_click.clone(), cw, ch, st.render_rgba(cw, ch));
                        }
                        score_sig.set(0);
                        depth_sig.set(0);
                        phase_sig.set(1);
                    });
                });
            }
            with_ui(|ui| ui.append_child(p, ov));
        },
        None,
    );

    let st_keys = state.clone();
    let ck_keys = canvas_key.clone();
    set_scoped_key_handler(move |k| {
        if let Ok(mut st) = st_keys.lock() {
            match k {
                "left" | "ArrowLeft" | "a" | "A" => {
                    if !st.running && !disabled {
                        st.reset_and_start();
                        phase_sig.set(1);
                    }
                    st.target_x = (st.target_x - 42).clamp(0, SB_WIDTH);
                    return true;
                }
                "right" | "ArrowRight" | "d" | "D" => {
                    if !st.running && !disabled {
                        st.reset_and_start();
                        phase_sig.set(1);
                    }
                    st.target_x = (st.target_x + 42).clamp(0, SB_WIDTH);
                    return true;
                }
                "1" | "2" | "3" | "4" | "5" => {
                    let l = k.as_bytes()[0] as i32 - b'1' as i32;
                    if !st.running && !disabled {
                        st.reset_and_start();
                        phase_sig.set(1);
                    }
                    st.target_x = l * SB_LANE + SB_LANE / 2;
                    return true;
                }
                "space" | "enter" if !disabled && !st.running => {
                    st.reset_and_start();
                    update_canvas_rgba(ck_keys.clone(), cw, ch, st.render_rgba(cw, ch));
                    score_sig.set(0);
                    depth_sig.set(0);
                    phase_sig.set(1);
                    return true;
                }
                _ => {}
            }
        }
        false
    });

    let alive_cleanup = alive_flag.clone();
    on_cleanup(move || {
        alive_cleanup.store(false, Ordering::SeqCst);
        clear_scoped_key_handler();
    });

    if !cfg!(test) && std::env::var_os("FORMA_SCREENSHOT").is_none() {
        let st_bg = state.clone();
        let ck_bg = canvas_key.clone();
        let alive_bg = alive_flag.clone();
        spawn_bg(move || {
            while alive_bg.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1000 / SB_TICKS_PER_SEC));
                let step_res = if let Ok(mut st) = st_bg.lock() {
                    if st.running {
                        let finished = st.step_tick();
                        let rgba = st.render_rgba(cw, ch);
                        let encoded = if finished {
                            Some(sb_encode_inputs(&st.steering))
                        } else {
                            None
                        };
                        Some((rgba, st.score, st.k, encoded))
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some((rgba, score, depth, finished_inputs)) = step_res {
                    update_canvas_rgba(ck_bg.clone(), cw, ch, rgba);
                    forma_core::post_ui_task(move || {
                        score_sig.set(score);
                        depth_sig.set(depth);
                        if let Some(encoded) = finished_inputs {
                            phase_sig.set(2);
                            SNAKE_SUBMIT_HOOK.with(|slot| {
                                if let Some((act, handler)) = slot.borrow().as_ref() {
                                    if !act.is_empty() {
                                        let mut m = HashMap::new();
                                        m.insert("inputs".into(), Value::String(encoded));
                                        handler(act.clone(), m);
                                    }
                                }
                            });
                        }
                    });
                }
            }
        });
    }
}

// ── 5. 1:1 Pointer-Drag + Animated Train Sim `RailyardBoard` (`railyard/sim.ts` parity!) ──

const RY_N: usize = 0;
const RY_E: usize = 1;
const RY_S: usize = 2;
const RY_W: usize = 3;
const RY_FIRST: u8 = 64;
const RY_CONNS: [(usize, usize); 6] = [
    (RY_N, RY_S),
    (RY_E, RY_W),
    (RY_N, RY_E),
    (RY_E, RY_S),
    (RY_S, RY_W),
    (RY_W, RY_N),
];

fn ry_palette_rgba(colour: i64) -> [u8; 4] {
    match colour {
        1 => parse_hex_rgba("#D55E00"),
        2 => parse_hex_rgba("#0072B2"),
        4 => parse_hex_rgba("#F0E442"),
        3 => parse_hex_rgba("#CC79A7"),
        5 => parse_hex_rgba("#E69F00"),
        6 => parse_hex_rgba("#009E73"),
        7 => parse_hex_rgba("#8B5A2B"),
        _ => [228, 228, 231, 255],
    }
}

#[derive(Clone, Debug)]
enum RyCell {
    Empty,
    Rock,
    Source { dir: usize, trains: Vec<i64> },
    Station { needs: Vec<i64> },
}

#[derive(Clone, Debug)]
struct RyTrain {
    id: usize,
    r: isize,
    c: isize,
    dir: usize,
    colour: i64,
    via: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RyOutcome {
    Running,
    Solved,
    Failed,
}

struct RyRun {
    rows: usize,
    cols: usize,
    cells: Vec<RyCell>,
    tracks: Vec<u8>,
    trains: Vec<RyTrain>,
    needs: Vec<Vec<i64>>,
    sent: Vec<usize>,
    switched: Vec<bool>,
    tick: usize,
    next_id: usize,
    outcome: RyOutcome,
    crashes: Vec<(usize, usize)>,
    wrong: Vec<(usize, usize)>,
}

impl RyRun {
    fn new(rows: usize, cols: usize, cells: Vec<RyCell>, tracks: Vec<u8>) -> Self {
        let needs = cells
            .iter()
            .map(|c| match c {
                RyCell::Station { needs } => needs.clone(),
                _ => Vec::new(),
            })
            .collect();
        let sent = vec![0; cells.len()];
        let switched = tracks.iter().map(|&m| (m & RY_FIRST) != 0).collect();
        Self {
            rows,
            cols,
            cells,
            tracks,
            trains: Vec::new(),
            needs,
            sent,
            switched,
            tick: 0,
            next_id: 0,
            outcome: RyOutcome::Running,
            crashes: Vec::new(),
            wrong: Vec::new(),
        }
    }

    fn route(&mut self, i: usize, entry: usize) -> Option<(usize, usize)> {
        let mask = self.tracks[i];
        let mut opts = Vec::new();
        for (b, &(a, z)) in RY_CONNS.iter().enumerate() {
            if (mask & (1 << b)) == 0 {
                continue;
            }
            if a == entry {
                opts.push((b, z));
            } else if z == entry {
                opts.push((b, a));
            }
        }
        if opts.is_empty() {
            return None;
        }
        if opts.len() == 1 {
            return Some(opts[0]);
        }
        let pick = opts[if self.switched[i] { 1 } else { 0 }];
        self.switched[i] = !self.switched[i];
        Some(pick)
    }

    fn step_tick(&mut self) {
        if self.outcome != RyOutcome::Running {
            return;
        }
        if self.tick % 2 == 0 {
            for i in 0..self.cells.len() {
                if let RyCell::Source { dir, ref trains } = self.cells[i] {
                    if let Some(&colour) = trains.get(self.sent[i]) {
                        let id = self.next_id;
                        self.next_id += 1;
                        self.trains.push(RyTrain {
                            id,
                            r: (i / self.cols) as isize,
                            c: (i % self.cols) as isize,
                            dir,
                            colour,
                            via: 255,
                        });
                        self.sent[i] += 1;
                    }
                }
            }
        }
        self.tick += 1;

        let prev_trains = std::mem::take(&mut self.trains);
        let mut alive: Vec<RyTrain> = Vec::new();
        let mut moved_from: Vec<(isize, isize)> = Vec::new();

        for tr in prev_trains {
            let (nr, nc) = ry_step(tr.r, tr.c, tr.dir);
            if nr < 0 || nc < 0 || nr >= self.rows as isize || nc >= self.cols as isize {
                self.crashes.push((tr.r.max(0) as usize, tr.c.max(0) as usize));
                continue;
            }
            let idx = nr as usize * self.cols + nc as usize;
            match self.cells[idx] {
                RyCell::Rock | RyCell::Source { .. } => {
                    self.crashes.push((nr as usize, nc as usize));
                }
                RyCell::Station { .. } => {
                    if let Some(pos) = self.needs[idx].iter().position(|&c| c == tr.colour) {
                        self.needs[idx].remove(pos);
                    } else {
                        self.wrong.push((nr as usize, nc as usize));
                    }
                }
                RyCell::Empty => {
                    if let Some((via, next_dir)) = self.route(idx, (tr.dir + 2) % 4) {
                        alive.push(RyTrain {
                            id: tr.id,
                            r: nr,
                            c: nc,
                            dir: next_dir,
                            colour: tr.colour,
                            via,
                        });
                        moved_from.push((tr.r, tr.c));
                    } else {
                        self.crashes.push((nr as usize, nc as usize));
                    }
                }
            }
        }

        let mut dead = vec![false; alive.len()];
        for a in 0..alive.len() {
            for b in (a + 1)..alive.len() {
                if alive[a].r == moved_from[b].0
                    && alive[a].c == moved_from[b].1
                    && alive[b].r == moved_from[a].0
                    && alive[b].c == moved_from[a].1
                {
                    dead[a] = true;
                    dead[b] = true;
                    self.crashes
                        .push((alive[a].r as usize, alive[a].c as usize));
                }
            }
        }

        let mut merged: Vec<Option<RyTrain>> = Vec::new();
        for (k, tr) in alive.into_iter().enumerate() {
            if dead[k] {
                continue;
            }
            if let Some(j) = merged
                .iter()
                .position(|m| m.as_ref().is_some_and(|o| o.r == tr.r && o.c == tr.c))
            {
                let other = merged[j].as_ref().unwrap().clone();
                if other.dir == tr.dir {
                    merged[j] = Some(RyTrain {
                        colour: other.colour | tr.colour,
                        ..other
                    });
                    continue;
                }
                let (oa, oz) = RY_CONNS[other.via.min(5)];
                let (ta, tz) = RY_CONNS[tr.via.min(5)];
                if other.via != tr.via && oa != ta && oz != tz && oa != tz && oz != ta {
                    merged.push(Some(tr));
                    continue;
                }
                merged[j] = None;
                self.crashes.push((tr.r as usize, tr.c as usize));
            } else {
                merged.push(Some(tr));
            }
        }
        self.trains = merged.into_iter().flatten().collect();

        let all_sent = self.cells.iter().enumerate().all(|(i, c)| match c {
            RyCell::Source { trains, .. } => self.sent[i] >= trains.len(),
            _ => true,
        });
        if all_sent && self.trains.is_empty() {
            let clean = self.crashes.is_empty()
                && self.wrong.is_empty()
                && self.needs.iter().all(|n| n.is_empty());
            self.outcome = if clean {
                RyOutcome::Solved
            } else {
                RyOutcome::Failed
            };
        } else if self.tick >= 400 {
            self.outcome = RyOutcome::Failed;
        }
    }
}

fn ry_step(r: isize, c: isize, edge: usize) -> (isize, isize) {
    match edge {
        RY_N => (r - 1, c),
        RY_E => (r, c + 1),
        RY_S => (r + 1, c),
        _ => (r, c - 1),
    }
}

fn ry_bit(a: usize, b: usize) -> u8 {
    for (i, &(x, y)) in RY_CONNS.iter().enumerate() {
        if (x == a && y == b) || (x == b && y == a) {
            return 1 << i;
        }
    }
    0
}

fn ry_is_switch(mask: u8) -> bool {
    let used: Vec<(usize, usize)> = RY_CONNS
        .iter()
        .enumerate()
        .filter(|(b, _)| (mask & (1 << b)) != 0)
        .map(|(_, &pair)| pair)
        .collect();
    used.len() == 2
        && (used[0].0 == used[1].0
            || used[0].0 == used[1].1
            || used[0].1 == used[1].0
            || used[0].1 == used[1].1)
}

fn ry_decode_tracks(text: &str, size: usize) -> Vec<u8> {
    let mut tracks = vec![0u8; size];
    for part in text.split(',') {
        if let Some((is, ms)) = part.split_once(':') {
            if let (Ok(i), Ok(m)) = (is.trim().parse::<usize>(), ms.trim().parse::<u8>()) {
                if i < size {
                    tracks[i] = m;
                }
            }
        }
    }
    tracks
}

fn ry_encode_tracks(tracks: &[u8]) -> String {
    tracks
        .iter()
        .enumerate()
        .filter_map(|(i, &m)| if m != 0 { Some(format!("{i}:{m}")) } else { None })
        .collect::<Vec<_>>()
        .join(",")
}

fn ry_board_key(level: i64, rows: usize, cols: usize, cells: &[RyCell]) -> String {
    let parts: Vec<String> = cells
        .iter()
        .map(|c| match c {
            RyCell::Empty => "empty".into(),
            RyCell::Rock => "rock".into(),
            RyCell::Source { dir, trains } => {
                let ts = trains.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(".");
                format!("source:{dir}:{ts}")
            }
            RyCell::Station { needs } => {
                let ns = needs.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(".");
                format!("station:{ns}")
            }
        })
        .collect();
    format!("{level}:{rows}x{cols}:{}", parts.join(","))
}

fn ry_edge_pt(r: usize, c: usize, edge: usize, tile: f32) -> (f32, f32) {
    let x = c as f32 * tile;
    let y = r as f32 * tile;
    let h = tile * 0.5;
    match edge {
        RY_N => (x + h, y),
        RY_E => (x + tile, y + h),
        RY_S => (x + h, y + tile),
        _ => (x, y + h),
    }
}

fn ry_mid_local(edge: usize, tile: f32) -> (f32, f32) {
    let h = tile * 0.5;
    match edge {
        RY_N => (h, 0.0),
        RY_S => (h, tile),
        RY_E => (tile, h),
        _ => (0.0, h),
    }
}

fn ry_along(r: isize, c: isize, from: usize, to: usize, u: f32, tile: f32) -> (f32, f32) {
    let (x0, y0) = ry_mid_local(from, tile);
    let (x2, y2) = ry_mid_local(to, tile);
    let h = tile * 0.5;
    let v = 1.0 - u;
    (
        c as f32 * tile + v * v * x0 + 2.0 * u * v * h + u * u * x2,
        r as f32 * tile + v * v * y0 + 2.0 * u * v * h + u * u * y2,
    )
}

fn ry_point_on(t: &RyTrain, u: f32, tile: f32) -> (f32, f32) {
    let h = tile * 0.5;
    if t.via == 255 {
        let k = (u - 0.5).max(0.0) * 2.0;
        let (ex, ey) = ry_mid_local(t.dir, tile);
        return (
            t.c as f32 * tile + h + (ex - h) * k,
            t.r as f32 * tile + h + (ey - h) * k,
        );
    }
    let (a, b) = RY_CONNS[t.via.min(5)];
    let from = if a == t.dir { b } else { a };
    ry_along(t.r, t.c, from, t.dir, u, tile)
}

fn ry_came_from(t: &RyTrain, before: &HashMap<usize, RyTrain>) -> RyTrain {
    if let Some(known) = before.get(&t.id) {
        return known.clone();
    }
    let (a, b) = RY_CONNS[t.via.min(5)];
    let entry = if a == t.dir { b } else { a };
    let (r, c) = ry_step(t.r, t.c, entry);
    RyTrain {
        id: t.id,
        r,
        c,
        dir: (entry + 2) % 4,
        colour: t.colour,
        via: 255,
    }
}

/// Exact Okabe-Ito shapes from `railyard-board.svelte` with crisp `#0b0d12` outlines!
fn draw_ry_symbol(buf: &mut CanvasBuf, colour: i64, cx: f32, cy: f32, s: f32) {
    let fill = ry_palette_rgba(colour);
    let outline = [11, 13, 18, 255];
    match colour {
        1 => {
            // Triangle (Vermilion)
            let pts = [
                (cx, cy - s),
                (cx + s * 0.9, cy + s * 0.7),
                (cx - s * 0.9, cy + s * 0.7),
            ];
            buf.fill_polygon(&pts, fill);
            buf.stroke_polygon(&pts, 2.0, outline);
        }
        2 => {
            // Circle (Blue)
            buf.fill_circle(cx, cy, s, fill);
            buf.stroke_circle(cx, cy, s, 2.0, outline);
        }
        4 => {
            // Square (Yellow)
            let h = s * 0.8;
            let pts = [
                (cx - h, cy - h),
                (cx + h, cy - h),
                (cx + h, cy + h),
                (cx - h, cy + h),
            ];
            buf.fill_polygon(&pts, fill);
            buf.stroke_polygon(&pts, 2.0, outline);
        }
        3 => {
            // Diamond (Purple)
            let pts = [(cx, cy - s), (cx + s, cy), (cx, cy + s), (cx - s, cy)];
            buf.fill_polygon(&pts, fill);
            buf.stroke_polygon(&pts, 2.0, outline);
        }
        5 => {
            // 5-Point Star (Orange)
            let mut pts = Vec::with_capacity(10);
            for k in 0..10 {
                let rad = if k % 2 == 0 { s } else { s * 0.45 };
                let ang = (std::f32::consts::PI / 5.0) * k as f32 - std::f32::consts::FRAC_PI_2;
                pts.push((cx + ang.cos() * rad, cy + ang.sin() * rad));
            }
            buf.fill_polygon(&pts, fill);
            buf.stroke_polygon(&pts, 1.8, outline);
        }
        6 => {
            // Plus (Green)
            let t = s * 0.35;
            let pts = [
                (cx - t, cy - s),
                (cx + t, cy - s),
                (cx + t, cy - t),
                (cx + s, cy - t),
                (cx + s, cy + t),
                (cx + t, cy + t),
                (cx + t, cy + s),
                (cx - t, cy + s),
                (cx - t, cy + t),
                (cx - s, cy + t),
                (cx - s, cy - t),
                (cx - t, cy - t),
            ];
            buf.fill_polygon(&pts, fill);
            buf.stroke_polygon(&pts, 1.8, outline);
        }
        _ => {
            // Cross (Brown)
            let t = s * 0.3;
            let pts = [
                (cx - s, cy - s + t),
                (cx - s + t, cy - s),
                (cx, cy - t),
                (cx + s - t, cy - s),
                (cx + s, cy - s + t),
                (cx + t, cy),
                (cx + s, cy + s - t),
                (cx + s - t, cy + s),
                (cx, cy + t),
                (cx - s + t, cy + s),
                (cx - s, cy + s - t),
                (cx - t, cy),
            ];
            buf.fill_polygon(&pts, fill);
            buf.stroke_polygon(&pts, 1.8, outline);
        }
    }
}

fn render_railyard_rgba(
    cw: u32,
    ch: u32,
    rows: usize,
    cols: usize,
    cells: &[RyCell],
    tracks: &[u8],
    needs_override: Option<&[Vec<i64>]>,
    sprites: &[(f32, f32, i64)],
    crashes: &[(usize, usize)],
    wrong: &[(usize, usize)],
) -> Vec<u8> {
    let mut buf = CanvasBuf::new(cw, ch, [12, 12, 15, 255]);
    let tile = cw as f32 / cols as f32;
    let sc = tile / 60.0;

    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            let ox = c as f32 * tile;
            let oy = r as f32 * tile;
            let pad = (1.5 * sc).round() as i32;
            let tw = (tile - 3.0 * sc).round() as i32;
            let rx = (6.0 * sc).round() as i32;
            let tile_bg = if matches!(cells[idx], RyCell::Rock) {
                [63, 63, 70, 255] // #3f3f46
            } else {
                [24, 24, 27, 255] // #18181b
            };
            buf.fill_rounded_rect(ox as i32 + pad, oy as i32 + pad, tw, tw, rx, tile_bg);

            match &cells[idx] {
                RyCell::Rock => {
                    // Exact mountain silhouette polygon from railyard-board.svelte
                    let pts = [
                        (ox + 16.0 * sc, oy + 40.0 * sc),
                        (ox + 24.0 * sc, oy + 20.0 * sc),
                        (ox + 34.0 * sc, oy + 28.0 * sc),
                        (ox + 44.0 * sc, oy + 18.0 * sc),
                        (ox + 46.0 * sc, oy + 42.0 * sc),
                    ];
                    buf.fill_polygon(&pts, [82, 82, 91, 255]); // #52525b
                }
                RyCell::Source { dir, trains: queue } => {
                    let colour = *queue.first().unwrap_or(&1);
                    let col = ry_palette_rgba(colour);
                    let b_pad = (8.0 * sc).round() as i32;
                    let b_sz = (tile - 16.0 * sc).round() as i32;
                    buf.fill_rounded_rect(
                        ox as i32 + b_pad,
                        oy as i32 + b_pad,
                        b_sz,
                        b_sz,
                        (8.0 * sc).round() as i32,
                        [col[0], col[1], col[2], 76],
                    );
                    buf.stroke_rounded_rect(
                        ox as i32 + b_pad,
                        oy as i32 + b_pad,
                        b_sz,
                        b_sz,
                        (8.0 * sc).round() as i32,
                        3.0 * sc,
                        col,
                    );
                    let cx = ox + tile * 0.5;
                    let cy = oy + tile * 0.5;
                    let (ex, ey) = ry_edge_pt(r, c, *dir, tile);
                    // Steel exit rail + dashed ties
                    buf.draw_line(cx, cy, ex, ey, 12.0 * sc, [113, 113, 122, 255]);
                    buf.draw_dashed_line(cx, cy, ex, ey, 4.0 * sc, 2.5 * sc, 5.5 * sc, [212, 212, 216, 255]);
                    // Bold white directional arrowhead pointing out `dir`!
                    let ang = match *dir {
                        RY_N => 0.0f32,
                        RY_E => std::f32::consts::FRAC_PI_2,
                        RY_S => std::f32::consts::PI,
                        _ => -std::f32::consts::FRAC_PI_2,
                    };
                    let rot_pt = |px: f32, py: f32| {
                        let dx = px - 30.0;
                        let dy = py - 30.0;
                        let (sa, ca) = ang.sin_cos();
                        (cx + (dx * ca - dy * sa) * sc, cy + (dx * sa + dy * ca) * sc)
                    };
                    let arrow = [rot_pt(30.0, 1.0), rot_pt(41.0, 15.0), rot_pt(19.0, 15.0)];
                    buf.fill_polygon(&arrow, [244, 244, 245, 255]);
                    buf.stroke_polygon(&arrow, 2.0 * sc, [11, 13, 18, 255]);
                    // Central shape symbol
                    draw_ry_symbol(&mut buf, colour, cx, cy, 10.0 * sc);
                    if queue.len() > 1 {
                        buf.draw_text_centered(
                            (ox + tile - 14.0 * sc) as i32,
                            (oy + 14.0 * sc) as i32,
                            &format!("X{}", queue.len()),
                            2,
                            [244, 244, 245, 255],
                        );
                    }
                }
                RyCell::Station { needs } => {
                    let wants = needs_override
                        .and_then(|o| o.get(idx))
                        .map(|v| v.as_slice())
                        .unwrap_or(needs.as_slice());
                    let ring_col = if wants.is_empty() {
                        [34, 197, 94, 255] // #22c55e emerald when satisfied!
                    } else {
                        [244, 244, 245, 255] // #f4f4f5
                    };
                    let cx = ox + tile * 0.5;
                    let cy = oy + tile * 0.5;
                    buf.stroke_dashed_circle(cx, cy, tile * 0.5 - 4.0 * sc, 2.0 * sc, 4.0 * sc, 4.0 * sc, ring_col);
                    buf.fill_circle(cx, cy, tile * 0.5 - 9.0 * sc, [11, 13, 18, 255]);
                    buf.stroke_circle(cx, cy, tile * 0.5 - 9.0 * sc, 3.0 * sc, ring_col);
                    let n = wants.len().min(4);
                    let spacing = if n > 2 { 10.0 * sc } else { 14.0 * sc };
                    let sym_sz = if n > 2 { 5.8 * sc } else { 8.5 * sc };
                    for (k, &colour) in wants.iter().take(4).enumerate() {
                        let sx = cx + (k as f32 - (n as f32 - 1.0) * 0.5) * spacing;
                        draw_ry_symbol(&mut buf, colour, sx, cy, sym_sz);
                    }
                }
                RyCell::Empty => {
                    let mask = tracks[idx];
                    if mask != 0 {
                        let used: Vec<usize> = (0..6).filter(|&b| (mask & (1 << b)) != 0).collect();
                        let sw = ry_is_switch(mask);
                        let ordered: Vec<(usize, bool)> = if used.len() == 2 {
                            let (first_t, other) = if (mask & RY_FIRST) != 0 {
                                (used[1], used[0])
                            } else {
                                (used[0], used[1])
                            };
                            vec![(other, sw), (first_t, false)]
                        } else {
                            used.into_iter().map(|b| (b, false)).collect()
                        };
                        let cx = ox + tile * 0.5;
                        let cy = oy + tile * 0.5;
                        for (b, dim) in ordered {
                            let (ea, eb) = RY_CONNS[b];
                            let (x0, y0) = ry_edge_pt(r, c, ea, tile);
                            let (x1, y1) = ry_edge_pt(r, c, eb, tile);
                            let alpha = if dim { 115 } else { 255 };
                            let bed_col = [113, 113, 122, alpha]; // #71717a
                            let tie_col = [212, 212, 216, alpha]; // #d4d4d8
                            if b <= 1 {
                                buf.draw_line(x0, y0, x1, y1, 12.0 * sc, bed_col);
                                buf.draw_dashed_line(x0, y0, x1, y1, 4.0 * sc, 2.5 * sc, 5.5 * sc, tie_col);
                            } else {
                                buf.draw_quad_bezier(x0, y0, cx, cy, x1, y1, 12.0 * sc, bed_col);
                                buf.draw_dashed_quad_bezier(x0, y0, cx, cy, x1, y1, 4.0 * sc, 2.5 * sc, 5.5 * sc, tie_col);
                            }
                        }
                    }
                }
            }
        }
    }

    // Smoothly animated trains (dark backing + Okabe-Ito coloured shape!)
    for &(tx, ty, colour) in sprites {
        buf.fill_circle(tx, ty, 15.0 * sc, [11, 13, 18, 255]);
        draw_ry_symbol(&mut buf, colour, tx, ty, 11.0 * sc);
    }

    // Crash markers (rose ring + X)
    for &(cr, cc) in crashes {
        let cx = (cc as f32 + 0.5) * tile;
        let cy = (cr as f32 + 0.5) * tile;
        let col = [244, 63, 94, 255];
        buf.stroke_circle(cx, cy, 22.0 * sc, 4.0 * sc, col);
        buf.draw_line(cx - 9.0 * sc, cy - 9.0 * sc, cx + 9.0 * sc, cy + 9.0 * sc, 4.0 * sc, col);
        buf.draw_line(cx + 9.0 * sc, cy - 9.0 * sc, cx - 9.0 * sc, cy + 9.0 * sc, 4.0 * sc, col);
    }

    // Wrong station markers (amber dashed ring)
    for &(wr, wc) in wrong {
        let cx = (wc as f32 + 0.5) * tile;
        let cy = (wr as f32 + 0.5) * tile;
        buf.stroke_dashed_circle(cx, cy, 26.0 * sc, 4.0 * sc, 6.0 * sc, 5.0 * sc, [245, 158, 11, 255]);
    }

    buf.px
}

thread_local! {
    static RY_SUBMIT_HOOK: RefCell<Option<(String, String, i64, WorkflowActionHandler)>> =
        const { RefCell::new(None) };
    static RY_TRACK_CACHE: RefCell<HashMap<String, Vec<u8>>> = RefCell::new(HashMap::new());
}

pub fn mount_railyard_board(
    parent: NodeId,
    board_key: &str,
    action_id: &str,
    save_action_id: &str,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    ensure_game_styles();
    let Some(b) = scope.get_nested(board_key) else {
        return;
    };
    let rows = b.get("rows").and_then(|v| v.as_u64()).unwrap_or(5).clamp(3, 8) as usize;
    let cols = b.get("cols").and_then(|v| v.as_u64()).unwrap_or(5).clamp(3, 8) as usize;
    let level_num = b.get("level").and_then(|v| v.as_i64()).unwrap_or(0);
    let init_tracks_str = b.get("tracks").and_then(|v| v.as_str()).unwrap_or("");
    let cells: Vec<RyCell> = b
        .get("cells")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|c| match c.get("kind").and_then(|v| v.as_str()).unwrap_or("empty") {
                    "rock" => RyCell::Rock,
                    "source" => RyCell::Source {
                        dir: c.get("dir").and_then(|v| v.as_u64()).unwrap_or(1) as usize,
                        trains: c
                            .get("trains")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
                            .unwrap_or_default(),
                    },
                    "station" => RyCell::Station {
                        needs: c
                            .get("needs")
                            .and_then(|v| v.as_array())
                            .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
                            .unwrap_or_default(),
                    },
                    _ => RyCell::Empty,
                })
                .collect()
        })
        .unwrap_or_else(|| vec![RyCell::Empty; rows * cols]);

    let (vw, _) = forma_core::viewport_size();
    let target_board = if forma_core::is_mobile_viewport() {
        (vw - 64.0).clamp(260.0, 448.0).round() as u32
    } else {
        448u32
    };
    let cw = target_board;
    let ch = ((target_board as f32 * rows as f32) / cols.max(1) as f32).round() as u32;
    let tile_px_x = cw as f32 / cols.max(1) as f32;
    let tile_px_y = ch as f32 / rows.max(1) as f32;
    let canvas_key = stable_canvas_key("railyard");

    let puzzle_key = ry_board_key(level_num, rows, cols, &cells);
    let server_tracks = ry_decode_tracks(init_tracks_str, rows * cols);
    let init_tracks = RY_TRACK_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(cached) = map.get(&puzzle_key) {
            if cached.len() == rows * cols {
                return cached.clone();
            }
        }
        map.insert(puzzle_key.clone(), server_tracks.clone());
        server_tracks
    });

    update_canvas_rgba(
        canvas_key.clone(),
        cw,
        ch,
        render_railyard_rgba(cw, ch, rows, cols, &cells, &init_tracks, None, &[], &[], &[]),
    );

    let tracks_arc = Arc::new(Mutex::new(init_tracks));
    let last_bit_arc = Arc::new(Mutex::new(vec![0u8; rows * cols]));
    let cells_arc = Arc::new(cells);
    let running_flag = Arc::new(AtomicBool::new(false));
    let alive_flag = Arc::new(AtomicBool::new(true));
    let save_gen = Arc::new(AtomicU64::new(0));
    let tap_gen = Arc::new(AtomicU64::new(0));

    let run_act = interpolate_scope(scope, action_id);
    let save_act = interpolate_scope(scope, save_action_id);
    RY_SUBMIT_HOOK.with(|slot| {
        *slot.borrow_mut() = Some((run_act.clone(), save_act.clone(), level_num, on_action.clone()));
    });

    let running_sig = create_signal(false);
    let outcome_sig = create_signal((String::new(), false)); // (text, solved)

    let wrap = el_col();
    let canvas_node = el_canvas(canvas_key.clone(), cw, ch);
    let legend_box = el_col();
    let legend_keys = el_row();
    let start_dot = el_col();
    let start_lbl = el_text("Start");
    let stn_dot = el_col();
    let stn_lbl = el_text("Station");
    let legend = el_text("Trains leave a start the way its arrow points. Each colour has its own shape. Match the train to its station.");
    let foot = el_row();
    let go_btn = el_row();
    let go_txt = el_text("Go");
    let clear_btn = el_row();
    let clear_txt = el_text("Clear");
    let outcome_lbl = el_text("");

    struct RyDrag {
        path: Vec<usize>,
        moved: bool,
    }
    let drag_rc = Rc::new(RefCell::new(RyDrag {
        path: Vec::new(),
        moved: false,
    }));
    let pending_switch_arc: Arc<Mutex<Option<usize>>> = Arc::new(Mutex::new(None));

    let queue_save = {
        let save_gen = save_gen.clone();
        let alive_flag = alive_flag.clone();
        let tracks_arc = tracks_arc.clone();
        let puzzle_key = puzzle_key.clone();
        Rc::new(move || {
            let encoded = if let Ok(tr) = tracks_arc.lock() {
                RY_TRACK_CACHE.with(|c| {
                    c.borrow_mut().insert(puzzle_key.clone(), tr.clone());
                });
                ry_encode_tracks(&tr)
            } else {
                return;
            };
            let gen = save_gen.fetch_add(1, Ordering::SeqCst) + 1;
            let sg = save_gen.clone();
            let al = alive_flag.clone();
            if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
                return;
            }
            spawn_bg(move || {
                std::thread::sleep(Duration::from_millis(1200));
                if !al.load(Ordering::SeqCst) || sg.load(Ordering::SeqCst) != gen {
                    return;
                }
                forma_core::post_ui_task(move || {
                    RY_SUBMIT_HOOK.with(|slot| {
                        if let Some((_, save_a, lvl, handler)) = slot.borrow().as_ref() {
                            if !save_a.is_empty() {
                                let mut m = HashMap::new();
                                m.insert("tracks".into(), Value::String(encoded));
                                m.insert("level".into(), json!(lvl));
                                handler(save_a.clone(), m);
                            }
                        }
                    });
                });
            });
        })
    };

    let tracks_clear = tracks_arc.clone();
    let cells_clear = cells_arc.clone();
    let ck_clear = canvas_key.clone();
    let run_clear = running_flag.clone();
    let save_clear = queue_save.clone();

    let tracks_go = tracks_arc.clone();
    let cells_go = cells_arc.clone();
    let ck_go = canvas_key.clone();
    let run_go = running_flag.clone();
    let alive_go = alive_flag.clone();
    let save_gen_go = save_gen.clone();

    let tracks_ptr = tracks_arc.clone();
    let last_ptr = last_bit_arc.clone();
    let cells_ptr = cells_arc.clone();
    let ck_ptr = canvas_key.clone();
    let run_ptr = running_flag.clone();
    let save_ptr = queue_save.clone();
    let tap_gen_ptr = tap_gen.clone();
    let alive_ptr = alive_flag.clone();

    with_ui(|ui| {
        ui.add_class(wrap, "wfg::game_col");
        ui.add_class(legend, "wfg::ry_legend_txt");
        ui.add_class(foot, "wfg::ry_foot");
        ui.add_class(go_btn, "wfg::ry_go_btn");
        ui.add_class(clear_btn, "wfg::ry_clear_btn");
        ui.add_class(outcome_lbl, "wfg::ry_ok");

        ui.set_on_pointer(canvas_node, move |kind, lx, ly| {
            if run_ptr.load(Ordering::SeqCst) {
                return;
            }
            let idx_at = |x: f32, y: f32| -> Option<usize> {
                let c = (x / tile_px_x).floor() as isize;
                let r = (y / tile_px_y).floor() as isize;
                if r < 0 || c < 0 || r >= rows as isize || c >= cols as isize {
                    return None;
                }
                Some(r as usize * cols + c as usize)
            };
            let edge_toward = |from: usize, to: usize| -> Option<usize> {
                let (ar, ac) = (from / cols, from % cols);
                let (br, bc) = (to / cols, to % cols);
                if br + 1 == ar && bc == ac {
                    Some(RY_N)
                } else if br == ar + 1 && bc == ac {
                    Some(RY_S)
                } else if bc == ac + 1 && br == ar {
                    Some(RY_E)
                } else if bc + 1 == ac && br == ar {
                    Some(RY_W)
                } else {
                    None
                }
            };
            let extend_one = |d: &mut RyDrag, ni: usize| {
                if d.path.is_empty() {
                    return;
                }
                let last = *d.path.last().unwrap();
                if ni == last {
                    return;
                }
                if d.path.len() >= 2 && d.path[d.path.len() - 2] == ni {
                    d.path.pop();
                    return;
                }
                if edge_toward(last, ni).is_none() {
                    return;
                }
                d.moved = true;
                d.path.push(ni);
                if d.path.len() >= 3 {
                    let mid = d.path[d.path.len() - 2];
                    if matches!(cells_ptr[mid], RyCell::Empty) {
                        if let (Some(a), Some(b)) = (
                            edge_toward(mid, d.path[d.path.len() - 3]),
                            edge_toward(mid, ni),
                        ) {
                            if a != b {
                                let conn = ry_bit(a, b);
                                if let (Ok(mut tr), Ok(mut lb)) =
                                    (tracks_ptr.lock(), last_ptr.lock())
                                {
                                    if (tr[mid] & conn) == 0 {
                                        let cur = tr[mid] & !RY_FIRST;
                                        let cnt = cur.count_ones();
                                        tr[mid] = if cnt >= 2 {
                                            lb[mid] | conn
                                        } else {
                                            cur | conn
                                        };
                                        lb[mid] = conn;
                                    }
                                }
                            }
                        }
                    }
                }
            };

            let mut d = drag_rc.borrow_mut();
            match kind {
                PointerEventKind::Down => {
                    outcome_sig.set((String::new(), false));
                    d.path.clear();
                    d.moved = false;
                    if let Some(i) = idx_at(lx, ly) {
                        d.path.push(i);
                    }
                }
                PointerEventKind::Move => {
                    if d.path.is_empty() {
                        return;
                    }
                    let Some(i) = idx_at(lx, ly) else {
                        return;
                    };
                    let last = *d.path.last().unwrap();
                    if i == last {
                        return;
                    }
                    let (ar, ac) = ((last / cols) as isize, (last % cols) as isize);
                    let (br, bc) = ((i / cols) as isize, (i % cols) as isize);
                    let dr = br - ar;
                    let dc = bc - ac;
                    if (ar == br) != (ac == bc) {
                        let steps = dr.abs() + dc.abs();
                        for s in 1..=steps {
                            let r = (ar + dr.signum() * s) as usize;
                            let c = (ac + dc.signum() * s) as usize;
                            extend_one(&mut d, r * cols + c);
                        }
                    } else if dr.abs() == 1 && dc.abs() == 1 {
                        // Smooth L-corner interpolation so fast corner drags never skip a turn!
                        let prev_horz = d.path.len() >= 2
                            && (d.path[d.path.len() - 2] / cols) == (last / cols);
                        let corner = if prev_horz {
                            (ar as usize) * cols + (bc as usize)
                        } else {
                            (br as usize) * cols + (ac as usize)
                        };
                        extend_one(&mut d, corner);
                        extend_one(&mut d, i);
                    }
                    if let Ok(tr) = tracks_ptr.lock() {
                        update_canvas_rgba(
                            ck_ptr.clone(),
                            cw,
                            ch,
                            render_railyard_rgba(cw, ch, rows, cols, &cells_ptr, &tr, None, &[], &[], &[]),
                        );
                    }
                }
                PointerEventKind::Up => {
                    if d.path.is_empty() {
                        return;
                    }
                    let first_i = d.path[0];
                    let moved = d.moved;
                    d.path.clear();
                    d.moved = false;
                    if !moved && matches!(cells_ptr[first_i], RyCell::Empty) {
                        let cur = tracks_ptr.lock().map(|g| g[first_i]).unwrap_or(0);
                        if cur != 0 {
                            let was_pending = pending_switch_arc
                                .lock()
                                .ok()
                                .and_then(|g| *g)
                                == Some(first_i);
                            if was_pending {
                                // Second tap on a switch within 300ms -> flip FIRST branch!
                                tap_gen_ptr.fetch_add(1, Ordering::SeqCst);
                                if let Ok(mut ps) = pending_switch_arc.lock() {
                                    *ps = None;
                                }
                                if let Ok(mut tr) = tracks_ptr.lock() {
                                    tr[first_i] ^= RY_FIRST;
                                    update_canvas_rgba(
                                        ck_ptr.clone(),
                                        cw,
                                        ch,
                                        render_railyard_rgba(
                                            cw, ch, rows, cols, &cells_ptr, &tr, None, &[], &[], &[],
                                        ),
                                    );
                                }
                                save_ptr();
                                return;
                            }
                            if !ry_is_switch(cur) {
                                if let Ok(mut ps) = pending_switch_arc.lock() {
                                    *ps = None;
                                }
                                if let Ok(mut tr) = tracks_ptr.lock() {
                                    tr[first_i] = 0;
                                    update_canvas_rgba(
                                        ck_ptr.clone(),
                                        cw,
                                        ch,
                                        render_railyard_rgba(
                                            cw, ch, rows, cols, &cells_ptr, &tr, None, &[], &[], &[],
                                        ),
                                    );
                                }
                                save_ptr();
                                return;
                            }
                            // Switch tile: wait 300ms for a possible second tap (flip); else clear!
                            if let Ok(mut ps) = pending_switch_arc.lock() {
                                *ps = Some(first_i);
                            }
                            let tg = tap_gen_ptr.fetch_add(1, Ordering::SeqCst) + 1;
                            let tg_arc = tap_gen_ptr.clone();
                            let al_arc = alive_ptr.clone();
                            let tr_arc = tracks_ptr.clone();
                            let cells_c = cells_ptr.clone();
                            let ck_c = ck_ptr.clone();
                            let ps_arc = pending_switch_arc.clone();
                            let pkey_c = puzzle_key.clone();
                            spawn_bg(move || {
                                std::thread::sleep(Duration::from_millis(300));
                                if !al_arc.load(Ordering::SeqCst) || tg_arc.load(Ordering::SeqCst) != tg {
                                    return;
                                }
                                if let Ok(mut ps) = ps_arc.lock() {
                                    *ps = None;
                                }
                                let encoded_opt = if let Ok(mut tr) = tr_arc.lock() {
                                    tr[first_i] = 0;
                                    update_canvas_rgba(
                                        ck_c.clone(),
                                        cw,
                                        ch,
                                        render_railyard_rgba(
                                            cw, ch, rows, cols, &cells_c, &tr, None, &[], &[], &[],
                                        ),
                                    );
                                    Some((tr.clone(), ry_encode_tracks(&tr)))
                                } else {
                                    None
                                };
                                if let Some((tr_vec, encoded)) = encoded_opt {
                                    forma_core::post_ui_task(move || {
                                        RY_TRACK_CACHE.with(|c| {
                                            c.borrow_mut().insert(pkey_c, tr_vec);
                                        });
                                        RY_SUBMIT_HOOK.with(|slot| {
                                            if let Some((_, save_a, lvl, handler)) = slot.borrow().as_ref() {
                                                if !save_a.is_empty() {
                                                    let mut m = HashMap::new();
                                                    m.insert("tracks".into(), Value::String(encoded));
                                                    m.insert("level".into(), json!(lvl));
                                                    handler(save_a.clone(), m);
                                                }
                                            }
                                        });
                                    });
                                }
                            });
                            return;
                        }
                    }
                    if moved {
                        save_ptr();
                    }
                }
            }
        });

        ui.set_on_press(clear_btn, move || {
            if run_clear.load(Ordering::SeqCst) {
                return;
            }
            if let Ok(mut tr) = tracks_clear.lock() {
                tr.fill(0);
                update_canvas_rgba(
                    ck_clear.clone(),
                    cw,
                    ch,
                    render_railyard_rgba(cw, ch, rows, cols, &cells_clear, &tr, None, &[], &[], &[]),
                );
            }
            outcome_sig.set((String::new(), false));
            save_clear();
        });

        ui.set_on_press(go_btn, move || {
            if run_go.swap(true, Ordering::SeqCst) {
                return;
            }
            // Cancel any pending debounced save
            save_gen_go.fetch_add(1, Ordering::SeqCst);
            let snapshot_tracks = tracks_go
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| vec![0; rows * cols]);
            let encoded = ry_encode_tracks(&snapshot_tracks);
            let cells_cloned = (*cells_go).clone();
            let ck = ck_go.clone();
            let run_flag = run_go.clone();
            let alive = alive_go.clone();
            running_sig.set(true);
            outcome_sig.set((String::new(), false));

            spawn_bg(move || {
                let tick_ms = 320.0f32;
                let tile_f = tile_px_x;
                let mut sim = RyRun::new(rows, cols, cells_cloned.clone(), snapshot_tracks.clone());
                let mut before_map: HashMap<usize, RyTrain> = HashMap::new();
                let mut after_vec: Vec<RyTrain> = Vec::new();
                let mut last_tick = Instant::now() - Duration::from_millis(320);

                while alive.load(Ordering::SeqCst) {
                    if last_tick.elapsed().as_secs_f32() * 1000.0 >= tick_ms {
                        if sim.outcome != RyOutcome::Running {
                            break;
                        }
                        before_map = sim.trains.iter().map(|t| (t.id, t.clone())).collect();
                        sim.step_tick();
                        after_vec = sim.trains.clone();
                        last_tick = Instant::now();
                    }

                    let f = ((last_tick.elapsed().as_secs_f32() * 1000.0) / tick_ms).clamp(0.0, 1.0);
                    let mut sprites: Vec<(f32, f32, i64)> = Vec::new();
                    for t in &after_vec {
                        let (x, y) = if f < 0.5 {
                            ry_point_on(&ry_came_from(t, &before_map), 0.5 + f, tile_f)
                        } else {
                            ry_point_on(t, f - 0.5, tile_f)
                        };
                        sprites.push((x, y, t.colour));
                    }
                    for t in before_map.values() {
                        if after_vec.iter().any(|a| a.id == t.id) {
                            continue;
                        }
                        if f < 0.5 {
                            let (x, y) = ry_point_on(t, 0.5 + f, tile_f);
                            sprites.push((x, y, t.colour));
                        } else {
                            let (nr, nc) = ry_step(t.r, t.c, t.dir);
                            if nr >= 0 && nc >= 0 && nr < rows as isize && nc < cols as isize {
                                let (x, y) = ry_along(nr, nc, (t.dir + 2) % 4, t.dir, f - 0.5, tile_f);
                                sprites.push((x, y, t.colour));
                            }
                        }
                    }

                    let rgba = render_railyard_rgba(
                        cw,
                        ch,
                        rows,
                        cols,
                        &cells_cloned,
                        &snapshot_tracks,
                        Some(&sim.needs),
                        &sprites,
                        &sim.crashes,
                        &sim.wrong,
                    );
                    update_canvas_rgba(ck.clone(), cw, ch, rgba);

                    if sim.outcome != RyOutcome::Running && f >= 0.99 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(16));
                }

                let solved = sim.outcome == RyOutcome::Solved;
                let msg = if solved {
                    "All trains home!".to_string()
                } else {
                    let mut parts = Vec::new();
                    if !sim.crashes.is_empty() {
                        parts.push(if sim.crashes.len() == 1 {
                            "1 crash".to_string()
                        } else {
                            format!("{} crashes", sim.crashes.len())
                        });
                    }
                    if !sim.wrong.is_empty() {
                        parts.push(if sim.wrong.len() == 1 {
                            "1 wrong station".to_string()
                        } else {
                            format!("{} wrong stations", sim.wrong.len())
                        });
                    }
                    if parts.is_empty() {
                        "Some stations are still waiting.".to_string()
                    } else {
                        parts.join(", ")
                    }
                };
                let msg_preview = msg.clone();
                forma_core::post_ui_task(move || {
                    outcome_sig.set((msg_preview, solved));
                });

                // Hold outcome frame for 700ms (matching railyard-board.svelte), then submit!
                std::thread::sleep(Duration::from_millis(700));
                run_flag.store(false, Ordering::SeqCst);
                let final_rgba = render_railyard_rgba(
                    cw,
                    ch,
                    rows,
                    cols,
                    &cells_cloned,
                    &snapshot_tracks,
                    None,
                    &[],
                    &sim.crashes,
                    &sim.wrong,
                );
                update_canvas_rgba(ck.clone(), cw, ch, final_rgba);
                forma_core::post_ui_task(move || {
                    running_sig.set(false);
                    RY_SUBMIT_HOOK.with(|slot| {
                        if let Some((run_a, _, lvl, handler)) = slot.borrow().as_ref() {
                            if !run_a.is_empty() {
                                let mut m = HashMap::new();
                                m.insert("tracks".into(), Value::String(encoded));
                                m.insert("level".into(), json!(lvl));
                                handler(run_a.clone(), m);
                            }
                        }
                    });
                });
            });
        });

        ui.append_child(wrap, canvas_node);
        ui.add_class(legend_box, "wfg::ry_legend_box");
        ui.add_class(legend_keys, "wfg::ry_legend_keys");
        ui.add_class(start_dot, "wfg::ry_dot_start");
        ui.add_class(stn_dot, "wfg::ry_dot_stn");
        ui.add_class(start_lbl, "wfg::meta");
        ui.add_class(stn_lbl, "wfg::meta");
        ui.append_child(legend_keys, start_dot);
        ui.append_child(legend_keys, start_lbl);
        ui.append_child(legend_keys, stn_dot);
        ui.append_child(legend_keys, stn_lbl);
        ui.append_child(legend_box, legend_keys);
        ui.append_child(legend_box, legend);
        ui.append_child(wrap, legend_box);
        ui.append_child(go_btn, go_txt);
        ui.append_child(clear_btn, clear_txt);
        ui.append_child(foot, go_btn);
        ui.append_child(foot, clear_btn);
        ui.append_child(wrap, foot);
        ui.append_child(wrap, outcome_lbl);
        ui.append_child(parent, wrap);
    });

    create_effect(move || {
        let is_running = running_sig.get();
        let (msg, solved) = outcome_sig.get();
        with_ui(|ui| {
            ui.set_text(go_txt, if is_running { "Running…" } else { "Go" }.into());
            ui.set_text(outcome_lbl, msg);
            ui.add_class(outcome_lbl, if solved { "wfg::ry_ok" } else { "wfg::ry_err" });
        });
    });

    on_cleanup(move || {
        alive_flag.store(false, Ordering::SeqCst);
    });
}
