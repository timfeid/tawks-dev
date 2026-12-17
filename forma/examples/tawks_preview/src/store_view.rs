//! 1:1 Native Forma `Store` (`/store`) & `Customize` (`/customize` — 5 tabs:
//! Card, Character, Chat, Lobby, Profile page) + `Keepsakes` backed live by
//! `rspc/store_products`, `rspc/store_wallet`, `rspc/store_purchase`, and `rspc/store_equip`.

use forma_core::{
    create_effect, create_signal, el_button, el_canvas, el_col, el_icon, el_image, el_input,
    el_row, el_scroll, el_stack, el_text, on_cleanup, update_canvas_rgba, with_ui, Align, Color,
    Corners, Edges, FontFamily, Justify, NodeId, Overflow, Signal, Size, StylePatch, StyleRule,
    StyleSheet, VariantBlock,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static STORE_ANIM_GEN: AtomicU64 = AtomicU64::new(0);
static STORE_ANIM_TARGET: OnceLock<Mutex<Option<(String, String, String)>>> = OnceLock::new();

fn set_store_anim_target(target: Option<(String, String, String)>) {
    if let Ok(mut g) = STORE_ANIM_TARGET.get_or_init(|| Mutex::new(None)).lock() {
        *g = target;
    }
}

fn get_store_anim_target() -> Option<(String, String, String)> {
    STORE_ANIM_TARGET
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
}

pub struct StoreView;

pub struct StoreViewProps {
    pub tickets: Signal<u32>,
    pub settings_open: Signal<bool>,
    pub settings_tab: Signal<String>,
    pub active_channel: Signal<String>,
    pub show_userlist: Signal<bool>,
}

pub struct CustomizeView;

pub struct CustomizeViewProps {
    pub active_channel: Signal<String>,
    pub show_userlist: Signal<bool>,
}

pub struct ProfileCharView;

pub struct ProfileCharViewProps {
    pub user_id: forma_core::Prop<String>,
    pub display_name: forma_core::Prop<String>,
    pub is_bot: forma_core::Prop<bool>,
}

pub struct ProfileBannerView;

pub struct ProfileBannerViewProps {
    pub user_id: forma_core::Prop<String>,
    pub is_gold: forma_core::Prop<bool>,
}

fn ensure_store_styles() {
    if with_ui(|ui| ui.has_rule("stv::pane")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "stv::pane",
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
            class: "stv::top_bar",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(56.0)),
                pad: Some(Edges::xy(10.0, 16.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::tab_pill_wrap",
            base: StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 10)),
                border_color: Some(Color::rgba(255, 255, 255, 18)),
                border_width: Some(1.0),
                radius: Some(Corners::all(999.0)),
                pad: Some(Edges::all(4.0)),
                gap: Some(4.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::tab_pill",
            base: StylePatch {
                pad: Some(Edges::xy(6.0, 16.0)),
                radius: Some(Corners::all(999.0)),
                font_size: Some(13.0),
                font_weight: Some(600),
                color: Some(Color::rgb(161, 161, 170)),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.96),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgb(57, 255, 20)),
                    color: Some(Color::rgb(9, 9, 11)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::scroll",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(8.0, 36.0, 32.0, 36.0)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    pad: Some(Edges::trbl(8.0, 14.0, 28.0, 14.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::body",
            base: StylePatch {
                w: Some(Size::Fill),
                max_w: Some(1240.0),
                gap: Some(16.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hdr_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(4.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hdr_row",
            base: StylePatch {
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
            class: "stv::hdr_ico",
            base: StylePatch {
                w: Some(Size::Px(22.0)),
                h: Some(Size::Px(22.0)),
                color: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hdr_title",
            base: StylePatch {
                font_size: Some(24.0),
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
            class: "stv::hdr_sub",
            base: StylePatch {
                font_size: Some(13.5),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::pucklab_hero",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgb(11, 41, 48)),
                border_color: Some(Color::rgba(34, 211, 238, 60)),
                border_width: Some(1.0),
                radius: Some(Corners::all(18.0)),
                pad: Some(Edges::all(26.0)),
                gap: Some(20.0),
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
            class: "stv::hero_left",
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
            class: "stv::eyebrow",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(11.0),
                font_weight: Some(700),
                tracking: Some(1.2),
                color: Some(Color::rgb(103, 232, 249)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hero_title",
            base: StylePatch {
                font_size: Some(32.0),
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
            class: "stv::hero_desc",
            base: StylePatch {
                font_size: Some(13.5),
                color: Some(Color::rgb(203, 213, 225)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hero_perk",
            base: StylePatch {
                font_size: Some(12.5),
                color: Some(Color::rgb(148, 163, 184)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::cta_btn",
            base: StylePatch {
                pad: Some(Edges::xy(10.0, 18.0)),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgb(57, 255, 20)),
                color: Some(Color::rgb(9, 9, 11)),
                font_size: Some(13.5),
                font_weight: Some(800),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(88, 255, 58)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::guest_card",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 20)),
                border_width: Some(1.0),
                radius: Some(Corners::all(16.0)),
                pad: Some(Edges::all(22.0)),
                gap: Some(10.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::guest_title",
            base: StylePatch {
                font_size: Some(18.0),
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
            class: "stv::browse_shell",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(0.0, 28.0, 0.0, 28.0)),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::content_host",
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
            class: "stv::catalog_scroll",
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
            class: "stv::detail_host",
            base: StylePatch {
                w: Some(Size::Px(324.0)),
                h: Some(Size::Fill),
                align: Some(Align::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::catalog_split",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                gap: Some(16.0),
                align: Some(Align::Stretch),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_panel",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(1.0)),
                bg: Some(Color::rgb(18, 18, 22)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                border_width: Some(1.0),
                radius: Some(Corners::all(14.0)),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_thumb_stack",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(220.0)),
                radius: Some(Corners::new(13.0, 13.0, 0.0, 0.0)),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_thumb",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(220.0)),
                radius: Some(Corners::new(13.0, 13.0, 0.0, 0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_title",
            base: StylePatch {
                font_size: Some(18.0),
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
            class: "stv::detail_sec_btn",
            base: StylePatch {
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::xy(0.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 12)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                font_size: Some(12.5),
                font_weight: Some(600),
                color: Some(Color::rgb(244, 244, 245)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 22)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_full_btn",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(34.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 8)),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
                border_width: Some(1.0),
                font_size: Some(12.0),
                font_weight: Some(600),
                color: Some(Color::rgb(228, 228, 231)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 18)),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.98),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::thumb_stack",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(124.0)),
                radius: Some(Corners::new(11.0, 11.0, 0.0, 0.0)),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::badge_overlay_tr",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(8.0, 8.0, 0.0, 0.0)),
                align: Some(Align::Start),
                justify: Some(Justify::End),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::badge_overlay_tl",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(10.0, 0.0, 0.0, 10.0)),
                align: Some(Align::Start),
                justify: Some(Justify::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::owned_pill",
            base: StylePatch {
                pad: Some(Edges::xy(3.0, 7.0)),
                gap: Some(4.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(12, 12, 15, 225)),
                border_color: Some(Color::rgba(255, 255, 255, 32)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                font_size: Some(10.0),
                font_weight: Some(600),
                color: Some(Color::rgb(228, 228, 231)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "equipped",
                patch: StylePatch {
                    border_color: Some(Color::rgba(57, 255, 20, 140)),
                    color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::owned_pill_ico",
            base: StylePatch {
                w: Some(Size::Px(11.0)),
                h: Some(Size::Px(11.0)),
                color: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::owned_pill_txt",
            base: StylePatch {
                font_size: Some(10.0),
                font_weight: Some(600),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "equipped",
                patch: StylePatch {
                    color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::preview_pill",
            base: StylePatch {
                pad: Some(Edges::xy(3.0, 8.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(12, 12, 15, 210)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                font_size: Some(10.5),
                font_weight: Some(500),
                color: Some(Color::rgb(180, 180, 190)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::rank_left",
            base: StylePatch {
                min_w: Some(156.0),
                gap: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::thumb_sep",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(1.0)),
                bg: Some(Color::rgba(255, 255, 255, 14)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_meta",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(16.0)),
                gap: Some(8.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_buy_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(8.0),
                pad: Some(Edges::trbl(6.0, 0.0, 2.0, 0.0)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::detail_buy_btn",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::xy(0.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(57, 255, 20)),
                color: Some(Color::rgb(9, 9, 11)),
                font_size: Some(13.0),
                font_weight: Some(700),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(82, 255, 51)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::grid",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(0.0, 8.0, 28.0, 0.0)),
                gap: Some(12.0),
                wrap: Some(true),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::item_card",
            base: StylePatch {
                w: Some(Size::Px(224.0)),
                pad: Some(Edges::all(1.0)),
                bg: Some(Color::rgb(18, 18, 22)),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
                border_width: Some(1.0),
                radius: Some(Corners::all(12.0)),
                overflow: Some(Overflow::Clip),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(23, 23, 28)),
                border_color: Some(Color::rgba(57, 255, 20, 128)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.985),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "selected",
                patch: StylePatch {
                    bg: Some(Color::rgb(22, 24, 24)),
                    border_color: Some(Color::rgba(57, 255, 20, 220)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::item_thumb",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(124.0)),
                radius: Some(Corners::new(11.0, 11.0, 0.0, 0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::cust_card",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(16.0)),
                gap: Some(12.0),
                bg: Some(Color::rgb(20, 20, 23)),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
                border_width: Some(1.0),
                radius: Some(Corners::all(12.0)),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::item_meta",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(9.0, 12.0, 11.0, 12.0)),
                gap: Some(3.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::item_name",
            base: StylePatch {
                font_size: Some(13.5),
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
            class: "stv::item_cat",
            base: StylePatch {
                font_size: Some(11.0),
                color: Some(Color::rgb(138, 138, 148)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::item_foot",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(4.0, 0.0, 0.0, 0.0)),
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
            class: "stv::price_row",
            base: StylePatch {
                gap: Some(5.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::ticket_ico",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                color: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::price_lbl",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.5),
                font_weight: Some(700),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "owned",
                    patch: StylePatch {
                        color: Some(Color::rgb(180, 180, 190)),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "equipped",
                    patch: StylePatch {
                        color: Some(Color::rgb(57, 255, 20)),
                        font_weight: Some(700),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "stv::hdr_top",
            base: StylePatch {
                w: Some(Size::Fill),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                gap: Some(16.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hdr_actions",
            base: StylePatch {
                gap: Some(14.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::suggest_btn",
            base: StylePatch {
                gap: Some(6.0),
                pad: Some(Edges::xy(6.0, 10.0)),
                radius: Some(Corners::all(8.0)),
                align: Some(Align::Center),
                color: Some(Color::rgb(212, 212, 216)),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 14)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::wallet_box",
            base: StylePatch {
                pad: Some(Edges::xy(10.0, 14.0)),
                gap: Some(10.0),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgb(20, 20, 23)),
                border_color: Some(Color::rgba(255, 255, 255, 20)),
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
            class: "stv::rank_card",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(14.0, 18.0)),
                gap: Some(16.0),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgb(20, 20, 23)),
                border_color: Some(Color::rgba(255, 255, 255, 18)),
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
            class: "stv::rank_ico_box",
            base: StylePatch {
                w: Some(Size::Px(36.0)),
                h: Some(Size::Px(36.0)),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgba(255, 255, 255, 12)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::xp_track",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(10.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(255, 255, 255, 16)),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::xp_fill",
            base: StylePatch {
                w: Some(Size::Pct(30.0)),
                h: Some(Size::Fill),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(57, 255, 20)),
                animate_ms: Some(320.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::filter_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(10.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::search_wrap",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(38.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                gap: Some(8.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(16, 16, 19)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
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
            class: "stv::search_in",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(34.0)),
                bg: Some(Color::TRANSPARENT),
                font_size: Some(13.5),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::sort_btn",
            base: StylePatch {
                h: Some(Size::Px(38.0)),
                pad: Some(Edges::xy(0.0, 14.0)),
                gap: Some(10.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(16, 16, 19)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                color: Some(Color::rgb(228, 228, 231)),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 12)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::dept_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(6.0),
                wrap: Some(true),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::dept_tab",
            base: StylePatch {
                pad: Some(Edges::xy(7.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                font_size: Some(13.0),
                font_weight: Some(500),
                color: Some(Color::rgb(161, 161, 170)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgba(255, 255, 255, 16)),
                    color: Some(Color::rgb(250, 250, 250)),
                    font_weight: Some(600),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::detail_bar",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(12.0, 16.0)),
                gap: Some(14.0),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgba(57, 255, 20, 14)),
                border_color: Some(Color::rgba(57, 255, 20, 72)),
                border_width: Some(1.0),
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
            class: "stv::sec_btn",
            base: StylePatch {
                pad: Some(Edges::xy(6.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 14)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                font_size: Some(12.0),
                font_weight: Some(600),
                color: Some(Color::rgb(244, 244, 245)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 26)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::wallet_bar",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgba(57, 255, 20, 14)),
                border_color: Some(Color::rgba(57, 255, 20, 48)),
                border_width: Some(1.0),
                radius: Some(Corners::all(12.0)),
                pad: Some(Edges::xy(10.0, 16.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // ── 2-Column Customize Studio styles ──
        StyleRule {
            class: "stv::studio_split",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(20.0),
                align: Some(Align::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::studio_left",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(14.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::studio_right",
            base: StylePatch {
                w: Some(Size::Px(376.0)),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_card",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(1.0)),
                bg: Some(Color::rgb(12, 12, 15)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                radius: Some(Corners::all(16.0)),
                overflow: Some(Overflow::Clip),
                gap: Some(0.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_hero_stack",
            base: StylePatch {
                w: Some(Size::Fill),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_banner_canvas",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(124.0)),
                radius: Some(Corners::new(15.0, 15.0, 0.0, 0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_char_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(10.0, 12.0, 0.0, 0.0)),
                align: Some(Align::Start),
                justify: Some(Justify::End),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_char_box",
            base: StylePatch {
                w: Some(Size::Px(118.0)),
                h: Some(Size::Px(162.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_char_stage",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(260.0)),
                bg: Some(Color::rgb(13, 14, 18)),
                radius: Some(Corners::new(15.0, 15.0, 0.0, 0.0)),
                overflow: Some(Overflow::Clip),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_char_canvas",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                radius: Some(Corners::new(15.0, 15.0, 0.0, 0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_body",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(12.0, 16.0, 16.0, 16.0)),
                gap: Some(10.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_id_row",
            base: StylePatch {
                gap: Some(10.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_avatar",
            base: StylePatch {
                w: Some(Size::Px(42.0)),
                h: Some(Size::Px(42.0)),
                radius: Some(Corners::all(10.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_name",
            base: StylePatch {
                font_size: Some(15.5),
                font_weight: Some(700),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock { name: "gold", patch: StylePatch { color: Some(Color::rgb(250, 204, 21)), ..Default::default() } },
                VariantBlock { name: "rose", patch: StylePatch { color: Some(Color::rgb(251, 113, 133)), ..Default::default() } },
                VariantBlock { name: "cyan", patch: StylePatch { color: Some(Color::rgb(56, 189, 248)), ..Default::default() } },
                VariantBlock { name: "purple", patch: StylePatch { color: Some(Color::rgb(232, 121, 249)), ..Default::default() } },
                VariantBlock { name: "emerald", patch: StylePatch { color: Some(Color::rgb(57, 255, 20)), ..Default::default() } },
                VariantBlock { name: "orange", patch: StylePatch { color: Some(Color::rgb(251, 146, 60)), ..Default::default() } },
                VariantBlock { name: "shimmer", patch: StylePatch { color: Some(Color::rgb(155, 233, 138)), ..Default::default() } },
                VariantBlock { name: "glow", patch: StylePatch { color: Some(Color::rgb(255, 213, 154)), ..Default::default() } },
                VariantBlock { name: "sweep", patch: StylePatch { color: Some(Color::rgb(255, 255, 255)), ..Default::default() } },
                VariantBlock { name: "flicker", patch: StylePatch { color: Some(Color::rgb(255, 155, 224)), ..Default::default() } },
                VariantBlock { name: "engraved", patch: StylePatch { color: Some(Color::rgb(201, 206, 214)), ..Default::default() } },
                VariantBlock { name: "frost", patch: StylePatch { color: Some(Color::rgb(205, 238, 255)), ..Default::default() } },
            ],
        },
        StyleRule {
            class: "stv::preview_tagline",
            base: StylePatch {
                font_size: Some(12.0),
                font_family: Some(FontFamily::Mono),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_bio",
            base: StylePatch {
                w: Some(Size::Fill),
                font_size: Some(13.0),
                color: Some(Color::rgb(212, 212, 216)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::preview_label",
            base: StylePatch {
                font_size: Some(10.5),
                font_family: Some(FontFamily::Mono),
                font_weight: Some(700),
                color: Some(Color::rgb(113, 113, 122)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::widget_chip",
            base: StylePatch {
                pad: Some(Edges::xy(4.0, 9.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                border_color: Some(Color::rgba(255, 255, 255, 18)),
                border_width: Some(1.0),
                font_size: Some(11.0),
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
            class: "stv::title_plate",
            base: StylePatch {
                pad: Some(Edges::xy(2.0, 7.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(168, 85, 247, 38)),
                border_color: Some(Color::rgba(168, 85, 247, 92)),
                border_width: Some(1.0),
                font_size: Some(10.0),
                font_family: Some(FontFamily::Mono),
                font_weight: Some(700),
                color: Some(Color::rgb(233, 213, 255)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::chat_mock_row",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(12.0)),
                gap: Some(12.0),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgb(20, 20, 24)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                align: Some(Align::Start),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "glass",
                    patch: StylePatch {
                        bg: Some(Color::rgb(29, 32, 37)),
                        border_color: Some(Color::rgb(143, 163, 184)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "paper",
                    patch: StylePatch {
                        bg: Some(Color::rgb(43, 36, 28)),
                        border_color: Some(Color::rgb(160, 136, 102)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "comic",
                    patch: StylePatch {
                        bg: Some(Color::rgb(23, 23, 31)),
                        border_color: Some(Color::rgb(242, 242, 242)),
                        border_width: Some(2.0),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "terminal",
                    patch: StylePatch {
                        bg: Some(Color::rgb(7, 21, 13)),
                        border_color: Some(Color::rgb(57, 255, 20)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "neon",
                    patch: StylePatch {
                        bg: Some(Color::rgb(20, 10, 28)),
                        border_color: Some(Color::rgb(255, 79, 216)),
                        border_width: Some(1.5),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "chalk",
                    patch: StylePatch {
                        bg: Some(Color::rgb(31, 43, 38)),
                        border_color: Some(Color::rgb(217, 214, 200)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "stv::msg_preview_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(4.0),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::lobby_mock_tile",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(196.0)),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgb(20, 20, 24)),
                border_color: Some(Color::rgba(255, 255, 255, 20)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                gap: Some(10.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock { name: "gold", patch: StylePatch { border_color: Some(Color::rgba(250, 204, 21, 120)), ..Default::default() } },
                VariantBlock { name: "rose", patch: StylePatch { border_color: Some(Color::rgba(251, 113, 133, 120)), ..Default::default() } },
                VariantBlock { name: "cyan", patch: StylePatch { border_color: Some(Color::rgba(56, 189, 248, 120)), ..Default::default() } },
                VariantBlock { name: "purple", patch: StylePatch { border_color: Some(Color::rgba(192, 132, 252, 120)), ..Default::default() } },
                VariantBlock { name: "emerald", patch: StylePatch { border_color: Some(Color::rgba(57, 255, 20, 120)), ..Default::default() } },
            ],
        },
        StyleRule {
            class: "stv::lobby_mock_ring",
            base: StylePatch {
                pad: Some(Edges::all(4.0)),
                radius: Some(Corners::all(14.0)),
                border_width: Some(2.0),
                border_color: Some(Color::rgba(255, 255, 255, 36)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock { name: "gold", patch: StylePatch { border_color: Some(Color::rgb(250, 204, 21)), bg: Some(Color::rgba(250, 204, 21, 28)), ..Default::default() } },
                VariantBlock { name: "rose", patch: StylePatch { border_color: Some(Color::rgb(251, 113, 133)), bg: Some(Color::rgba(251, 113, 133, 28)), ..Default::default() } },
                VariantBlock { name: "cyan", patch: StylePatch { border_color: Some(Color::rgb(56, 189, 248)), bg: Some(Color::rgba(56, 189, 248, 28)), ..Default::default() } },
                VariantBlock { name: "purple", patch: StylePatch { border_color: Some(Color::rgb(192, 132, 252)), bg: Some(Color::rgba(192, 132, 252, 28)), ..Default::default() } },
                VariantBlock { name: "emerald", patch: StylePatch { border_color: Some(Color::rgb(57, 255, 20)), bg: Some(Color::rgba(57, 255, 20, 28)), ..Default::default() } },
            ],
        },
        StyleRule {
            class: "stv::lobby_mock_av",
            base: StylePatch {
                w: Some(Size::Px(64.0)),
                h: Some(Size::Px(64.0)),
                radius: Some(Corners::all(10.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::input_box",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(16, 16, 19)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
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
            class: "stv::part_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(4.0),
                wrap: Some(true),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::part_btn",
            base: StylePatch {
                h: Some(Size::Px(30.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                font_size: Some(12.5),
                font_weight: Some(500),
                color: Some(Color::rgb(161, 161, 170)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 12)),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgb(39, 39, 42)),
                    color: Some(Color::rgb(250, 250, 250)),
                    font_weight: Some(600),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::tile_grid",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(10.0),
                wrap: Some(true),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::look_tile",
            base: StylePatch {
                w: Some(Size::Px(134.0)),
                pad: Some(Edges::all(1.0)),
                bg: Some(Color::rgb(20, 20, 23)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
                border_width: Some(1.0),
                radius: Some(Corners::all(12.0)),
                overflow: Some(Overflow::Clip),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                border_color: Some(Color::rgba(57, 255, 20, 120)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "selected",
                patch: StylePatch {
                    border_color: Some(Color::rgba(57, 255, 20, 200)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::look_tile_art",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(74.0)),
                bg: Some(Color::rgb(28, 28, 32)),
                radius: Some(Corners::new(11.0, 11.0, 0.0, 0.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::look_tile_meta",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(8.0, 9.0, 9.0, 9.0)),
                gap: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::look_tile_kind",
            base: StylePatch {
                font_size: Some(10.0),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::look_tile_name",
            base: StylePatch {
                font_size: Some(12.5),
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
            class: "stv::look_tile_foot",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(3.0, 0.0, 0.0, 0.0)),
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
            class: "stv::look_tile_status",
            base: StylePatch {
                font_size: Some(10.5),
                font_weight: Some(600),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "stv::swatch_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(10.0),
                wrap: Some(true),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::swatch",
            base: StylePatch {
                w: Some(Size::Px(26.0)),
                h: Some(Size::Px(26.0)),
                radius: Some(Corners::all(999.0)),
                border_width: Some(2.0),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                scale: Some(1.12),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.94),
                ..Default::default()
            }),
            focus: None,
            variants: vec![
                VariantBlock { name: "selected", patch: StylePatch { border_color: Some(Color::rgb(255, 255, 255)), ..Default::default() } },
                VariantBlock { name: "gold", patch: StylePatch { bg: Some(Color::rgb(250, 204, 21)), ..Default::default() } },
                VariantBlock { name: "magenta", patch: StylePatch { bg: Some(Color::rgb(217, 70, 239)), ..Default::default() } },
                VariantBlock { name: "green", patch: StylePatch { bg: Some(Color::rgb(34, 197, 94)), ..Default::default() } },
                VariantBlock { name: "neon", patch: StylePatch { bg: Some(Color::rgb(57, 255, 20)), ..Default::default() } },
                VariantBlock { name: "sky", patch: StylePatch { bg: Some(Color::rgb(56, 189, 248)), ..Default::default() } },
                VariantBlock { name: "orange", patch: StylePatch { bg: Some(Color::rgb(249, 115, 22)), ..Default::default() } },
                VariantBlock { name: "rose", patch: StylePatch { bg: Some(Color::rgb(244, 63, 94)), ..Default::default() } },
                VariantBlock { name: "silver", patch: StylePatch { bg: Some(Color::rgb(163, 163, 163)), ..Default::default() } },
                VariantBlock { name: "clover", patch: StylePatch { bg: Some(Color::rgb(98, 195, 112)), ..Default::default() } },
                VariantBlock { name: "sunny", patch: StylePatch { bg: Some(Color::rgb(255, 210, 63)), ..Default::default() } },
                VariantBlock { name: "blip", patch: StylePatch { bg: Some(Color::rgb(77, 150, 255)), ..Default::default() } },
                VariantBlock { name: "rosie", patch: StylePatch { bg: Some(Color::rgb(255, 111, 159)), ..Default::default() } },
                VariantBlock { name: "bruno", patch: StylePatch { bg: Some(Color::rgb(176, 122, 79)), ..Default::default() } },
                VariantBlock { name: "vex", patch: StylePatch { bg: Some(Color::rgb(155, 93, 229)), ..Default::default() } },
                VariantBlock { name: "frost", patch: StylePatch { bg: Some(Color::rgb(233, 243, 250)), ..Default::default() } },
                VariantBlock { name: "bolt", patch: StylePatch { bg: Some(Color::rgb(255, 94, 91)), ..Default::default() } },
                VariantBlock { name: "onyx", patch: StylePatch { bg: Some(Color::rgb(43, 43, 53)), ..Default::default() } },
                VariantBlock { name: "coral", patch: StylePatch { bg: Some(Color::rgb(251, 113, 133)), ..Default::default() } },
                VariantBlock { name: "berry", patch: StylePatch { bg: Some(Color::rgb(192, 38, 211)), ..Default::default() } },
                VariantBlock { name: "lilac", patch: StylePatch { bg: Some(Color::rgb(167, 139, 250)), ..Default::default() } },
                VariantBlock { name: "mint", patch: StylePatch { bg: Some(Color::rgb(94, 234, 212)), ..Default::default() } },
                VariantBlock { name: "obsidian", patch: StylePatch { bg: Some(Color::rgb(63, 63, 70)), ..Default::default() } },
            ],
        },
        StyleRule {
            class: "stv::layer_chip",
            base: StylePatch {
                h: Some(Size::Px(26.0)),
                pad: Some(Edges::xy(0.0, 10.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 14)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
                border_width: Some(1.0),
                font_size: Some(11.5),
                font_weight: Some(500),
                color: Some(Color::rgb(228, 228, 231)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(239, 68, 68, 38)),
                border_color: Some(Color::rgba(239, 68, 68, 110)),
                color: Some(Color::rgb(254, 202, 202)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "stv::hdr_actions",
            base: StylePatch {
                gap: Some(10.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
    ];
    with_ui(|ui| ui.register_sheet(StyleSheet { rules }));
}

/// Renders the glowing cyan/white flying PuckLab hockey puck graphic for the Store hero card.
fn render_pucklab_emblem(w: u32, h: u32) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.62;
    let cy = hf * 0.48;
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let idx = ((y * w + x) * 4) as usize;
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;

            // Soft cyan aura behind puck
            let gd = ((fx - cx) / 72.0).hypot((fy - cy) / 58.0);
            if gd < 1.35 {
                let glow = (1.0 - gd / 1.35).powi(2) * 0.45;
                r = 34.0;
                g = 211.0;
                b = 238.0;
                a = glow;
            }

            // Diagonal motion streak lines trailing left-down from puck
            let dx = fx - cx;
            let dy = fy - cy;
            let u = dx * 0.92 + dy * 0.39;
            let v = -dx * 0.39 + dy * 0.92;
            if u < 6.0 && u > -96.0 {
                let taper = (1.0 - (-u / 96.0)).clamp(0.0, 1.0);
                let in_flame = (v.abs() < 26.0 * taper)
                    && (((v + 12.0).abs() < 7.0 * taper)
                        || ((v - 8.0).abs() < 6.0 * taper)
                        || (v.abs() < 5.0 * taper));
                if in_flame {
                    let bright = if v.abs() < 5.0 * taper { 1.0 } else { 0.85 };
                    r = 90.0 + 165.0 * bright;
                    g = 245.0;
                    b = 250.0;
                    a = 0.92;
                }
            }

            // 3D Hockey Puck Cylinder (bottom skirt + dark face + bright cyan/white bevel rim)
            let ex = (fx - cx) / 44.0;
            let ey_bot = (fy - (cy + 14.0)) / 24.0;
            let ey_top = (fy - (cy - 2.0)) / 24.0;
            let d_bot = ex.hypot(ey_bot);
            let d_top = ex.hypot(ey_top);
            let in_side = ex.abs() <= 1.0 && fy >= cy - 2.0 && fy <= cy + 14.0;
            if d_bot <= 1.0 || in_side {
                r = 12.0;
                g = 22.0;
                b = 30.0;
                a = 1.0;
                if d_bot > 0.88 && fy > cy + 6.0 {
                    r = 180.0;
                    g = 245.0;
                    b = 255.0;
                }
            }
            if d_top <= 1.02 {
                if d_top >= 0.84 {
                    r = 235.0;
                    g = 250.0;
                    b = 255.0;
                    a = 1.0;
                } else {
                    r = 15.0;
                    g = 23.0;
                    b = 34.0;
                    a = 1.0;
                }
            }

            px[idx] = r.clamp(0.0, 255.0) as u8;
            px[idx + 1] = g.clamp(0.0, 255.0) as u8;
            px[idx + 2] = b.clamp(0.0, 255.0) as u8;
            px[idx + 3] = (a.clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    px
}

fn friendly_category(name: &str, ptype: &str) -> (&'static str, &'static str) {
    let low = name.to_ascii_lowercase();
    if ptype.contains("effect")
        || low.contains("aurora")
        || low.contains("embers")
        || low.contains("snowfall")
        || low.contains("gilded")
        || low.contains("glow")
        || low.contains("glitch")
        || low.contains("confetti")
        || low.contains("fireworks")
        || low.contains("starburst")
        || low.contains("holo")
    {
        ("Profile card", "Look")
    } else if ptype.contains("lobby") || ptype.contains("intro") || ptype.contains("billboard") {
        ("Lobbies", "Tawks")
    } else if low.contains("pucklab") {
        ("Games", "Tawks")
    } else {
        ("Character", "Games")
    }
}

/// Renders a crisp 2x-supersampled 3D toon-shaded cosmetic preview matching `store-thumbnails.ts` & `store-thumbnail.svelte`!
const SNOWDRIFT_SKINS_JSON: &str =
    include_str!("../../../../games/canvases/src/party/snowdrift/skins.json");

#[derive(Clone)]
struct SnowdriftSkinThumb {
    rig0: (f32, f32, f32),
    rig1: (f32, f32, f32),
    rig3: (f32, f32, f32),
    fx1: (f32, f32, f32),
    prestige: bool,
}

fn lookup_snowdrift_skin(product_id: &str, name: &str) -> Option<SnowdriftSkinThumb> {
    static MAP: std::sync::OnceLock<(
        std::collections::HashMap<String, SnowdriftSkinThumb>,
        std::collections::HashMap<String, SnowdriftSkinThumb>,
    )> = std::sync::OnceLock::new();
    let (by_id, by_name) = MAP.get_or_init(|| {
        let mut ids = std::collections::HashMap::new();
        let mut names = std::collections::HashMap::new();
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(SNOWDRIFT_SKINS_JSON) {
            for item in arr {
                let rig = item.get("rig").and_then(|v| v.as_array());
                let fx = item.get("fx").and_then(|v| v.as_array());
                let hex = |a: Option<&Vec<serde_json::Value>>, i: usize, fb: (f32, f32, f32)| {
                    a.and_then(|v| v.get(i))
                        .and_then(|s| s.as_str())
                        .map(|h| crate::card_render::parse_hex_rgb(h, fb))
                        .unwrap_or(fb)
                };
                let thumb = SnowdriftSkinThumb {
                    rig0: hex(rig, 0, (77.0, 187.0, 255.0)),
                    rig1: hex(rig, 1, (18.0, 48.0, 90.0)),
                    rig3: hex(rig, 3, (194.0, 242.0, 255.0)),
                    fx1: hex(fx, 1, (74.0, 198.0, 255.0)),
                    prestige: item.get("tier").and_then(|v| v.as_str()) == Some("prestige"),
                };
                if let Some(pid) = item.get("product_id").and_then(|v| v.as_str()) {
                    ids.insert(pid.to_ascii_lowercase(), thumb.clone());
                }
                if let Some(nm) = item.get("name").and_then(|v| v.as_str()) {
                    names.insert(nm.to_ascii_lowercase(), thumb);
                }
            }
        }
        (ids, names)
    });
    let pid_l = product_id.to_ascii_lowercase();
    if let Some(s) = by_id.get(&pid_l) {
        return Some(s.clone());
    }
    by_name.get(&name.to_ascii_lowercase()).cloned()
}

/// Exact `store-thumbnail.svelte:92-146` Snowdrift Arena skin / champion art card.
fn render_snowdrift_thumbnail(
    skin: Option<&SnowdriftSkinThumb>,
    w: u32,
    h: u32,
    t: f32,
) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    let wf = w as f32;
    let hf = h as f32;
    let s = (wf / 290.0).min(hf / 150.0);
    let (r0, r1, r3, fx1, prestige) = if let Some(sk) = skin {
        (sk.rig0, sk.rig1, sk.rig3, sk.fx1, sk.prestige)
    } else {
        // Champion fallback (`store-thumbnail.svelte:131`)
        (
            (21.0, 62.0, 99.0),
            (11.0, 31.0, 58.0),
            (125.0, 211.0, 252.0),
            (125.0, 211.0, 252.0),
            false,
        )
    };
    let pulse = 0.90 + 0.10 * (t * 2.4).sin();
    let cx = wf * 0.5;
    let cy = hf * 0.44;
    let ring_r = 24.0 * s;

    for y in 0..h {
        let ty = y as f32 / hf;
        for x in 0..w {
            let tx = x as f32 / wf;
            let diag = (tx * 0.52 + ty * 0.68).clamp(0.0, 1.0);
            let (mut r, mut g, mut b) = if diag < 0.68 {
                let u = diag / 0.68;
                (
                    r1.0 * (1.0 - u) + r0.0 * u,
                    r1.1 * (1.0 - u) + r0.1 * u,
                    r1.2 * (1.0 - u) + r0.2 * u,
                )
            } else {
                let u = (diag - 0.68) / 0.32;
                (
                    r0.0 * (1.0 - u) + (r0.0 * 0.65 + fx1.0 * 0.35) * u,
                    r0.1 * (1.0 - u) + (r0.1 * 0.65 + fx1.1 * 0.35) * u,
                    r0.2 * (1.0 - u) + (r0.2 * 0.65 + fx1.2 * 0.35) * u,
                )
            };
            // Subtle bg-black/20 scrim + radial glow at (50%, 42%)
            r *= 0.80;
            g *= 0.80;
            b *= 0.80;
            let dist = ((x as f32 - cx) / (wf * 0.44)).hypot((y as f32 - cy) / (hf * 0.56));
            let glow = (1.0 - dist).clamp(0.0, 1.0).powi(2) * 0.44 * pulse;
            r = (r + fx1.0 * glow).min(255.0);
            g = (g + fx1.1 * glow).min(255.0);
            b = (b + fx1.2 * glow).min(255.0);

            // Center medallion ring + glowing emblem diamond
            let cd = (x as f32 - cx).hypot(y as f32 - cy);
            if cd < ring_r + 14.0 * s {
                let aura = (1.0 - ((cd - ring_r).max(0.0) / (14.0 * s))).clamp(0.0, 1.0).powi(2) * 0.52;
                r = (r + fx1.0 * aura).min(255.0);
                g = (g + fx1.1 * aura).min(255.0);
                b = (b + fx1.2 * aura).min(255.0);
            }
            if cd < ring_r {
                r *= 0.55;
                g *= 0.55;
                b *= 0.55;
                // Crisp inner star/emblem
                let dx = (x as f32 - cx).abs();
                let dy = (y as f32 - cy).abs();
                if dx + dy < 11.5 * s || (dx.max(dy) < 7.5 * s) {
                    r = 248.0;
                    g = 250.0;
                    b = 255.0;
                }
            }
            if (cd - ring_r).abs() < 1.3 * s {
                let bcol = if prestige { (252.0, 211.0, 77.0) } else { (255.0, 255.0, 255.0) };
                r = r * 0.4 + bcol.0 * 0.6;
                g = g * 0.4 + bcol.1 * 0.6;
                b = b * 0.4 + bcol.2 * 0.6;
            }

            // Bottom 4 palette swatch dots (`store-thumbnail.svelte:117-126`)
            if skin.is_some() {
                let swatches = [r0, r1, r3, fx1];
                let dot_y = hf - 14.0 * s;
                let dot_r = 5.0 * s;
                let spacing = 16.0 * s;
                let start_x = cx - spacing * 1.5;
                for (si, sw) in swatches.iter().enumerate() {
                    let sx = start_x + si as f32 * spacing;
                    let dd = (x as f32 - sx).hypot(y as f32 - dot_y);
                    if dd < dot_r {
                        r = sw.0;
                        g = sw.1;
                        b = sw.2;
                    } else if dd < dot_r + 1.3 * s {
                        r = r * 0.4 + 255.0 * 0.6;
                        g = g * 0.4 + 255.0 * 0.6;
                        b = b * 0.4 + 255.0 * 0.6;
                    }
                }
            }

            let idx = ((y * w + x) * 4) as usize;
            px[idx] = r.clamp(0.0, 255.0) as u8;
            px[idx + 1] = g.clamp(0.0, 255.0) as u8;
            px[idx + 2] = b.clamp(0.0, 255.0) as u8;
            px[idx + 3] = 255;
        }
    }
    px
}

/// Time-animated 3D toon-shaded cosmetic preview (`t` in seconds) for live Store cards & detail previews.
pub(crate) fn render_store_item_preview_at(
    name: &str,
    ptype: &str,
    w: u32,
    h: u32,
    t: f32,
) -> Vec<u8> {
    render_store_item_preview_impl("", name, ptype, w, h, t, false)
}

fn render_store_item_preview_for(
    product_id: &str,
    name: &str,
    ptype: &str,
    w: u32,
    h: u32,
    t: f32,
) -> Vec<u8> {
    render_store_item_preview_impl(product_id, name, ptype, w, h, t, false)
}

fn render_store_item_preview_impl(
    product_id: &str,
    name: &str,
    ptype: &str,
    w: u32,
    h: u32,
    t: f32,
    transparent_bg: bool,
) -> Vec<u8> {
    let low = name.to_ascii_lowercase();
    let pid_low = product_id.to_ascii_lowercase();
    if low.contains("pucklab") || pid_low == "pucklab" {
        return render_pucklab_emblem(w, h);
    }
    if pid_low.starts_with("tawkathon-skin-") || pid_low.starts_with("tawkathon-champ-") {
        let skin = lookup_snowdrift_skin(product_id, name);
        return render_snowdrift_thumbnail(skin.as_ref(), w, h, t);
    }
    if let Some(skin) = lookup_snowdrift_skin(product_id, name) {
        return render_snowdrift_thumbnail(Some(&skin), w, h, t);
    }
    if ptype == "tawks-effect" || pid_low.starts_with("effect-") {
        let bare = pid_low.strip_prefix("effect-").unwrap_or(&pid_low);
        match classify_effect_bucket(bare) {
            EffectBucket::CardBackdrop
            | EffectBucket::CardFrame
            | EffectBucket::CardName
            | EffectBucket::CardStand
            | EffectBucket::CardPose
            | EffectBucket::CardTrophy
            | EffectBucket::ProfilePage => {
                return crate::card_render::render_look_thumbnail_rgba(
                    bare, "#39ff14", "wash", false, w, h,
                );
            }
            _ => {}
        }
    }
    if ptype == "cosmetic" || pid_low.starts_with("cos-") {
        let bare = pid_low.strip_prefix("cos-").unwrap_or(&pid_low);
        let slot_hint = if low.contains("bubble") || bare.contains("bubble") {
            "chat.bubble"
        } else if low.contains("name") || bare.contains("name") || low.contains("shimmer") || low.contains("engraved") || low.contains("flicker") {
            "chat.name_effect"
        } else if low.contains("typing") || bare.contains("typing") {
            "chat.typing"
        } else if low.contains("entrance") || bare.contains("entrance") {
            "chat.entrance"
        } else if low.contains("burst") || bare.contains("burst") {
            "chat.reaction_burst"
        } else if low.contains("mention") || bare.contains("mention") {
            "chat.mention"
        } else if low.contains("sound") || bare.contains("sound") || low.contains("kit") || low.contains("chime") {
            "sound.kit"
        } else if low.contains("ring") || bare.contains("ring") || low.contains("lobby") || low.contains("presence") {
            "lobby.voice_ring"
        } else {
            "profile.title"
        };
        return crate::card_render::render_cosmetic_tile_rgba(bare, slot_hint, name, "", w, h);
    }
    if let Some(px3d) = crate::mesh3d::render_store_3d_thumbnail(
        product_id,
        name,
        ptype,
        w,
        h,
        t,
        transparent_bg,
    ) {
        return px3d;
    }
    let mut px = vec![0u8; (w * h * 4) as usize];
    let wf = w as f32;
    let hf = h as f32;
    // Scale factor relative to 286x150 logical card (so 572x300 renders at exact 2x HiDPI sharpness!)
    let s = (wf / 286.0).min(hf / 150.0);
    let cx = wf * 0.5;
    let cy_base = hf * 0.56;

    let mut hash: u32 = 2166136261;
    for b in name.bytes() {
        hash = (hash ^ b as u32).wrapping_mul(16777619);
    }

    if !transparent_bg {
        // Exact `store-tile.svelte` `.product-art` studio gradient (`linear-gradient(145deg, #323236, #19191b)`)
        for y in 0..h {
            let ty = y as f32 / hf;
            for x in 0..w {
                let tx = x as f32 / wf;
                let diag = (tx * 0.55 + ty * 0.85).clamp(0.0, 1.0);
                let fx = (x as f32 - cx) / (wf * 0.52);
                let fy = (y as f32 - hf * 0.44) / (hf * 0.60);
                let spot = (1.0 - fx.hypot(fy)).clamp(0.0, 1.0).powi(2) * 18.0;
                let base = 46.0 * (1.0 - diag) + 21.0 * diag + spot;
                let idx = ((y * w + x) * 4) as usize;
                px[idx] = base.clamp(0.0, 255.0) as u8;
                px[idx + 1] = base.clamp(0.0, 255.0) as u8;
                px[idx + 2] = (base + 2.0).clamp(0.0, 255.0) as u8;
                px[idx + 3] = 255;
            }
        }
    }

    let blend = |px: &mut [u8], x: i32, y: i32, cr: f32, cg: f32, cb: f32, ca: f32| {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || ca <= 0.001 {
            return;
        }
        let idx = ((y as u32 * w + x as u32) * 4) as usize;
        let a = ca.clamp(0.0, 1.0);
        if transparent_bg {
            let dst_a = px[idx + 3] as f32 / 255.0;
            let out_a = a + dst_a * (1.0 - a);
            if out_a > 0.0001 {
                px[idx] = ((cr * a + px[idx] as f32 * dst_a * (1.0 - a)) / out_a)
                    .clamp(0.0, 255.0) as u8;
                px[idx + 1] = ((cg * a + px[idx + 1] as f32 * dst_a * (1.0 - a)) / out_a)
                    .clamp(0.0, 255.0) as u8;
                px[idx + 2] = ((cb * a + px[idx + 2] as f32 * dst_a * (1.0 - a)) / out_a)
                    .clamp(0.0, 255.0) as u8;
                px[idx + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
            }
        } else {
            px[idx] = (px[idx] as f32 * (1.0 - a) + cr * a).clamp(0.0, 255.0) as u8;
            px[idx + 1] = (px[idx + 1] as f32 * (1.0 - a) + cg * a).clamp(0.0, 255.0) as u8;
            px[idx + 2] = (px[idx + 2] as f32 * (1.0 - a) + cb * a).clamp(0.0, 255.0) as u8;
            px[idx + 3] = 255;
        }
    };

    // Directional light matching Three.js `store-thumbnails.ts` (`light.position.set(-3, 5, 4)` normalized)
    let lx = -0.424f32;
    let ly = -0.707f32;
    let lz = 0.566f32;

    // 3D Toon-shaded ellipsoid with Hemisphere bounce + Directional light + Fresnel rim + crisp AA edge!
    let draw_3d_sphere = |px: &mut [u8],
                          ecx: f32,
                          ecy: f32,
                          rx: f32,
                          ry: f32,
                          r: f32,
                          g: f32,
                          b: f32,
                          spec: f32,
                          alpha: f32| {
        let x0 = (ecx - rx - 2.0).floor() as i32;
        let x1 = (ecx + rx + 2.0).ceil() as i32;
        let y0 = (ecy - ry - 2.0).floor() as i32;
        let y1 = (ecy + ry + 2.0).ceil() as i32;
        let inv_aa = 1.0 / (1.3 / rx.min(ry).max(1.0));
        for y in y0..=y1 {
            let ny = (y as f32 + 0.5 - ecy) / ry;
            for x in x0..=x1 {
                let nx = (x as f32 + 0.5 - ecx) / rx;
                let d2 = nx * nx + ny * ny;
                if d2 <= 1.06 {
                    let d = d2.sqrt();
                    let edge = ((1.0 - d) * inv_aa + 0.5).clamp(0.0, 1.0);
                    let nz = (1.0 - d2.min(1.0)).sqrt();
                    let ndotl = (nx * lx + ny * ly + nz * lz).clamp(0.0, 1.0);
                    // Smooth 3D toon ramp + hemisphere ambient + soft sky rim
                    let toon_lit = 0.52 + 0.48 * (ndotl.powf(0.75) * 0.72 + (ndotl * 2.4).clamp(0.0, 1.0) * 0.28);
                    let hemi = 0.10 * (1.0 - ny) * 0.5;
                    let rim = (1.0 - nz).powi(3) * 0.22;
                    let sp = if spec > 0.0 {
                        let hx = lx;
                        let hy = ly;
                        let hz = lz + 1.0;
                        let hl = (hx * hx + hy * hy + hz * hz).sqrt();
                        ((nx * hx + ny * hy + nz * hz) / hl).max(0.0).powf(24.0) * spec
                    } else {
                        0.0
                    };
                    let cr = (r * (toon_lit + hemi) + 255.0 * (rim * 0.35 + sp)).min(255.0);
                    let cg = (g * (toon_lit + hemi) + 255.0 * (rim * 0.38 + sp)).min(255.0);
                    let cb = (b * (toon_lit + hemi) + 255.0 * (rim * 0.45 + sp)).min(255.0);
                    blend(px, x, y, cr, cg, cb, alpha * edge);
                }
            }
        }
    };

    let draw_flat_ellipse = |px: &mut [u8],
                             ecx: f32,
                             ecy: f32,
                             rx: f32,
                             ry: f32,
                             r: f32,
                             g: f32,
                             b: f32,
                             a: f32| {
        let x0 = (ecx - rx - 2.0).floor() as i32;
        let x1 = (ecx + rx + 2.0).ceil() as i32;
        let y0 = (ecy - ry - 2.0).floor() as i32;
        let y1 = (ecy + ry + 2.0).ceil() as i32;
        let inv_aa = 1.0 / (1.3 / rx.min(ry).max(1.0));
        for y in y0..=y1 {
            let ny = (y as f32 + 0.5 - ecy) / ry;
            for x in x0..=x1 {
                let nx = (x as f32 + 0.5 - ecx) / rx;
                let d = (nx * nx + ny * ny).sqrt();
                if d <= 1.05 {
                    let edge = ((1.0 - d) * inv_aa + 0.5).clamp(0.0, 1.0);
                    blend(px, x, y, r, g, b, a * edge);
                }
            }
        }
    };

    let draw_segment = |px: &mut [u8],
                        x0: f32,
                        y0: f32,
                        x1: f32,
                        y1: f32,
                        rad: f32,
                        r: f32,
                        g: f32,
                        b: f32,
                        a: f32| {
        let min_x = (x0.min(x1) - rad - 2.0).floor() as i32;
        let max_x = (x0.max(x1) + rad + 2.0).ceil() as i32;
        let min_y = (y0.min(y1) - rad - 2.0).floor() as i32;
        let max_y = (y0.max(y1) + rad + 2.0).ceil() as i32;
        let vx = x1 - x0;
        let vy = y1 - y0;
        let vlen2 = (vx * vx + vy * vy).max(0.0001);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let wx = x as f32 + 0.5 - x0;
                let wy = y as f32 + 0.5 - y0;
                let t = ((wx * vx + wy * vy) / vlen2).clamp(0.0, 1.0);
                let dist = (wx - vx * t).hypot(wy - vy * t);
                if dist <= rad + 1.2 {
                    let edge = ((rad - dist) + 0.7).clamp(0.0, 1.0);
                    blend(px, x, y, r, g, b, a * edge);
                }
            }
        }
    };

    // Match real web item categories (`store-items.ts`, `costumes/catalog.json`, `models/catalog.json`, `reactions/catalog.json`)
    let is_effect = ptype.contains("effect")
        || low.contains("aurora")
        || low.contains("embers")
        || low.contains("snowfall")
        || low.contains("gilded")
        || low.contains("glitch")
        || low.contains("confetti")
        || low.contains("fireworks")
        || low.contains("starburst")
        || low.contains("holo");

    // Whole character models (`models/catalog.json`)
    let is_cowboy = low.contains("cowboy");
    let is_robot = low.contains("robot");
    let is_ninja = low.contains("ninja");
    let is_goblin = low.contains("goblin");
    let is_knight = low.contains("knight");
    let is_pirate = low.contains("pirate");

    // Reactions (`reactions/catalog.json`)
    let is_angry = low.contains("angry") || low.contains("steam");
    let is_laugh = low.contains("laugh") || low.contains("lol") || low.contains("giggle");
    let is_blush = low.contains("blush") || low.contains("shy");
    let is_wink = low.contains("wink");
    let is_shock = low.contains("shock") || low.contains("surpris") || low.contains("gasp");
    let is_heart = low.contains("heart") || low.contains("love");
    let is_starry = low.contains("starry");
    let is_tongue = low.contains("tongue");
    let is_smug = low.contains("smug");
    let is_sleepy = low.contains("sleepy");

    // Hats / Headwear (`costumes/catalog.json`)
    let is_beanie = low.contains("beanie");
    let is_cap = low.contains("cap") && !low.contains("cape");
    let is_visor = low.contains("visor");
    let is_tophat = low.contains("top hat");
    let is_wizard = low.contains("wizard");
    let is_santa = low.contains("santa hat");
    let is_elf = low.contains("elf hat");
    let is_antlers = low.contains("antler") || low.contains("reindeer");
    let is_horns = low.contains("horn");
    let is_rabbit = low.contains("rabbit") || low.contains("bunny");
    let is_crown = low.contains("crown");
    let is_halo = low.contains("halo");
    let is_headphones = low.contains("headphone");
    let is_glasses = low.contains("glass") || low.contains("shade") || low.contains("goggle");

    // Clothing / Extras / Bags (`costumes/catalog.json`)
    let is_shirt = low.contains("shirt") || low.contains("hoodie") || low.contains("jersey") || low.contains("jacket");
    let is_pants = low.contains("shorts") || low.contains("jeans") || low.contains("track pants");
    let is_shoes = low.contains("boots") || low.contains("sneaker") || low.contains("skate");
    let is_gloves = low.contains("mitten") || low.contains("glove");
    let is_cigar = low.contains("cigar");
    let is_char_bowtie = low.contains("bow tie") || low.contains("bowtie");
    let is_char_scarf = low == "scarf";
    let is_medal = low.contains("medal");
    let is_bag = low.contains("stocking")
        || low.contains("pillowcase")
        || low.contains("pumpkin")
        || low.contains("santa sack");

    // 1. Profile Card Effects & Celebrations (`store-thumbnail.svelte` mini-card preview!)
    if is_effect {
        let (er, eg, eb) = if low.contains("aurora") {
            (56.0, 210.0, 232.0)
        } else if low.contains("ember") {
            (251.0, 146.0, 60.0)
        } else if low.contains("snow") {
            (186.0, 230.0, 253.0)
        } else if low.contains("gild") {
            (250.0, 204.0, 21.0)
        } else if low.contains("glitch") {
            (57.0, 255.0, 20.0)
        } else {
            (216.0, 180.0, 254.0)
        };
        let cw = 186.0 * s;
        let ch = 96.0 * s;
        let hover_y = (t * 2.0).sin() * 2.8 * s;
        let card_cy = hf * 0.5 + hover_y;
        let x0 = (cx - cw * 0.5) as i32;
        let y0 = (card_cy - ch * 0.5) as i32;
        let x1 = (cx + cw * 0.5) as i32;
        let y1 = (card_cy + ch * 0.5) as i32;
        // Pulsing ambient glow behind card
        let glow_alpha = 0.22 + 0.10 * (t * 2.6).sin();
        draw_flat_ellipse(&mut px, cx, card_cy, cw * 0.68, ch * 0.80, er, eg, eb, glow_alpha);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let on_border = (x - x0) < (1.5 * s) as i32
                    || (x1 - x) < (1.5 * s) as i32
                    || (y - y0) < (1.5 * s) as i32
                    || (y1 - y) < (1.5 * s) as i32;
                if on_border {
                    blend(&mut px, x, y, er, eg, eb, 0.58 + 0.22 * (t * 3.0).sin().abs());
                } else {
                    blend(&mut px, x, y, 15.0, 15.0, 18.0, 0.92);
                }
            }
        }
        // Skeleton avatar circle + 2 text bars matching `store-thumbnail.svelte` lines 100-107
        draw_3d_sphere(&mut px, x0 as f32 + 34.0 * s, card_cy, 16.0 * s, 16.0 * s, er * 0.8 + 40.0, eg * 0.8 + 40.0, eb * 0.8 + 40.0, 0.3, 0.9);
        draw_segment(&mut px, x0 as f32 + 64.0 * s, card_cy - 8.0 * s, x1 as f32 - 22.0 * s, card_cy - 8.0 * s, 3.5 * s, 220.0, 220.0, 226.0, 0.45);
        draw_segment(&mut px, x0 as f32 + 64.0 * s, card_cy + 8.0 * s, x1 as f32 - 58.0 * s, card_cy + 8.0 * s, 2.5 * s, 180.0, 180.0, 190.0, 0.25);
        for i in 0..12u32 {
            let phase = (t * 0.48 + (i as f32) * 0.13).fract();
            let base_x = (((hash.wrapping_add(i * 131)) % 162) as f32) * s;
            let base_y = (((hash.wrapping_add(i * 73)) % 76) as f32) * s;
            let drift_x = (t * 1.9 + i as f32 * 1.3).sin() * 6.0 * s;
            let drift_y = if low.contains("snow") {
                (base_y + phase * ch * 0.85) % (ch - 14.0 * s)
            } else {
                (base_y - phase * ch * 0.75).rem_euclid(ch - 14.0 * s)
            };
            let sx = x0 as f32 + 12.0 * s + base_x + drift_x;
            let sy = y0 as f32 + 8.0 * s + drift_y;
            let twinkle = 0.45 + 0.55 * (t * 4.5 + i as f32 * 0.9).sin().abs();
            draw_flat_ellipse(&mut px, sx, sy, (2.2 + 1.1 * twinkle) * s, (2.2 + 1.1 * twinkle) * s, er, eg, eb, 0.85 * twinkle);
        }
        return px;
    }

    // 2. 3D Tawkathon Character & Whole Character Models (`Cowboy`, `Robot`, `Ninja`, `Goblin`, `Knight`, `Pirate` + all costumes!)
    let (br, bg, bb) = if is_robot {
        (164.0f32, 178.0f32, 196.0f32) // brushed steel
    } else if is_ninja {
        (42.0, 44.0, 62.0) // stealth indigo
    } else if is_goblin {
        (104.0, 178.0, 74.0) // goblin green
    } else if is_knight {
        (178.0, 186.0, 198.0) // polished armor
    } else if is_cowboy {
        (232.0, 182.0, 134.0) // western tan
    } else if is_pirate {
        (232.0, 178.0, 138.0) // swashbuckler
    } else if is_angry || is_beanie || is_blush {
        (244.0, 122.0, 112.0) // warm coral
    } else if is_laugh || is_crown || is_cap {
        (94.0, 202.0, 116.0) // Tawks signature clover green
    } else {
        let palette = [
            (94.0, 202.0, 116.0),  // clover
            (244.0, 122.0, 112.0), // coral
            (86.0, 186.0, 242.0),  // sky
            (250.0, 198.0, 62.0),  // honey
            (176.0, 134.0, 248.0), // violet
        ];
        palette[(hash as usize) % palette.len()]
    };

    // Frame slightly higher when showcasing boots/skates/pants so feet & legs are clearly visible!
    let lower_focus = if is_shoes || is_pants { -24.0 * s } else { 0.0 };
    let (sr, sg, sb) = if is_cowboy {
        (158.0, 102.0, 56.0)
    } else if is_pirate {
        (188.0, 38.0, 48.0)
    } else if is_knight {
        (152.0, 160.0, 174.0)
    } else if is_goblin {
        (118.0, 82.0, 48.0)
    } else if is_shirt {
        if low.contains("hockey") || low.contains("jersey") {
            (218.0, 40.0, 56.0)
        } else if low.contains("hoodie") {
            (72.0, 94.0, 214.0)
        } else {
            (58.0, 178.0, 122.0)
        }
    } else {
        (br, bg, bb)
    };
    let bob = if is_laugh {
        -(t * 7.8).sin().abs() * 5.8 * s
    } else if is_angry {
        (t * 3.4).sin() * 2.2 * s
    } else {
        (t * 2.8).sin() * 3.4 * s
    };
    let angry_shake = if is_angry { (t * 26.0).sin() * 1.4 * s } else { 0.0 };
    let sway = (t * 1.35).sin() * 5.8 * s;
    let cy = cy_base + bob + lower_focus;
    let body_cx = cx + angry_shake * 0.4;
    let head_cx = cx + angry_shake;
    let fx = head_cx - 4.5 * s + sway;
    let arm_bob = (t * 2.8 + 0.9).sin() * 2.2 * s;

    // Legs / Pants / Shoes (`Boots`, `Sneakers`, `Hockey skates`, `Shorts`, `Jeans`, `Track pants`)
    if is_shoes || is_pants {
        let (pr, pg, pb) = if low.contains("jeans") {
            (58.0, 98.0, 172.0)
        } else if low.contains("track") {
            (32.0, 34.0, 42.0)
        } else if low.contains("short") {
            (236.0, 118.0, 52.0)
        } else {
            (62.0, 74.0, 96.0)
        };
        let step = (t * 4.0).sin() * 3.0 * s;
        draw_3d_sphere(&mut px, body_cx - 14.0 * s, cy + 72.0 * s + step, 11.0 * s, 16.0 * s, pr, pg, pb, 0.12, 1.0);
        draw_3d_sphere(&mut px, body_cx + 14.0 * s, cy + 72.0 * s - step, 11.0 * s, 16.0 * s, pr, pg, pb, 0.12, 1.0);
        if low.contains("track") {
            draw_segment(&mut px, body_cx - 22.0 * s, cy + 60.0 * s, body_cx - 22.0 * s, cy + 84.0 * s, 2.0 * s, 250.0, 250.0, 255.0, 0.95);
            draw_segment(&mut px, body_cx + 22.0 * s, cy + 60.0 * s, body_cx + 22.0 * s, cy + 84.0 * s, 2.0 * s, 250.0, 250.0, 255.0, 0.95);
        }
        if low.contains("boots") {
            draw_3d_sphere(&mut px, body_cx - 16.0 * s, cy + 84.0 * s + step, 14.0 * s, 9.5 * s, 128.0, 72.0, 36.0, 0.25, 1.0);
            draw_3d_sphere(&mut px, body_cx + 16.0 * s, cy + 84.0 * s - step, 14.0 * s, 9.5 * s, 128.0, 72.0, 36.0, 0.25, 1.0);
            draw_segment(&mut px, body_cx - 26.0 * s, cy + 91.0 * s + step, body_cx - 5.0 * s, cy + 91.0 * s + step, 2.6 * s, 46.0, 28.0, 18.0, 1.0);
            draw_segment(&mut px, body_cx + 5.0 * s, cy + 91.0 * s - step, body_cx + 26.0 * s, cy + 91.0 * s - step, 2.6 * s, 46.0, 28.0, 18.0, 1.0);
        } else if low.contains("sneaker") {
            draw_3d_sphere(&mut px, body_cx - 16.0 * s, cy + 84.0 * s + step, 14.0 * s, 8.5 * s, 232.0, 48.0, 62.0, 0.28, 1.0);
            draw_3d_sphere(&mut px, body_cx + 16.0 * s, cy + 84.0 * s - step, 14.0 * s, 8.5 * s, 232.0, 48.0, 62.0, 0.28, 1.0);
            draw_segment(&mut px, body_cx - 27.0 * s, cy + 90.0 * s + step, body_cx - 4.0 * s, cy + 90.0 * s + step, 2.5 * s, 248.0, 248.0, 252.0, 1.0);
            draw_segment(&mut px, body_cx + 4.0 * s, cy + 90.0 * s - step, body_cx + 27.0 * s, cy + 90.0 * s - step, 2.5 * s, 248.0, 248.0, 252.0, 1.0);
        } else if low.contains("skate") {
            draw_3d_sphere(&mut px, body_cx - 16.0 * s, cy + 82.0 * s + step, 13.0 * s, 9.0 * s, 26.0, 28.0, 34.0, 0.35, 1.0);
            draw_3d_sphere(&mut px, body_cx + 16.0 * s, cy + 82.0 * s - step, 13.0 * s, 9.0 * s, 26.0, 28.0, 34.0, 0.35, 1.0);
            draw_segment(&mut px, body_cx - 28.0 * s, cy + 93.0 * s + step, body_cx - 3.0 * s, cy + 93.0 * s + step, 2.2 * s, 214.0, 230.0, 244.0, 1.0);
            draw_segment(&mut px, body_cx + 3.0 * s, cy + 93.0 * s - step, body_cx + 28.0 * s, cy + 93.0 * s - step, 2.2 * s, 214.0, 230.0, 244.0, 1.0);
        }
    }

    // Arms tucked at sides (plus Mittens / Hockey gloves when showcased!)
    draw_3d_sphere(&mut px, body_cx - 38.0 * s, cy + 44.0 * s + arm_bob, 12.0 * s, 22.0 * s, sr * 0.94, sg * 0.94, sb * 0.94, 0.10, 1.0);
    draw_3d_sphere(&mut px, body_cx + 38.0 * s, cy + 44.0 * s - arm_bob, 12.0 * s, 22.0 * s, sr * 0.94, sg * 0.94, sb * 0.94, 0.10, 1.0);
    if is_gloves {
        let (gr, gg, gb) = if low.contains("hockey") { (216.0, 38.0, 52.0) } else { (228.0, 62.0, 74.0) };
        draw_3d_sphere(&mut px, body_cx - 42.0 * s, cy + 52.0 * s + arm_bob, 13.5 * s, 13.0 * s, gr, gg, gb, 0.22, 1.0);
        draw_3d_sphere(&mut px, body_cx + 42.0 * s, cy + 52.0 * s - arm_bob, 13.5 * s, 13.0 * s, gr, gg, gb, 0.22, 1.0);
        draw_3d_sphere(&mut px, body_cx - 41.0 * s, cy + 42.0 * s + arm_bob, 12.0 * s, 4.5 * s, 246.0, 246.0, 250.0, 0.1, 1.0);
        draw_3d_sphere(&mut px, body_cx + 41.0 * s, cy + 42.0 * s - arm_bob, 12.0 * s, 4.5 * s, 246.0, 246.0, 250.0, 0.1, 1.0);
    }

    // Torso sphere + belly / outfit details
    draw_3d_sphere(&mut px, body_cx, cy + 46.0 * s, 38.0 * s, 36.0 * s, sr, sg, sb, if is_robot || is_knight { 0.45 } else { 0.14 }, 1.0);
    if is_shirt {
        draw_3d_sphere(&mut px, fx, cy + 32.0 * s, 24.0 * s, 6.0 * s, 244.0, 244.0, 248.0, 0.15, 0.95);
        if low.contains("jersey") || low.contains("hockey") {
            draw_segment(&mut px, body_cx - 32.0 * s, cy + 50.0 * s, body_cx + 32.0 * s, cy + 50.0 * s, 4.0 * s, 248.0, 248.0, 252.0, 0.92);
        }
    } else if is_cowboy {
        // Red western neckerchief + gold sheriff star!
        draw_3d_sphere(&mut px, fx, cy + 28.0 * s, 22.0 * s, 8.0 * s, 214.0, 42.0, 48.0, 0.15, 1.0);
        draw_3d_sphere(&mut px, fx - 12.0 * s, cy + 44.0 * s, 5.5 * s, 5.5 * s, 250.0, 204.0, 21.0, 0.85, 1.0);
    } else if is_robot {
        // Chest power core + LED indicators
        let led_a = 0.65 + 0.35 * (t * 5.0).sin().abs();
        draw_3d_sphere(&mut px, fx, cy + 44.0 * s, 10.0 * s, 10.0 * s, 56.0, 220.0, 248.0, 0.7, led_a);
    } else if is_pirate {
        draw_segment(&mut px, body_cx - 26.0 * s, cy + 32.0 * s, body_cx + 26.0 * s, cy + 62.0 * s, 4.5 * s, 42.0, 32.0, 28.0, 1.0);
        draw_3d_sphere(&mut px, fx, cy + 47.0 * s, 6.0 * s, 6.0 * s, 248.0, 202.0, 44.0, 0.7, 1.0);
    } else {
        draw_3d_sphere(&mut px, fx, cy + 48.0 * s, 23.0 * s, 22.0 * s, 250.0, 238.0, 228.0, 0.08, 0.92);
    }

    // Neck accessories (`Bow tie`, `Scarf`, `Gold medal`)
    if is_char_bowtie {
        draw_3d_sphere(&mut px, fx - 9.0 * s, cy + 27.0 * s, 9.0 * s, 6.0 * s, 224.0, 46.0, 86.0, 0.25, 1.0);
        draw_3d_sphere(&mut px, fx + 9.0 * s, cy + 27.0 * s, 9.0 * s, 6.0 * s, 224.0, 46.0, 86.0, 0.25, 1.0);
        draw_3d_sphere(&mut px, fx, cy + 27.0 * s, 4.5 * s, 4.5 * s, 250.0, 204.0, 21.0, 0.5, 1.0);
    } else if is_char_scarf {
        let sw = (t * 2.8).sin() * 4.0 * s;
        draw_3d_sphere(&mut px, head_cx, cy + 25.0 * s, 32.0 * s, 8.5 * s, 220.0, 52.0, 62.0, 0.15, 1.0);
        draw_segment(&mut px, head_cx + 12.0 * s, cy + 28.0 * s, head_cx + 16.0 * s + sw, cy + 52.0 * s, 6.5 * s, 220.0, 52.0, 62.0, 1.0);
    } else if is_medal {
        draw_segment(&mut px, fx - 14.0 * s, cy + 22.0 * s, fx, cy + 44.0 * s, 3.0 * s, 220.0, 44.0, 56.0, 1.0);
        draw_segment(&mut px, fx + 14.0 * s, cy + 22.0 * s, fx, cy + 44.0 * s, 3.0 * s, 220.0, 44.0, 56.0, 1.0);
        draw_3d_sphere(&mut px, fx, cy + 48.0 * s, 11.0 * s, 11.0 * s, 252.0, 206.0, 38.0, 0.9, 1.0);
    }

    // Loot Bags slung at side (`Christmas stocking`, `Pillowcase`, `Pumpkin pail`, `Santa sack`)
    if is_bag {
        let bag_sway = (t * 3.0).sin() * 4.5 * s;
        let bx = body_cx + 46.0 * s + bag_sway * 0.5;
        let by = cy + 26.0 * s;
        if low.contains("stocking") {
            draw_segment(&mut px, bx, by - 14.0 * s, bx + bag_sway * 0.4, by + 16.0 * s, 11.0 * s, 218.0, 36.0, 48.0, 1.0);
            draw_3d_sphere(&mut px, bx + 11.0 * s + bag_sway * 0.5, by + 20.0 * s, 14.0 * s, 9.5 * s, 218.0, 36.0, 48.0, 0.2, 1.0);
            draw_3d_sphere(&mut px, bx, by - 16.0 * s, 14.0 * s, 6.0 * s, 248.0, 248.0, 252.0, 0.15, 1.0);
            draw_segment(&mut px, bx - 4.0 * s, by - 20.0 * s, bx - 10.0 * s, by - 32.0 * s, 3.2 * s, 248.0, 248.0, 252.0, 1.0);
            draw_segment(&mut px, bx - 6.0 * s, by - 24.0 * s, bx - 8.0 * s, by - 28.0 * s, 3.2 * s, 224.0, 38.0, 48.0, 1.0);
        } else if low.contains("pumpkin") {
            draw_3d_sphere(&mut px, bx, by + 8.0 * s, 18.0 * s, 16.0 * s, 244.0, 128.0, 28.0, 0.25, 1.0);
            draw_flat_ellipse(&mut px, bx - 5.5 * s, by + 4.0 * s, 3.0 * s, 3.0 * s, 36.0, 20.0, 12.0, 0.95);
            draw_flat_ellipse(&mut px, bx + 5.5 * s, by + 4.0 * s, 3.0 * s, 3.0 * s, 36.0, 20.0, 12.0, 0.95);
            draw_segment(&mut px, bx - 6.0 * s, by + 13.0 * s, bx + 6.0 * s, by + 13.0 * s, 2.0 * s, 36.0, 20.0, 12.0, 0.95);
            draw_segment(&mut px, bx, by - 8.0 * s, bx + 2.0 * s, by - 15.0 * s, 2.6 * s, 72.0, 142.0, 56.0, 1.0);
        } else if low.contains("santa sack") {
            draw_3d_sphere(&mut px, bx, by + 10.0 * s, 20.0 * s, 22.0 * s, 212.0, 36.0, 46.0, 0.18, 1.0);
            draw_segment(&mut px, bx - 12.0 * s, by - 8.0 * s, bx + 12.0 * s, by - 8.0 * s, 3.0 * s, 250.0, 204.0, 21.0, 1.0);
        } else {
            draw_3d_sphere(&mut px, bx, by + 10.0 * s, 18.0 * s, 22.0 * s, 240.0, 234.0, 220.0, 0.12, 1.0);
        }
    }

    // Back ears / horns / antlers / ninja sash / goblin ears
    let hat_lag = (t * 2.8 - 0.35).sin() * 1.8 * s;
    if is_rabbit {
        let ear_sway = (t * 3.1).sin() * 3.2 * s;
        draw_3d_sphere(&mut px, head_cx - 16.0 * s - ear_sway * 0.5, cy - 42.0 * s + hat_lag, 8.5 * s, 23.0 * s, 244.0, 244.0, 248.0, 0.18, 1.0);
        draw_3d_sphere(&mut px, head_cx + 16.0 * s + ear_sway * 0.5, cy - 42.0 * s + hat_lag, 8.5 * s, 23.0 * s, 244.0, 244.0, 248.0, 0.18, 1.0);
        draw_flat_ellipse(&mut px, head_cx - 16.0 * s - ear_sway * 0.5, cy - 40.0 * s + hat_lag, 4.2 * s, 14.0 * s, 248.0, 166.0, 188.0, 0.95);
        draw_flat_ellipse(&mut px, head_cx + 16.0 * s + ear_sway * 0.5, cy - 40.0 * s + hat_lag, 4.2 * s, 14.0 * s, 248.0, 166.0, 188.0, 0.95);
    } else if is_horns {
        draw_3d_sphere(&mut px, head_cx - 24.0 * s, cy - 30.0 * s + hat_lag, 8.0 * s, 16.0 * s, 208.0, 38.0, 52.0, 0.35, 1.0);
        draw_3d_sphere(&mut px, head_cx + 24.0 * s, cy - 30.0 * s + hat_lag, 8.0 * s, 16.0 * s, 208.0, 38.0, 52.0, 0.35, 1.0);
    } else if is_antlers {
        draw_segment(&mut px, head_cx - 16.0 * s, cy - 26.0 * s, head_cx - 32.0 * s, cy - 52.0 * s + hat_lag, 3.6 * s, 138.0, 86.0, 48.0, 1.0);
        draw_segment(&mut px, head_cx - 24.0 * s, cy - 40.0 * s, head_cx - 16.0 * s, cy - 49.0 * s + hat_lag, 2.8 * s, 138.0, 86.0, 48.0, 1.0);
        draw_segment(&mut px, head_cx + 16.0 * s, cy - 26.0 * s, head_cx + 32.0 * s, cy - 52.0 * s + hat_lag, 3.6 * s, 138.0, 86.0, 48.0, 1.0);
        draw_segment(&mut px, head_cx + 24.0 * s, cy - 40.0 * s, head_cx + 16.0 * s, cy - 49.0 * s + hat_lag, 2.8 * s, 138.0, 86.0, 48.0, 1.0);
    } else if is_goblin {
        draw_segment(&mut px, head_cx - 28.0 * s, cy - 4.0 * s, head_cx - 50.0 * s, cy - 14.0 * s, 6.5 * s, 94.0, 168.0, 64.0, 1.0);
        draw_segment(&mut px, head_cx + 28.0 * s, cy - 4.0 * s, head_cx + 50.0 * s, cy - 14.0 * s, 6.5 * s, 94.0, 168.0, 64.0, 1.0);
    } else if is_ninja {
        let tail = (t * 6.0).sin() * 6.0 * s;
        draw_segment(&mut px, head_cx + 28.0 * s, cy - 16.0 * s, head_cx + 54.0 * s, cy - 10.0 * s + tail, 4.5 * s, 218.0, 38.0, 52.0, 1.0);
    } else if is_robot {
        draw_segment(&mut px, head_cx, cy - 32.0 * s, head_cx + sway * 0.2, cy - 48.0 * s, 2.4 * s, 140.0, 152.0, 168.0, 1.0);
        draw_3d_sphere(&mut px, head_cx + sway * 0.2, cy - 50.0 * s, 5.2 * s, 5.2 * s, 56.0, 224.0, 255.0, 0.8, 1.0);
    }

    // 3D Character Head Sphere
    draw_3d_sphere(&mut px, head_cx, cy - 2.0 * s, 34.0 * s, 32.0 * s, br, bg, bb, if is_robot || is_knight { 0.5 } else { 0.22 }, 1.0);

    // Facial Expressions (`reactions/face.ts`: all 10 reactions + Robot visor + Knight visor + Pirate eyepatch!)
    if is_robot {
        draw_3d_sphere(&mut px, fx, cy - 4.0 * s, 24.0 * s, 10.5 * s, 18.0, 28.0, 42.0, 0.6, 1.0);
        let glow = 0.75 + 0.25 * (t * 4.0).sin().abs();
        draw_flat_ellipse(&mut px, fx - 9.5 * s, cy - 4.0 * s, 5.2 * s, 5.2 * s, 56.0, 232.0, 255.0, glow);
        draw_flat_ellipse(&mut px, fx + 9.5 * s, cy - 4.0 * s, 5.2 * s, 5.2 * s, 56.0, 232.0, 255.0, glow);
    } else if is_knight {
        draw_3d_sphere(&mut px, head_cx, cy - 36.0 * s + hat_lag, 8.0 * s, 14.0 * s, 218.0, 36.0, 48.0, 0.2, 1.0);
        draw_segment(&mut px, fx - 20.0 * s, cy - 4.0 * s, fx + 20.0 * s, cy - 4.0 * s, 4.2 * s, 22.0, 24.0, 32.0, 1.0);
        draw_segment(&mut px, fx, cy - 10.0 * s, fx, cy + 12.0 * s, 2.5 * s, 22.0, 24.0, 32.0, 1.0);
    } else if is_ninja {
        // Ninja headband + bright eyes slit
        draw_3d_sphere(&mut px, head_cx, cy - 15.0 * s, 34.5 * s, 5.5 * s, 218.0, 38.0, 52.0, 0.2, 1.0);
        draw_3d_sphere(&mut px, fx, cy - 3.0 * s, 22.0 * s, 8.5 * s, 236.0, 194.0, 158.0, 0.15, 1.0);
        draw_3d_sphere(&mut px, fx - 9.0 * s, cy - 3.0 * s, 4.0 * s, 4.4 * s, 20.0, 20.0, 28.0, 0.6, 1.0);
        draw_3d_sphere(&mut px, fx + 9.0 * s, cy - 3.0 * s, 4.0 * s, 4.4 * s, 20.0, 20.0, 28.0, 0.6, 1.0);
    } else if is_angry {
        let flush_a = 0.24 + 0.14 * (t * 4.2).sin().abs();
        draw_flat_ellipse(&mut px, fx, cy - 12.0 * s, 24.0 * s, 12.0 * s, 235.0, 48.0, 56.0, flush_a);
        draw_3d_sphere(&mut px, fx - 11.5 * s, cy - 3.0 * s, 6.8 * s, 7.6 * s, 252.0, 252.0, 255.0, 0.2, 1.0);
        draw_3d_sphere(&mut px, fx + 11.5 * s, cy - 3.0 * s, 6.8 * s, 7.6 * s, 252.0, 252.0, 255.0, 0.2, 1.0);
        draw_3d_sphere(&mut px, fx - 11.0 * s, cy - 2.5 * s, 3.4 * s, 3.8 * s, 24.0, 20.0, 28.0, 0.5, 1.0);
        draw_3d_sphere(&mut px, fx + 12.0 * s, cy - 2.5 * s, 3.4 * s, 3.8 * s, 24.0, 20.0, 28.0, 0.5, 1.0);
        let brow_dip = (t * 5.0).sin() * 1.2 * s;
        draw_segment(&mut px, fx - 20.0 * s, cy - 14.0 * s, fx - 4.0 * s, cy - 8.5 * s + brow_dip, 2.5 * s, 28.0, 22.0, 28.0, 1.0);
        draw_segment(&mut px, fx + 20.0 * s, cy - 14.0 * s, fx + 4.0 * s, cy - 8.5 * s + brow_dip, 2.5 * s, 28.0, 22.0, 28.0, 1.0);
        draw_segment(&mut px, fx - 7.5 * s, cy + 12.5 * s, fx, cy + 9.5 * s, 2.1 * s, 54.0, 18.0, 26.0, 1.0);
        draw_segment(&mut px, fx, cy + 9.5 * s, fx + 7.5 * s, cy + 12.5 * s, 2.1 * s, 54.0, 18.0, 26.0, 1.0);
        for k in 0..3u32 {
            let p = (t * 1.15 + (k as f32) * 0.333).fract();
            let puff_dx = (34.0 + p * 22.0) * s;
            let puff_dy = -(14.0 + p * 34.0) * s;
            let puff_r = (6.8 + p * 6.5) * s;
            let puff_a = ((1.0 - p).powf(0.75) * (p * 5.0).min(1.0) * 0.92).clamp(0.0, 0.92);
            draw_3d_sphere(&mut px, head_cx - puff_dx, cy + puff_dy, puff_r, puff_r * 0.88, 238.0, 242.0, 248.0, 0.15, puff_a);
            draw_3d_sphere(&mut px, head_cx + puff_dx - 2.0 * s, cy + puff_dy, puff_r, puff_r * 0.88, 238.0, 242.0, 248.0, 0.15, puff_a);
        }
    } else if is_laugh {
        draw_segment(&mut px, fx - 18.0 * s, cy - 3.0 * s, fx - 12.0 * s, cy - 9.5 * s, 2.4 * s, 24.0, 24.0, 32.0, 1.0);
        draw_segment(&mut px, fx - 12.0 * s, cy - 9.5 * s, fx - 6.0 * s, cy - 3.0 * s, 2.4 * s, 24.0, 24.0, 32.0, 1.0);
        draw_segment(&mut px, fx + 6.0 * s, cy - 3.0 * s, fx + 12.0 * s, cy - 9.5 * s, 2.4 * s, 24.0, 24.0, 32.0, 1.0);
        draw_segment(&mut px, fx + 12.0 * s, cy - 9.5 * s, fx + 18.0 * s, cy - 3.0 * s, 2.4 * s, 24.0, 24.0, 32.0, 1.0);
        for k in 0..2u32 {
            let tp = (t * 1.6 + (k as f32) * 0.5).fract();
            let tdx = (20.0 + tp * 14.0) * s;
            let tdy = (1.0 - (tp * std::f32::consts::PI).sin() * 6.0 + tp * 10.0) * s;
            let ta = (1.0 - tp) * 0.95;
            draw_3d_sphere(&mut px, fx - tdx, cy + tdy, 4.8 * s, 3.4 * s, 88.0, 206.0, 255.0, 0.8, ta);
            draw_3d_sphere(&mut px, fx + tdx, cy + tdy, 4.8 * s, 3.4 * s, 88.0, 206.0, 255.0, 0.8, ta);
        }
        let m_open = (10.0 + (t * 9.5).sin().abs() * 2.4) * s;
        draw_flat_ellipse(&mut px, fx, cy + 9.5 * s, 12.5 * s, m_open, 72.0, 18.0, 34.0, 1.0);
        draw_flat_ellipse(&mut px, fx, cy + 3.0 * s, 13.5 * s, 5.2 * s, br * 0.92, bg * 0.92, bb * 0.92, 1.0);
        draw_segment(&mut px, fx - 9.0 * s, cy + 6.8 * s, fx + 9.0 * s, cy + 6.8 * s, 2.0 * s, 252.0, 252.0, 255.0, 0.95);
        draw_flat_ellipse(&mut px, fx, cy + 14.5 * s, 6.8 * s, 4.0 * s, 252.0, 114.0, 146.0, 1.0);
    } else if is_blush {
        let blush_a = 0.60 + 0.22 * (t * 3.0).sin().abs();
        draw_flat_ellipse(&mut px, fx - 17.5 * s, cy + 5.5 * s, 9.5 * s, 5.8 * s, 255.0, 96.0, 138.0, blush_a);
        draw_flat_ellipse(&mut px, fx + 17.5 * s, cy + 5.5 * s, 9.5 * s, 5.8 * s, 255.0, 96.0, 138.0, blush_a);
        for off in [-3.5f32, 0.0, 3.5] {
            draw_segment(&mut px, fx - 18.5 * s + off * s, cy + 7.5 * s, fx - 16.5 * s + off * s, cy + 3.5 * s, 0.9 * s, 255.0, 165.0, 190.0, 0.75);
            draw_segment(&mut px, fx + 16.5 * s + off * s, cy + 7.5 * s, fx + 18.5 * s + off * s, cy + 3.5 * s, 0.9 * s, 255.0, 165.0, 190.0, 0.75);
        }
        let star_r = (2.4 + 0.5 * (t * 5.0).sin()) * s;
        draw_3d_sphere(&mut px, fx - 11.0 * s, cy - 4.5 * s, 6.5 * s, 7.8 * s, 26.0, 24.0, 34.0, 0.5, 1.0);
        draw_3d_sphere(&mut px, fx + 11.0 * s, cy - 4.5 * s, 6.5 * s, 7.8 * s, 26.0, 24.0, 34.0, 0.5, 1.0);
        draw_flat_ellipse(&mut px, fx - 13.0 * s, cy - 7.5 * s, star_r, star_r, 255.0, 255.0, 255.0, 1.0);
        draw_flat_ellipse(&mut px, fx + 9.0 * s, cy - 7.5 * s, star_r, star_r, 255.0, 255.0, 255.0, 1.0);
        draw_segment(&mut px, fx - 5.5 * s, cy + 9.5 * s, fx - 2.2 * s, cy + 11.8 * s, 1.6 * s, 82.0, 24.0, 42.0, 1.0);
        draw_segment(&mut px, fx - 2.2 * s, cy + 11.8 * s, fx, cy + 9.2 * s, 1.6 * s, 82.0, 24.0, 42.0, 1.0);
        draw_segment(&mut px, fx, cy + 9.2 * s, fx + 2.2 * s, cy + 11.8 * s, 1.6 * s, 82.0, 24.0, 42.0, 1.0);
        draw_segment(&mut px, fx + 2.2 * s, cy + 11.8 * s, fx + 5.5 * s, cy + 9.5 * s, 1.6 * s, 82.0, 24.0, 42.0, 1.0);
    } else if is_heart {
        let hp = (7.0 + 0.9 * (t * 4.5).sin().abs()) * s;
        draw_3d_sphere(&mut px, fx - 12.0 * s, cy - 4.0 * s, hp, hp, 244.0, 46.0, 96.0, 0.5, 1.0);
        draw_3d_sphere(&mut px, fx + 12.0 * s, cy - 4.0 * s, hp, hp, 244.0, 46.0, 96.0, 0.5, 1.0);
        draw_flat_ellipse(&mut px, fx, cy + 9.5 * s, 6.5 * s, 4.5 * s, 82.0, 22.0, 38.0, 0.95);
    } else if is_starry {
        let sp = (6.8 + 1.2 * (t * 5.0).sin().abs()) * s;
        draw_3d_sphere(&mut px, fx - 11.5 * s, cy - 4.0 * s, sp, sp, 255.0, 210.0, 42.0, 0.8, 1.0);
        draw_3d_sphere(&mut px, fx + 11.5 * s, cy - 4.0 * s, sp, sp, 255.0, 210.0, 42.0, 0.8, 1.0);
        draw_flat_ellipse(&mut px, fx - 11.5 * s, cy - 4.0 * s, sp * 0.45, sp * 0.45, 255.0, 255.0, 232.0, 0.95);
        draw_flat_ellipse(&mut px, fx + 11.5 * s, cy - 4.0 * s, sp * 0.45, sp * 0.45, 255.0, 255.0, 232.0, 0.95);
        draw_segment(&mut px, fx - 6.0 * s, cy + 9.0 * s, fx, cy + 12.5 * s, 1.8 * s, 72.0, 24.0, 36.0, 1.0);
        draw_segment(&mut px, fx, cy + 12.5 * s, fx + 6.0 * s, cy + 9.0 * s, 1.8 * s, 72.0, 24.0, 36.0, 1.0);
    } else if is_sleepy {
        draw_segment(&mut px, fx - 17.0 * s, cy - 3.0 * s, fx - 6.0 * s, cy - 3.0 * s, 2.2 * s, 28.0, 26.0, 36.0, 1.0);
        draw_segment(&mut px, fx + 6.0 * s, cy - 3.0 * s, fx + 17.0 * s, cy - 3.0 * s, 2.2 * s, 28.0, 26.0, 36.0, 1.0);
        draw_flat_ellipse(&mut px, fx, cy + 10.0 * s, 4.2 * s, 4.2 * s, 72.0, 24.0, 36.0, 0.9);
        // Drifting sleepy Z bubbles
        for k in 0..2u32 {
            let zp = (t * 0.8 + k as f32 * 0.5).fract();
            let zx = head_cx + (26.0 + zp * 16.0) * s;
            let zy = cy - (18.0 + zp * 28.0) * s;
            let za = (1.0 - zp) * 0.9;
            draw_segment(&mut px, zx - 4.0 * s, zy - 4.0 * s, zx + 4.0 * s, zy - 4.0 * s, 1.5 * s, 186.0, 218.0, 255.0, za);
            draw_segment(&mut px, zx + 4.0 * s, zy - 4.0 * s, zx - 4.0 * s, zy + 4.0 * s, 1.5 * s, 186.0, 218.0, 255.0, za);
            draw_segment(&mut px, zx - 4.0 * s, zy + 4.0 * s, zx + 4.0 * s, zy + 4.0 * s, 1.5 * s, 186.0, 218.0, 255.0, za);
        }
    } else {
        let blink_phase = (t % 3.4) / 3.4;
        let blinking = t > 0.1 && blink_phase > 0.93;
        draw_flat_ellipse(&mut px, fx - 17.0 * s, cy + 6.5 * s, 6.5 * s, 4.0 * s, 255.0, 126.0, 146.0, 0.42);
        draw_flat_ellipse(&mut px, fx + 17.0 * s, cy + 6.5 * s, 6.5 * s, 4.0 * s, 255.0, 126.0, 146.0, 0.42);
        if blinking && !is_pirate {
            draw_segment(&mut px, fx - 16.5 * s, cy - 4.0 * s, fx - 6.0 * s, cy - 4.0 * s, 2.2 * s, 24.0, 24.0, 32.0, 1.0);
            draw_segment(&mut px, fx + 6.0 * s, cy - 4.0 * s, fx + 16.5 * s, cy - 4.0 * s, 2.2 * s, 24.0, 24.0, 32.0, 1.0);
        } else {
            draw_3d_sphere(&mut px, fx - 11.5 * s, cy - 4.0 * s, 6.8 * s, 8.2 * s, 252.0, 252.0, 255.0, 0.15, 1.0);
            draw_3d_sphere(&mut px, fx - 10.5 * s, cy - 3.5 * s, 3.6 * s, 4.2 * s, 22.0, 22.0, 28.0, 0.6, 1.0);
            draw_flat_ellipse(&mut px, fx - 12.0 * s, cy - 5.8 * s, 1.5 * s, 1.5 * s, 255.0, 255.0, 255.0, 1.0);
            if is_pirate {
                // Pirate black eyepatch + diagonal strap!
                draw_segment(&mut px, head_cx - 24.0 * s, cy - 22.0 * s, head_cx + 30.0 * s, cy - 2.0 * s, 2.0 * s, 22.0, 22.0, 28.0, 1.0);
                draw_3d_sphere(&mut px, fx + 11.5 * s, cy - 4.0 * s, 8.8 * s, 8.0 * s, 22.0, 22.0, 28.0, 0.35, 1.0);
            } else if is_wink {
                draw_segment(&mut px, fx + 6.0 * s, cy - 4.0 * s, fx + 16.5 * s, cy - 4.0 * s, 2.2 * s, 24.0, 24.0, 32.0, 1.0);
            } else {
                draw_3d_sphere(&mut px, fx + 11.5 * s, cy - 4.0 * s, 6.8 * s, 8.2 * s, 252.0, 252.0, 255.0, 0.15, 1.0);
                draw_3d_sphere(&mut px, fx + 12.5 * s, cy - 3.5 * s, 3.6 * s, 4.2 * s, 22.0, 22.0, 28.0, 0.6, 1.0);
                draw_flat_ellipse(&mut px, fx + 11.0 * s, cy - 5.8 * s, 1.5 * s, 1.5 * s, 255.0, 255.0, 255.0, 1.0);
            }
            if is_smug {
                draw_segment(&mut px, fx - 19.0 * s, cy - 8.5 * s, fx - 4.0 * s, cy - 8.5 * s, 2.4 * s, br * 0.85, bg * 0.85, bb * 0.85, 1.0);
                draw_segment(&mut px, fx + 4.0 * s, cy - 8.5 * s, fx + 19.0 * s, cy - 8.5 * s, 2.4 * s, br * 0.85, bg * 0.85, bb * 0.85, 1.0);
            }
        }
        if is_shock {
            draw_flat_ellipse(&mut px, fx, cy + 10.5 * s, 5.2 * s, 6.5 * s, 64.0, 20.0, 32.0, 0.95);
        } else if is_tongue {
            draw_segment(&mut px, fx - 7.0 * s, cy + 9.0 * s, fx + 7.0 * s, cy + 9.0 * s, 2.0 * s, 72.0, 24.0, 36.0, 1.0);
            draw_3d_sphere(&mut px, fx + 2.0 * s, cy + 14.5 * s, 5.5 * s, 6.8 * s, 252.0, 106.0, 146.0, 0.25, 1.0);
        } else if is_smug {
            draw_segment(&mut px, fx - 4.0 * s, cy + 11.0 * s, fx + 9.5 * s, cy + 7.5 * s, 1.9 * s, 72.0, 24.0, 36.0, 1.0);
        } else {
            draw_segment(&mut px, fx - 6.0 * s, cy + 9.0 * s, fx, cy + 12.0 * s, 1.8 * s, 72.0, 24.0, 36.0, 0.95);
            draw_segment(&mut px, fx, cy + 12.0 * s, fx + 6.0 * s, cy + 9.0 * s, 1.8 * s, 72.0, 24.0, 36.0, 0.95);
        }
    }

    // Cigar with glowing orange ember + rising smoke wisps!
    if is_cigar {
        draw_segment(&mut px, fx + 4.0 * s, cy + 10.5 * s, fx + 27.0 * s, cy + 14.0 * s, 3.6 * s, 122.0, 72.0, 40.0, 1.0);
        let emb = 0.7 + 0.3 * (t * 6.0).sin().abs();
        draw_3d_sphere(&mut px, fx + 29.0 * s, cy + 14.5 * s, 4.0 * s, 4.0 * s, 255.0, 118.0, 36.0, 0.4, emb);
        for k in 0..3u32 {
            let sp = (t * 0.95 + k as f32 * 0.33).fract();
            let sx = fx + 31.0 * s + (t * 2.5 + k as f32).sin() * 4.0 * s + sp * 8.0 * s;
            let sy = cy + 10.0 * s - sp * 34.0 * s;
            let sr_p = (3.8 + sp * 5.2) * s;
            draw_3d_sphere(&mut px, sx, sy, sr_p, sr_p * 0.85, 224.0, 228.0, 236.0, 0.1, (1.0 - sp) * 0.65);
        }
    }

    // 4. 3D Headwear & Eyewear (`Beanie`, `Cap`, `Visor`, `Top hat`, `Wizard hat`, `Santa hat`, `Elf hat`, `Cowboy`, `Pirate`, `Crown`, `Halo`, `Headphones`, `Glasses`)
    let hy = cy + hat_lag * 0.45;
    if is_cowboy {
        // Wide-brimmed Stetson cowboy hat!
        draw_3d_sphere(&mut px, head_cx, hy - 20.0 * s, 48.0 * s, 8.5 * s, 142.0, 84.0, 42.0, 0.18, 1.0);
        draw_3d_sphere(&mut px, head_cx, hy - 32.0 * s, 26.0 * s, 16.0 * s, 156.0, 94.0, 48.0, 0.2, 1.0);
        draw_segment(&mut px, head_cx - 24.0 * s, hy - 22.0 * s, head_cx + 24.0 * s, hy - 22.0 * s, 3.0 * s, 68.0, 38.0, 20.0, 1.0);
    } else if is_pirate {
        // Black pirate bicorne hat + white skull emblem
        draw_3d_sphere(&mut px, head_cx, hy - 22.0 * s, 44.0 * s, 12.0 * s, 26.0, 26.0, 34.0, 0.28, 1.0);
        draw_3d_sphere(&mut px, head_cx, hy - 31.0 * s, 28.0 * s, 14.0 * s, 32.0, 32.0, 42.0, 0.25, 1.0);
        draw_flat_ellipse(&mut px, fx, hy - 28.0 * s, 6.0 * s, 5.5 * s, 242.0, 242.0, 246.0, 0.95);
    } else if is_elf {
        // Pointed green festive Elf hat with red scalloped trim & golden jingle bell!
        draw_3d_sphere(&mut px, head_cx, hy - 18.0 * s, 36.0 * s, 8.5 * s, 218.0, 42.0, 52.0, 0.18, 1.0);
        draw_segment(&mut px, head_cx, hy - 22.0 * s, head_cx + 22.0 * s + sway * 0.4, hy - 48.0 * s + hat_lag, 14.0 * s, 42.0, 168.0, 74.0, 1.0);
        draw_3d_sphere(&mut px, head_cx + 28.0 * s + sway * 0.4, hy - 44.0 * s + hat_lag, 6.5 * s, 6.5 * s, 250.0, 204.0, 21.0, 0.75, 1.0);
    } else if is_beanie {
        draw_3d_sphere(&mut px, head_cx, hy - 23.0 * s, 34.0 * s, 22.0 * s, 44.0, 62.0, 114.0, 0.14, 1.0);
        draw_3d_sphere(&mut px, head_cx, hy - 11.5 * s, 36.0 * s, 7.8 * s, 238.0, 242.0, 248.0, 0.12, 1.0);
        draw_3d_sphere(&mut px, head_cx + sway * 0.2, hy - 43.0 * s + hat_lag * 0.5, 9.2 * s, 8.6 * s, 246.0, 248.0, 252.0, 0.16, 1.0);
    } else if is_cap {
        draw_3d_sphere(&mut px, head_cx, hy - 23.0 * s, 34.0 * s, 19.0 * s, 40.0, 122.0, 236.0, 0.22, 1.0);
        draw_3d_sphere(&mut px, head_cx - 12.0 * s + sway * 0.6, hy - 13.0 * s, 32.0 * s, 6.5 * s, 28.0, 92.0, 196.0, 0.25, 1.0);
    } else if is_visor {
        draw_3d_sphere(&mut px, head_cx, hy - 17.0 * s, 35.0 * s, 7.0 * s, 240.0, 244.0, 250.0, 0.2, 1.0);
        draw_3d_sphere(&mut px, head_cx - 10.0 * s + sway * 0.6, hy - 12.0 * s, 32.0 * s, 5.5 * s, 57.0, 255.0, 20.0, 0.35, 0.96);
    } else if is_tophat {
        draw_3d_sphere(&mut px, head_cx, hy - 22.0 * s, 40.0 * s, 6.5 * s, 28.0, 28.0, 36.0, 0.35, 1.0);
        draw_segment(&mut px, head_cx, hy - 26.0 * s, head_cx + sway * 0.2, hy - 46.0 * s, 21.0 * s, 32.0, 32.0, 42.0, 1.0);
        draw_segment(&mut px, head_cx - 21.0 * s, hy - 26.0 * s, head_cx + 21.0 * s, hy - 26.0 * s, 3.5 * s, 224.0, 54.0, 66.0, 1.0);
    } else if is_wizard {
        draw_3d_sphere(&mut px, head_cx, hy - 20.0 * s, 42.0 * s, 7.5 * s, 88.0, 56.0, 188.0, 0.25, 1.0);
        draw_segment(&mut px, head_cx, hy - 24.0 * s, head_cx + 8.0 * s + sway * 0.4, hy - 52.0 * s + hat_lag, 16.0 * s, 102.0, 68.0, 212.0, 1.0);
        draw_flat_ellipse(&mut px, head_cx - 4.0 * s, hy - 34.0 * s, 3.2 * s, 3.2 * s, 250.0, 204.0, 21.0, 1.0);
    } else if is_santa {
        draw_3d_sphere(&mut px, head_cx, hy - 24.0 * s, 32.0 * s, 20.0 * s, 220.0, 38.0, 48.0, 0.2, 1.0);
        draw_3d_sphere(&mut px, head_cx, hy - 13.0 * s, 36.0 * s, 8.0 * s, 248.0, 248.0, 252.0, 0.1, 1.0);
        draw_3d_sphere(&mut px, head_cx + 24.0 * s + sway * 0.3, hy - 34.0 * s + hat_lag, 9.0 * s, 9.0 * s, 248.0, 248.0, 252.0, 0.15, 1.0);
    } else if is_crown {
        draw_3d_sphere(&mut px, head_cx, hy - 30.0 * s, 24.0 * s, 7.5 * s, 250.0, 204.0, 21.0, 0.75, 1.0);
        draw_3d_sphere(&mut px, head_cx - 14.0 * s, hy - 38.0 * s, 6.0 * s, 9.5 * s, 250.0, 204.0, 21.0, 0.75, 1.0);
        draw_3d_sphere(&mut px, head_cx, hy - 41.0 * s, 6.5 * s, 11.0 * s, 250.0, 204.0, 21.0, 0.75, 1.0);
        draw_3d_sphere(&mut px, head_cx + 14.0 * s, hy - 38.0 * s, 6.0 * s, 9.5 * s, 250.0, 204.0, 21.0, 0.75, 1.0);
    } else if is_halo {
        let halo_y = hy - 44.0 * s + (t * 3.5).sin() * 2.5 * s;
        draw_flat_ellipse(&mut px, head_cx, halo_y, 28.0 * s, 8.5 * s, 255.0, 232.0, 120.0, 0.40);
        draw_3d_sphere(&mut px, head_cx, halo_y, 24.0 * s, 5.5 * s, 255.0, 224.0, 82.0, 0.85, 0.95);
        draw_flat_ellipse(&mut px, head_cx, halo_y, 17.0 * s, 2.8 * s, 32.0, 32.0, 36.0, 0.95);
    } else if is_headphones {
        draw_segment(&mut px, head_cx - 34.0 * s, cy - 6.0 * s, head_cx - 20.0 * s, cy - 34.0 * s, 4.0 * s, 44.0, 46.0, 56.0, 1.0);
        draw_segment(&mut px, head_cx - 20.0 * s, cy - 34.0 * s, head_cx + 20.0 * s, cy - 34.0 * s, 4.2 * s, 44.0, 46.0, 56.0, 1.0);
        draw_segment(&mut px, head_cx + 20.0 * s, cy - 34.0 * s, head_cx + 34.0 * s, cy - 6.0 * s, 4.0 * s, 44.0, 46.0, 56.0, 1.0);
        draw_3d_sphere(&mut px, head_cx - 35.0 * s, cy - 2.0 * s, 9.0 * s, 15.0 * s, 38.0, 40.0, 50.0, 0.4, 1.0);
        draw_3d_sphere(&mut px, head_cx + 35.0 * s, cy - 2.0 * s, 9.0 * s, 15.0 * s, 38.0, 40.0, 50.0, 0.4, 1.0);
        draw_3d_sphere(&mut px, head_cx - 37.0 * s, cy - 2.0 * s, 4.5 * s, 9.0 * s, 57.0, 255.0, 20.0, 0.4, 0.9);
        draw_3d_sphere(&mut px, head_cx + 37.0 * s, cy - 2.0 * s, 4.5 * s, 9.0 * s, 57.0, 255.0, 20.0, 0.4, 0.9);
    } else if is_glasses {
        draw_3d_sphere(&mut px, fx - 12.0 * s, cy - 4.0 * s, 11.0 * s, 8.5 * s, 20.0, 20.0, 26.0, 0.8, 0.94);
        draw_3d_sphere(&mut px, fx + 12.0 * s, cy - 4.0 * s, 11.0 * s, 8.5 * s, 20.0, 20.0, 26.0, 0.8, 0.94);
        draw_segment(&mut px, fx - 2.0 * s, cy - 5.0 * s, fx + 2.0 * s, cy - 5.0 * s, 2.0 * s, 215.0, 215.0, 225.0, 1.0);
    }
    px
}

impl StoreView {
    #[allow(dead_code)]
    pub fn mount(props: StoreViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: StoreViewProps) -> NodeId {
        ensure_store_styles();
        let view_tab = create_signal("browse".to_string());
        let dept_sig = create_signal("all".to_string());
        let search_sig = create_signal(String::new());
        let sort_sig = create_signal("name".to_string());
        let selected_pid = create_signal(String::new());
        let catalog_rev = create_signal(0u64);
        let reload_rev = create_signal(0u64);
        let gift_target_pid = create_signal(String::new());
        let gift_note_sig = create_signal(String::new());
        let gift_friends_sig: forma_core::Signal<Vec<serde_json::Value>> =
            create_signal(Vec::new());
        let tickets_sig = props.tickets;
        let settings_open = props.settings_open;
        let settings_tab = props.settings_tab;
        let active_channel = props.active_channel;
        let _show_userlist = props.show_userlist;

        let pane = el_col();
        let top_bar = el_row();
        let pill_wrap = el_row();
        let tab_browse = el_button("Browse");
        let tab_coll = el_button("Collection");
        let tab_act = el_button("Activity");
        let content_host = el_col();

        let puck_key = "store-pucklab-emblem".to_string();
        update_canvas_rgba(puck_key.clone(), 400, 280, render_pucklab_emblem(400, 280));

        with_ui(|ui| {
            ui.add_class(pane, "stv::pane");
            ui.add_class(top_bar, "stv::top_bar");
            ui.add_class(pill_wrap, "stv::tab_pill_wrap");
            ui.add_class(tab_browse, "stv::tab_pill");
            ui.add_class(tab_coll, "stv::tab_pill");
            ui.add_class(tab_act, "stv::tab_pill");
            ui.add_class(content_host, "stv::content_host");
            ui.set_on_press(tab_browse, move || view_tab.set("browse".into()));
            ui.set_on_press(tab_coll, move || view_tab.set("collection".into()));
            ui.set_on_press(tab_act, move || view_tab.set("activity".into()));
            ui.append_child(pill_wrap, tab_browse);
            ui.append_child(pill_wrap, tab_coll);
            ui.append_child(pill_wrap, tab_act);
            ui.append_child(top_bar, pill_wrap);
            ui.append_child(pane, top_bar);
            ui.append_child(pane, content_host);
            ui.append_child(parent, pane);
        });

        let products_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(
            crate::stack::fetch_store_products()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default(),
        );
        let owned_ids_sig: forma_core::Signal<std::collections::HashSet<String>> =
            create_signal(std::collections::HashSet::new());
        let equipped_ids_sig: forma_core::Signal<std::collections::HashSet<String>> =
            create_signal(std::collections::HashSet::new());
        let cosmetic_slots_sig: forma_core::Signal<std::collections::HashMap<String, String>> =
            create_signal(std::collections::HashMap::new());
        let purchases_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let gifts_received_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let gifts_sent_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let giftable_ids_sig: forma_core::Signal<std::collections::HashSet<String>> =
            create_signal(std::collections::HashSet::new());
        let wallet_sig: forma_core::Signal<Option<serde_json::Value>> = create_signal(None);
        let ticket_bundles_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());

        create_effect(move || {
            let rev = reload_rev.get();
            if crate::stack::is_guest_session() || cfg!(test) {
                return;
            }
            forma_core::spawn_bg(move || {
                let fresh_products = if rev > 0 {
                    crate::stack::fetch_store_products().and_then(|v| v.as_array().cloned())
                } else {
                    None
                };
                let wallet_val = crate::stack::fetch_store_wallet();
                let mut owned = std::collections::HashSet::new();
                let mut equipped = std::collections::HashSet::new();
                let mut slot_map = std::collections::HashMap::new();

                // Build real item_id -> slot map from `cosmetics_catalog`
                if let Some(cat) = crate::stack::fetch_cosmetics_catalog() {
                    if let Some(items) = cat
                        .get("items")
                        .and_then(|v| v.as_array())
                        .or_else(|| cat.as_array())
                    {
                        for it in items {
                            if let (Some(id), Some(slot)) = (
                                it.get("id").and_then(|v| v.as_str()),
                                it.get("slot").and_then(|v| v.as_str()),
                            ) {
                                slot_map.insert(id.to_string(), slot.to_string());
                                slot_map.insert(format!("cos-{id}"), slot.to_string());
                            }
                        }
                    }
                }

                // `effects_mine` returns `{ owned: string[], worn: { card, celebration } }`
                if let Some(val) = crate::stack::fetch_effects_mine() {
                    if let Some(arr) = val
                        .get("owned")
                        .and_then(|v| v.as_array())
                        .or_else(|| val.as_array())
                    {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                owned.insert(s.to_string());
                                owned.insert(format!("effect-{s}"));
                            } else {
                                for k in ["id", "effect_id", "product_id"] {
                                    if let Some(s) = item.get(k).and_then(|v| v.as_str()) {
                                        owned.insert(s.to_string());
                                        owned.insert(format!("effect-{s}"));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(worn) = val.get("worn") {
                        for k in ["card", "celebration"] {
                            if let Some(s) = worn.get(k).and_then(|v| v.as_str()) {
                                equipped.insert(s.to_string());
                                equipped.insert(format!("effect-{s}"));
                            }
                        }
                    }
                    // Also hydrate active profile_card layers so owned card layers show as Equipped!
                    let me_uid = crate::seed_current_user().id;
                    if !me_uid.is_empty() {
                        if let Some(pc) = crate::stack::fetch_profile_card(&me_uid) {
                            for k in ["stand", "pose", "trophy", "backdrop", "frame", "name"] {
                                if let Some(s) = pc.get(k).and_then(|v| v.as_str()) {
                                    equipped.insert(s.to_string());
                                    equipped.insert(format!("effect-{s}"));
                                }
                            }
                            for arr_k in ["layers", "backdrops", "frames", "effects"] {
                                if let Some(arr) = pc.get(arr_k).and_then(|v| v.as_array()) {
                                    for item in arr {
                                        if let Some(s) = item.as_str().or_else(|| item.get("id").and_then(|v| v.as_str())) {
                                            equipped.insert(s.to_string());
                                            equipped.insert(format!("effect-{s}"));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // `cosmetics_mine` returns owned bare IDs & equipped map
                if let Some(val) = crate::stack::fetch_cosmetics_mine() {
                    if let Some(arr) = val
                        .as_array()
                        .or_else(|| val.get("owned").and_then(|v| v.as_array()))
                        .or_else(|| val.get("items").and_then(|v| v.as_array()))
                    {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                owned.insert(s.to_string());
                                owned.insert(format!("cos-{s}"));
                            } else {
                                for k in ["id", "cosmetic_id", "product_id"] {
                                    if let Some(s) = item.get(k).and_then(|v| v.as_str()) {
                                        owned.insert(s.to_string());
                                        owned.insert(format!("cos-{s}"));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(eq_obj) = val
                        .get("slots")
                        .or_else(|| val.get("equipped"))
                        .and_then(|v| v.as_object())
                    {
                        for (_, v) in eq_obj {
                            if let Some(s) = v.as_str() {
                                equipped.insert(s.to_string());
                                equipped.insert(format!("cos-{s}"));
                            }
                        }
                    }
                }

                // `party_wardrobe` returns bare IDs + current `costume`
                if let Some(val) = crate::stack::fetch_party_wardrobe() {
                    if let Some(arr) = val
                        .as_array()
                        .or_else(|| val.get("items").and_then(|v| v.as_array()))
                        .or_else(|| val.get("owned").and_then(|v| v.as_array()))
                    {
                        for item in arr {
                            if let Some(s) = item.as_str() {
                                owned.insert(s.to_string());
                                owned.insert(format!("tawkathon-{s}"));
                            } else {
                                for k in ["id", "item_id", "product_id"] {
                                    if let Some(s) = item.get(k).and_then(|v| v.as_str()) {
                                        owned.insert(s.to_string());
                                        owned.insert(format!("tawkathon-{s}"));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(costume) = val.get("costume").and_then(|v| v.as_object()) {
                        for (_, v) in costume {
                            if let Some(s) = v.as_str() {
                                equipped.insert(s.to_string());
                                equipped.insert(format!("tawkathon-{s}"));
                            }
                        }
                    }
                }

                // Only count `fulfilled` purchases as owned; keep full history for Activity tab
                let purchases = crate::stack::fetch_store_purchases()
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default();
                for item in &purchases {
                    let st = item.get("status").and_then(|v| v.as_str()).unwrap_or("fulfilled");
                    if st == "fulfilled" || st == "delivered" || st == "completed" {
                        if let Some(s) = item.get("product_id").and_then(|v| v.as_str()) {
                            owned.insert(s.to_string());
                        }
                    }
                }

                // Gifts received / sent / giftable
                let mut g_recv = Vec::new();
                let mut g_sent = Vec::new();
                let mut g_able = std::collections::HashSet::new();
                if let Some(gv) = crate::stack::fetch_store_gifts() {
                    if let Some(a) = gv.get("received").and_then(|v| v.as_array()) {
                        g_recv = a.clone();
                    }
                    if let Some(a) = gv.get("sent").and_then(|v| v.as_array()) {
                        g_sent = a.clone();
                    }
                    if let Some(a) = gv.get("giftable").and_then(|v| v.as_array()) {
                        for x in a {
                            if let Some(s) = x.as_str() {
                                g_able.insert(s.to_string());
                            }
                        }
                    }
                }

                let bundles = crate::stack::fetch_ticket_shop()
                    .and_then(|v| {
                        v.get("bundles")
                            .or_else(|| v.get("packs"))
                            .and_then(|a| a.as_array())
                            .or_else(|| v.as_array())
                            .cloned()
                    })
                    .unwrap_or_default();

                forma_core::post_ui_task(move || {
                    if let Some(p) = fresh_products {
                        products_sig.set(p);
                    }
                    if let Some(ref w) = wallet_val {
                        if let Some(t) = w.get("tickets").and_then(|v| v.as_u64()) {
                            tickets_sig.set(t as u32);
                        }
                    }
                    wallet_sig.set(wallet_val);
                    cosmetic_slots_sig.set(slot_map);
                    owned_ids_sig.set(owned);
                    equipped_ids_sig.set(equipped);
                    purchases_sig.set(purchases);
                    gifts_received_sig.set(g_recv);
                    gifts_sent_sig.set(g_sent);
                    giftable_ids_sig.set(g_able);
                    ticket_bundles_sig.set(bundles);
                });
            });
        });
        let rendered_thumbs: std::rc::Rc<std::cell::RefCell<std::collections::HashSet<String>>> =
            std::rc::Rc::new(std::cell::RefCell::new(std::collections::HashSet::new()));
        let active_cards: std::rc::Rc<std::cell::RefCell<Vec<(String, NodeId)>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let active_filtered: std::rc::Rc<std::cell::RefCell<Vec<serde_json::Value>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let detail_host_cell: std::rc::Rc<std::cell::RefCell<Option<NodeId>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));

        let anim_gen = STORE_ANIM_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        set_store_anim_target(None);
        on_cleanup(move || {
            STORE_ANIM_GEN.fetch_add(1, Ordering::SeqCst);
            set_store_anim_target(None);
        });
        if !cfg!(test) && std::env::var_os("FORMA_SCREENSHOT").is_none() {
            forma_core::spawn_bg(move || {
                let start = std::time::Instant::now();
                while STORE_ANIM_GEN.load(Ordering::SeqCst) == anim_gen {
                    if !forma_core::is_window_focused() {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                        continue;
                    }
                    if let Some((pid, pname, ptype)) = get_store_anim_target() {
                        let t = start.elapsed().as_secs_f32();
                        let detail_px = render_store_item_preview_for(&pid, &pname, &ptype, 636, 440, t);
                        update_canvas_rgba(format!("store-detail-{pid}"), 636, 440, detail_px);
                        let card_px = render_store_item_preview_for(&pid, &pname, &ptype, 444, 248, t);
                        update_canvas_rgba(format!("store-thumb-{pid}"), 444, 248, card_px);
                        std::thread::sleep(std::time::Duration::from_millis(66));
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                    }
                }
            });
        }

        let active_cards_c = active_cards.clone();
        let active_filtered_c = active_filtered.clone();
        let detail_host_c = detail_host_cell.clone();
        let rendered_thumbs_c = rendered_thumbs.clone();

        create_effect(move || {
            let tab = view_tab.get();
            let dept = dept_sig.get();
            let q = search_sig.get().trim().to_ascii_lowercase();
            let sort_mode = sort_sig.get();
            let tix = tickets_sig.get();
            let is_guest = crate::stack::is_guest_session();
            let cur_user = crate::seed_current_user();
            let prods = products_sig.get();
            let owned_set = owned_ids_sig.get();
            let equipped_set = equipped_ids_sig.get();
            let wallet_val = wallet_sig.get();
            let purchases_list = purchases_sig.get();
            let gifts_recv = gifts_received_sig.get();
            let gifts_sent = gifts_sent_sig.get();
            let bundles = ticket_bundles_sig.get();
            let pk = puck_key.clone();

            let owned_count = prods
                .iter()
                .filter(|p| {
                    let pid = p.get("product_id").or_else(|| p.get("id")).and_then(|v| v.as_str()).unwrap_or("");
                    p.get("owned").and_then(|v| v.as_bool()).unwrap_or(false) || owned_set.contains(pid)
                })
                .count();

            let is_mob = forma_core::is_mobile_viewport();
            let use_pinned_desktop = tab == "browse" && !is_guest && !is_mob;
            let body = el_col();
            let outer_scroll = if use_pinned_desktop {
                None
            } else {
                Some(el_scroll())
            };
            with_ui(|ui| {
                ui.set_text(
                    tab_coll,
                    if owned_count > 0 {
                        format!("Collection {owned_count}")
                    } else {
                        "Collection".into()
                    },
                );
                ui.set_variant(tab_browse, "active", tab == "browse");
                ui.set_variant(tab_coll, "active", tab == "collection");
                ui.set_variant(tab_act, "active", tab == "activity");
                ui.clear_children(content_host);
                if let Some(scroll) = outer_scroll {
                    ui.add_class(scroll, "stv::scroll");
                    ui.set_variant(scroll, "mobile", is_mob);
                    ui.add_class(body, "stv::body");
                    ui.append_child(scroll, body);
                    ui.append_child(content_host, scroll);
                } else {
                    ui.add_class(body, "stv::browse_shell");
                    ui.append_child(content_host, body);
                }
            });
            active_cards_c.borrow_mut().clear();
            active_filtered_c.borrow_mut().clear();
            *detail_host_c.borrow_mut() = None;

            // 1. Exact `web_store.png` Header Row: Store + subtitle | Suggest items + Ticket Wallet Box
            let hdr_top = if is_mob { el_col() } else { el_row() };
            let hcol = el_col();
            let hrow = el_row();
            let hico = el_icon("shopping-bag");
            let htitle = el_text("Store");
            let hsub = el_text("Find your look. Make it yours.");
            let hact = el_row();
            let sug_btn = el_row();
            let sug_ico = el_icon("lightbulb");
            let sug_txt = el_text("Suggest items");
            let wbox = el_row();
            let wico = el_icon("ticket");
            let wcol = el_col();
            let wnum = el_text(format!("{tix} tickets"));
            let wsub = el_text("For the store and lobby perks");
            with_ui(|ui| {
                ui.add_class(hdr_top, "stv::hdr_top");
                ui.add_class(hcol, "stv::hdr_col");
                ui.add_class(hrow, "stv::hdr_row");
                ui.add_class(hico, "stv::hdr_ico");
                ui.add_class(htitle, "stv::hdr_title");
                ui.add_class(hsub, "stv::hdr_sub");
                ui.add_class(hact, "stv::hdr_actions");
                ui.add_class(sug_btn, "stv::suggest_btn");
                ui.add_class(sug_ico, "stv::item_cat");
                ui.add_class(sug_txt, "stv::hdr_sub");
                ui.set_on_press(sug_btn, move || {
                    active_channel.set("Requests".into());
                });
                ui.add_class(wbox, "stv::wallet_box");
                ui.add_class(wico, "stv::ticket_ico");
                ui.add_class(wnum, "stv::item_name");
                ui.add_class(wsub, "stv::item_cat");
                ui.append_child(hrow, hico);
                ui.append_child(hrow, htitle);
                ui.append_child(hcol, hrow);
                ui.append_child(hcol, hsub);
                ui.append_child(sug_btn, sug_ico);
                ui.append_child(sug_btn, sug_txt);
                ui.append_child(wcol, wnum);
                ui.append_child(wcol, wsub);
                ui.append_child(wbox, wico);
                ui.append_child(wbox, wcol);
                ui.append_child(hact, sug_btn);
                ui.append_child(hact, wbox);
                ui.append_child(hdr_top, hcol);
                ui.append_child(hdr_top, hact);
                ui.append_child(body, hdr_top);
            });

            if tab == "browse" {
                // 2. Real `store_wallet` Rank Progress Card (when signed in) or Guest Card
                if !is_guest {
                    let w_rank = wallet_val
                        .as_ref()
                        .and_then(|w| w.get("rank").and_then(|v| v.as_i64()))
                        .unwrap_or(cur_user.rank);
                    let w_xp = wallet_val
                        .as_ref()
                        .and_then(|w| w.get("xp").and_then(|v| v.as_i64()))
                        .unwrap_or(cur_user.xp);
                    let w_tier = wallet_val
                        .as_ref()
                        .and_then(|w| w.get("tier").and_then(|v| v.as_str()))
                        .unwrap_or_else(|| crate::rank_tier_label(w_rank));
                    let floor = wallet_val
                        .as_ref()
                        .and_then(|w| w.get("rank_floor").and_then(|v| v.as_i64()))
                        .unwrap_or((w_xp / 100) * 100);
                    let next_at = wallet_val
                        .as_ref()
                        .and_then(|w| w.get("next_rank_at").and_then(|v| v.as_i64()))
                        .unwrap_or(floor + 100);
                    let next_tix = wallet_val
                        .as_ref()
                        .and_then(|w| w.get("next_rank_tickets").and_then(|v| v.as_i64()))
                        .unwrap_or(3);
                    let span = (next_at - floor).max(1);
                    let into = (w_xp - floor).clamp(0, span);
                    let pct = ((into as f32 / span as f32) * 100.0).clamp(4.0, 100.0);

                    let rcard = el_row();
                    let rico_box = el_row();
                    let rico = el_icon("trophy");
                    let rleft = el_col();
                    let rtitle = el_text(format!("Rank {w_rank} · {w_tier}"));
                    let rxp = el_text(format!("{} XP earned", crate::format_commas(w_xp)));
                    let rright = el_col();
                    let track = el_row();
                    let fill = el_col();
                    let rmeta = el_row();
                    let rgoal = el_text(format!("{into} / {span} XP to rank {}", w_rank + 1));
                    let rrew = el_text(format!("+{next_tix} tickets at rank {}", w_rank + 1));
                    let rhint = el_text("XP levels you up. Tickets get you the good stuff.");
                    with_ui(|ui| {
                        ui.add_class(rcard, "stv::rank_card");
                        ui.add_class(rico_box, "stv::rank_ico_box");
                        ui.add_class(rico, "stv::item_cat");
                        ui.add_class(rleft, "stv::rank_left");
                        ui.add_class(rtitle, "stv::item_name");
                        ui.add_class(rxp, "stv::item_cat");
                        ui.add_class(rright, "stv::hdr_col");
                        ui.add_class(track, "stv::xp_track");
                        ui.add_class(fill, "stv::xp_fill");
                        ui.set_w_pct(fill, pct);
                        ui.add_class(rmeta, "stv::item_foot");
                        ui.add_class(rgoal, "stv::item_cat");
                        ui.add_class(rrew, "stv::item_cat");
                        ui.add_class(rhint, "stv::item_cat");
                        ui.append_child(rico_box, rico);
                        ui.append_child(rleft, rtitle);
                        ui.append_child(rleft, rxp);
                        ui.append_child(track, fill);
                        ui.append_child(rmeta, rgoal);
                        ui.append_child(rmeta, rrew);
                        ui.append_child(rright, track);
                        ui.append_child(rright, rmeta);
                        ui.append_child(rright, rhint);
                        ui.append_child(rcard, rico_box);
                        ui.append_child(rcard, rleft);
                        ui.append_child(rcard, rright);
                        ui.append_child(body, rcard);
                    });

                    // Buy Tickets strip when bundles are available from `store_ticket_shop`
                    if !bundles.is_empty() {
                        let trow = el_row();
                        let tlbl = el_text("Get tickets:");
                        with_ui(|ui| {
                            ui.add_class(trow, "stv::dept_row");
                            ui.add_class(tlbl, "stv::item_cat");
                            ui.append_child(trow, tlbl);
                            ui.append_child(body, trow);
                        });
                        for b in bundles.iter().take(4) {
                            let cnt = b.get("tickets").and_then(|v| v.as_i64()).unwrap_or(0);
                            if cnt <= 0 {
                                continue;
                            }
                            let label = b
                                .get("price_label")
                                .or_else(|| b.get("label"))
                                .and_then(|v| v.as_str())
                                .map(|p| format!("{cnt} tickets · {p}"))
                                .or_else(|| {
                                    b.get("price_cents").and_then(|v| v.as_i64()).map(|c| {
                                        if c % 100 == 0 {
                                            format!("{cnt} tickets · ${}", c / 100)
                                        } else {
                                            format!("{cnt} tickets · ${:.2}", c as f64 / 100.0)
                                        }
                                    })
                                })
                                .unwrap_or_else(|| format!("{cnt} tickets"));
                            let btn = el_button(label);
                            with_ui(|ui| {
                                ui.add_class(btn, "stv::sec_btn");
                                ui.set_on_press(btn, move || {
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::start_ticket_checkout(cnt);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(v) => {
                                                if let Some(u) = v.get("url").and_then(|x| x.as_str()) {
                                                    crate::open_external_url(u);
                                                    crate::tawks_runtime::toast_info("Opened ticket checkout in browser");
                                                }
                                            }
                                            Err(e) => crate::tawks_runtime::toast_error(&format!("Checkout failed: {e}")),
                                        });
                                    });
                                });
                                ui.append_child(trow, btn);
                            });
                        }
                    }

                    // 3. Exact `web_store.png` Search + Sort + REAL Refresh Row
                    let frow = el_row();
                    let swrap = el_row();
                    let sico = el_icon("search");
                    let sin = el_input();
                    let sort_btn = el_row();
                    let sort_lbl = el_text(match sort_mode.as_str() {
                        "price_asc" => "Price: Low–High",
                        "price_desc" => "Price: High–Low",
                        _ => "Name: A–Z",
                    });
                    let sort_chev = el_icon("chevron-down");
                    let ref_btn = el_row();
                    let ref_ico = el_icon("refresh-cw");
                    with_ui(|ui| {
                        ui.add_class(frow, "stv::filter_row");
                        ui.add_class(swrap, "stv::search_wrap");
                        ui.add_class(sico, "stv::item_cat");
                        ui.add_class(sin, "stv::search_in");
                        ui.bind_input(sin, search_sig);
                        ui.set_placeholder(sin, "Search the store".into());
                        ui.add_class(sort_btn, "stv::sort_btn");
                        ui.add_class(sort_lbl, "stv::hdr_sub");
                        ui.add_class(sort_chev, "stv::item_cat");
                        ui.set_on_press(sort_btn, move || {
                            let next = match sort_sig.get().as_str() {
                                "name" => "price_asc",
                                "price_asc" => "price_desc",
                                _ => "name",
                            };
                            sort_sig.set(next.into());
                        });
                        ui.add_class(ref_btn, "stv::sort_btn");
                        ui.add_class(ref_ico, "stv::item_cat");
                        ui.set_on_press(ref_btn, move || {
                            reload_rev.update(|v| *v = v.wrapping_add(1));
                            crate::tawks_runtime::toast_info("Refreshing store catalog…");
                        });
                        ui.append_child(swrap, sico);
                        ui.append_child(swrap, sin);
                        ui.append_child(sort_btn, sort_lbl);
                        ui.append_child(sort_btn, sort_chev);
                        ui.append_child(ref_btn, ref_ico);
                        ui.append_child(frow, swrap);
                        ui.append_child(frow, sort_btn);
                        ui.append_child(frow, ref_btn);
                        ui.append_child(body, frow);
                    });

                    // 4. Web-parity 6 Department Filter Tabs
                    let drow = el_row();
                    with_ui(|ui| {
                        ui.add_class(drow, "stv::dept_row");
                        ui.append_child(body, drow);
                    });
                    for &(did, dlbl) in &[
                        ("all", "Everything"),
                        ("seasonal", "Seasonal"),
                        ("look", "Your look"),
                        ("lobbies", "Lobbies and play"),
                        ("friends", "Friends and groups"),
                        ("games", "Games and more"),
                    ] {
                        let b = el_button(dlbl);
                        let did_s = did.to_string();
                        with_ui(|ui| {
                            ui.add_class(b, "stv::dept_tab");
                            ui.set_variant(b, "active", dept == did);
                            ui.set_on_press(b, move || dept_sig.set(did_s.clone()));
                            ui.append_child(drow, b);
                        });
                    }

                    // Filter & sort products
                    let mut filtered: Vec<&serde_json::Value> = prods
                        .iter()
                        .filter(|p| {
                            let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            let ptype = p.get("product_type").and_then(|v| v.as_str()).unwrap_or("");
                            let (cat_lbl, _) = friendly_category(pname, ptype);
                            let is_seasonal = p.get("seasonal").and_then(|v| v.as_bool()).unwrap_or(false)
                                || p.get("season").is_some_and(|v| !v.is_null())
                                || pname.to_ascii_lowercase().contains("yule")
                                || pname.to_ascii_lowercase().contains("winter")
                                || pname.to_ascii_lowercase().contains("frost");
                            let dept_ok = match dept.as_str() {
                                "seasonal" => is_seasonal,
                                "look" => cat_lbl == "Character" || cat_lbl == "Profile card",
                                "lobbies" => cat_lbl == "Lobbies",
                                "friends" => cat_lbl == "Profile card" || cat_lbl == "Lobbies",
                                "games" => cat_lbl == "Games" || ptype.contains("pucklab"),
                                _ => true,
                            };
                            let q_ok = q.is_empty()
                                || pname.to_ascii_lowercase().contains(&q)
                                || cat_lbl.to_ascii_lowercase().contains(&q);
                            dept_ok && q_ok
                        })
                        .collect();
                    match sort_mode.as_str() {
                        "price_asc" => filtered.sort_by_key(|p| {
                            p.get("price")
                                .or_else(|| p.get("price_tickets"))
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0)
                        }),
                        "price_desc" => filtered.sort_by(|a, b| {
                            let pa = a.get("price").or_else(|| a.get("price_tickets")).and_then(|v| v.as_u64()).unwrap_or(0);
                            let pb = b.get("price").or_else(|| b.get("price_tickets")).and_then(|v| v.as_u64()).unwrap_or(0);
                            pb.cmp(&pa)
                        }),
                        _ => filtered.sort_by(|a, b| {
                            let na = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            let nb = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            na.cmp(nb)
                        }),
                    }

                    let count_lbl = el_text(format!("{} items to make your own", filtered.len()));
                    with_ui(|ui| {
                        ui.add_class(count_lbl, "stv::item_cat");
                        ui.append_child(body, count_lbl);
                    });

                    // 5. Exact web 2-column Browse Layout: independently scrolling Catalog Grid (left) + PINNED 324px Item Detail Card (right)!
                    let split_row = if is_mob { el_col() } else { el_row() };
                    let grid = el_row();
                    let detail_host = if use_pinned_desktop {
                        el_scroll()
                    } else {
                        el_col()
                    };
                    let catalog_scroll_opt = if use_pinned_desktop {
                        Some(el_scroll())
                    } else {
                        None
                    };
                    with_ui(|ui| {
                        ui.add_class(split_row, "stv::catalog_split");
                        ui.add_class(grid, "stv::grid");
                        ui.add_class(detail_host, "stv::detail_host");
                        if let Some(catalog_scroll) = catalog_scroll_opt {
                            ui.add_class(catalog_scroll, "stv::catalog_scroll");
                            ui.append_child(catalog_scroll, grid);
                            ui.append_child(split_row, catalog_scroll);
                        } else {
                            ui.append_child(split_row, grid);
                        }
                        ui.append_child(split_row, detail_host);
                        ui.append_child(body, split_row);
                    });

                    let mut cards_vec = Vec::with_capacity(filtered.len());
                    for p in filtered.iter() {
                        let pid = p
                            .get("product_id")
                            .or_else(|| p.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("item")
                            .to_string();
                        let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("Cosmetic");
                        let ptype = p
                            .get("product_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("cosmetic");
                        let price = p
                            .get("price")
                            .or_else(|| p.get("price_tickets"))
                            .and_then(|v| v.as_u64())
                            .unwrap_or(2);
                        let owned = p.get("owned").and_then(|v| v.as_bool()).unwrap_or(false)
                            || owned_set.contains(&pid);
                        let is_eq = equipped_set.contains(&pid);
                        let (cat_lbl, src_lbl) = friendly_category(pname, ptype);

                        let ic = el_col();
                        let thumb_key = format!("store-thumb-{pid}");
                        if rendered_thumbs_c.borrow_mut().insert(thumb_key.clone()) {
                            update_canvas_rgba(
                                thumb_key.clone(),
                                444,
                                248,
                                render_store_item_preview_for(&pid, pname, ptype, 444, 248, 0.0),
                            );
                        }
                        let thumb_stack = el_stack();
                        let thumb = el_canvas(thumb_key, 222, 124);
                        let badge_ico = if owned || is_eq { Some(el_icon("check")) } else { None };
                        let sep = el_col();
                        let meta = el_col();
                        let ct = el_text(cat_lbl);
                        let nm = el_text(pname);
                        let ft = el_row();
                        let src = el_text(src_lbl);
                        let prow = el_row();
                        let tico = el_icon(if is_eq || owned { "check" } else { "ticket" });
                        let pr = el_text(if is_eq {
                            "Equipped".into()
                        } else if owned {
                            "Owned".into()
                        } else {
                            format!("{price}")
                        });
                        let pid_sel = pid.clone();
                        cards_vec.push((pid.clone(), ic));
                        with_ui(|ui| {
                            ui.add_class(ic, "stv::item_card");
                            ui.set_on_press(ic, move || {
                                gift_target_pid.set(String::new());
                                selected_pid.set(pid_sel.clone());
                            });
                            ui.add_class(thumb_stack, "stv::thumb_stack");
                            ui.add_class(thumb, "stv::item_thumb");
                            ui.append_child(thumb_stack, thumb);
                            if let Some(pico) = badge_ico {
                                let ov = ui.create_row();
                                let pill = ui.create_row();
                                let ptxt = ui.create_text(if is_eq { "Equipped" } else { "Owned" });
                                ui.add_class(ov, "stv::badge_overlay_tr");
                                ui.add_class(pill, "stv::owned_pill");
                                ui.set_variant(pill, "equipped", is_eq);
                                ui.add_class(pico, "stv::owned_pill_ico");
                                ui.add_class(ptxt, "stv::owned_pill_txt");
                                ui.set_variant(ptxt, "equipped", is_eq);
                                ui.append_child(pill, pico);
                                ui.append_child(pill, ptxt);
                                ui.append_child(ov, pill);
                                ui.append_child(thumb_stack, ov);
                            }
                            ui.add_class(sep, "stv::thumb_sep");
                            ui.add_class(meta, "stv::item_meta");
                            ui.add_class(ct, "stv::item_cat");
                            ui.add_class(nm, "stv::item_name");
                            ui.add_class(ft, "stv::item_foot");
                            ui.add_class(src, "stv::item_cat");
                            ui.add_class(prow, "stv::price_row");
                            ui.add_class(tico, "stv::ticket_ico");
                            ui.add_class(pr, "stv::price_lbl");
                            ui.set_variant(pr, "equipped", is_eq);
                            ui.set_variant(pr, "owned", owned && !is_eq);
                            ui.append_child(prow, tico);
                            ui.append_child(prow, pr);
                            ui.append_child(ft, src);
                            ui.append_child(ft, prow);
                            ui.append_child(meta, ct);
                            ui.append_child(meta, nm);
                            ui.append_child(meta, ft);
                            ui.append_child(ic, thumb_stack);
                            ui.append_child(ic, sep);
                            ui.append_child(ic, meta);
                            ui.append_child(grid, ic);
                        });
                    }
                    *active_cards_c.borrow_mut() = cards_vec;
                    *active_filtered_c.borrow_mut() = filtered.into_iter().cloned().collect();
                    *detail_host_c.borrow_mut() = Some(detail_host);
                    let next_rev = catalog_rev.try_get().unwrap_or(0).wrapping_add(1);
                    catalog_rev.set(next_rev);
                } else {
                    set_store_anim_target(None);
                    // Guest view: PuckLab hero + Make yourself at home card (exact tawks.app/store guest parity!)
                    let hero = if is_mob { el_col() } else { el_row() };
                    let hleft = el_col();
                    let eye = el_text("OUR HOCKEY GAME");
                    let hname = el_text("PuckLab");
                    let hdesc = el_text("Build your Lab club, climb the online ladder and settle it in Lab Rivals with your people on Tawks. Buy it once and online play is included for good.");
                    let hperk = el_text("Comes with a PuckLab jersey for your Tawks character, in your Lab club's colours.");
                    let cta_row = el_row();
                    let cta_btn = el_button("Sign in to get PuckLab");
                    let puck_canvas = if is_mob {
                        el_canvas(pk, 160, 112)
                    } else {
                        el_canvas(pk, 200, 140)
                    };
                    with_ui(|ui| {
                        ui.add_class(hero, "stv::pucklab_hero");
                        ui.add_class(hleft, "stv::hero_left");
                        ui.add_class(eye, "stv::eyebrow");
                        ui.add_class(hname, "stv::hero_title");
                        ui.add_class(hdesc, "stv::hero_desc");
                        ui.add_class(hperk, "stv::hero_perk");
                        ui.add_class(cta_btn, "stv::cta_btn");
                        ui.set_on_press(cta_btn, move || {
                            settings_tab.set("account".into());
                            settings_open.set(true);
                        });
                        ui.append_child(hleft, eye);
                        ui.append_child(hleft, hname);
                        ui.append_child(hleft, hdesc);
                        ui.append_child(hleft, hperk);
                        ui.append_child(cta_row, cta_btn);
                        ui.append_child(hleft, cta_row);
                        if is_mob {
                            ui.append_child(hero, puck_canvas);
                            ui.append_child(hero, hleft);
                        } else {
                            ui.append_child(hero, hleft);
                            ui.append_child(hero, puck_canvas);
                        }
                        ui.append_child(body, hero);
                    });

                    let gcard = el_col();
                    let gico = el_icon("sparkles");
                    let gtitle = el_text("Make yourself at home.");
                    let gdesc = el_text(
                        "Sign in to earn tickets, browse the store, and keep everything you collect.",
                    );
                    let grow = el_row();
                    let gbtn = el_button("Sign in / Link device");
                    let cust_btn = el_button("Preview Customize");
                    with_ui(|ui| {
                        ui.add_class(gcard, "stv::guest_card");
                        ui.add_class(gico, "stv::hdr_ico");
                        ui.add_class(gtitle, "stv::guest_title");
                        ui.add_class(gdesc, "stv::hdr_sub");
                        ui.add_class(grow, "stv::hdr_row");
                        ui.add_class(gbtn, "stv::cta_btn");
                        ui.add_class(cust_btn, "stv::sec_btn");
                        ui.set_on_press(gbtn, move || {
                            settings_tab.set("account".into());
                            settings_open.set(true);
                        });
                        ui.set_on_press(cust_btn, move || {
                            active_channel.set("Customize".into());
                        });
                        ui.append_child(gcard, gico);
                        ui.append_child(gcard, gtitle);
                        ui.append_child(gcard, gdesc);
                        ui.append_child(grow, gbtn);
                        ui.append_child(grow, cust_btn);
                        ui.append_child(gcard, grow);
                        ui.append_child(body, gcard);
                    });
                }
            } else if tab == "collection" {
                set_store_anim_target(None);
                // Real Collection tab: Received Gifts + Owned Items grid with Wear/Equip + Open Customize!
                if is_guest {
                    let gcard = el_col();
                    let t = el_text("Your Collection");
                    let d = el_text("Sign in to see your owned frames, card effects, outfits, and chat looks.");
                    let btn = el_button("Sign in");
                    with_ui(|ui| {
                        ui.add_class(gcard, "stv::guest_card");
                        ui.add_class(t, "stv::guest_title");
                        ui.add_class(d, "stv::hdr_sub");
                        ui.add_class(btn, "stv::cta_btn");
                        ui.set_on_press(btn, move || {
                            settings_tab.set("account".into());
                            settings_open.set(true);
                        });
                        ui.append_child(gcard, t);
                        ui.append_child(gcard, d);
                        ui.append_child(gcard, btn);
                        ui.append_child(body, gcard);
                    });
                } else {
                    let top_row = el_row();
                    let h = el_text(format!("Your Collection ({owned_count} items)"));
                    let cust_btn = el_button("Open Customize");
                    with_ui(|ui| {
                        ui.add_class(top_row, "stv::hdr_top");
                        ui.add_class(h, "stv::guest_title");
                        ui.add_class(cust_btn, "stv::cta_btn");
                        ui.set_on_press(cust_btn, move || active_channel.set("Customize".into()));
                        ui.append_child(top_row, h);
                        ui.append_child(top_row, cust_btn);
                        ui.append_child(body, top_row);
                    });

                    // Gifts received section (`store_gifts.received`)
                    if !gifts_recv.is_empty() {
                        let gtitle = el_text(format!("Gifts received ({})", gifts_recv.len()));
                        with_ui(|ui| {
                            ui.add_class(gtitle, "stv::item_name");
                            ui.append_child(body, gtitle);
                        });
                        for g in &gifts_recv {
                            let gid = g.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let pname = g
                                .get("product_name")
                                .or_else(|| g.get("product_id"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("Gift");
                            let from = g
                                .pointer("/sender/display_name")
                                .or_else(|| g.pointer("/sender/username"))
                                .or_else(|| g.get("from_name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("a friend");
                            let note = g.get("note").and_then(|v| v.as_str()).unwrap_or("");
                            let card = el_row();
                            let col = el_col();
                            let t = el_text(format!("{pname} · from {from}"));
                            let sub = el_text(if note.is_empty() {
                                "Unlocked in your collection".to_string()
                            } else {
                                format!("\"{note}\"")
                            });
                            let dec_btn = el_button("Decline");
                            with_ui(|ui| {
                                ui.add_class(card, "stv::rank_card");
                                ui.add_class(col, "stv::hdr_col");
                                ui.add_class(t, "stv::item_name");
                                ui.add_class(sub, "stv::item_cat");
                                ui.add_class(dec_btn, "stv::sec_btn");
                                ui.set_on_press(dec_btn, move || {
                                    let id = gid.clone();
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::decline_store_gift(&id);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(_) => {
                                                reload_rev.update(|v| *v = v.wrapping_add(1));
                                                crate::tawks_runtime::toast_success("Gift declined");
                                            }
                                            Err(e) => crate::tawks_runtime::toast_error(&e),
                                        });
                                    });
                                });
                                ui.append_child(col, t);
                                ui.append_child(col, sub);
                                ui.append_child(card, col);
                                ui.append_child(card, dec_btn);
                                ui.append_child(body, card);
                            });
                        }
                    }

                    let owned_prods: Vec<&serde_json::Value> = prods
                        .iter()
                        .filter(|p| {
                            let pid = p.get("product_id").or_else(|| p.get("id")).and_then(|v| v.as_str()).unwrap_or("");
                            p.get("owned").and_then(|v| v.as_bool()).unwrap_or(false) || owned_set.contains(pid)
                        })
                        .collect();
                    if owned_prods.is_empty() {
                        let empty = el_text("Nothing unlocked yet — browse the store to pick your first look!");
                        with_ui(|ui| {
                            ui.add_class(empty, "stv::hdr_sub");
                            ui.append_child(body, empty);
                        });
                    } else {
                        let grid = el_row();
                        with_ui(|ui| {
                            ui.add_class(grid, "stv::grid");
                            ui.append_child(body, grid);
                        });
                        for p in owned_prods {
                            let pid = p.get("product_id").or_else(|| p.get("id")).and_then(|v| v.as_str()).unwrap_or("item").to_string();
                            let pname = p.get("name").and_then(|v| v.as_str()).unwrap_or("Item").to_string();
                            let ptype = p.get("product_type").and_then(|v| v.as_str()).unwrap_or("cosmetic").to_string();
                            let is_eq = equipped_set.contains(&pid);
                            let (cat_lbl, src_lbl) = friendly_category(&pname, &ptype);
                            let thumb_key = format!("store-thumb-{pid}");
                            if rendered_thumbs_c.borrow_mut().insert(thumb_key.clone()) {
                                update_canvas_rgba(
                                    thumb_key.clone(),
                                    444,
                                    248,
                                    render_store_item_preview_for(&pid, &pname, &ptype, 444, 248, 0.0),
                                );
                            }
                            let card = el_col();
                            let thumb_stack = el_stack();
                            let thumb = el_canvas(thumb_key, 222, 124);
                            let badge_ico = el_icon("check");
                            let sep = el_col();
                            let meta = el_col();
                            let ct = el_text(cat_lbl);
                            let nm = el_text(pname.clone());
                            let ft = el_row();
                            let src = el_text(src_lbl);
                            let prow = el_row();
                            let tico = el_icon("check");
                            let pr = el_text(if is_eq { "Equipped" } else { "Inspect" });
                            let pid_c = pid.clone();
                            with_ui(|ui| {
                                ui.add_class(card, "stv::item_card");
                                ui.set_variant(card, "selected", is_eq);
                                ui.add_class(thumb_stack, "stv::thumb_stack");
                                ui.add_class(thumb, "stv::item_thumb");
                                ui.append_child(thumb_stack, thumb);
                                let ov = ui.create_row();
                                let pill = ui.create_row();
                                let pico = badge_ico;
                                let ptxt = ui.create_text(if is_eq { "Equipped" } else { "Owned" });
                                ui.add_class(ov, "stv::badge_overlay_tr");
                                ui.add_class(pill, "stv::owned_pill");
                                ui.set_variant(pill, "equipped", is_eq);
                                ui.add_class(pico, "stv::owned_pill_ico");
                                ui.add_class(ptxt, "stv::owned_pill_txt");
                                ui.set_variant(ptxt, "equipped", is_eq);
                                ui.append_child(pill, pico);
                                ui.append_child(pill, ptxt);
                                ui.append_child(ov, pill);
                                ui.append_child(thumb_stack, ov);
                                ui.add_class(sep, "stv::thumb_sep");
                                ui.add_class(meta, "stv::item_meta");
                                ui.add_class(ct, "stv::item_cat");
                                ui.add_class(nm, "stv::item_name");
                                ui.add_class(ft, "stv::item_foot");
                                ui.add_class(src, "stv::item_cat");
                                ui.add_class(prow, "stv::price_row");
                                ui.add_class(tico, "stv::ticket_ico");
                                ui.add_class(pr, "stv::price_lbl");
                                ui.set_variant(pr, "equipped", is_eq);
                                ui.set_variant(pr, "owned", !is_eq);
                                ui.set_on_press(card, move || {
                                    if is_eq {
                                        active_channel.set("Customize".into());
                                    } else {
                                        selected_pid.set(pid_c.clone());
                                        view_tab.set("browse".into());
                                    }
                                });
                                ui.append_child(prow, tico);
                                ui.append_child(prow, pr);
                                ui.append_child(ft, src);
                                ui.append_child(ft, prow);
                                ui.append_child(meta, ct);
                                ui.append_child(meta, nm);
                                ui.append_child(meta, ft);
                                ui.append_child(card, thumb_stack);
                                ui.append_child(card, sep);
                                ui.append_child(card, meta);
                                ui.append_child(grid, card);
                            });
                        }
                    }
                }
            } else {
                // Real Activity tab: Purchase history + Gifts sent!
                set_store_anim_target(None);
                let hdr = el_text(format!("Purchase & Gift Activity ({} orders)", purchases_list.len()));
                with_ui(|ui| {
                    ui.add_class(hdr, "stv::guest_title");
                    ui.append_child(body, hdr);
                });
                if purchases_list.is_empty() && gifts_sent.is_empty() {
                    let empty = el_text("No store purchases or sent gifts yet.");
                    with_ui(|ui| {
                        ui.add_class(empty, "stv::hdr_sub");
                        ui.append_child(body, empty);
                    });
                } else {
                    for p in purchases_list.iter().take(40) {
                        let pname = p
                            .get("product_name")
                            .or_else(|| p.get("product_id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Store item");
                        let st = p.get("status").and_then(|v| v.as_str()).unwrap_or("fulfilled");
                        let st_label = match st {
                            "fulfilled" | "delivered" => "Delivered",
                            "pending" => "Pending",
                            "refunded" | "failed" => "Refunded",
                            other => other,
                        };
                        let cost = p
                            .get("price_tickets")
                            .or_else(|| p.get("price"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let created = p
                            .get("created_at")
                            .and_then(|v| v.as_str())
                            .map(|s| s.chars().take(10).collect::<String>())
                            .unwrap_or_default();
                        let card = el_row();
                        let col = el_col();
                        let t = el_text(pname);
                        let sub = el_text(format!("{st_label} · {created}"));
                        let price_t = el_text(format!("-{cost} tickets"));
                        with_ui(|ui| {
                            ui.add_class(card, "stv::rank_card");
                            ui.add_class(col, "stv::hdr_col");
                            ui.add_class(t, "stv::item_name");
                            ui.add_class(sub, "stv::item_cat");
                            ui.add_class(price_t, "stv::price_lbl");
                            ui.append_child(col, t);
                            ui.append_child(col, sub);
                            ui.append_child(card, col);
                            ui.append_child(card, price_t);
                            ui.append_child(body, card);
                        });
                    }
                    if !gifts_sent.is_empty() {
                        let gs_hdr = el_text(format!("Gifts you sent ({})", gifts_sent.len()));
                        with_ui(|ui| {
                            ui.add_class(gs_hdr, "stv::item_name");
                            ui.append_child(body, gs_hdr);
                        });
                        for g in gifts_sent.iter().take(20) {
                            let pname = g
                                .get("product_name")
                                .or_else(|| g.get("product_id"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("Gift");
                            let to = g
                                .pointer("/recipient/display_name")
                                .or_else(|| g.pointer("/recipient/username"))
                                .or_else(|| g.get("to_name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("friend");
                            let st = g.get("status").and_then(|v| v.as_str()).unwrap_or("sent");
                            let card = el_row();
                            let t = el_text(format!("{pname} → {to}"));
                            let s = el_text(st);
                            with_ui(|ui| {
                                ui.add_class(card, "stv::rank_card");
                                ui.add_class(t, "stv::item_name");
                                ui.add_class(s, "stv::item_cat");
                                ui.append_child(card, t);
                                ui.append_child(card, s);
                                ui.append_child(body, card);
                            });
                        }
                    }
                }
            }
        });

        // Effect 2: Selection-only update (updates green selected border & pinned RHS detail card
        // WITHOUT rebuilding the catalog grid or resetting scroll position!)
        create_effect(move || {
            let sel = selected_pid.get();
            let _rev = catalog_rev.get();
            let tix = tickets_sig.get();
            let gift_open_pid = gift_target_pid.get();
            let gift_friends = gift_friends_sig.get();
            let owned_set = owned_ids_sig.get();
            let equipped_set = equipped_ids_sig.get();
            let slot_map = cosmetic_slots_sig.get();
            let giftable_set = giftable_ids_sig.get();
            let Some(detail_host) = *detail_host_cell.borrow() else {
                set_store_anim_target(None);
                return;
            };
            let filtered = active_filtered.borrow();
            let active_sel = if !sel.is_empty()
                && filtered.iter().any(|p| {
                    p.get("product_id")
                        .or_else(|| p.get("id"))
                        .and_then(|v| v.as_str())
                        == Some(sel.as_str())
                })
            {
                sel.clone()
            } else {
                filtered
                    .first()
                    .and_then(|p| {
                        p.get("product_id")
                            .or_else(|| p.get("id"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("")
                    .to_string()
            };

            let cards = active_cards.borrow();
            with_ui(|ui| {
                for (pid, node) in cards.iter() {
                    ui.set_variant(*node, "selected", *pid == active_sel);
                }
                ui.clear_children(detail_host);
            });

            let mut next_anim_target = None;
            if !active_sel.is_empty() {
                if let Some(sp) = filtered.iter().find(|p| {
                    p.get("product_id")
                        .or_else(|| p.get("id"))
                        .and_then(|v| v.as_str())
                        == Some(active_sel.as_str())
                }) {
                    let sp_name = sp
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Item")
                        .to_string();
                    let sp_type = sp
                        .get("product_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("cosmetic");
                    next_anim_target =
                        Some((active_sel.clone(), sp_name.clone(), sp_type.to_string()));
                    let sp_desc = sp
                        .get("description")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Wearable Tawks cosmetic item.")
                        .to_string();
                    let sp_price = sp
                        .get("price")
                        .or_else(|| sp.get("price_tickets"))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(2);
                    let sp_owned = sp.get("owned").and_then(|v| v.as_bool()).unwrap_or(false)
                        || owned_set.contains(&active_sel);
                    let sp_equipped = equipped_set.contains(&active_sel);
                    let sp_giftable = giftable_set.is_empty() || giftable_set.contains(&active_sel);
                    let resolved_slot = slot_map
                        .get(&active_sel)
                        .cloned()
                        .or_else(|| {
                            active_sel
                                .strip_prefix("cos-")
                                .and_then(|b| slot_map.get(b).cloned())
                        })
                        .unwrap_or_else(|| "card_effect".into());
                    let (cat_lbl, src_lbl) = friendly_category(&sp_name, sp_type);

                    let dpanel = el_col();
                    let dthumb_key = format!("store-detail-{active_sel}");
                    if rendered_thumbs.borrow_mut().insert(dthumb_key.clone()) {
                        update_canvas_rgba(
                            dthumb_key.clone(),
                            636,
                            440,
                            render_store_item_preview_for(&active_sel, &sp_name, sp_type, 636, 440, 0.0),
                        );
                    }
                    let dthumb_stack = el_stack();
                    let dthumb = el_canvas(dthumb_key, 318, 220);
                    let preview_tag = if active_sel.starts_with("tawkathon-skin-") {
                        "Skin preview"
                    } else if active_sel.starts_with("tawkathon-champ-") {
                        "Champion"
                    } else if sp_type == "tawks-effect" || active_sel.starts_with("effect-") {
                        "Card preview"
                    } else if sp_type.starts_with("tawkathon-") || active_sel.starts_with("tawkathon-") {
                        "Try it on"
                    } else {
                        "Preview"
                    };
                    let dsep = el_col();
                    let dmeta = el_col();
                    let dcat = el_text(cat_lbl);
                    let dname = el_text(sp_name.clone());
                    let dby = el_text(format!("By {src_lbl}"));
                    let ddesc = el_text(sp_desc);
                    let dbuy_row = el_row();
                    let buy_btn = el_button(if sp_equipped {
                        "Unequip".to_string()
                    } else if sp_owned {
                        "Equip look".to_string()
                    } else {
                        format!("Buy for {sp_price} tickets")
                    });
                    let gift_btn = el_button("Gift");
                    let cust_try_btn = el_button("Open in Customize");
                    let needed = sp_price.saturating_sub(tix as u64);
                    let dhint = el_text(if sp_equipped {
                        "Currently worn on your profile.".to_string()
                    } else if sp_owned {
                        "Owned · Equip now or fine-tune in Customize.".to_string()
                    } else if needed > 0 {
                        format!("{needed} more tickets needed. Earn tickets by ranking up.")
                    } else {
                        "Ready to unlock with your tickets.".to_string()
                    });
                    let pid_buy = active_sel.clone();
                    let nm_buy = sp_name.clone();
                    let ty_buy = sp_type.to_string();
                    let slot_buy = resolved_slot.clone();
                    let pid_gift = active_sel.clone();
                    let effect_kind = if sp_name.to_ascii_lowercase().contains("celebrat")
                        || sp_name.to_ascii_lowercase().contains("confetti")
                        || sp_name.to_ascii_lowercase().contains("firework")
                    {
                        "celebration"
                    } else {
                        "card"
                    };
                    with_ui(|ui| {
                        ui.add_class(dpanel, "stv::detail_panel");
                        ui.add_class(dthumb_stack, "stv::detail_thumb_stack");
                        ui.add_class(dthumb, "stv::detail_thumb");
                        ui.append_child(dthumb_stack, dthumb);
                        let dov = ui.create_row();
                        let dpill = ui.create_text(preview_tag);
                        ui.add_class(dov, "stv::badge_overlay_tl");
                        ui.add_class(dpill, "stv::preview_pill");
                        ui.append_child(dov, dpill);
                        ui.append_child(dthumb_stack, dov);
                        ui.add_class(dsep, "stv::thumb_sep");
                        ui.add_class(dmeta, "stv::detail_meta");
                        ui.add_class(dcat, "stv::item_cat");
                        ui.add_class(dname, "stv::detail_title");
                        ui.add_class(dby, "stv::item_cat");
                        ui.add_class(ddesc, "stv::hdr_sub");
                        ui.add_class(dbuy_row, "stv::detail_buy_row");
                        ui.add_class(buy_btn, if sp_equipped { "stv::detail_sec_btn" } else { "stv::detail_buy_btn" });
                        ui.add_class(gift_btn, "stv::detail_sec_btn");
                        ui.add_class(cust_try_btn, "stv::detail_full_btn");
                        ui.add_class(dhint, "stv::item_cat");
                        ui.set_on_press(cust_try_btn, move || {
                            active_channel.set("Customize".into());
                        });
                        ui.set_on_press(buy_btn, move || {
                            let id = pid_buy.clone();
                            let nm = nm_buy.clone();
                            let ptype = ty_buy.clone();
                            let slot = slot_buy.clone();
                            if sp_owned {
                                let bare = id
                                    .strip_prefix("cos-")
                                    .or_else(|| id.strip_prefix("effect-"))
                                    .unwrap_or(&id)
                                    .to_string();
                                let unequip = sp_equipped;
                                forma_core::spawn_bg(move || {
                                    let me_id = crate::seed_current_user().id;
                                    let res = if ptype == "tawks-effect" || id.starts_with("effect-") {
                                        match classify_effect_bucket(&bare) {
                                            EffectBucket::CardBackdrop => {
                                                toggle_profile_card_layer(&me_id, "backdrop", &bare, 85)
                                            }
                                            EffectBucket::CardFrame => {
                                                toggle_profile_card_layer(&me_id, "frame", &bare, 70)
                                            }
                                            EffectBucket::CardName => {
                                                toggle_profile_card_layer(&me_id, "name", &bare, 60)
                                            }
                                            EffectBucket::CardStand => {
                                                set_profile_card_single(&me_id, "stand", if unequip { None } else { Some(&bare) })
                                            }
                                            EffectBucket::CardPose => {
                                                set_profile_card_single(&me_id, "pose", if unequip { None } else { Some(&bare) })
                                            }
                                            EffectBucket::CardTrophy => {
                                                set_profile_card_single(&me_id, "trophy", if unequip { None } else { Some(&bare) })
                                            }
                                            EffectBucket::Celebration => crate::stack::wear_effect_kind(
                                                "celebration",
                                                if unequip { None } else { Some(&bare) },
                                            ),
                                            EffectBucket::CardEffect | EffectBucket::ProfilePage => {
                                                crate::stack::wear_effect_kind(
                                                    effect_kind,
                                                    if unequip { None } else { Some(&bare) },
                                                )
                                            }
                                        }
                                    } else if id.starts_with("tawkathon-skin-") || id.starts_with("tawkathon-champ-") {
                                        Ok(serde_json::json!({ "notice": "Select this champion skin in Tawkathon when launching a match." }))
                                    } else if ptype == "tawkathon-cosmetic"
                                        || ptype == "tawkathon-reaction"
                                        || id.starts_with("tawkathon-")
                                    {
                                        crate::stack::apply_party_costume(&id)
                                    } else if crate::stack::equip_cosmetic(
                                        &slot,
                                        if unequip { None } else { Some(&bare) },
                                    )
                                    .is_some()
                                    {
                                        Ok(serde_json::Value::Null)
                                    } else {
                                        Err("Could not equip cosmetic".into())
                                    };
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            crate::shell_data::clear_cosmetics_loadout_cache();
                                            reload_rev.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!(
                                                "{} {nm}",
                                                if unequip { "Unequipped" } else { "Equipped" }
                                            ));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&format!("Equip failed: {e}")),
                                    });
                                });
                            } else {
                                let cur_tix = tickets_sig.try_get().unwrap_or(0);
                                if (cur_tix as u64) < sp_price {
                                    crate::tawks_runtime::toast_error(&format!(
                                        "Need {} more tickets for {nm}",
                                        sp_price.saturating_sub(cur_tix as u64)
                                    ));
                                    return;
                                }
                                let id_owned = id.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::mutate_store_purchase_checked(
                                        &id,
                                        Some(sp_price as i64),
                                    );
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            tickets_sig.update(|v| {
                                                *v = v.saturating_sub(sp_price as u32);
                                            });
                                            owned_ids_sig.update(|set| {
                                                set.insert(id_owned);
                                            });
                                            reload_rev.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!("Unlocked {nm}!"));
                                        }
                                        Err(e) => {
                                            crate::tawks_runtime::toast_error(&format!(
                                                "Purchase failed: {e}"
                                            ));
                                        }
                                    });
                                });
                            }
                        });
                        ui.set_on_press(gift_btn, move || {
                            let pid_f = pid_gift.clone();
                            if gift_target_pid.try_get().as_deref() == Some(pid_f.as_str()) {
                                gift_target_pid.set(String::new());
                                return;
                            }
                            gift_target_pid.set(pid_f.clone());
                            forma_core::spawn_bg(move || {
                                let friends = crate::stack::fetch_store_gift_friends(&pid_f)
                                    .and_then(|v| v.as_array().cloned())
                                    .unwrap_or_default();
                                forma_core::post_ui_task(move || {
                                    gift_friends_sig.set(friends);
                                });
                            });
                        });
                        ui.append_child(dbuy_row, buy_btn);
                        if sp_giftable {
                            ui.append_child(dbuy_row, gift_btn);
                        }
                        ui.append_child(dmeta, dcat);
                        ui.append_child(dmeta, dname);
                        ui.append_child(dmeta, dby);
                        ui.append_child(dmeta, ddesc);
                        ui.append_child(dmeta, dbuy_row);
                        ui.append_child(dmeta, cust_try_btn);
                        ui.append_child(dmeta, dhint);

                        // Inline real Gift Friend Picker (`store_gift_friends` + `store_gift_send`)
                        if gift_open_pid == active_sel {
                            let gbox = ui.create_col();
                            let ghdr = ui.create_text("Gift to a friend:");
                            let gnote = ui.create_input();
                            ui.add_class(gbox, "stv::detail_meta");
                            ui.add_class(ghdr, "stv::item_name");
                            ui.add_class(gnote, "stv::search_in");
                            ui.bind_input(gnote, gift_note_sig);
                            ui.set_placeholder(gnote, "Optional gift note (max 120 chars)".into());
                            ui.append_child(gbox, ghdr);
                            ui.append_child(gbox, gnote);
                            if gift_friends.is_empty() {
                                let none_t = ui.create_text("No eligible friends found to gift this item.");
                                ui.add_class(none_t, "stv::item_cat");
                                ui.append_child(gbox, none_t);
                            } else {
                                for fr in gift_friends.iter().take(6) {
                                    let fid = fr
                                        .get("user_id")
                                        .or_else(|| fr.pointer("/user/id"))
                                        .or_else(|| fr.get("id"))
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    let fname = fr
                                        .pointer("/user/display_name")
                                        .or_else(|| fr.pointer("/user/username"))
                                        .or_else(|| fr.get("display_name"))
                                        .or_else(|| fr.get("username"))
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("Friend")
                                        .to_string();
                                    let already = fr.get("already_owns").and_then(|v| v.as_bool()).unwrap_or(false);
                                    let fbtn = ui.create_button(if already {
                                        format!("{fname} (already owns)")
                                    } else {
                                        format!("Send gift to {fname}")
                                    });
                                    ui.add_class(fbtn, "stv::sec_btn");
                                    if !already && !fid.is_empty() {
                                        let pid_s = active_sel.clone();
                                        let fn_s = fname.clone();
                                        ui.set_on_press(fbtn, move || {
                                            let note_raw = gift_note_sig.try_get().unwrap_or_default();
                                            let note_opt = if note_raw.trim().is_empty() {
                                                None
                                            } else {
                                                Some(note_raw.trim().chars().take(120).collect::<String>())
                                            };
                                            let p = pid_s.clone();
                                            let r = fid.clone();
                                            let f = fn_s.clone();
                                            forma_core::spawn_bg(move || {
                                                let res = crate::stack::send_store_gift(
                                                    &p,
                                                    &r,
                                                    note_opt.as_deref(),
                                                    Some(sp_price as i64),
                                                );
                                                forma_core::post_ui_task(move || match res {
                                                    Ok(_) => {
                                                        gift_target_pid.set(String::new());
                                                        gift_note_sig.set(String::new());
                                                        reload_rev.update(|v| *v = v.wrapping_add(1));
                                                        crate::tawks_runtime::toast_success(&format!("Gift sent to {f}"));
                                                    }
                                                    Err(e) => crate::tawks_runtime::toast_error(&format!("Gift failed: {e}")),
                                                });
                                            });
                                        });
                                    }
                                    ui.append_child(gbox, fbtn);
                                }
                            }
                            ui.append_child(dmeta, gbox);
                        }

                        ui.append_child(dpanel, dthumb_stack);
                        ui.append_child(dpanel, dsep);
                        ui.append_child(dpanel, dmeta);
                        ui.append_child(detail_host, dpanel);
                    });
                }
            }
            set_store_anim_target(next_anim_target);
        });

        pane
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EffectBucket {
    CardBackdrop,
    CardFrame,
    CardName,
    CardStand,
    CardPose,
    CardTrophy,
    ProfilePage,
    Celebration,
    CardEffect,
}

fn classify_effect_bucket(raw_id: &str) -> EffectBucket {
    let id = raw_id.trim().to_ascii_lowercase();
    if id.starts_with("theme-")
        || id.starts_with("font-")
        || id.starts_with("sections-")
        || id.starts_with("layout-")
        || id.starts_with("badges-")
        || id == "banner-glow"
    {
        return EffectBucket::ProfilePage;
    }
    if id.starts_with("name-") {
        return EffectBucket::CardName;
    }
    if id.starts_with("stand-") {
        return EffectBucket::CardStand;
    }
    if id.starts_with("pose-") {
        return EffectBucket::CardPose;
    }
    if id.starts_with("trophy-") {
        return EffectBucket::CardTrophy;
    }
    if matches!(
        id.as_str(),
        "sparkle-border"
            | "holo-foil"
            | "neon-glow"
            | "pixel-edge"
            | "ice-edge"
            | "flame-edge"
            | "gold-filigree"
            | "gradient-sweep"
            | "harvest-wreath"
            | "plaid-edge"
            | "string-lights"
            | "candy-cane-edge"
            | "icicle-edge"
            | "holly-corners"
    ) {
        return EffectBucket::CardFrame;
    }
    if id.contains("celebrat") || matches!(id.as_str(), "confetti" | "fireworks" | "starburst") {
        return EffectBucket::Celebration;
    }
    if matches!(
        id.as_str(),
        "dawn-haze"
            | "mesh-glow"
            | "deep-ocean"
            | "starry-night"
            | "card-felt"
            | "kraft-paper"
            | "bokeh"
            | "ice-rink"
            | "turf-field"
            | "snowy-hills"
            | "autumn-canopy"
            | "spring-meadow"
            | "desert-dunes"
            | "sunset-bands"
            | "blueprint"
            | "chalkboard"
            | "aurora-veil"
            | "nebula"
            | "rain-on-glass"
            | "neon-grid"
            | "hardwood-court"
            | "cherry-blossom"
            | "lava-lamp"
            | "ocean-swell"
            | "city-night"
            | "arcade-carpet"
            | "drifting-clouds"
            | "meteor-shower"
            | "colour-flow"
            | "autumn-dusk"
            | "harvest-moon"
            | "northern-sky"
            | "pine-ridge"
            | "parallax-drift"
            | "soft-blur"
            | "tint"
            | "duotone"
            | "light-leaks"
            | "holo-sheen"
            | "vignette"
            | "grain"
            | "scanlines"
            | "dots"
            | "grid"
            | "stripes"
            | "checker"
            | "topo"
            | "hex"
            | "rink-lines"
            | "waves"
            | "flannel"
            | "leaf-print"
            | "corn-maze"
            | "sweater-knit"
            | "snowflake-lattice"
            | "gift-wrap"
            | "flurries"
            | "sparks"
            | "confetti-drift"
            | "bubbles"
            | "starfield"
            | "leaves"
            | "rain"
            | "pucks"
            | "maple-fall"
            | "acorns"
            | "blizzard"
            | "tree-lights"
            | "gingerbread"
    ) {
        return EffectBucket::CardBackdrop;
    }
    EffectBucket::CardEffect
}

fn toggle_profile_card_layer(
    user_id: &str,
    slot_key: &str,
    layer_id: &str,
    default_intensity: i32,
) -> Result<serde_json::Value, String> {
    let slot = slot_key.to_string();
    let lid = layer_id.to_string();
    crate::stack::save_profile_card_merged(user_id, move |obj| {
        let arr = obj
            .entry(slot)
            .or_insert_with(|| serde_json::Value::Array(Vec::new()));
        if !arr.is_array() {
            *arr = serde_json::Value::Array(Vec::new());
        }
        if let Some(list) = arr.as_array_mut() {
            if let Some(pos) = list
                .iter()
                .position(|x| x.get("id").and_then(|v| v.as_str()) == Some(lid.as_str()))
            {
                list.remove(pos);
            } else {
                list.push(serde_json::json!({
                    "id": lid,
                    "intensity": default_intensity,
                }));
            }
        }
    })
}

fn set_profile_card_single(
    user_id: &str,
    slot_key: &str,
    val: Option<&str>,
) -> Result<serde_json::Value, String> {
    let slot = slot_key.to_string();
    let v_owned = val.map(str::to_string);
    crate::stack::save_profile_card_merged(user_id, move |obj| {
        obj.insert(
            slot,
            v_owned
                .map(serde_json::Value::String)
                .unwrap_or(serde_json::Value::Null),
        );
    })
}

fn pretty_item_title(raw: &str) -> String {
    let s = raw
        .strip_prefix("name-")
        .or_else(|| raw.strip_prefix("stand-"))
        .or_else(|| raw.strip_prefix("pose-"))
        .or_else(|| raw.strip_prefix("trophy-"))
        .or_else(|| raw.strip_prefix("reaction-"))
        .unwrap_or(raw)
        .replace(['-', '_'], " ");
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn accent_variant_key(hex: &str) -> &'static str {
    match hex.trim().to_ascii_lowercase().as_str() {
        "#facc15" | "#f59e0b" | "#eab308" => "gold",
        "#d946ef" | "#a855f7" => "purple",
        "#38bdf8" | "#22d3ee" => "cyan",
        "#f43f5e" | "#ef4444" | "#ec4899" => "rose",
        "#f97316" => "orange",
        "#22c55e" | "#39ff14" | "#34d399" => "emerald",
        _ => "",
    }
}

/// Appends a Web-parity `StoreTile` (`store-tile.svelte` + `look-tile-grid.svelte`) with a
/// rendered visual preview canvas, kind line, title, seller, and green Equipped/On status.
fn append_visual_look_tile(
    grid: NodeId,
    canvas_key: String,
    rgba: Vec<u8>,
    cw: u32,
    ch: u32,
    kind: &str,
    name: String,
    status: &str,
    selected: bool,
    on_press: impl Fn() + 'static,
) {
    update_canvas_rgba(canvas_key.clone(), cw, ch, rgba);
    let tile = el_col();
    let art = el_canvas(canvas_key, 132, 74);
    let sep = el_col();
    let meta = el_col();
    let kind_t = el_text(kind);
    let name_t = el_text(name);
    let foot = el_row();
    let seller_t = el_text("Tawks");
    let status_t = el_text(status);
    with_ui(|ui| {
        ui.add_class(tile, "stv::look_tile");
        ui.set_variant(tile, "selected", selected);
        ui.add_class(art, "stv::look_tile_art");
        ui.add_class(sep, "stv::thumb_sep");
        ui.add_class(meta, "stv::look_tile_meta");
        ui.add_class(kind_t, "stv::look_tile_kind");
        ui.add_class(name_t, "stv::look_tile_name");
        ui.add_class(foot, "stv::look_tile_foot");
        ui.add_class(seller_t, "stv::look_tile_kind");
        ui.add_class(status_t, "stv::look_tile_status");
        ui.set_variant(status_t, "active", selected);
        ui.set_on_press(tile, on_press);
        ui.append_child(foot, seller_t);
        ui.append_child(foot, status_t);
        ui.append_child(meta, kind_t);
        ui.append_child(meta, name_t);
        ui.append_child(meta, foot);
        ui.append_child(tile, art);
        ui.append_child(tile, sep);
        ui.append_child(tile, meta);
        ui.append_child(grid, tile);
    });
}

impl CustomizeView {
    #[allow(dead_code)]
    pub fn mount(props: CustomizeViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: CustomizeViewProps) -> NodeId {
        ensure_store_styles();
        let tab_sig = create_signal("card".to_string());
        let card_part_sig = create_signal("look".to_string());
        let chat_part_sig = create_signal("all".to_string());
        let lobby_part_sig = create_signal("presence".to_string());
        // (item_id, name, slot, style_hint, price)
        let try_cosmetic_sig: Signal<Option<(String, String, String, String, i64)>> = create_signal(None);
        let active_channel = props.active_channel;
        let _show_userlist = props.show_userlist;
        let reload_sig = create_signal(0u64);

        let me_init = crate::seed_current_user();
        let card_info = crate::shell_data::load_profile_card_info(&me_init.id);
        let disp_name_sig = create_signal(me_init.display_name.clone());
        let bio_sig = create_signal(card_info.bio.clone());
        let tagline_sig = create_signal(card_info.tagline.clone());
        let accent_sig = create_signal(if card_info.accent.is_empty() {
            "#22c55e".to_string()
        } else {
            card_info.accent.clone()
        });
        let base_sig = create_signal(if card_info.look.base.is_empty() {
            "wash".to_string()
        } else {
            card_info.look.base.clone()
        });
        let backdrop_ids_sig: Signal<Vec<String>> = create_signal(
            card_info.look.backdrop.iter().map(|l| l.id.clone()).collect(),
        );
        let frame_ids_sig: Signal<Vec<String>> = create_signal(
            card_info.look.frame.iter().map(|l| l.id.clone()).collect(),
        );
        let name_ids_sig: Signal<Vec<String>> = create_signal(
            card_info.look.name_layers.iter().map(|l| l.id.clone()).collect(),
        );
        let stand_sig = create_signal(card_info.look.stand.clone());
        let pose_sig = create_signal(card_info.look.pose.clone());
        let trophy_sig = create_signal(card_info.look.trophy.clone());
        let widgets_sig: Signal<Vec<String>> = create_signal(vec![
            "playing".into(),
            "milestone".into(),
            "streak".into(),
            "team".into(),
        ]);

        let wallet_sig: Signal<Option<serde_json::Value>> = create_signal(None);
        let effects_sig: Signal<Option<serde_json::Value>> = create_signal(None);
        let cosmetics_cat_sig: Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let cosmetics_mine_sig: Signal<Option<serde_json::Value>> = create_signal(None);
        let wardrobe_sig: Signal<Option<serde_json::Value>> = create_signal(None);
        let intro_sig: Signal<Option<serde_json::Value>> = create_signal(None);
        let keepsakes_sig: Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let banner_url_sig = create_signal(card_info.banner_url.clone());

        create_effect(move || {
            let _rev = reload_sig.get();
            if crate::stack::is_guest_session() || cfg!(test) {
                return;
            }
            let me_id = crate::seed_current_user().id;
            forma_core::spawn_bg(move || {
                let wallet = crate::stack::fetch_store_wallet();
                let live_card = crate::stack::fetch_profile_card(&me_id);
                let live_prof = crate::stack::fetch_profile_get(&me_id);
                let eff = crate::stack::fetch_effects_mine();
                let cat = crate::stack::fetch_cosmetics_catalog()
                    .and_then(|v| {
                        v.get("items")
                            .and_then(|a| a.as_array())
                            .or_else(|| v.as_array())
                            .cloned()
                    })
                    .unwrap_or_default();
                let cmine = crate::stack::fetch_cosmetics_mine();
                let ward = crate::stack::fetch_party_wardrobe();
                let intro = crate::stack::fetch_lobby_intro_mine();
                let ks = crate::stack::fetch_keepsakes_mine()
                    .and_then(|v| {
                        v.get("keepsakes")
                            .and_then(|a| a.as_array())
                            .or_else(|| v.as_array())
                            .cloned()
                    })
                    .unwrap_or_default();
                forma_core::post_ui_task(move || {
                    wallet_sig.set(wallet);
                    if let Some(ref p) = live_prof {
                        if let Some(b) = p.get("banner_url").and_then(|v| v.as_str()) {
                            banner_url_sig.set(b.to_string());
                        }
                    }
                    if let Some(ref c) = live_card {
                        let parsed = crate::shell_data::parse_card_look_json(c);
                        if !parsed.accent.is_empty() {
                            accent_sig.set(parsed.accent);
                        }
                        if !parsed.base.is_empty() {
                            base_sig.set(parsed.base);
                        }
                        backdrop_ids_sig.set(parsed.backdrop.into_iter().map(|l| l.id).collect());
                        frame_ids_sig.set(parsed.frame.into_iter().map(|l| l.id).collect());
                        name_ids_sig.set(parsed.name_layers.into_iter().map(|l| l.id).collect());
                        stand_sig.set(parsed.stand);
                        pose_sig.set(parsed.pose);
                        trophy_sig.set(parsed.trophy);
                        if let Some(tag) = c.get("tagline").and_then(|v| v.as_str()) {
                            tagline_sig.set(tag.to_string());
                        }
                        if let Some(ws) = c.get("widgets").and_then(|v| v.as_array()) {
                            let list: Vec<String> = ws
                                .iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect();
                            widgets_sig.set(list);
                        }
                    }
                    effects_sig.set(eff);
                    cosmetics_cat_sig.set(cat);
                    cosmetics_mine_sig.set(cmine);
                    wardrobe_sig.set(ward);
                    intro_sig.set(intro);
                    keepsakes_sig.set(ks);
                });
            });
        });

        let pane = el_col();
        let top_bar = el_row();
        let pill_wrap = el_row();
        let scroll = el_scroll();
        let body = el_col();

        let tabs: &[(&str, &str)] = &[
            ("card", "Card"),
            ("character", "Character"),
            ("chat", "Chat"),
            ("lobby", "Lobby"),
            ("profile", "Profile page"),
        ];
        let tab_btns: Vec<(NodeId, String)> = tabs
            .iter()
            .map(|&(id, lbl)| (el_button(lbl), id.to_string()))
            .collect();
        with_ui(|ui| {
            ui.add_class(pane, "stv::pane");
            ui.add_class(top_bar, "stv::top_bar");
            ui.add_class(pill_wrap, "stv::tab_pill_wrap");
            ui.add_class(scroll, "stv::scroll");
            ui.add_class(body, "stv::body");
            for (b, id_s) in &tab_btns {
                let id_c = id_s.clone();
                ui.add_class(*b, "stv::tab_pill");
                ui.set_on_press(*b, move || tab_sig.set(id_c.clone()));
                ui.append_child(pill_wrap, *b);
            }
            ui.append_child(top_bar, pill_wrap);
            ui.append_child(scroll, body);
            ui.append_child(pane, top_bar);
            ui.append_child(pane, scroll);
            ui.append_child(parent, pane);
        });

        create_effect(move || {
            let cur = tab_sig.get();
            let cur_card_part = card_part_sig.get();
            let cur_chat_part = chat_part_sig.get();
            let cur_lobby_part = lobby_part_sig.get();
            let cur_try_cos = try_cosmetic_sig.get();
            let cur_accent = accent_sig.get();
            let cur_base = base_sig.get();
            let cur_backdrops = backdrop_ids_sig.get();
            let cur_frames = frame_ids_sig.get();
            let cur_names = name_ids_sig.get();
            let cur_stand = stand_sig.get();
            let cur_pose = pose_sig.get();
            let cur_trophy = trophy_sig.get();
            let cur_widgets = widgets_sig.get();
            let cur_banner_url = banner_url_sig.get();
            let wallet_val = wallet_sig.get();
            let eff_val = effects_sig.get();
            let cat_items = cosmetics_cat_sig.get();
            let cmine_val = cosmetics_mine_sig.get();
            let ward_val = wardrobe_sig.get();
            let intro_val = intro_sig.get();
            let ks_list = keepsakes_sig.get();
            let me = crate::seed_current_user();

            with_ui(|ui| {
                for (b, id) in &tab_btns {
                    ui.set_variant(*b, "active", *id == cur);
                }
                ui.clear_children(body);
            });

            // ── Exact Web `PageHeader` (`card-studio.svelte:1005-1023`): id-card + Store + Tickets StatTile ──
            let cur_tickets = wallet_val
                .as_ref()
                .and_then(|w| w.get("tickets").and_then(|v| v.as_i64()))
                .unwrap_or(me.tickets as i64);
            let hdr_row = el_row();
            let hcol = el_col();
            let hrow = el_row();
            let hico = el_icon("id-card");
            let ht = el_text("Customize");
            let hs = el_text("How other people see and hear you.");
            let hacts = el_row();
            let store_btn = el_button("Store");
            let wbox = el_row();
            let wico = el_icon("ticket");
            let wmeta = el_col();
            let wval = el_text(format!("{} tickets", crate::format_commas(cur_tickets)));
            let wsub = el_text("Your balance");
            with_ui(|ui| {
                ui.add_class(hdr_row, "stv::hdr_top");
                ui.add_class(hcol, "stv::hdr_col");
                ui.add_class(hrow, "stv::hdr_row");
                ui.add_class(hico, "stv::hdr_ico");
                ui.add_class(ht, "stv::hdr_title");
                ui.add_class(hs, "stv::hdr_sub");
                ui.add_class(hacts, "stv::hdr_actions");
                ui.add_class(store_btn, "stv::sec_btn");
                ui.add_class(wbox, "stv::wallet_box");
                ui.add_class(wico, "stv::ticket_ico");
                ui.add_class(wval, "stv::item_name");
                ui.add_class(wsub, "stv::item_cat");
                ui.set_on_press(store_btn, move || active_channel.set("Store".into()));
                ui.append_child(wmeta, wval);
                ui.append_child(wmeta, wsub);
                ui.append_child(wbox, wico);
                ui.append_child(wbox, wmeta);
                ui.append_child(hacts, store_btn);
                ui.append_child(hacts, wbox);
                ui.append_child(hrow, hico);
                ui.append_child(hrow, ht);
                ui.append_child(hcol, hrow);
                ui.append_child(hcol, hs);
                ui.append_child(hdr_row, hcol);
                ui.append_child(hdr_row, hacts);
                ui.append_child(body, hdr_row);
            });

            if crate::stack::is_guest_session() && !cfg!(test) {
                let gcard = el_col();
                let gt = el_text("Sign in to customize your look");
                let gd = el_text("Your card look, character outfit, and lobby flair save to your Tawks account.");
                with_ui(|ui| {
                    ui.add_class(gcard, "stv::guest_card");
                    ui.add_class(gt, "stv::guest_title");
                    ui.add_class(gd, "stv::hdr_sub");
                    ui.append_child(gcard, gt);
                    ui.append_child(gcard, gd);
                    ui.append_child(body, gcard);
                });
                return;
            }

            // ── Exact Web `RankStrip` on Card tab (`card-studio.svelte:1026-1028`) ──
            if cur == "card" {
                let w_rank = wallet_val
                    .as_ref()
                    .and_then(|w| w.get("rank").and_then(|v| v.as_i64()))
                    .unwrap_or(me.rank.max(1));
                let w_xp = wallet_val
                    .as_ref()
                    .and_then(|w| w.get("xp").and_then(|v| v.as_i64()))
                    .unwrap_or(me.xp);
                let w_tier = wallet_val
                    .as_ref()
                    .and_then(|w| w.get("tier").and_then(|v| v.as_str()))
                    .unwrap_or_else(|| crate::rank_tier_label(w_rank));
                let floor = wallet_val
                    .as_ref()
                    .and_then(|w| w.get("rank_floor").and_then(|v| v.as_i64()))
                    .unwrap_or((w_xp / 100) * 100);
                let next_at = wallet_val
                    .as_ref()
                    .and_then(|w| w.get("next_rank_at").and_then(|v| v.as_i64()))
                    .unwrap_or(floor + 100);
                let next_tix = wallet_val
                    .as_ref()
                    .and_then(|w| w.get("next_rank_tickets").and_then(|v| v.as_i64()))
                    .unwrap_or(3);
                let span = (next_at - floor).max(1);
                let into = (w_xp - floor).clamp(0, span);
                let pct = ((into as f32 / span as f32) * 100.0).clamp(4.0, 100.0);

                let rcard = el_row();
                let rico_box = el_row();
                let rico = el_icon("trophy");
                let rleft = el_col();
                let rtitle = el_text(format!("Rank {w_rank} · {w_tier}"));
                let rxp = el_text(format!("{} XP earned", crate::format_commas(w_xp)));
                let rright = el_col();
                let track = el_row();
                let fill = el_col();
                let rmeta = el_row();
                let rgoal = el_text(format!("{into} / {span} XP to rank {}", w_rank + 1));
                let rrew = el_text(format!("+{next_tix} tickets at rank {}", w_rank + 1));
                with_ui(|ui| {
                    ui.add_class(rcard, "stv::rank_card");
                    ui.add_class(rico_box, "stv::rank_ico_box");
                    ui.add_class(rico, "stv::item_cat");
                    ui.add_class(rtitle, "stv::item_name");
                    ui.add_class(rxp, "stv::item_cat");
                    ui.add_class(rright, "stv::hdr_col");
                    ui.add_class(track, "stv::xp_track");
                    ui.add_class(fill, "stv::xp_fill");
                    ui.set_w_pct(fill, pct);
                    ui.add_class(rmeta, "stv::item_foot");
                    ui.add_class(rgoal, "stv::item_cat");
                    ui.add_class(rrew, "stv::item_cat");
                    ui.append_child(rico_box, rico);
                    ui.append_child(rleft, rtitle);
                    ui.append_child(rleft, rxp);
                    ui.append_child(track, fill);
                    ui.append_child(rmeta, rgoal);
                    ui.append_child(rmeta, rrew);
                    ui.append_child(rright, track);
                    ui.append_child(rright, rmeta);
                    ui.append_child(rcard, rico_box);
                    ui.append_child(rcard, rleft);
                    ui.append_child(rcard, rright);
                    ui.append_child(body, rcard);
                });
            }

            // Build live CardLookSpec & CharacterLookSpec for the right-hand preview studio
            let worn_card = eff_val
                .as_ref()
                .and_then(|v| v.pointer("/worn/card").and_then(|s| s.as_str()))
                .unwrap_or("")
                .to_string();
            let worn_celebration = eff_val
                .as_ref()
                .and_then(|v| v.pointer("/worn/celebration").and_then(|s| s.as_str()))
                .unwrap_or("")
                .to_string();
            let owned_effs: Vec<String> = eff_val
                .as_ref()
                .and_then(|v| v.get("owned").and_then(|a| a.as_array()))
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();

            let live_look = crate::shell_data::CardLookSpec {
                accent: cur_accent.clone(),
                base: cur_base.clone(),
                backdrop: cur_backdrops
                    .iter()
                    .map(|id| crate::shell_data::CardLayerSpec {
                        id: id.clone(),
                        intensity: 85.0,
                        color: String::new(),
                        blend: String::new(),
                    })
                    .collect(),
                frame: cur_frames
                    .iter()
                    .map(|id| crate::shell_data::CardLayerSpec {
                        id: id.clone(),
                        intensity: 70.0,
                        color: String::new(),
                        blend: String::new(),
                    })
                    .collect(),
                name_layers: cur_names
                    .iter()
                    .map(|id| crate::shell_data::CardLayerSpec {
                        id: id.clone(),
                        intensity: 60.0,
                        color: String::new(),
                        blend: String::new(),
                    })
                    .collect(),
                stand: cur_stand.clone(),
                pose: cur_pose.clone(),
                trophy: cur_trophy.clone(),
                effect: worn_card.clone(),
                ..Default::default()
            };

            let live_char = ward_val
                .as_ref()
                .map(crate::shell_data::parse_character_costume)
                .unwrap_or_else(|| crate::shell_data::load_profile_card_info(&me.id).character);

            let owned_cos: std::collections::HashSet<String> = cmine_val
                .as_ref()
                .and_then(|v| {
                    v.get("owned")
                        .or_else(|| v.get("items"))
                        .and_then(|a| a.as_array())
                        .or_else(|| v.as_array())
                })
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| {
                            x.as_str()
                                .or_else(|| x.get("id").and_then(|s| s.as_str()))
                                .map(str::to_string)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let equipped_by_slot: std::collections::HashMap<String, String> = cmine_val
                .as_ref()
                .and_then(|v| {
                    v.get("slots")
                        .or_else(|| v.get("equipped"))
                        .and_then(|o| o.as_object())
                })
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                        .collect()
                })
                .unwrap_or_default();

            let resolve_cos_name = |slot_substr: &str| -> String {
                for (sl, iid) in &equipped_by_slot {
                    if sl.to_ascii_lowercase().contains(slot_substr) {
                        if let Some(meta) = cat_items.iter().find(|it| {
                            it.get("id").and_then(|v| v.as_str()) == Some(iid.as_str())
                        }) {
                            return meta
                                .pointer("/config/text")
                                .or_else(|| meta.get("name"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(iid)
                                .to_string();
                        }
                        return pretty_item_title(iid);
                    }
                }
                String::new()
            };
            let equipped_title_text = resolve_cos_name("title");
            let equipped_name_eff = resolve_cos_name("name_effect");
            let equipped_bubble = resolve_cos_name("bubble");
            let equipped_ring = resolve_cos_name("ring");
            let equipped_sound = resolve_cos_name("sound");

            // 2-Column Studio Split (`grid-cols-[minmax(0,1fr)_376px]`)
            let split = el_row();
            let left_col = el_col();
            let right_col = el_col();
            with_ui(|ui| {
                ui.add_class(split, "stv::studio_split");
                ui.add_class(left_col, "stv::studio_left");
                ui.add_class(right_col, "stv::studio_right");
                ui.append_child(split, left_col);
                ui.append_child(split, right_col);
                ui.append_child(body, split);
            });

            if cur == "card" {
                // ── RIGHT COLUMN: Live Card Preview + Reset + Circular Accent Swatches + Active Layers ──
                let prev_card = el_col();
                let hero_stack = el_stack();
                let hero_base = el_col();
                let banner_host = el_col();
                let prev_body = el_col();
                let id_row = el_row();
                let av_img = el_image(me.avatar_url.clone());
                let name_col = el_col();
                let name_row = el_row();
                let preview_dn = disp_name_sig.try_get().unwrap_or_else(|| me.display_name.clone());
                let dn_txt = el_text(if preview_dn.trim().is_empty() {
                    me.display_name.clone()
                } else {
                    preview_dn
                });
                let rank_pill = el_text(format!("Rank {}", me.rank));
                let title_node = if !equipped_title_text.is_empty() {
                    Some(el_text(equipped_title_text.clone()))
                } else {
                    None
                };
                let cur_tag = tagline_sig.try_get().unwrap_or_default();
                let tag_node = el_text(if !cur_tag.trim().is_empty() {
                    cur_tag
                } else {
                    format!("@{}", me.username)
                });
                let cur_bio = bio_sig.try_get().unwrap_or_default();
                let bio_node = if !cur_bio.trim().is_empty() {
                    Some(el_text(cur_bio))
                } else {
                    None
                };
                let w_row = el_row();
                let char_layer = el_row();
                let char_box = el_col();

                let banner_key = format!(
                    "cust-banner-{}-{}-{}-{}",
                    cur_accent,
                    cur_base,
                    cur_backdrops.join("_"),
                    worn_card
                );
                let banner_canvas = crate::card_render::mount_composited_banner(
                    banner_host,
                    banner_key,
                    cur_banner_url.clone(),
                    live_look.clone(),
                    false,
                    374,
                    124,
                    2,
                );
                crate::card_render::mount_animated_character(
                    char_box,
                    format!("card-preview-{}", me.id),
                    me.display_name.clone(),
                    false,
                    live_look.clone(),
                    live_char.clone(),
                );

                // Control row under preview (`Reset` matching `card-studio.svelte:1064`)
                let ctrl_row = el_row();
                let ctrl_lbl = el_text("Card preview · saves automatically");
                let reset_btn = el_button("Reset");
                let uid_reset = me.id.clone();

                // Accent Colour card (`card-studio.svelte:880`) with circular swatches!
                let acc_card = el_col();
                let acc_h = el_text("Accent colour");
                let acc_sub = el_text("Your name, the Message button, the glow and the wash");
                let sw_row = el_row();

                let avk = accent_variant_key(&cur_accent);
                with_ui(|ui| {
                    ui.add_class(prev_card, "stv::preview_card");
                    ui.add_class(hero_stack, "stv::preview_hero_stack");
                    ui.add_class(banner_canvas, "stv::preview_banner_canvas");
                    ui.add_class(prev_body, "stv::preview_body");
                    ui.add_class(id_row, "stv::preview_id_row");
                    ui.add_class(av_img, "stv::preview_avatar");
                    ui.add_class(name_row, "stv::hdr_row");
                    ui.add_class(dn_txt, "stv::preview_name");
                    if !avk.is_empty() {
                        ui.set_variant(dn_txt, avk, true);
                    }
                    ui.add_class(rank_pill, "stv::widget_chip");
                    ui.add_class(tag_node, "stv::preview_tagline");
                    ui.add_class(w_row, "stv::dept_row");
                    ui.add_class(char_layer, "stv::preview_char_layer");
                    ui.add_class(char_box, "stv::preview_char_box");

                    ui.append_child(name_row, dn_txt);
                    ui.append_child(name_row, rank_pill);
                    if let Some(tn) = title_node {
                        ui.add_class(tn, "stv::title_plate");
                        ui.append_child(name_row, tn);
                    }
                    ui.append_child(name_col, name_row);
                    ui.append_child(name_col, tag_node);
                    ui.append_child(id_row, av_img);
                    ui.append_child(id_row, name_col);
                    ui.append_child(prev_body, id_row);
                    if let Some(bn) = bio_node {
                        ui.add_class(bn, "stv::preview_bio");
                        ui.append_child(prev_body, bn);
                    }
                    for wid in &cur_widgets {
                        let wlbl = match wid.as_str() {
                            "playing" => "Now playing",
                            "milestone" => "Top medal",
                            "rank" => "Tawks rank",
                            "streak" => "Daily streak",
                            "team" => "PuckLab club",
                            other => other,
                        };
                        let chip = ui.create_text(wlbl);
                        ui.add_class(chip, "stv::widget_chip");
                        ui.append_child(w_row, chip);
                    }
                    if !cur_widgets.is_empty() {
                        ui.append_child(prev_body, w_row);
                    }
                    ui.append_child(hero_base, banner_host);
                    ui.append_child(hero_base, prev_body);
                    ui.append_child(char_layer, char_box);
                    ui.append_child(hero_stack, hero_base);
                    ui.append_child(hero_stack, char_layer);
                    ui.append_child(prev_card, hero_stack);
                    ui.append_child(right_col, prev_card);

                    // Reset bar
                    ui.add_class(ctrl_row, "stv::hdr_top");
                    ui.add_class(ctrl_lbl, "stv::item_cat");
                    ui.add_class(reset_btn, "stv::sec_btn");
                    ui.set_on_press(reset_btn, move || {
                        accent_sig.set("#22c55e".into());
                        base_sig.set("wash".into());
                        backdrop_ids_sig.set(Vec::new());
                        frame_ids_sig.set(Vec::new());
                        let uid = uid_reset.clone();
                        forma_core::spawn_bg(move || {
                            let res = crate::stack::save_profile_card_merged(&uid, |obj| {
                                obj.insert("accent".into(), serde_json::Value::String("#22c55e".into()));
                                obj.insert("base".into(), serde_json::Value::String("wash".into()));
                                obj.insert("backdrop".into(), serde_json::Value::Array(Vec::new()));
                                obj.insert("frame".into(), serde_json::Value::Array(Vec::new()));
                            });
                            forma_core::post_ui_task(move || match res {
                                Ok(_) => {
                                    crate::shell_data::clear_profile_card_cache();
                                    crate::tawks_runtime::toast_success("Card look reset to default");
                                }
                                Err(e) => crate::tawks_runtime::toast_error(&e),
                            });
                        });
                    });
                    ui.append_child(ctrl_row, ctrl_lbl);
                    ui.append_child(ctrl_row, reset_btn);
                    ui.append_child(right_col, ctrl_row);

                    // Circular Accent Swatch Picker
                    ui.add_class(acc_card, "stv::cust_card");
                    ui.add_class(acc_h, "stv::item_name");
                    ui.add_class(acc_sub, "stv::item_cat");
                    ui.add_class(sw_row, "stv::swatch_row");
                    for &(hex, var_name, lbl) in &[
                        ("#facc15", "gold", "Gold"),
                        ("#d946ef", "magenta", "Magenta"),
                        ("#22c55e", "green", "Green"),
                        ("#38bdf8", "sky", "Sky"),
                        ("#f97316", "orange", "Orange"),
                        ("#f43f5e", "rose", "Rose"),
                        ("#a3a3a3", "silver", "Silver"),
                    ] {
                        let sw = ui.create_row();
                        let h_s = hex.to_string();
                        let uid_c = me.id.clone();
                        ui.add_class(sw, "stv::swatch");
                        ui.set_variant(sw, var_name, true);
                        ui.set_variant(sw, "selected", cur_accent.eq_ignore_ascii_case(hex));
                        ui.set_on_press(sw, move || {
                            accent_sig.set(h_s.clone());
                            let ac = h_s.clone();
                            let uid = uid_c.clone();
                            forma_core::spawn_bg(move || {
                                let res = crate::stack::save_profile_card_merged(&uid, move |obj| {
                                    obj.insert("accent".into(), serde_json::Value::String(ac));
                                });
                                forma_core::post_ui_task(move || match res {
                                    Ok(_) => {
                                        crate::shell_data::clear_profile_card_cache();
                                        crate::tawks_runtime::toast_success(&format!("Accent set to {lbl}"));
                                    }
                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                });
                            });
                        });
                        ui.append_child(sw_row, sw);
                    }
                    ui.append_child(acc_card, acc_h);
                    ui.append_child(acc_card, acc_sub);
                    ui.append_child(acc_card, sw_row);
                    ui.append_child(right_col, acc_card);

                    // Active Layers panel (`LookLayers` under preview!)
                    if !cur_backdrops.is_empty() || !cur_frames.is_empty() {
                        let lcard = ui.create_col();
                        let lh = ui.create_text(format!(
                            "Active layers ({})",
                            cur_backdrops.len() + cur_frames.len()
                        ));
                        let lsub = ui.create_text("Click a layer to remove it from your card.");
                        let lrow = ui.create_row();
                        ui.add_class(lcard, "stv::cust_card");
                        ui.add_class(lh, "stv::item_name");
                        ui.add_class(lsub, "stv::item_cat");
                        ui.add_class(lrow, "stv::dept_row");
                        for bid in &cur_backdrops {
                            let chip = ui.create_button(format!("{} ×", pretty_item_title(bid)));
                            let bid_c = bid.clone();
                            let uid_c = me.id.clone();
                            ui.add_class(chip, "stv::layer_chip");
                            ui.set_on_press(chip, move || {
                                let rm = bid_c.clone();
                                backdrop_ids_sig.update(|list| list.retain(|x| x != &rm));
                                let uid = uid_c.clone();
                                let lid = bid_c.clone();
                                forma_core::spawn_bg(move || {
                                    let _ = toggle_profile_card_layer(&uid, "backdrop", &lid, 85);
                                    forma_core::post_ui_task(|| {
                                        crate::shell_data::clear_profile_card_cache();
                                    });
                                });
                            });
                            ui.append_child(lrow, chip);
                        }
                        for fid in &cur_frames {
                            let chip = ui.create_button(format!("Frame: {} ×", pretty_item_title(fid)));
                            let fid_c = fid.clone();
                            let uid_c = me.id.clone();
                            ui.add_class(chip, "stv::layer_chip");
                            ui.set_on_press(chip, move || {
                                let rm = fid_c.clone();
                                frame_ids_sig.update(|list| list.retain(|x| x != &rm));
                                let uid = uid_c.clone();
                                let lid = fid_c.clone();
                                forma_core::spawn_bg(move || {
                                    let _ = toggle_profile_card_layer(&uid, "frame", &lid, 70);
                                    forma_core::post_ui_task(|| {
                                        crate::shell_data::clear_profile_card_cache();
                                    });
                                });
                            });
                            ui.append_child(lrow, chip);
                        }
                        ui.append_child(lcard, lh);
                        ui.append_child(lcard, lsub);
                        ui.append_child(lcard, lrow);
                        ui.append_child(right_col, lcard);
                    }
                });

                // ── LEFT COLUMN: Exact Web `PartRow` + Visual `LookTileGrid` Sections ──
                let part_row = el_row();
                let hint_txt = el_text("Click a tile to apply it to your player card.");
                with_ui(|ui| {
                    ui.add_class(part_row, "stv::part_row");
                    ui.add_class(hint_txt, "stv::item_cat");
                    for &(pid, plbl) in &[
                        ("look", "Look"),
                        ("name", "Name"),
                        ("character", "Character on the card"),
                        ("medals", "Medals"),
                        ("moments", "Moments"),
                        ("widgets", "Widgets"),
                    ] {
                        let b = ui.create_button(plbl);
                        let p_s = pid.to_string();
                        ui.add_class(b, "stv::part_btn");
                        ui.set_variant(b, "active", cur_card_part == pid);
                        ui.set_on_press(b, move || card_part_sig.set(p_s.clone()));
                        ui.append_child(part_row, b);
                    }
                    ui.append_child(left_col, part_row);
                    if cur_card_part != "widgets" {
                        ui.append_child(left_col, hint_txt);
                    }
                });

                let owned_backdrops: Vec<String> = owned_effs
                    .iter()
                    .filter(|id| classify_effect_bucket(id) == EffectBucket::CardBackdrop)
                    .cloned()
                    .collect();
                let owned_frames: Vec<String> = owned_effs
                    .iter()
                    .filter(|id| classify_effect_bucket(id) == EffectBucket::CardFrame)
                    .cloned()
                    .collect();
                let owned_card_effs: Vec<String> = owned_effs
                    .iter()
                    .filter(|id| classify_effect_bucket(id) == EffectBucket::CardEffect)
                    .cloned()
                    .collect();
                let owned_celebs: Vec<String> = owned_effs
                    .iter()
                    .filter(|id| classify_effect_bucket(id) == EffectBucket::Celebration)
                    .cloned()
                    .collect();

                if cur_card_part == "look" {
                    // Backgrounds section (`Base` + all owned scenic Backdrops as 3-col visual tiles!)
                    let bd_sec = el_col();
                    let bd_h = el_text("Backgrounds");
                    let bd_desc = el_text(format!("{} items", 3 + owned_backdrops.len()));
                    let bd_grid = el_row();
                    with_ui(|ui| {
                        ui.add_class(bd_sec, "stv::cust_card");
                        ui.add_class(bd_h, "stv::item_name");
                        ui.add_class(bd_desc, "stv::item_cat");
                        ui.add_class(bd_grid, "stv::tile_grid");
                        ui.append_child(bd_sec, bd_h);
                        ui.append_child(bd_sec, bd_desc);
                        ui.append_child(bd_sec, bd_grid);
                        ui.append_child(left_col, bd_sec);
                    });
                    for &(bk, bl) in &[("wash", "Wash"), ("gradient", "Gradient"), ("banner", "Banner")] {
                        let selected = cur_base == bk;
                        let rgba = crate::card_render::render_look_thumbnail_rgba(
                            &format!("base-{bk}"),
                            &cur_accent,
                            bk,
                            false,
                            264,
                            148,
                        );
                        let bk_s = bk.to_string();
                        let uid_c = me.id.clone();
                        append_visual_look_tile(
                            bd_grid,
                            format!("cust-tile-base-{bk}-{cur_accent}"),
                            rgba,
                            264,
                            148,
                            "Base",
                            bl.to_string(),
                            if selected { "Equipped" } else { "Free" },
                            selected,
                            move || {
                                base_sig.set(bk_s.clone());
                                let bs = bk_s.clone();
                                let uid = uid_c.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::save_profile_card_merged(&uid, move |obj| {
                                        obj.insert("base".into(), serde_json::Value::String(bs));
                                    });
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            crate::tawks_runtime::toast_success(&format!("Base set to {bl}"));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            },
                        );
                    }
                    for bid in &owned_backdrops {
                        let is_on = cur_backdrops.iter().any(|x| x == bid);
                        let pretty = pretty_item_title(bid);
                        let rgba = crate::card_render::render_look_thumbnail_rgba(
                            bid,
                            &cur_accent,
                            &cur_base,
                            false,
                            264,
                            148,
                        );
                        let bid_c = bid.clone();
                        let uid_c = me.id.clone();
                        let title_c = pretty.clone();
                        append_visual_look_tile(
                            bd_grid,
                            format!("cust-tile-bd-{bid}-{cur_accent}"),
                            rgba,
                            264,
                            148,
                            "Backdrop",
                            pretty,
                            if is_on { "Equipped" } else { "Owned" },
                            is_on,
                            move || {
                                let id_toggle = bid_c.clone();
                                backdrop_ids_sig.update(|list| {
                                    if let Some(pos) = list.iter().position(|x| x == &id_toggle) {
                                        list.remove(pos);
                                    } else {
                                        list.push(id_toggle.clone());
                                    }
                                });
                                let uid = uid_c.clone();
                                let lid = bid_c.clone();
                                let nm = title_c.clone();
                                forma_core::spawn_bg(move || {
                                    let res = toggle_profile_card_layer(&uid, "backdrop", &lid, 85);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            crate::tawks_runtime::toast_success(&format!(
                                                "{} {nm}",
                                                if is_on { "Removed" } else { "Applied" }
                                            ));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            },
                        );
                    }

                    if !owned_frames.is_empty() {
                        let fr_sec = el_col();
                        let fr_h = el_text("Frames");
                        let fr_desc = el_text(format!("{} owned", owned_frames.len()));
                        let fr_grid = el_row();
                        with_ui(|ui| {
                            ui.add_class(fr_sec, "stv::cust_card");
                            ui.add_class(fr_h, "stv::item_name");
                            ui.add_class(fr_desc, "stv::item_cat");
                            ui.add_class(fr_grid, "stv::tile_grid");
                            ui.append_child(fr_sec, fr_h);
                            ui.append_child(fr_sec, fr_desc);
                            ui.append_child(fr_sec, fr_grid);
                            ui.append_child(left_col, fr_sec);
                        });
                        for fid in &owned_frames {
                            let is_on = cur_frames.iter().any(|x| x == fid);
                            let pretty = pretty_item_title(fid);
                            let rgba = crate::card_render::render_look_thumbnail_rgba(
                                fid,
                                &cur_accent,
                                "wash",
                                false,
                                264,
                                148,
                            );
                            let fid_c = fid.clone();
                            let uid_c = me.id.clone();
                            append_visual_look_tile(
                                fr_grid,
                                format!("cust-tile-fr-{fid}-{cur_accent}"),
                                rgba,
                                264,
                                148,
                                "Frame",
                                pretty,
                                if is_on { "Equipped" } else { "Owned" },
                                is_on,
                                move || {
                                    let id_t = fid_c.clone();
                                    frame_ids_sig.update(|list| {
                                        if let Some(p) = list.iter().position(|x| x == &id_t) {
                                            list.remove(p);
                                        } else {
                                            list.push(id_t.clone());
                                        }
                                    });
                                    let uid = uid_c.clone();
                                    let lid = fid_c.clone();
                                    forma_core::spawn_bg(move || {
                                        let _ = toggle_profile_card_layer(&uid, "frame", &lid, 70);
                                        forma_core::post_ui_task(|| {
                                            crate::shell_data::clear_profile_card_cache();
                                        });
                                    });
                                },
                            );
                        }
                    }
                } else if cur_card_part == "name" {
                    let id_card = el_col();
                    let id_h = el_text("Identity, Bio & Tagline");
                    let id_sub = el_text("Shown at the top of your player card and profile.");
                    let dn_wrap = el_row();
                    let dn_in = el_input();
                    let bio_wrap = el_row();
                    let bio_in = el_input();
                    let tag_wrap = el_row();
                    let tag_in = el_input();
                    let save_prof_btn = el_button("Save identity & tagline");
                    let me_id_prof = me.id.clone();
                    with_ui(|ui| {
                        ui.add_class(id_card, "stv::cust_card");
                        ui.add_class(id_h, "stv::item_name");
                        ui.add_class(id_sub, "stv::item_cat");
                        ui.add_class(dn_wrap, "stv::input_box");
                        ui.add_class(dn_in, "stv::search_in");
                        ui.add_class(bio_wrap, "stv::input_box");
                        ui.add_class(bio_in, "stv::search_in");
                        ui.add_class(tag_wrap, "stv::input_box");
                        ui.add_class(tag_in, "stv::search_in");
                        ui.bind_input(dn_in, disp_name_sig);
                        ui.bind_input(bio_in, bio_sig);
                        ui.bind_input(tag_in, tagline_sig);
                        ui.set_placeholder(dn_in, "Display name".into());
                        ui.set_placeholder(bio_in, "Short bio (max 190 chars)".into());
                        ui.set_placeholder(tag_in, "Card tagline (e.g. Late night puck drops)".into());
                        ui.add_class(save_prof_btn, "stv::cta_btn");
                        ui.set_on_press(save_prof_btn, move || {
                            let dn = disp_name_sig.try_get().unwrap_or_default();
                            let b = bio_sig.try_get().unwrap_or_default();
                            let tg = tagline_sig.try_get().unwrap_or_default();
                            let uid = me_id_prof.clone();
                            forma_core::spawn_bg(move || {
                                let r1 = crate::stack::update_profile(
                                    if dn.trim().is_empty() { None } else { Some(dn.trim()) },
                                    Some(b.trim()),
                                    None,
                                );
                                let tg_trim = tg.trim().to_string();
                                let r2 = crate::stack::save_profile_card_merged(&uid, move |obj| {
                                    obj.insert("tagline".into(), serde_json::Value::String(tg_trim));
                                });
                                forma_core::post_ui_task(move || match (r1, r2) {
                                    (Ok(_), Ok(_)) => {
                                        crate::shell_data::clear_profile_card_cache();
                                        reload_sig.update(|v| *v = v.wrapping_add(1));
                                        crate::tawks_runtime::toast_success("Identity & tagline saved");
                                    }
                                    (Err(e), _) | (_, Err(e)) => {
                                        crate::tawks_runtime::toast_error(&format!("Save failed: {e}"));
                                    }
                                });
                            });
                        });
                        ui.append_child(dn_wrap, dn_in);
                        ui.append_child(bio_wrap, bio_in);
                        ui.append_child(tag_wrap, tag_in);
                        ui.append_child(id_card, id_h);
                        ui.append_child(id_card, id_sub);
                        ui.append_child(id_card, dn_wrap);
                        ui.append_child(id_card, bio_wrap);
                        ui.append_child(id_card, tag_wrap);
                        ui.append_child(id_card, save_prof_btn);
                        ui.append_child(left_col, id_card);
                    });
                } else if cur_card_part == "character" {
                    let owned_stands: Vec<String> = owned_effs
                        .iter()
                        .filter(|id| classify_effect_bucket(id) == EffectBucket::CardStand)
                        .cloned()
                        .collect();
                    let owned_poses: Vec<String> = owned_effs
                        .iter()
                        .filter(|id| classify_effect_bucket(id) == EffectBucket::CardPose)
                        .cloned()
                        .collect();
                    let csec = el_col();
                    let ch = el_text("Stands & Poses");
                    let cdesc = el_text("Customize how your character stands on your player card.");
                    let crow = el_row();
                    let open_char = el_button("Edit character outfit");
                    with_ui(|ui| {
                        ui.add_class(csec, "stv::cust_card");
                        ui.add_class(ch, "stv::item_name");
                        ui.add_class(cdesc, "stv::item_cat");
                        ui.add_class(crow, "stv::dept_row");
                        ui.add_class(open_char, "stv::sec_btn");
                        ui.set_on_press(open_char, move || tab_sig.set("character".into()));
                        if owned_stands.is_empty() && owned_poses.is_empty() {
                            let empty = ui.create_text("No card stands or poses unlocked yet — browse the Store to collect them.");
                            ui.add_class(empty, "stv::item_cat");
                            ui.append_child(crow, empty);
                        } else {
                            for sid in &owned_stands {
                                let is_on = cur_stand == *sid;
                                let b = ui.create_button(format!("Stand: {}", pretty_item_title(sid)));
                                let sid_c = sid.clone();
                                let uid_c = me.id.clone();
                                ui.add_class(b, "stv::dept_tab");
                                ui.set_variant(b, "active", is_on);
                                ui.set_on_press(b, move || {
                                    let next = if is_on { String::new() } else { sid_c.clone() };
                                    stand_sig.set(next.clone());
                                    let uid = uid_c.clone();
                                    forma_core::spawn_bg(move || {
                                        let _ = set_profile_card_single(
                                            &uid,
                                            "stand",
                                            if next.is_empty() { None } else { Some(next.as_str()) },
                                        );
                                        forma_core::post_ui_task(|| crate::shell_data::clear_profile_card_cache());
                                    });
                                });
                                ui.append_child(crow, b);
                            }
                            for pid in &owned_poses {
                                let is_on = cur_pose == *pid;
                                let b = ui.create_button(format!("Pose: {}", pretty_item_title(pid)));
                                let pid_c = pid.clone();
                                let uid_c = me.id.clone();
                                ui.add_class(b, "stv::dept_tab");
                                ui.set_variant(b, "active", is_on);
                                ui.set_on_press(b, move || {
                                    let next = if is_on { String::new() } else { pid_c.clone() };
                                    pose_sig.set(next.clone());
                                    let uid = uid_c.clone();
                                    forma_core::spawn_bg(move || {
                                        let _ = set_profile_card_single(
                                            &uid,
                                            "pose",
                                            if next.is_empty() { None } else { Some(next.as_str()) },
                                        );
                                        forma_core::post_ui_task(|| crate::shell_data::clear_profile_card_cache());
                                    });
                                });
                                ui.append_child(crow, b);
                            }
                        }
                        ui.append_child(csec, ch);
                        ui.append_child(csec, cdesc);
                        ui.append_child(csec, crow);
                        ui.append_child(csec, open_char);
                        ui.append_child(left_col, csec);
                    });
                } else if cur_card_part == "medals" {
                    let msec = el_col();
                    let mh = el_text("4-Slot Medals Showcase");
                    let mdesc = el_text("Pin up to 4 favorite medals to highlight on your player card.");
                    let medals_btn = el_button("Open Medals Showcase");
                    with_ui(|ui| {
                        ui.add_class(msec, "stv::cust_card");
                        ui.add_class(mh, "stv::item_name");
                        ui.add_class(mdesc, "stv::item_cat");
                        ui.add_class(medals_btn, "stv::cta_btn");
                        ui.set_on_press(medals_btn, move || active_channel.set("Medals".into()));
                        ui.append_child(msec, mh);
                        ui.append_child(msec, mdesc);
                        ui.append_child(msec, medals_btn);
                        ui.append_child(left_col, msec);
                    });
                } else if cur_card_part == "moments" {
                    let eff_sec = el_col();
                    let eh = el_text("Card Effects & Win Celebrations");
                    let edesc = el_text(format!(
                        "{} card effect{} · {} celebration{} owned",
                        owned_card_effs.len(),
                        if owned_card_effs.len() == 1 { "" } else { "s" },
                        owned_celebs.len(),
                        if owned_celebs.len() == 1 { "" } else { "s" }
                    ));
                    let egrid = el_row();
                    with_ui(|ui| {
                        ui.add_class(eff_sec, "stv::cust_card");
                        ui.add_class(eh, "stv::item_name");
                        ui.add_class(edesc, "stv::item_cat");
                        ui.add_class(egrid, "stv::tile_grid");
                        ui.append_child(eff_sec, eh);
                        ui.append_child(eff_sec, edesc);
                        ui.append_child(eff_sec, egrid);
                        ui.append_child(left_col, eff_sec);
                    });
                    // "None" card effect tile
                    let none_rgba = crate::card_render::render_look_thumbnail_rgba("", "#27272a", "wash", false, 264, 148);
                    append_visual_look_tile(
                        egrid,
                        "cust-tile-eff-none".into(),
                        none_rgba,
                        264,
                        148,
                        "Card effect",
                        "None".into(),
                        if worn_card.is_empty() { "Equipped" } else { "Free" },
                        worn_card.is_empty(),
                        move || {
                            forma_core::spawn_bg(move || {
                                let res = crate::stack::wear_effect_kind("card", None);
                                forma_core::post_ui_task(move || match res {
                                    Ok(_) => {
                                        crate::shell_data::clear_profile_card_cache();
                                        reload_sig.update(|v| *v = v.wrapping_add(1));
                                        crate::tawks_runtime::toast_success("Cleared card effect");
                                    }
                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                });
                            });
                        },
                    );
                    for eid in &owned_card_effs {
                        let is_on = worn_card == *eid;
                        let pretty = pretty_item_title(eid);
                        let rgba = crate::card_render::render_look_thumbnail_rgba(eid, &cur_accent, "wash", true, 264, 148);
                        let eid_c = eid.clone();
                        let title_c = pretty.clone();
                        append_visual_look_tile(
                            egrid,
                            format!("cust-tile-eff-{eid}-{cur_accent}"),
                            rgba,
                            264,
                            148,
                            "Card effect",
                            pretty,
                            if is_on { "Equipped" } else { "Owned" },
                            is_on,
                            move || {
                                let e_id = eid_c.clone();
                                let nm = title_c.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::wear_effect_kind("card", Some(&e_id));
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!("Equipped {nm}"));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            },
                        );
                    }
                    for cid in &owned_celebs {
                        let is_on = worn_celebration == *cid;
                        let pretty = pretty_item_title(cid);
                        let rgba = render_store_item_preview_at(&pretty, "tawks-effect", 264, 148, 0.4);
                        let cid_c = cid.clone();
                        append_visual_look_tile(
                            egrid,
                            format!("cust-tile-celeb-{cid}"),
                            rgba,
                            264,
                            148,
                            "Celebration",
                            pretty,
                            if is_on { "Equipped" } else { "Owned" },
                            is_on,
                            move || {
                                let next = if is_on { None } else { Some(cid_c.clone()) };
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::wear_effect_kind("celebration", next.as_deref());
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success("Updated win celebration");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            },
                        );
                    }
                } else {
                    // Widgets section (`card-studio.svelte:1156`)
                    let w_sec = el_col();
                    let wh = el_text("Widgets");
                    let wdesc = el_text("Up to 4 info tiles on your card. Each shows only when there is something in it.");
                    let wgrid = el_row();
                    with_ui(|ui| {
                        ui.add_class(w_sec, "stv::cust_card");
                        ui.add_class(wh, "stv::item_name");
                        ui.add_class(wdesc, "stv::item_cat");
                        ui.add_class(wgrid, "stv::tile_grid");
                        ui.append_child(w_sec, wh);
                        ui.append_child(w_sec, wdesc);
                        ui.append_child(w_sec, wgrid);
                        ui.append_child(left_col, w_sec);
                    });
                    for &(wid, wlbl, wkind) in &[
                        ("playing", "Now playing", "Live game status"),
                        ("milestone", "Top medal", "Featured trophy"),
                        ("rank", "Tawks rank", "XP & tier"),
                        ("streak", "Daily streak", "Daily arcade"),
                        ("team", "PuckLab club", "Club jersey"),
                    ] {
                        let is_on = cur_widgets.iter().any(|x| x == wid);
                        let rgba = crate::card_render::render_look_thumbnail_rgba(
                            if is_on { "mesh-glow" } else { "" },
                            if is_on { &cur_accent } else { "#3f3f46" },
                            "wash",
                            false,
                            264,
                            148,
                        );
                        let wid_s = wid.to_string();
                        let uid_c = me.id.clone();
                        append_visual_look_tile(
                            wgrid,
                            format!("cust-tile-wid-{wid}-{is_on}-{cur_accent}"),
                            rgba,
                            264,
                            148,
                            wkind,
                            wlbl.to_string(),
                            if is_on { "On" } else { "Off" },
                            is_on,
                            move || {
                                let mut next = widgets_sig.try_get().unwrap_or_default();
                                if let Some(p) = next.iter().position(|x| x == &wid_s) {
                                    next.remove(p);
                                } else if next.len() < 4 {
                                    next.push(wid_s.clone());
                                } else {
                                    crate::tawks_runtime::toast_info("Up to 4 widgets can be shown on your card");
                                    return;
                                }
                                widgets_sig.set(next.clone());
                                let uid = uid_c.clone();
                                forma_core::spawn_bg(move || {
                                    let arr: Vec<serde_json::Value> =
                                        next.into_iter().map(serde_json::Value::String).collect();
                                    let res = crate::stack::save_profile_card_merged(&uid, move |obj| {
                                        obj.insert("widgets".into(), serde_json::Value::Array(arr));
                                    });
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            crate::tawks_runtime::toast_success("Card widgets updated");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            },
                        );
                    }
                }
            } else if cur == "character" {
                let cur_costume = ward_val.as_ref().and_then(|v| v.get("costume"));
                let cur_color = cur_costume
                    .and_then(|c| c.get("color").and_then(|v| v.as_str()))
                    .unwrap_or("clover")
                    .to_string();
                let mut worn_ward = std::collections::HashSet::<String>::new();
                if let Some(cobj) = cur_costume.and_then(|c| c.as_object()) {
                    for k in ["hat", "head", "shirt", "pants", "shoes", "gloves", "bag", "model_id", "reaction"] {
                        if let Some(s) = cobj.get(k).and_then(|v| v.as_str()) {
                            worn_ward.insert(s.to_string());
                        }
                    }
                    if let Some(ex) = cobj.get("extras").and_then(|v| v.as_array()) {
                        for x in ex {
                            if let Some(s) = x.as_str() {
                                worn_ward.insert(s.to_string());
                            }
                        }
                    }
                }
                // ── RIGHT COLUMN: Live Animated 3D Character Stage (`character-tab.svelte`) ──
                let prev_card = el_col();
                let stage = el_col();
                let prev_body = el_col();
                let p_title = el_text(format!("{} · {}", me.display_name, pretty_item_title(&cur_color)));
                let worn_summary = {
                    let mut pieces: Vec<String> = Vec::new();
                    if !live_char.shirt.is_empty() { pieces.push(pretty_item_title(&live_char.shirt)); }
                    if !live_char.hat.is_empty() { pieces.push(pretty_item_title(&live_char.hat)); }
                    if !live_char.head.is_empty() { pieces.push(pretty_item_title(&live_char.head)); }
                    if !live_char.bag.is_empty() { pieces.push(pretty_item_title(&live_char.bag)); }
                    if pieces.is_empty() {
                        "Default outfit · Click any piece on the left to wear it".to_string()
                    } else {
                        pieces.join(" · ")
                    }
                };
                let p_sub = el_text(worn_summary);

                crate::card_render::mount_animated_character_stage(
                    stage,
                    format!("studio-{}", me.id),
                    me.display_name.clone(),
                    false,
                    live_look.clone(),
                    live_char.clone(),
                );
                let stage_sep = el_col();
                with_ui(|ui| {
                    ui.add_class(prev_card, "stv::preview_card");
                    ui.add_class(stage, "stv::preview_char_stage");
                    ui.add_class(stage_sep, "stv::thumb_sep");
                    ui.add_class(prev_body, "stv::preview_body");
                    ui.add_class(p_title, "stv::item_name");
                    ui.add_class(p_sub, "stv::item_cat");
                    ui.append_child(prev_body, p_title);
                    ui.append_child(prev_body, p_sub);
                    ui.append_child(prev_card, stage);
                    ui.append_child(prev_card, stage_sep);
                    ui.append_child(prev_card, prev_body);
                    ui.append_child(right_col, prev_card);
                });

                {
                    // Appearance: exact 9 `ROSTER_COLORS` swatches (`roster.json`) + `Head` choices (`avatar-shop.svelte`)
                    let color_card = el_col();
                    let color_h = el_text("Appearance");
                    let color_sub = el_text(format!("Skin colour · {}", pretty_item_title(&cur_color)));
                    let sw_row = el_row();
                    let head_sub = el_text("Head");
                    let head_row = el_row();
                    let cur_head = live_char.head.clone();
                    with_ui(|ui| {
                        ui.add_class(color_card, "stv::cust_card");
                        ui.add_class(color_h, "stv::item_name");
                        ui.add_class(color_sub, "stv::item_cat");
                        ui.add_class(sw_row, "stv::swatch_row");
                        ui.add_class(head_sub, "stv::item_cat");
                        ui.add_class(head_row, "stv::part_row");
                        for &(cid, lbl) in &[
                            ("sunny", "Yellow"),
                            ("clover", "Green"),
                            ("blip", "Blue"),
                            ("rosie", "Pink"),
                            ("bruno", "Brown"),
                            ("vex", "Purple"),
                            ("frost", "White"),
                            ("bolt", "Red"),
                            ("onyx", "Black"),
                        ] {
                            let sw = ui.create_row();
                            let c_id = cid.to_string();
                            ui.add_class(sw, "stv::swatch");
                            ui.set_variant(sw, cid, true);
                            ui.set_variant(sw, "selected", cur_color.eq_ignore_ascii_case(cid));
                            ui.set_on_press(sw, move || {
                                let col_val = c_id.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::apply_party_color(&col_val);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!("Skin colour set to {lbl}"));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                            ui.append_child(sw_row, sw);
                        }
                        for &(hid, hlbl) in &[
                            ("", "Round"),
                            ("head-pumpkin", "Pumpkin"),
                            ("head-turkey", "Turkey"),
                            ("head-gingerbread", "Gingerbread"),
                            ("head-snowman", "Snowman"),
                            ("head-penguin", "Penguin"),
                        ] {
                            let hb = ui.create_button(hlbl);
                            let active = (hid.is_empty() && cur_head.is_empty())
                                || (!hid.is_empty() && cur_head.eq_ignore_ascii_case(hid));
                            ui.add_class(hb, "stv::part_btn");
                            ui.set_variant(hb, "active", active);
                            let hid_s = if hid.is_empty() {
                                cur_head.clone()
                            } else {
                                hid.to_string()
                            };
                            ui.set_on_press(hb, move || {
                                if hid_s.is_empty() {
                                    return;
                                }
                                let target = hid_s.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::apply_party_costume(&target);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!("Head set to {hlbl}"));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                            ui.append_child(head_row, hb);
                        }
                        ui.append_child(color_card, color_h);
                        ui.append_child(color_card, color_sub);
                        ui.append_child(color_card, sw_row);
                        ui.append_child(color_card, head_sub);
                        ui.append_child(color_card, head_row);
                        ui.append_child(left_col, color_card);
                    });

                    // Owned Wardrobe visual 3D `StoreTile` Grid
                    let owned_ward: Vec<String> = ward_val
                        .as_ref()
                        .and_then(|v| {
                            v.get("owned")
                                .or_else(|| v.get("items"))
                                .and_then(|a| a.as_array())
                        })
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| {
                                    x.as_str()
                                        .or_else(|| x.get("id").and_then(|s| s.as_str()))
                                        .map(str::to_string)
                                })
                                .filter(|s| !s.starts_with("pet-"))
                                .collect()
                        })
                        .unwrap_or_default();
                    let ward_card = el_col();
                    let wh = el_text("Wardrobe & Reactions");
                    let wdesc = el_text(format!("{} owned", owned_ward.len()));
                    let wgrid = el_row();
                    with_ui(|ui| {
                        ui.add_class(ward_card, "stv::cust_card");
                        ui.add_class(wh, "stv::item_name");
                        ui.add_class(wdesc, "stv::item_cat");
                        ui.add_class(wgrid, "stv::tile_grid");
                        ui.append_child(ward_card, wh);
                        ui.append_child(ward_card, wdesc);
                        if owned_ward.is_empty() {
                            let empty = ui.create_text("No unlocked wardrobe pieces yet — browse Store for outfits, hats & reactions.");
                            ui.add_class(empty, "stv::item_cat");
                            ui.append_child(ward_card, empty);
                        } else {
                            ui.append_child(ward_card, wgrid);
                        }
                        ui.append_child(left_col, ward_card);
                    });
                    for item_id in owned_ward.iter().take(32) {
                        let is_worn = worn_ward.contains(item_id);
                        let pretty = pretty_item_title(item_id);
                        let ptype = if item_id.starts_with("reaction-") {
                            "tawkathon-reaction"
                        } else {
                            "tawkathon-cosmetic"
                        };
                        let kind_lbl = if item_id.starts_with("reaction-") {
                            "Reaction"
                        } else {
                            "Outfit"
                        };
                        let rgba = render_store_item_preview_for(item_id, &pretty, ptype, 264, 148, 0.35);
                        let id_c = item_id.clone();
                        let title_c = pretty.clone();
                        append_visual_look_tile(
                            wgrid,
                            format!("cust-tile-ward-{item_id}"),
                            rgba,
                            264,
                            148,
                            kind_lbl,
                            pretty,
                            if is_worn { "Equipped" } else { "Owned" },
                            is_worn,
                            move || {
                                let iid = id_c.clone();
                                let title = title_c.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::apply_party_costume(&iid);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            crate::shell_data::clear_profile_card_cache();
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!(
                                                "{} {title}",
                                                if is_worn { "Unequipped" } else { "Equipped" }
                                            ));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            },
                        );
                    }
                }
            } else if cur == "chat" || cur == "lobby" {
                let want_chat = cur == "chat";

                // Resolve active preview cosmetic (either tried-on or currently equipped!)
                let tried_for_slot = |substr: &str| -> Option<(String, String, String)> {
                    cur_try_cos.as_ref().and_then(|(id, nm, sl, st, _)| {
                        if sl.to_ascii_lowercase().contains(substr) {
                            Some((id.clone(), nm.clone(), st.clone()))
                        } else {
                            None
                        }
                    })
                };

                // ── RIGHT COLUMN: Live Chat or Lobby Preview + Try-On & Buy-in-Place Bar ──
                if want_chat {
                    let eff_name = tried_for_slot("name_effect")
                        .map(|(_, nm, st)| (nm, st))
                        .unwrap_or_else(|| (equipped_name_eff.clone(), equipped_name_eff.clone()));
                    let eff_bubble = tried_for_slot("bubble")
                        .map(|(_, nm, st)| (nm, st))
                        .unwrap_or_else(|| (equipped_bubble.clone(), equipped_bubble.clone()));
                    let eff_title = tried_for_slot("title")
                        .map(|(_, nm, _)| nm)
                        .unwrap_or_else(|| equipped_title_text.clone());
                    let eff_typing = tried_for_slot("typing").map(|(_, nm, _)| nm);

                    let bubble_var: &'static str = {
                        let b = format!("{} {}", eff_bubble.0, eff_bubble.1).to_ascii_lowercase();
                        if b.contains("paper") { "paper" }
                        else if b.contains("comic") { "comic" }
                        else if b.contains("terminal") { "terminal" }
                        else if b.contains("neon") { "neon" }
                        else if b.contains("chalk") { "chalk" }
                        else if !b.trim().is_empty() { "glass" }
                        else { "" }
                    };
                    let name_var: &'static str = {
                        let n = format!("{} {}", eff_name.0, eff_name.1).to_ascii_lowercase();
                        if n.contains("shimmer") { "shimmer" }
                        else if n.contains("glow") { "glow" }
                        else if n.contains("sweep") || n.contains("gradient") { "sweep" }
                        else if n.contains("flicker") { "flicker" }
                        else if n.contains("engraved") { "engraved" }
                        else if n.contains("frost") { "frost" }
                        else if !n.trim().is_empty() {
                            match crate::shell_data::classify_cosmetic_color_key(&n).as_str() {
                                "gold" => "gold",
                                "rose" => "rose",
                                "cyan" => "cyan",
                                "purple" => "purple",
                                "emerald" => "emerald",
                                _ => "",
                            }
                        } else {
                            ""
                        }
                    };

                    let prev_card = el_col();
                    let prev_body = el_col();
                    let mock_row = el_row();
                    let av_img = el_image(me.avatar_url.clone());
                    let msg_col = el_col();
                    let head_row = el_row();
                    let author_txt = el_text(me.display_name.clone());
                    let title_opt = if !eff_title.is_empty() {
                        Some(el_text(eff_title.clone()))
                    } else {
                        None
                    };
                    let time_txt = el_text("just now");
                    let body_txt = el_text("Good game, everyone! Ready for the next round?");
                    let typing_opt = eff_typing.map(|t| el_text(format!("••• {} is typing ({t})", me.display_name)));
                    let status_txt = el_text(format!(
                        "Name: {} · Bubble: {} · Title: {}",
                        if eff_name.0.is_empty() { "Default" } else { &eff_name.0 },
                        if eff_bubble.0.is_empty() { "None" } else { &eff_bubble.0 },
                        if eff_title.is_empty() { "None" } else { &eff_title }
                    ));
                    with_ui(|ui| {
                        ui.add_class(prev_card, "stv::preview_card");
                        ui.add_class(prev_body, "stv::preview_body");
                        ui.add_class(mock_row, "stv::chat_mock_row");
                        if !bubble_var.is_empty() {
                            ui.set_variant(mock_row, bubble_var, true);
                        }
                        ui.add_class(av_img, "stv::preview_avatar");
                        ui.add_class(msg_col, "stv::msg_preview_col");
                        ui.add_class(head_row, "stv::hdr_row");
                        ui.add_class(author_txt, "stv::preview_name");
                        if !name_var.is_empty() {
                            ui.set_variant(author_txt, name_var, true);
                        }
                        ui.add_class(time_txt, "stv::preview_tagline");
                        ui.add_class(body_txt, "stv::preview_bio");
                        ui.add_class(status_txt, "stv::item_cat");
                        ui.append_child(head_row, author_txt);
                        if let Some(tn) = title_opt {
                            ui.add_class(tn, "stv::title_plate");
                            ui.append_child(head_row, tn);
                        }
                        ui.append_child(head_row, time_txt);
                        ui.append_child(msg_col, head_row);
                        ui.append_child(msg_col, body_txt);
                        if let Some(ty) = typing_opt {
                            ui.add_class(ty, "stv::preview_tagline");
                            ui.append_child(msg_col, ty);
                        }
                        ui.append_child(mock_row, av_img);
                        ui.append_child(mock_row, msg_col);
                        ui.append_child(prev_body, mock_row);
                        ui.append_child(prev_body, status_txt);
                        ui.append_child(prev_card, prev_body);
                        ui.append_child(right_col, prev_card);
                    });
                } else {
                    let eff_ring = tried_for_slot("ring")
                        .or_else(|| tried_for_slot("lobby"))
                        .map(|(_, nm, _)| nm)
                        .unwrap_or_else(|| equipped_ring.clone());
                    let eff_sound = tried_for_slot("sound")
                        .map(|(_, nm, _)| nm)
                        .unwrap_or_else(|| equipped_sound.clone());
                    let prev_card = el_col();
                    let prev_body = el_col();
                    let tile = el_col();
                    let ring = el_col();
                    let av_img = el_image(me.avatar_url.clone());
                    let name_row = el_row();
                    let nm_txt = el_text(format!("{} (you)", me.display_name));
                    let title_opt = if !equipped_title_text.is_empty() {
                        Some(el_text(equipped_title_text.clone()))
                    } else {
                        None
                    };
                    let status_txt = el_text(format!(
                        "Voice ring: {} · Sound kit: {}",
                        if eff_ring.is_empty() { "Default" } else { &eff_ring },
                        if eff_sound.is_empty() { "Default" } else { &eff_sound }
                    ));
                    let ring_raw = if !eff_ring.is_empty() {
                        crate::shell_data::classify_cosmetic_color_key(&eff_ring)
                    } else {
                        crate::shell_data::cosmetic_lobby_ring_color(&me.id)
                    };
                    let ring_key: &'static str = match ring_raw.as_str() {
                        "gold" => "gold",
                        "rose" => "rose",
                        "cyan" => "cyan",
                        "purple" => "purple",
                        "emerald" => "emerald",
                        _ => "",
                    };
                    with_ui(|ui| {
                        ui.add_class(prev_card, "stv::preview_card");
                        ui.add_class(prev_body, "stv::preview_body");
                        ui.add_class(tile, "stv::lobby_mock_tile");
                        ui.add_class(ring, "stv::lobby_mock_ring");
                        if !ring_key.is_empty() {
                            ui.set_variant(tile, ring_key, true);
                            ui.set_variant(ring, ring_key, true);
                        }
                        ui.add_class(av_img, "stv::lobby_mock_av");
                        ui.add_class(name_row, "stv::hdr_row");
                        ui.add_class(nm_txt, "stv::item_name");
                        ui.add_class(status_txt, "stv::item_cat");
                        ui.append_child(ring, av_img);
                        ui.append_child(name_row, nm_txt);
                        if let Some(tn) = title_opt {
                            ui.add_class(tn, "stv::title_plate");
                            ui.append_child(name_row, tn);
                        }
                        ui.append_child(tile, ring);
                        ui.append_child(tile, name_row);
                        ui.append_child(prev_body, tile);
                        ui.append_child(prev_body, status_txt);
                        ui.append_child(prev_card, prev_body);
                        ui.append_child(right_col, prev_card);
                    });
                }

                // Try-On & Buy-in-Place card right under preview (`loadout-section.svelte:69-82`)!
                if let Some((try_id, try_nm, try_sl, _, try_price)) = cur_try_cos.clone() {
                    let is_relevant = if want_chat {
                        try_sl.contains("chat") || try_sl.contains("title") || try_sl.contains("name") || try_sl.contains("bubble")
                    } else {
                        try_sl.contains("lobby") || try_sl.contains("sound") || try_sl.contains("ring") || try_sl.contains("voice")
                    };
                    if is_relevant && !owned_cos.contains(&try_id) {
                        let tcard = el_col();
                        let th = el_text(format!("Trying on {try_nm}"));
                        let td = el_text("Only you see this preview until you unlock it.");
                        let trow = el_row();
                        let buy_lbl = if try_price > 0 {
                            format!("Get for {try_price} tickets")
                        } else {
                            "View in Store".to_string()
                        };
                        let buy_btn = el_button(buy_lbl);
                        let stop_btn = el_button("Stop");
                        with_ui(|ui| {
                            ui.add_class(tcard, "stv::cust_card");
                            ui.add_class(th, "stv::item_name");
                            ui.add_class(td, "stv::item_cat");
                            ui.add_class(trow, "stv::hdr_actions");
                            ui.add_class(buy_btn, "stv::cta_btn");
                            ui.add_class(stop_btn, "stv::sec_btn");
                            ui.set_on_press(stop_btn, move || try_cosmetic_sig.set(None));
                            ui.set_on_press(buy_btn, move || {
                                if try_price <= 0 {
                                    active_channel.set("Store".into());
                                    return;
                                }
                                let pid = format!("cos-{try_id}");
                                let id_eq = try_id.clone();
                                let sl_eq = try_sl.clone();
                                let nm_eq = try_nm.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::mutate_store_purchase_checked(&pid, Some(try_price));
                                    if res.is_ok() {
                                        let _ = crate::stack::equip_cosmetic(&sl_eq, Some(&id_eq));
                                    }
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            try_cosmetic_sig.set(None);
                                            crate::shell_data::clear_cosmetics_loadout_cache();
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!("Unlocked & equipped {nm_eq}!"));
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&format!("Purchase failed: {e}")),
                                    });
                                });
                            });
                            ui.append_child(trow, buy_btn);
                            ui.append_child(trow, stop_btn);
                            ui.append_child(tcard, th);
                            ui.append_child(tcard, td);
                            ui.append_child(tcard, trow);
                            ui.append_child(right_col, tcard);
                        });
                    }
                }

                // ── LEFT COLUMN: Sub-tab `PartRow` + Visual Cosmetic Tile Grid ──
                let sub_row = el_row();
                let hint_txt = el_text("Click an owned item to equip it, or any store item to try it on live.");
                with_ui(|ui| {
                    ui.add_class(sub_row, "stv::part_row");
                    ui.add_class(hint_txt, "stv::item_cat");
                    if want_chat {
                        for &(pid, plbl) in &[
                            ("all", "All"),
                            ("name", "Name effects"),
                            ("bubble", "Bubbles"),
                            ("typing", "Typing"),
                            ("entrance", "Entrances"),
                            ("burst", "Bursts"),
                            ("mention", "Mentions"),
                            ("title", "Titles"),
                        ] {
                            let b = ui.create_button(plbl);
                            let p_s = pid.to_string();
                            ui.add_class(b, "stv::part_btn");
                            ui.set_variant(b, "active", cur_chat_part == pid);
                            ui.set_on_press(b, move || chat_part_sig.set(p_s.clone()));
                            ui.append_child(sub_row, b);
                        }
                    } else {
                        for &(pid, plbl) in &[
                            ("presence", "Presence & Rings"),
                            ("sounds", "Sound Kits"),
                            ("intro", "Entrance Intro"),
                        ] {
                            let b = ui.create_button(plbl);
                            let p_s = pid.to_string();
                            ui.add_class(b, "stv::part_btn");
                            ui.set_variant(b, "active", cur_lobby_part == pid);
                            ui.set_on_press(b, move || lobby_part_sig.set(p_s.clone()));
                            ui.append_child(sub_row, b);
                        }
                    }
                    ui.append_child(left_col, sub_row);
                    ui.append_child(left_col, hint_txt);
                });

                let show_intro_only = !want_chat && cur_lobby_part == "intro";
                if !show_intro_only {
                    let mut matching: Vec<&serde_json::Value> = cat_items
                        .iter()
                        .filter(|it| {
                            let slot = it.get("slot").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
                            if want_chat {
                                let in_chat = slot.starts_with("chat.")
                                    || slot.starts_with("titles.")
                                    || slot.contains("chat")
                                    || slot.contains("name")
                                    || slot.contains("title")
                                    || slot.contains("plate")
                                    || slot.contains("status")
                                    || slot.contains("bubble");
                                if !in_chat {
                                    return false;
                                }
                                match cur_chat_part.as_str() {
                                    "name" => slot.contains("name"),
                                    "bubble" => slot.contains("bubble"),
                                    "typing" => slot.contains("typing"),
                                    "entrance" => slot.contains("entrance"),
                                    "burst" => slot.contains("burst") || slot.contains("reaction"),
                                    "mention" => slot.contains("mention"),
                                    "title" => slot.contains("title") || slot.contains("plate") || slot.contains("status"),
                                    _ => true,
                                }
                            } else {
                                match cur_lobby_part.as_str() {
                                    "sounds" => slot.starts_with("sound.") || slot.contains("sound"),
                                    _ => slot.starts_with("lobby.") || slot.contains("lobby") || slot.contains("voice") || slot.contains("ring"),
                                }
                            }
                        })
                        .collect();
                    matching.sort_by_key(|it| {
                        let id = it.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        if owned_cos.contains(id) { 0u8 } else { 1u8 }
                    });

                    let list_card = el_col();
                    let owned_cnt = matching
                        .iter()
                        .filter(|it| {
                            let id = it.get("id").and_then(|v| v.as_str()).unwrap_or("");
                            owned_cos.contains(id)
                        })
                        .count();
                    let list_h = el_text(if want_chat {
                        match cur_chat_part.as_str() {
                            "name" => "Name Effects",
                            "bubble" => "Chat Bubbles",
                            "typing" => "Typing Indicators",
                            "entrance" => "Message Entrances",
                            "burst" => "Reaction Bursts",
                            "mention" => "Mention Pills",
                            "title" => "Titles & Status",
                            _ => "Chat Flair & Title Plates",
                        }
                    } else if cur_lobby_part == "sounds" {
                        "Sound Kits"
                    } else {
                        "Lobby Presence & Voice Rings"
                    });
                    let list_sub = el_text(format!("{owned_cnt} owned · {} items", matching.len()));
                    let grid = el_row();
                    with_ui(|ui| {
                        ui.add_class(list_card, "stv::cust_card");
                        ui.add_class(list_h, "stv::item_name");
                        ui.add_class(list_sub, "stv::item_cat");
                        ui.add_class(grid, "stv::tile_grid");
                        ui.append_child(list_card, list_h);
                        ui.append_child(list_card, list_sub);
                        if matching.is_empty() {
                            let d = ui.create_text("No items in this category yet — check Store or switch tabs.");
                            ui.add_class(d, "stv::item_cat");
                            ui.append_child(list_card, d);
                        } else {
                            ui.append_child(list_card, grid);
                        }
                        ui.append_child(left_col, list_card);
                    });
                    for it in matching.iter().take(48) {
                        let id = it.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let name = it.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                        let slot = it.get("slot").and_then(|v| v.as_str()).unwrap_or("chat.bubble").to_string();
                        let style_hint = it
                            .pointer("/config/style")
                            .or_else(|| it.pointer("/config/effect"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let price = it.get("price").and_then(|v| v.as_i64()).unwrap_or(0);
                        let is_owned = owned_cos.contains(&id);
                        let is_eq = equipped_by_slot.get(&slot).map(|s| s == &id).unwrap_or(false);
                        let is_tried = cur_try_cos.as_ref().is_some_and(|(tid, _, _, _, _)| tid == &id);
                        let slot_pretty = pretty_item_title(&slot.replace('.', " "));
                        let rgba = crate::card_render::render_cosmetic_tile_rgba(
                            &id,
                            &slot,
                            &name,
                            &style_hint,
                            264,
                            148,
                        );
                        let status_lbl = if is_eq {
                            "Equipped".to_string()
                        } else if is_tried {
                            "Trying".to_string()
                        } else if is_owned {
                            "Owned".to_string()
                        } else if price > 0 {
                            format!("{price} tix")
                        } else {
                            "Try on".to_string()
                        };
                        let id_c = id.clone();
                        let sl_c = slot.clone();
                        let nm_c = name.clone();
                        let st_c = style_hint.clone();
                        append_visual_look_tile(
                            grid,
                            format!("cust-tile-cos-v2-{id}"),
                            rgba,
                            264,
                            148,
                            &slot_pretty,
                            name,
                            &status_lbl,
                            is_eq || is_tried,
                            move || {
                                if !is_owned {
                                    if is_tried {
                                        try_cosmetic_sig.set(None);
                                    } else {
                                        try_cosmetic_sig.set(Some((
                                            id_c.clone(),
                                            nm_c.clone(),
                                            sl_c.clone(),
                                            st_c.clone(),
                                            price,
                                        )));
                                    }
                                    return;
                                }
                                let sl = sl_c.clone();
                                let item_arg = if is_eq { None } else { Some(id_c.clone()) };
                                let label_nm = nm_c.clone();
                                forma_core::spawn_bg(move || {
                                    let ok = crate::stack::equip_cosmetic(&sl, item_arg.as_deref()).is_some();
                                    forma_core::post_ui_task(move || {
                                        if ok {
                                            try_cosmetic_sig.set(None);
                                            crate::shell_data::clear_cosmetics_loadout_cache();
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success(&format!(
                                                "{} {label_nm}",
                                                if item_arg.is_none() { "Unequipped" } else { "Equipped" }
                                            ));
                                        } else {
                                            crate::tawks_runtime::toast_error("Could not update cosmetic");
                                        }
                                    });
                                });
                            },
                        );
                    }
                }

                if !want_chat && (cur_lobby_part == "intro" || cur_lobby_part == "presence") {
                    if let Some(iv) = intro_val {
                        let icard = el_col();
                        let ititle = el_text("Lobby Entrance Intro");
                        let owned_intro = iv.get("owned").and_then(|v| v.as_bool()).unwrap_or(false);
                        let idesc = el_text(if owned_intro {
                            "Your entrance intro is unlocked and plays automatically when joining voice lobbies."
                        } else {
                            "Unlock an entrance intro to play a custom sting when you enter a voice lobby."
                        });
                        let price = iv.get("price").and_then(|v| v.as_i64()).unwrap_or(10);
                        let ibtn = if owned_intro {
                            el_text("Unlocked ✓")
                        } else {
                            el_button(format!("Unlock Intro ({price} tickets)"))
                        };
                        with_ui(|ui| {
                            ui.add_class(icard, "stv::cust_card");
                            ui.add_class(ititle, "stv::item_name");
                            ui.add_class(idesc, "stv::item_cat");
                            ui.add_class(ibtn, if owned_intro { "stv::widget_chip" } else { "stv::cta_btn" });
                            if !owned_intro {
                                ui.set_on_press(ibtn, move || {
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::buy_lobby_intro(price);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(_) => {
                                                reload_sig.update(|v| *v = v.wrapping_add(1));
                                                crate::tawks_runtime::toast_success("Lobby intro unlocked!");
                                            }
                                            Err(e) => crate::tawks_runtime::toast_error(&e),
                                        });
                                    });
                                });
                            }
                            ui.append_child(icard, ititle);
                            ui.append_child(icard, idesc);
                            ui.append_child(icard, ibtn);
                            ui.append_child(left_col, icard);
                        });
                    }
                }
            } else {
                // ── PROFILE PAGE TAB (2-column) ──
                let pinned_n = ks_list
                    .iter()
                    .filter(|k| k.get("profile_slot").is_some_and(|v| !v.is_null()))
                    .count();
                let owned_profile_styles: Vec<String> = owned_effs
                    .iter()
                    .filter(|id| classify_effect_bucket(id) == EffectBucket::ProfilePage)
                    .cloned()
                    .collect();

                let prev_card = el_col();
                let banner_host = el_col();
                let prev_body = el_col();
                let id_row = el_row();
                let av_img = el_image(me.avatar_url.clone());
                let meta_col = el_col();
                let pt = el_text(format!("/u/{}", me.username));
                let ps = el_text(format!("{pinned_n} of 6 keepsakes pinned · {} themes unlocked", owned_profile_styles.len()));
                let open_btn = el_button("Open & Edit Profile Page");
                let my_uname = me.username.clone();

                let b_canvas = crate::card_render::mount_composited_banner(
                    banner_host,
                    format!("cust-prof-banner-{}-{}", cur_accent, cur_backdrops.join("_")),
                    cur_banner_url.clone(),
                    live_look.clone(),
                    false,
                    374,
                    124,
                    2,
                );
                with_ui(|ui| {
                    ui.add_class(prev_card, "stv::preview_card");
                    ui.add_class(b_canvas, "stv::preview_banner_canvas");
                    ui.add_class(prev_body, "stv::preview_body");
                    ui.add_class(id_row, "stv::preview_id_row");
                    ui.add_class(av_img, "stv::preview_avatar");
                    ui.add_class(pt, "stv::item_name");
                    ui.add_class(ps, "stv::item_cat");
                    ui.add_class(open_btn, "stv::cta_btn");
                    ui.set_on_press(open_btn, move || {
                        crate::set_profile_target_user(&my_uname);
                        active_channel.set("Profile".into());
                    });
                    ui.append_child(meta_col, pt);
                    ui.append_child(meta_col, ps);
                    ui.append_child(id_row, av_img);
                    ui.append_child(id_row, meta_col);
                    ui.append_child(prev_body, id_row);
                    ui.append_child(prev_body, open_btn);
                    ui.append_child(prev_card, banner_host);
                    ui.append_child(prev_card, prev_body);
                    ui.append_child(right_col, prev_card);
                });

                let theme_card = el_col();
                let th = el_text(format!("Owned Profile Themes & Layouts ({})", owned_profile_styles.len()));
                let ts = el_text("Unlocked profile page themes, fonts, section styles, and column layouts.");
                let trow = el_row();
                with_ui(|ui| {
                    ui.add_class(theme_card, "stv::cust_card");
                    ui.add_class(th, "stv::item_name");
                    ui.add_class(ts, "stv::item_cat");
                    ui.add_class(trow, "stv::dept_row");
                    for pid in &owned_profile_styles {
                        let chip = ui.create_text(pretty_item_title(pid));
                        ui.add_class(chip, "stv::widget_chip");
                        ui.append_child(trow, chip);
                    }
                    ui.append_child(theme_card, th);
                    ui.append_child(theme_card, ts);
                    ui.append_child(theme_card, trow);
                    ui.append_child(left_col, theme_card);
                });

                let kcard = el_col();
                let kt = el_text(format!("Pinned Keepsakes ({pinned_n} of 6)"));
                let open_ks = el_button("Open Keepsakes");
                with_ui(|ui| {
                    ui.add_class(kcard, "stv::cust_card");
                    ui.add_class(kt, "stv::item_name");
                    ui.add_class(open_ks, "stv::sec_btn");
                    ui.set_on_press(open_ks, move || active_channel.set("Keepsakes".into()));
                    ui.append_child(kcard, kt);
                    if ks_list.is_empty() {
                        let empty = ui.create_text("No keepsakes yet — win games or collect milestones to pin them here.");
                        ui.add_class(empty, "stv::item_cat");
                        ui.append_child(kcard, empty);
                    } else {
                        for ks in ks_list.iter().take(6) {
                            let kid = ks.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let title = ks
                                .get("title")
                                .or_else(|| ks.get("kind"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("Keepsake");
                            let is_pinned = ks.get("profile_slot").is_some_and(|v| !v.is_null());
                            let row = ui.create_row();
                            let lt = ui.create_text(title);
                            let pbtn = ui.create_button(if is_pinned { "Unpin" } else { "Pin to profile" });
                            let used_slots: std::collections::HashSet<i32> = ks_list
                                .iter()
                                .filter_map(|item| item.get("profile_slot").and_then(|v| v.as_i64()).map(|n| n as i32))
                                .collect();
                            let first_free_slot = (1..=6).find(|slot| !used_slots.contains(slot));
                            let next_slot = if is_pinned { None } else { first_free_slot };
                            ui.add_class(row, "stv::hdr_top");
                            ui.add_class(lt, "stv::item_cat");
                            ui.add_class(pbtn, "stv::dept_tab");
                            ui.set_on_press(pbtn, move || {
                                if !is_pinned && next_slot.is_none() {
                                    crate::tawks_runtime::toast_info("All 6 profile keepsake slots are full — unpin one first.");
                                    return;
                                }
                                let id_c = kid.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::pin_keepsake(&id_c, next_slot);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success("Updated keepsake pin");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                            ui.append_child(row, lt);
                            ui.append_child(row, pbtn);
                            ui.append_child(kcard, row);
                        }
                    }
                    ui.append_child(kcard, open_ks);
                    ui.append_child(left_col, kcard);
                });
            }
        });

        pane
    }
}

/// Renders a user's 3D Tawkathon character on a transparent canvas
/// so it blends seamlessly over the ShowcaseCard banner (zero gray square box!).
#[cfg(test)]
pub(crate) fn render_profile_character_rgba(
    user_id: &str,
    display_name: &str,
    is_bot: bool,
    w: u32,
    h: u32,
    t: f32,
) -> Vec<u8> {
    let look = crate::shell_data::CardLookSpec::default();
    let ch = crate::shell_data::CharacterLookSpec::default();
    crate::mesh3d::render_character_scene_rgba(
        user_id,
        display_name,
        is_bot,
        &look,
        &ch,
        w,
        h,
        t,
        false,
        true,
    )
}

impl ProfileCharView {
    #[allow(dead_code)]
    pub fn mount(props: ProfileCharViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: ProfileCharViewProps) -> NodeId {
        let uid = props.user_id.get();
        let dname = props.display_name.get();
        let is_bot = props.is_bot.get();
        let card = crate::shell_data::load_profile_card_info(&uid);
        crate::card_render::mount_animated_character(
            parent,
            uid,
            dname,
            is_bot,
            card.look,
            card.character,
        )
    }
}

impl ProfileBannerView {
    #[allow(dead_code)]
    pub fn mount(props: ProfileBannerViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: ProfileBannerViewProps) -> NodeId {
        if !with_ui(|ui| ui.has_rule("pban::canvas")) {
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "pban::canvas",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            h: Some(Size::Px(124.0)),
                            radius: Some(Corners::new(13.0, 13.0, 0.0, 0.0)),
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
        let uid = props.user_id.get();
        let is_gold = props.is_gold.get();
        let card = crate::shell_data::load_profile_card_info(&uid);
        let key = format!("profile-banner-v4-{}-{uid}", if is_gold { "gold" } else { "std" });
        let canvas = crate::card_render::mount_composited_banner(
            parent,
            key,
            card.banner_url,
            card.look,
            is_gold,
            492,
            124,
            1,
        );
        with_ui(|ui| ui.add_class(canvas, "pban::canvas"));
        canvas
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_bucket_classification_matches_catalog() {
        assert_eq!(classify_effect_bucket("starry-night"), EffectBucket::CardBackdrop);
        assert_eq!(classify_effect_bucket("ice-rink"), EffectBucket::CardBackdrop);
        assert_eq!(classify_effect_bucket("dawn-haze"), EffectBucket::CardBackdrop);
        assert_eq!(classify_effect_bucket("flannel"), EffectBucket::CardBackdrop);
        assert_eq!(classify_effect_bucket("sparkle-border"), EffectBucket::CardFrame);
        assert_eq!(classify_effect_bucket("name-rainbow"), EffectBucket::CardName);
        assert_eq!(classify_effect_bucket("stand-rink"), EffectBucket::CardStand);
        assert_eq!(classify_effect_bucket("pose-wave"), EffectBucket::CardPose);
        assert_eq!(classify_effect_bucket("trophy-halo"), EffectBucket::CardTrophy);
        assert_eq!(classify_effect_bucket("theme-midnight"), EffectBucket::ProfilePage);
        assert_eq!(classify_effect_bucket("font-inter"), EffectBucket::ProfilePage);
        assert_eq!(classify_effect_bucket("confetti"), EffectBucket::Celebration);
        assert_eq!(classify_effect_bucket("aurora"), EffectBucket::CardEffect);
    }

    #[test]
    fn store_3d_previews_animate_over_time() {
        for &(name, ptype) in &[
            ("Angry steam", "tawkathon-reaction"),
            ("Aurora", "tawks-effect"),
            ("Big laugh", "tawkathon-reaction"),
            ("Boots", "tawkathon-cosmetic"),
            ("Christmas stocking", "tawkathon-cosmetic"),
            ("Cigar", "tawkathon-cosmetic"),
            ("Cowboy", "tawkathon-cosmetic"),
            ("Elf hat", "tawkathon-cosmetic"),
        ] {
            let f0 = render_store_item_preview_at(name, ptype, 145, 75, 0.0);
            let f1 = render_store_item_preview_at(name, ptype, 145, 75, 0.45);
            assert_eq!(f0.len(), 145 * 75 * 4);
            assert_ne!(
                f0, f1,
                "expected store 3D preview for `{name}` to animate across frames"
            );
        }
        // Verify distinct store items render genuinely distinct visuals (not identical bare characters)
        let cowboy = render_store_item_preview_at("Cowboy", "tawkathon-cosmetic", 145, 75, 0.0);
        let elf = render_store_item_preview_at("Elf hat", "tawkathon-cosmetic", 145, 75, 0.0);
        let cigar = render_store_item_preview_at("Cigar", "tawkathon-cosmetic", 145, 75, 0.0);
        let stocking = render_store_item_preview_at("Christmas stocking", "tawkathon-cosmetic", 145, 75, 0.0);
        assert_ne!(cowboy, elf);
        assert_ne!(cigar, stocking);
        let prof = render_profile_character_rgba("user-1", "dazed", false, 128, 152, 0.0);
        assert_eq!(prof.len(), 128 * 152 * 4);
    }

    #[test]
    #[ignore]
    fn probe_live_store_and_customize_as_current_user() {
        let me = crate::seed_current_user();
        eprintln!("[probe] user={} id={} guest={}", me.username, me.id, crate::stack::is_guest_session());
        let summarize = |label: &str, v: Option<serde_json::Value>| match v {
            None => eprintln!("[probe] {label}: NONE"),
            Some(val) => {
                let s = serde_json::to_string(&val).unwrap_or_default();
                let preview: String = s.chars().take(420).collect();
                eprintln!("[probe] {label}: len={} sample={preview}", s.len());
            }
        };
        summarize("store_products", crate::stack::fetch_store_products());
        summarize("store_wallet", crate::stack::fetch_store_wallet());
        summarize("cosmetics_catalog", crate::stack::fetch_cosmetics_catalog());
        summarize("cosmetics_mine", crate::stack::fetch_cosmetics_mine());
        summarize("effects_mine", crate::stack::fetch_effects_mine());
        summarize("party_wardrobe", crate::stack::fetch_party_wardrobe());
        summarize("lobby_intro_mine", crate::stack::fetch_lobby_intro_mine());
        summarize("keepsakes_mine", crate::stack::fetch_keepsakes_mine());
        summarize("store_gifts", crate::stack::fetch_store_gifts());
        summarize("ticket_shop", crate::stack::fetch_ticket_shop());
    }
}
