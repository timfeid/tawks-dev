//! Native Lobby Activities Host:
//! - `MadeArcade` (`wf-made-arcade-bot` — Minigames picker: Made in Builder + 26 Tawkathon classics)
//! - `LobbyPredictions` + `PredictionsDrawer` (`wf-predictions-bot` + side sheet beside any game)
//! - `TracklinesCanvas` (`wf-tracklines_board-bot` — Rails North America interactive map)
//! - `BattlefieldCanvas` (Mana Clash card arena)
//! - `Activity` (hosted external activity bundles: Cards, Lampfoot, Outroads, Longtable, Encore)
//! - Registers ALL custom workflow displays with `forma_workflow::set_custom_display_renderer`!

use crate::game_controls;
use crate::minigame_canvas;
use crate::remote_play;
use forma_core::{
    create_effect, create_signal, el_button, el_canvas, el_col, el_icon, el_input, el_row,
    el_scroll, el_text, on_cleanup, post_ui_task, spawn_bg, update_canvas_rgba, with_ui, Align,
    Color, Corners, Edges, Justify, NodeId, Overflow, Size, StylePatch, StyleRule, StyleSheet,
    VariantBlock,
};
use forma_workflow::{
    set_custom_display_renderer, CustomDisplayKind, WorkflowActionHandler, WorkflowResource,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Register all native Tawks Activity & Minigame displays with `forma-workflow`.
/// Call once at app startup (and in tests).
pub fn register_activity_displays() {
    crate::activity_webview::probe_dynamic_popout_base_bg();
    set_custom_display_renderer(Rc::new(|parent, kind, wf, on_action| match kind {
        CustomDisplayKind::MadeArcade => {
            mount_made_arcade(parent, wf);
            true
        }
        CustomDisplayKind::MadeCanvas => {
            if !try_mount_dynamic_popout(parent, wf, "made", "Loading game...") {
                minigame_canvas::mount_made_canvas(parent, wf, on_action);
            }
            true
        }
        CustomDisplayKind::PartyCanvas => {
            mount_party_canvas_live(parent, wf, on_action);
            true
        }
        CustomDisplayKind::RemotePlayCanvas => {
            if !try_mount_dynamic_popout(parent, wf, "remote-play", "Loading Remote Play...") {
                remote_play::mount_remote_play_canvas(parent, wf, on_action);
            }
            true
        }
        CustomDisplayKind::LobbyPredictions => {
            let lid = wf
                .inputs
                .get("lobby_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            mount_lobby_predictions(parent, lid, false);
            true
        }
        CustomDisplayKind::TracklinesCanvas => {
            mount_tracklines_canvas(parent, wf, on_action);
            true
        }
        CustomDisplayKind::BattlefieldCanvas => {
            mount_battlefield_canvas(parent, wf, on_action);
            true
        }
        CustomDisplayKind::Activity { state, action } => {
            mount_hosted_activity(parent, wf, &state, &action, on_action);
            true
        }
        CustomDisplayKind::PlayerCard { data } => {
            mount_workflow_player_card(parent, &data);
            true
        }
        CustomDisplayKind::CosmeticPreview { data } => {
            mount_workflow_cosmetic_preview(parent, &data);
            true
        }
    }));
}

fn mount_workflow_player_card(parent: NodeId, data: &Value) {
    ensure_activity_styles();
    let display_name = data
        .get("display_name")
        .or_else(|| data.get("username"))
        .and_then(Value::as_str)
        .unwrap_or("Player")
        .to_string();
    let username = data
        .get("username")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let banner_url = data
        .get("banner_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let accent = data
        .get("accent")
        .and_then(Value::as_str)
        .unwrap_or("#3b82f6")
        .to_string();
    let rank_label = data
        .get("rank_label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let xp_label = data
        .get("xp_label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let bio = data
        .get("bio")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let card = el_col();
    let banner_box = el_col();
    let mut look = crate::shell_data::CardLookSpec::default();
    look.accent = accent.clone();
    let canvas_key = format!("wf_pcard::{}", if username.is_empty() { &display_name } else { &username });
    crate::card_render::mount_composited_banner(
        banner_box,
        canvas_key,
        banner_url,
        look,
        false,
        640,
        112,
        1,
    );
    let body_col = el_col();
    let hdr_row = el_row();
    let name_txt = el_text(display_name);
    let u_node = (!username.is_empty()).then(|| el_text(format!("  @{username}")));
    let r_node = (!rank_label.is_empty()).then(|| el_text(format!("  ·  {rank_label}")));
    let x_node = (!xp_label.is_empty()).then(|| el_text(format!("  ·  {xp_label}")));
    let b_node = (!bio.is_empty()).then(|| el_text(bio));
    with_ui(|ui| {
        ui.add_class(card, "act::card");
        ui.add_class(name_txt, "act::h1");
        ui.append_child(hdr_row, name_txt);
        if let Some(u) = u_node {
            ui.add_class(u, "act::sub");
            ui.append_child(hdr_row, u);
        }
        if let Some(r) = r_node {
            ui.add_class(r, "act::sub");
            ui.append_child(hdr_row, r);
        }
        if let Some(x) = x_node {
            ui.add_class(x, "act::sub");
            ui.append_child(hdr_row, x);
        }
        ui.append_child(body_col, hdr_row);
        if let Some(b) = b_node {
            ui.add_class(b, "act::sub");
            ui.append_child(body_col, b);
        }
        ui.append_child(card, banner_box);
        ui.append_child(card, body_col);
        ui.append_child(parent, card);
    });
}

fn mount_workflow_cosmetic_preview(parent: NodeId, data: &Value) {
    let title = data
        .get("title")
        .or_else(|| data.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("Showcase")
        .to_string();
    let subtitle = data
        .get("subtitle")
        .or_else(|| data.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let accent = data
        .get("accent")
        .and_then(Value::as_str)
        .unwrap_or("#f59e0b")
        .to_string();
    let icon = data
        .get("icon")
        .and_then(Value::as_str)
        .unwrap_or("award")
        .to_string();
    let rarity = data
        .get("rarity")
        .or_else(|| data.get("tier"))
        .and_then(Value::as_str)
        .unwrap_or("rare")
        .to_string();
    let trophy = data
        .get("trophy")
        .and_then(Value::as_str)
        .unwrap_or("trophy-spotlight")
        .to_string();
    let user_id = data
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or(&title)
        .to_string();

    let wrap = el_col();
    crate::card_render::ShowcaseMedalView::mount_into(
        wrap,
        crate::card_render::ShowcaseMedalViewProps {
            user_id: forma_core::Prop::from(user_id),
            accent: forma_core::Prop::from(accent),
            trophy: forma_core::Prop::from(trophy),
            icon: forma_core::Prop::from(icon),
            name: forma_core::Prop::from(title),
            rarity: forma_core::Prop::from(rarity),
        },
    );
    let sub_node = (!subtitle.is_empty()).then(|| el_text(subtitle));
    with_ui(|ui| {
        if let Some(sub) = sub_node {
            ui.add_class(sub, "act::sub");
            ui.append_child(wrap, sub);
        }
        ui.append_child(parent, wrap);
    });
}

fn ensure_activity_styles() {
    if with_ui(|ui| ui.has_rule("act::scroll")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "act::scroll",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: forma_core::resolve_token("tawks.bg"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(24.0, 20.0)),
                        align: Some(Align::Center),
                        gap: Some(24.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::content",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(740.0),
                        gap: Some(22.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::hdr",
                    base: StylePatch {
                        w: Some(Size::Fill),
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
                    class: "act::h1",
                    base: StylePatch {
                        font_size: Some(26.0),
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
                    class: "act::sub",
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
                    class: "act::sec_title",
                    base: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(244, 244, 245)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::grid",
                    base: StylePatch {
                        w: Some(Size::Fill),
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
                    class: "act::tile",
                    base: StylePatch {
                        w: Some(Size::Px(236.0)),
                        min_h: Some(132.0),
                        pad: Some(Edges::xy(14.0, 14.0)),
                        gap: Some(8.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(20, 20, 23)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 16)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(35, 35, 42)),
                        border_color: Some(Color::rgba(255, 255, 255, 36)),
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
                    class: "act::tile_ico",
                    base: StylePatch {
                        w: Some(Size::Px(24.0)),
                        h: Some(Size::Px(24.0)),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::tile_title",
                    base: StylePatch {
                        font_size: Some(14.0),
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
                    class: "act::tile_meta",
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
                    class: "act::btn_outline",
                    base: StylePatch {
                        h: Some(Size::Px(34.0)),
                        pad: Some(Edges::xy(0.0, 14.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgba(255, 255, 255, 10)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 26)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(244, 244, 245)),
                        font_size: Some(13.0),
                        font_weight: Some(600),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 22)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::btn_primary",
                    base: StylePatch {
                        h: Some(Size::Px(34.0)),
                        pad: Some(Edges::xy(0.0, 14.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(8.0)),
                        bg: forma_core::resolve_token("tawks.primary"),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(9, 9, 11)),
                        font_size: Some(13.0),
                        font_weight: Some(700),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        opacity: Some(0.9),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::all(14.0)),
                        gap: Some(10.0),
                        radius: Some(Corners::all(12.0)),
                        bg: Some(Color::rgb(18, 18, 22)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 20)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::drawer",
                    base: StylePatch {
                        w: Some(Size::Px(360.0)),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgb(14, 14, 17)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 20)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::row_between",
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
                    class: "act::row_wrap",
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
                    class: "act::input",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(34.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(24, 24, 28)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 24)),
                        color: Some(Color::rgb(244, 244, 245)),
                        font_size: Some(13.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::pill",
                    base: StylePatch {
                        h: Some(Size::Px(26.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        color: Some(Color::rgb(228, 228, 231)),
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
                        name: "active",
                        patch: StylePatch {
                            bg: forma_core::resolve_token("tawks.primary"),
                            color: Some(Color::rgb(9, 9, 11)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "act::badge",
                    base: StylePatch {
                        pad: Some(Edges::xy(2.0, 8.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: Some(Color::rgba(34, 197, 94, 32)),
                        color: Some(Color::rgb(74, 222, 128)),
                        font_size: Some(11.0),
                        font_weight: Some(700),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "act::canvas_fill",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: Some(Color::rgb(9, 12, 18)),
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

// ── 1. MadeArcade (`wf-made-arcade-bot` — Minigames Picker) ──

#[derive(Clone, Debug)]
pub struct ArcadeGameEntry {
    pub workflow_id: String,
    pub name: String,
    pub icon: String,
    pub source: String,
    pub kind: String,
    pub maker_name: Option<String>,
    pub min_players: u32,
    pub max_players: u32,
    pub plays: u64,
}

fn map_icon(icon: &str) -> String {
    match icon {
        "" | "game" => "gamepad-2".into(),
        other => other.to_string(),
    }
}

pub fn parse_made_arcade(val: &Value) -> Vec<ArcadeGameEntry> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let workflow_id = item.get("workflow_id")?.as_str()?.to_string();
            let name = item.get("name")?.as_str()?.to_string();
            Some(ArcadeGameEntry {
                workflow_id,
                name,
                icon: map_icon(item.get("icon").and_then(|v| v.as_str()).unwrap_or("gamepad-2")),
                source: item
                    .get("source")
                    .and_then(|v| v.as_str())
                    .unwrap_or("classic")
                    .to_string(),
                kind: item
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("game")
                    .to_string(),
                maker_name: item
                    .get("maker_name")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                min_players: item.get("min_players").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
                max_players: item.get("max_players").and_then(|v| v.as_u64()).unwrap_or(8) as u32,
                plays: item.get("plays").and_then(|v| v.as_u64()).unwrap_or(0),
            })
        })
        .collect()
}

const NATIVE_BEVY_CLASSICS: &[(&str, &str, &str)] = &[
    ("wf-classic-ghosts-bot", "Ghost Busting", "ghost"),
    ("wf-classic-tank-bot", "Tank Clash", "shield"),
    ("wf-classic-crumble-bot", "Crumble Run", "grid-3x3"),
    ("wf-classic-balloon-bot", "Balloon Brawl", "sparkles"),
    ("wf-classic-hotpotato-bot", "Hot Potato Panic", "flame"),
    ("wf-classic-bumper-bot", "Bumper Balls", "circle-dot"),
    ("wf-classic-dodgeball-bot", "Dodgeball", "target"),
    ("wf-classic-race-bot", "Rocker Rally", "flag"),
    ("wf-classic-shooter-bot", "Paint Blasters", "crosshair"),
    ("wf-classic-coins-bot", "Coin Scramble", "coins"),
    ("wf-classic-tug-bot", "Tug of War", "users"),
    ("wf-classic-soccer-bot", "Soccer", "trophy"),
    ("wf-classic-hockey-bot", "Hockey", "trophy"),
    ("wf-classic-basketball-bot", "Basketball", "trophy"),
    ("wf-classic-football-bot", "Football", "trophy"),
    ("wf-classic-volleyball-bot", "Volleyball", "trophy"),
    ("wf-classic-tennis-bot", "Tennis", "trophy"),
    ("wf-classic-jetski-bot", "Jet Ski", "waves"),
    ("wf-classic-kart-bot", "Kart Race", "flag"),
    ("wf-classic-powder-bot", "Powder Run", "snowflake"),
    ("wf-classic-flux_skip-bot", "Flux Skip", "zap"),
    ("wf-classic-rime-bot", "Rime Slide", "snowflake"),
    ("wf-classic-fuse-bot", "Fuse", "flame"),
    ("wf-classic-lastfloor-bot", "Last Floor", "layers"),
    ("wf-classic-teeter-bot", "Teeter", "layers"),
    ("wf-classic-glass-bot", "Glass Bridge", "grid-3x3"),
    ("wf-classic-echo-bot", "Echo", "sparkles"),
    ("wf-classic-lineup-bot", "Lineup", "users"),
    ("wf-classic-stencil-bot", "Stencil", "sparkles"),
    ("wf-classic-mugshot-bot", "Mugshot", "camera"),
    ("wf-classic-blueprints-bot", "Blueprints", "layers"),
    ("wf-classic-diner-bot", "Diner Dash", "utensils"),
    ("wf-classic-bridgecrew-bot", "Bridge Crew", "compass"),
    ("wf-classic-gallery-bot", "Ghost Gallery", "ghost"),
];

pub fn is_native_bevy_classic(workflow_id: &str) -> bool {
    NATIVE_BEVY_CLASSICS.iter().any(|(id, _, _)| *id == workflow_id)
}

fn default_classics_fallback() -> Vec<ArcadeGameEntry> {
    NATIVE_BEVY_CLASSICS
        .iter()
        .map(|(wf, name, ico)| ArcadeGameEntry {
            workflow_id: (*wf).into(),
            name: (*name).into(),
            icon: (*ico).into(),
            source: "classic".into(),
            kind: "game".into(),
            maker_name: None,
            min_players: 1,
            max_players: 8,
            plays: 0,
        })
        .collect()
}

pub fn mount_made_arcade(parent: NodeId, _wf: &WorkflowResource) {
    ensure_activity_styles();
    let scroll = el_scroll();
    let wrap = el_col();
    let content = el_col();
    with_ui(|ui| {
        ui.add_class(scroll, "act::scroll");
        ui.add_class(wrap, "act::wrap");
        ui.add_class(content, "act::content");
        ui.append_child(wrap, content);
        ui.append_child(scroll, wrap);
        ui.append_child(parent, scroll);
    });

    let games_sig = create_signal::<Vec<ArcadeGameEntry>>(Vec::new());
    let loaded_sig = create_signal(false);

    let pending: Arc<Mutex<Option<Vec<ArcadeGameEntry>>>> = Arc::new(Mutex::new(None));
    let rev = create_signal(0u64);
    let pending_eff = pending.clone();
    create_effect(move || {
        if rev.get() == 0 {
            return;
        }
        if let Some(list) = pending_eff.lock().ok().and_then(|mut g| g.take()) {
            games_sig.set(list);
            loaded_sig.set(true);
        }
    });

    // Fetch live catalog from `rspc/made_arcade`
    if cfg!(test) {
        let list = crate::stack::fetch_made_arcade()
            .map(|v| parse_made_arcade(&v))
            .filter(|l| !l.is_empty())
            .unwrap_or_else(default_classics_fallback);
        games_sig.set(list);
        loaded_sig.set(true);
    } else {
        let slot = pending.clone();
        spawn_bg(move || {
            let list = crate::stack::fetch_made_arcade()
                .map(|v| parse_made_arcade(&v))
                .filter(|l| !l.is_empty())
                .unwrap_or_else(default_classics_fallback);
            if let Ok(mut g) = slot.lock() {
                *g = Some(list);
            }
            post_ui_task(move || rev.update(|v| *v = v.wrapping_add(1)));
        });
    }

    create_effect(move || {
        let games = games_sig.get();
        let loaded = loaded_sig.get();
        with_ui(|ui| ui.clear_children(content));

        // Header (single Controls button lives in LobbyPane top bar — no duplicate button here!)
        let hdr = el_col();
        let h1 = el_text("Minigames");
        let sub = el_text("Native Bevy 3D classics and Builder games. Pick one and everyone here plays in native 3D.");
        let btn_row = el_row();
        let pred_btn = el_row();
        let pred_ico = el_icon("trending-up");
        let pred_txt = el_text("Predictions");
        with_ui(|ui| {
            ui.add_class(hdr, "act::hdr");
            ui.add_class(h1, "act::h1");
            ui.add_class(sub, "act::sub");
            ui.add_class(btn_row, "act::row_wrap");
            ui.add_class(pred_btn, "act::btn_outline");
            ui.set_on_press(pred_btn, || {
                if !crate::lobby_rtc::snapshot().is_lobby_owner && !cfg!(test) {
                    crate::tawks_runtime::toast_info("Only the lobby host can start activities");
                    return;
                }
                crate::lobby_rtc::start_lobby_activity("wf-predictions-bot", "Predictions");
            });
            ui.append_child(pred_btn, pred_ico);
            ui.append_child(pred_btn, pred_txt);
            ui.append_child(btn_row, pred_btn);
            ui.append_child(hdr, h1);
            ui.append_child(hdr, sub);
            ui.append_child(hdr, btn_row);
            ui.append_child(content, hdr);
        });

        if !loaded {
            let l = el_text("Loading minigames...");
            with_ui(|ui| {
                ui.add_class(l, "act::sub");
                ui.append_child(content, l);
            });
            return;
        }

        let made: Vec<&ArcadeGameEntry> = games.iter().filter(|g| g.source != "classic").collect();
        let classics_native: Vec<&ArcadeGameEntry> = games
            .iter()
            .filter(|g| g.source == "classic" && is_native_bevy_classic(&g.workflow_id))
            .collect();
        let fallback_native;
        let classics: Vec<&ArcadeGameEntry> = if !classics_native.is_empty() {
            classics_native
        } else {
            fallback_native = default_classics_fallback();
            fallback_native.iter().collect()
        };

        // Section 1: Made in the Builder
        let s1_title = el_text(format!("Made in the Builder ({})", made.len()));
        with_ui(|ui| {
            ui.add_class(s1_title, "act::sec_title");
            ui.append_child(content, s1_title);
        });
        if made.is_empty() {
            let empty = el_text("Nobody has published a minigame yet. Make one in the Builder and publish it to see it here.");
            with_ui(|ui| {
                ui.add_class(empty, "act::sub");
                ui.append_child(content, empty);
            });
        } else {
            let grid = el_row();
            with_ui(|ui| {
                ui.add_class(grid, "act::grid");
                ui.append_child(content, grid);
            });
            for g in made {
                mount_arcade_tile(grid, g);
            }
        }

        // Section 2: Tawkathon classics
        if !classics.is_empty() {
            let s2_title = el_text(format!("Tawkathon classics ({})", classics.len()));
            let grid = el_row();
            with_ui(|ui| {
                ui.add_class(s2_title, "act::sec_title");
                ui.add_class(grid, "act::grid");
                ui.append_child(content, s2_title);
                ui.append_child(content, grid);
            });
            for g in classics {
                mount_arcade_tile(grid, g);
            }
        }
    });
}

fn mount_arcade_tile(grid: NodeId, game: &ArcadeGameEntry) {
    let seats = if game.kind == "sim" {
        "A simulation to watch together".to_string()
    } else if game.min_players == game.max_players {
        format!("{} players", game.min_players)
    } else {
        format!("{} to {} players", game.min_players, game.max_players)
    };
    let meta = if game.source == "classic" {
        format!("Tawkathon classic, {seats}")
    } else {
        let plays = match game.plays {
            0 => "new".to_string(),
            1 => "played once".to_string(),
            n => format!("played {n} times"),
        };
        if let Some(m) = &game.maker_name {
            format!("By {m}, {seats}, {plays}")
        } else {
            format!("{seats}, {plays}")
        }
    };

    let tile = el_col();
    let ico = el_icon(game.icon.clone());
    let title = el_text(game.name.clone());
    let sub = el_text(meta);
    let wf_id = game.workflow_id.clone();
    let label = game.name.clone();
    with_ui(|ui| {
        ui.add_class(tile, "act::tile");
        ui.add_class(ico, "act::tile_ico");
        ui.add_class(title, "act::tile_title");
        ui.add_class(sub, "act::tile_meta");
        ui.set_on_press(tile, move || {
            if !crate::lobby_rtc::snapshot().is_lobby_owner && !cfg!(test) {
                crate::tawks_runtime::toast_info("Only the lobby host can change the game");
                return;
            }
            crate::lobby_rtc::start_lobby_activity(&wf_id, &label);
            crate::tawks_runtime::toast_info(&format!("Starting {label}..."));
        });
        ui.append_child(tile, ico);
        ui.append_child(tile, title);
        ui.append_child(tile, sub);
        ui.append_child(grid, tile);
    });
}

// ── 2. LobbyPredictions & PredictionsDrawer (`wf-predictions-bot`) ──

pub fn mount_lobby_predictions(parent: NodeId, lobby_id: String, narrow: bool) {
    ensure_activity_styles();
    let scroll = el_scroll();
    let wrap = el_col();
    let content = el_col();
    with_ui(|ui| {
        ui.add_class(scroll, "act::scroll");
        ui.add_class(wrap, "act::wrap");
        ui.add_class(content, "act::content");
        ui.append_child(wrap, content);
        ui.append_child(scroll, wrap);
        ui.append_child(parent, scroll);
    });

    let lid = if lobby_id.is_empty() {
        crate::lobby_rtc::snapshot().joined_lobby_id
    } else {
        lobby_id
    };

    let data_sig = create_signal::<Option<Value>>(None);
    let loaded_sig = create_signal(false);
    let composing_sig = create_signal(false);
    let q_draft = create_signal(String::new());
    let opt_a_draft = create_signal("Yes".to_string());
    let opt_b_draft = create_signal("No".to_string());
    let stake_amount = create_signal(0i64);
    let refresh_tick = create_signal(0u64);

    let pending: Arc<Mutex<Option<Option<Value>>>> = Arc::new(Mutex::new(None));
    let rev = create_signal(0u64);
    let pending_eff = pending.clone();
    create_effect(move || {
        if rev.get() == 0 {
            return;
        }
        if let Some(val) = pending_eff.lock().ok().and_then(|mut g| g.take()) {
            data_sig.set(val);
            loaded_sig.set(true);
        }
    });

    let lid_fetch = lid.clone();
    let pending_load = pending.clone();
    create_effect(move || {
        let _t = refresh_tick.get();
        let id = lid_fetch.clone();
        if id.is_empty() || id.starts_with("local-") {
            data_sig.set(Some(json!({ "predictions": [], "open_block": null })));
            loaded_sig.set(true);
            return;
        }
        if cfg!(test) {
            let v = crate::stack::fetch_prediction_lobby(&id);
            data_sig.set(v);
            loaded_sig.set(true);
        } else {
            let slot = pending_load.clone();
            spawn_bg(move || {
                let v = crate::stack::fetch_prediction_lobby(&id);
                if let Ok(mut g) = slot.lock() {
                    *g = Some(v);
                }
                post_ui_task(move || rev.update(|n| *n = n.wrapping_add(1)));
            });
        }
    });

    let lid_ui = lid.clone();
    create_effect(move || {
        let data = data_sig.get();
        let loaded = loaded_sig.get();
        let composing = composing_sig.get();
        let cur_stake = stake_amount.get();
        with_ui(|ui| ui.clear_children(content));

        // Header
        let hdr = el_row();
        let left = el_col();
        let title = el_text(if narrow { "Lobby Predictions" } else { "Predictions" });
        let sub = el_text("Dollars only go between friends as IOUs. Everyone else picks for their record.");
        let new_btn = el_button(if composing { "Cancel" } else { "+ New prediction" });
        with_ui(|ui| {
            ui.add_class(hdr, "act::row_between");
            ui.add_class(title, "act::sec_title");
            ui.add_class(sub, "act::sub");
            ui.add_class(new_btn, "act::btn_primary");
            ui.set_on_press(new_btn, move || composing_sig.set(!composing));
            ui.append_child(left, title);
            ui.append_child(left, sub);
            ui.append_child(hdr, left);
            ui.append_child(hdr, new_btn);
            ui.append_child(content, hdr);
        });

        // Stake selector bar ($0 record / $1 / $5 / $10)
        let stake_bar = el_row();
        let stake_lbl = el_text("Pick stake:");
        with_ui(|ui| {
            ui.add_class(stake_bar, "act::row_wrap");
            ui.add_class(stake_lbl, "act::sub");
            ui.append_child(stake_bar, stake_lbl);
            for amt in [0i64, 1, 5, 10] {
                let lbl = if amt == 0 {
                    "Record ($0)".to_string()
                } else {
                    format!("${amt}")
                };
                let b = ui.mk_button(lbl);
                ui.add_class(b, "act::pill");
                ui.set_variant(b, "active", cur_stake == amt);
                ui.set_on_press(b, move || stake_amount.set(amt));
                ui.append_child(stake_bar, b);
            }
            ui.append_child(content, stake_bar);
        });

        // Inline New Prediction Composer
        if composing {
            let card = el_col();
            let q_in = el_input();
            let a_in = el_input();
            let b_in = el_input();
            let create_btn = el_button("Open prediction");
            let lid_c = lid_ui.clone();
            with_ui(|ui| {
                ui.add_class(card, "act::card");
                ui.add_class(q_in, "act::input");
                ui.add_class(a_in, "act::input");
                ui.add_class(b_in, "act::input");
                ui.add_class(create_btn, "act::btn_primary");
                ui.set_placeholder(q_in, "What happens next? (e.g. Who wins this round?)".into());
                ui.set_placeholder(a_in, "Option 1 (e.g. Yes)".into());
                ui.set_placeholder(b_in, "Option 2 (e.g. No)".into());
                ui.bind_input(q_in, q_draft);
                ui.bind_input(a_in, opt_a_draft);
                ui.bind_input(b_in, opt_b_draft);
                ui.set_on_press(create_btn, move || {
                    let q = q_draft.try_get().unwrap_or_default().trim().to_string();
                    let oa = opt_a_draft.try_get().unwrap_or_else(|| "Yes".into());
                    let ob = opt_b_draft.try_get().unwrap_or_else(|| "No".into());
                    if q.is_empty() {
                        crate::tawks_runtime::toast_info("Enter a prediction question first");
                        return;
                    }
                    let payload = json!({
                        "lobby_id": lid_c,
                        "question": q,
                        "outcomes": [
                            { "label": oa, "color": serde_json::Value::Null, "user_id": serde_json::Value::Null },
                            { "label": ob, "color": serde_json::Value::Null, "user_id": serde_json::Value::Null },
                        ],
                        "window_secs": 120,
                        "resolver": "creator",
                    });
                    spawn_bg(move || {
                        let ok = crate::stack::mutate_prediction_open(&payload).is_some();
                        post_ui_task(move || {
                            if ok {
                                q_draft.set(String::new());
                                composing_sig.set(false);
                                refresh_tick.update(|n| *n = n.wrapping_add(1));
                                crate::tawks_runtime::toast_info("Prediction opened");
                            } else {
                                crate::tawks_runtime::toast_info("Could not open prediction (join a live lobby first)");
                            }
                        });
                    });
                });
                ui.append_child(card, q_in);
                ui.append_child(card, a_in);
                ui.append_child(card, b_in);
                ui.append_child(card, create_btn);
                ui.append_child(content, card);
            });
        }

        if !loaded {
            let l = el_text("Loading predictions...");
            with_ui(|ui| {
                ui.add_class(l, "act::sub");
                ui.append_child(content, l);
            });
            return;
        }

        let preds = data
            .as_ref()
            .and_then(|d| d.get("predictions"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        if preds.is_empty() {
            let empty = el_col();
            let ico = el_icon("trending-up");
            let t = el_text("Nothing to call yet");
            let s = el_text("Open a prediction and everyone here can pick how it turns out.");
            with_ui(|ui| {
                ui.add_class(empty, "act::card");
                ui.add_class(ico, "act::tile_ico");
                ui.add_class(t, "act::tile_title");
                ui.add_class(s, "act::sub");
                ui.append_child(empty, ico);
                ui.append_child(empty, t);
                ui.append_child(empty, s);
                ui.append_child(content, empty);
            });
            return;
        }

        for p in preds {
            let pid = p.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let question = p
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("Prediction")
                .to_string();
            let phase = p
                .get("phase")
                .and_then(|v| v.as_str())
                .unwrap_or("open")
                .to_string();
            let outcomes = p
                .get("outcomes")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            let card = el_col();
            let top = el_row();
            let q_txt = el_text(question);
            let ph_badge = el_text(phase.to_ascii_uppercase());
            with_ui(|ui| {
                ui.add_class(card, "act::card");
                ui.add_class(top, "act::row_between");
                ui.add_class(q_txt, "act::tile_title");
                ui.add_class(ph_badge, "act::badge");
                ui.append_child(top, q_txt);
                ui.append_child(top, ph_badge);
                ui.append_child(card, top);
                ui.append_child(content, card);
            });

            let out_row = el_row();
            with_ui(|ui| {
                ui.add_class(out_row, "act::row_wrap");
                ui.append_child(card, out_row);
            });
            // Host controls: Lock / Cancel / Resolve (gated to creator / lobby owner / server `can_manage`)
            let creator_id = p
                .get("creator_user_id")
                .or_else(|| p.get("creator_id"))
                .or_else(|| p.get("created_by"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let me_id = crate::seed_current_user().id;
            let can_manage_pred = p
                .get("can_manage")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| {
                    cfg!(test)
                        || crate::lobby_rtc::snapshot().is_lobby_owner
                        || (!creator_id.is_empty() && creator_id == me_id)
                });
            for o in &outcomes {
                let oid = o.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let olabel = o
                    .get("label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Pick")
                    .to_string();
                let picks = o
                    .get("backers")
                    .or_else(|| o.get("picks"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let btn_label = if phase == "locked" && can_manage_pred {
                    format!("Pick winner: {olabel} ({picks})")
                } else {
                    format!("{olabel} ({picks})")
                };
                let btn = el_button(btn_label);
                let pid_c = pid.clone();
                let oid_c = oid.clone();
                let phase_c = phase.clone();
                let clickable = phase == "open" || (phase == "locked" && can_manage_pred);
                with_ui(|ui| {
                    ui.add_class(btn, "act::btn_outline");
                    if clickable {
                        ui.set_on_press(btn, move || {
                            let pid2 = pid_c.clone();
                            let oid2 = oid_c.clone();
                            let ph2 = phase_c.clone();
                            let amt = cur_stake;
                            spawn_bg(move || {
                                let ok = if ph2 == "locked" {
                                    crate::stack::mutate_prediction_resolve(&pid2, &oid2).is_some()
                                } else {
                                    crate::stack::mutate_prediction_stake(&pid2, &oid2, amt).is_some()
                                };
                                post_ui_task(move || {
                                    if !ok {
                                        crate::tawks_runtime::toast_error(if ph2 == "locked" {
                                            "Could not resolve prediction"
                                        } else {
                                            "Could not place stake"
                                        });
                                    }
                                    refresh_tick.update(|n| *n = n.wrapping_add(1));
                                });
                            });
                        });
                    }
                    ui.append_child(out_row, btn);
                });
            }

            if can_manage_pred && (phase == "open" || phase == "locked") {
                let ctl_row = el_row();
                let pid_lock = pid.clone();
                let pid_cancel = pid.clone();
                with_ui(|ui| {
                    ui.add_class(ctl_row, "act::row_wrap");
                    if phase == "open" {
                        let lbtn = ui.mk_button("Lock picks");
                        ui.add_class(lbtn, "act::pill");
                        ui.set_on_press(lbtn, move || {
                            let id = pid_lock.clone();
                            spawn_bg(move || {
                                let _ = crate::stack::mutate_prediction_lock(&id);
                                post_ui_task(move || refresh_tick.update(|n| *n = n.wrapping_add(1)));
                            });
                        });
                        ui.append_child(ctl_row, lbtn);
                    }
                    let cbtn = ui.mk_button("Cancel");
                    ui.add_class(cbtn, "act::pill");
                    ui.set_on_press(cbtn, move || {
                        let id = pid_cancel.clone();
                        spawn_bg(move || {
                            let _ = crate::stack::mutate_prediction_cancel(&id);
                            post_ui_task(move || refresh_tick.update(|n| *n = n.wrapping_add(1)));
                        });
                    });
                    ui.append_child(ctl_row, cbtn);
                    ui.append_child(card, ctl_row);
                });
            }
        }
    });
}

/// Side-sheet Predictions drawer displayed beside a running minigame (`lobby-joined.svelte`).
pub struct PredictionsDrawer;

pub struct PredictionsDrawerProps {
    pub lobby_id: forma_core::Prop<String>,
    pub open: forma_core::Signal<bool>,
}

impl PredictionsDrawer {
    pub fn mount(props: PredictionsDrawerProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: PredictionsDrawerProps) -> NodeId {
        ensure_activity_styles();
        let drawer = el_col();
        let hdr = el_row();
        let title = el_text("Predictions");
        let close_btn = el_button("×");
        let open_sig = props.open;
        with_ui(|ui| {
            ui.add_class(drawer, "act::drawer");
            ui.add_class(hdr, "act::row_between");
            ui.add_class(title, "act::sec_title");
            ui.add_class(close_btn, "act::pill");
            ui.set_on_press(close_btn, move || open_sig.set(false));
            ui.append_child(hdr, title);
            ui.append_child(hdr, close_btn);
            ui.append_child(drawer, hdr);
            ui.append_child(parent, drawer);
        });
        mount_lobby_predictions(drawer, props.lobby_id.get(), true);
        drawer
    }
}

// ── 3. TracklinesCanvas (`wf-tracklines_board-bot` — Rails North America) ──

pub fn mount_tracklines_canvas(
    parent: NodeId,
    wf: &WorkflowResource,
    on_action: &WorkflowActionHandler,
) {
    if try_mount_dynamic_popout(parent, wf, "tracklines", "Loading 3D Rails...") {
        return;
    }
    ensure_activity_styles();
    let root = el_col();
    let topbar = el_row();
    let title = el_text("Rails · North America");
    let controls_open = create_signal(false);
    let ctrl_btn = el_button("Controls");
    let canvas_key = format!("tracklines-{}", wf.instance_id);
    let canvas = el_canvas(canvas_key.clone(), 800, 450);

    let game_val = wf.inputs.get("game").cloned().unwrap_or(Value::Null);
    let stage = game_val
        .get("stage")
        .and_then(|v| v.as_str())
        .unwrap_or("lobby")
        .to_string();
    let status_txt = el_text(format!("Stage: {stage}"));

    let on_act_start = on_action.clone();
    let start_btn = el_button(if stage == "lobby" { "Start game" } else { "Draw card" });
    let stage_c = stage.clone();

    with_ui(|ui| {
        ui.add_class(root, "act::canvas_fill");
        ui.add_class(topbar, "act::row_between");
        ui.add_class(title, "act::sec_title");
        ui.add_class(status_txt, "act::sub");
        ui.add_class(ctrl_btn, "act::btn_outline");
        ui.add_class(start_btn, "act::btn_primary");
        ui.add_class(canvas, "act::canvas_fill");
        ui.set_on_press(ctrl_btn, move || controls_open.set(true));
        ui.set_on_press(start_btn, move || {
            let act = if stage_c == "lobby" {
                "start"
            } else {
                "draw_deck"
            };
            on_act_start(act.into(), HashMap::new());
        });
        ui.append_child(topbar, title);
        ui.append_child(topbar, status_txt);
        ui.append_child(topbar, start_btn);
        ui.append_child(topbar, ctrl_btn);
        ui.append_child(root, topbar);
        ui.append_child(root, canvas);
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

    // Render live North America rail network map onto GPU Canvas + poll gamepad cursor!
    let alive = Arc::new(AtomicBool::new(true));
    let alive_c = alive.clone();
    on_cleanup(move || alive_c.store(false, Ordering::Relaxed));
    let g_state = game_val.clone();
    spawn_bg(move || {
        let w = 800u32;
        let h = 450u32;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let mut cx = 400.0f32;
        let mut cy = 225.0f32;
        let cities: &[(&str, f32, f32)] = &[
            ("Vancouver", 110.0, 95.0),
            ("Seattle", 115.0, 125.0),
            ("San Francisco", 95.0, 245.0),
            ("Los Angeles", 135.0, 315.0),
            ("Denver", 285.0, 245.0),
            ("Dallas", 385.0, 335.0),
            ("Chicago", 490.0, 195.0),
            ("Toronto", 575.0, 155.0),
            ("Montreal", 645.0, 120.0),
            ("New York", 665.0, 200.0),
            ("Atlanta", 560.0, 310.0),
            ("Miami", 615.0, 395.0),
        ];
        let routes: &[(usize, usize, [u8; 3])] = &[
            (0, 1, [96, 165, 250]),
            (1, 2, [52, 211, 153]),
            (2, 3, [251, 191, 36]),
            (1, 4, [248, 113, 113]),
            (3, 5, [192, 132, 252]),
            (4, 5, [251, 146, 60]),
            (4, 6, [96, 165, 250]),
            (5, 10, [52, 211, 153]),
            (6, 7, [251, 191, 36]),
            (7, 8, [248, 113, 113]),
            (8, 9, [96, 165, 250]),
            (6, 9, [251, 146, 60]),
            (9, 10, [192, 132, 252]),
            (10, 11, [244, 114, 182]),
        ];
        let claimed_count = g_state
            .get("claimed")
            .and_then(|v| v.as_object())
            .map(|m| m.len())
            .unwrap_or(0);
        let _ = claimed_count;
        while alive.load(Ordering::Relaxed) {
            let inp = game_controls::read_game_action_input();
            cx = (cx + inp.move_x * 6.0).clamp(20.0, (w - 20) as f32);
            cy = (cy + inp.move_z * 6.0).clamp(20.0, (h - 20) as f32);

            // Parchment-dark cartographic sea/land background
            for y in 0..h {
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    let land = x > 70 && x < 720 && y > 55 && y < 415;
                    let (r, g, b) = if land { (26, 33, 44) } else { (13, 20, 32) };
                    buf[i] = r;
                    buf[i + 1] = g;
                    buf[i + 2] = b;
                    buf[i + 3] = 255;
                }
            }
            for &(a, b, col) in routes {
                let (_, x0, y0) = cities[a];
                let (_, x1, y1) = cities[b];
                minigame_canvas::draw_line_rgba(&mut buf, w, h, x0, y0, x1, y1, 3.0, col);
            }
            for &(_, x, y) in cities {
                minigame_canvas::draw_disc_rgba(&mut buf, w, h, x, y, 7.0, [250, 204, 21]);
                minigame_canvas::draw_disc_rgba(&mut buf, w, h, x, y, 4.0, [15, 23, 42]);
            }
            // Gamepad / keyboard cursor crosshair
            minigame_canvas::draw_disc_rgba(&mut buf, w, h, cx, cy, 8.0, [74, 222, 128]);
            update_canvas_rgba(&canvas_key, w, h, buf.clone());
            std::thread::sleep(Duration::from_millis(33));
        }
    });
}

// ── 4. BattlefieldCanvas (Mana Clash) ──

pub fn mount_battlefield_canvas(
    parent: NodeId,
    wf: &WorkflowResource,
    on_action: &WorkflowActionHandler,
) {
    if try_mount_dynamic_popout(parent, wf, "battlefield", "Loading 3D Cards...") {
        return;
    }
    mount_hosted_activity(parent, wf, "game", "play", on_action);
}

fn try_mount_dynamic_popout(
    parent: NodeId,
    wf: &WorkflowResource,
    kind: &str,
    loading_label: &str,
) -> bool {
    if !crate::activity_webview::is_embedded_webview_supported()
        || crate::activity_webview::dynamic_popout_base().is_none()
    {
        return false;
    }
    ensure_activity_styles();
    let host = el_col();
    let placeholder = el_text(loading_label);
    with_ui(|ui| {
        if !ui.has_rule("act::embed_host") {
            ui.register_sheet(StyleSheet {
                rules: vec![StyleRule {
                    class: "act::embed_host",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        min_h: Some(320.0),
                        bg: Some(Color::rgb(0, 0, 0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                }],
            });
        }
        ui.add_class(host, "act::embed_host");
        ui.add_class(placeholder, "act::sub");
        ui.append_child(host, placeholder);
        ui.append_child(parent, host);
    });
    crate::activity_webview::open_or_update_popout(host, wf, kind)
}

// ── 5. Hosted External Activity Bundles (`Cards`, `Lampfoot`, `Outroads`, `Longtable`, `Encore`)
//    & Direct 3D PartyCanvas Classics (`Balloon Brawl`, `Sumo`, `Coven`, `Landlord`, etc.) ──

fn party_join_action_for(workflow_id: &str) -> &'static str {
    if workflow_id.starts_with("wf-classic-") && workflow_id.ends_with("-bot") {
        "games.classic.join"
    } else if workflow_id == "wf-coven-bot" {
        "games.coven.join"
    } else if workflow_id == "wf-landlord-bot" {
        "games.landlord.join"
    } else {
        "games.party.join"
    }
}

pub fn mount_party_canvas_live(
    parent: NodeId,
    wf: &WorkflowResource,
    on_action: &WorkflowActionHandler,
) {
    let is_table_game = matches!(wf.workflow_id.as_str(), "wf-coven-bot" | "wf-landlord-bot");
    let is_classic =
        wf.workflow_id.starts_with("wf-classic-") && wf.workflow_id.ends_with("-bot");
    // All classic minigames & Tawkathon launch natively in Bevy (`tawkathon-native`)!
    // Only table card games (`Coven`, `Landlord`) stay inline.
    if is_classic || (!is_table_game && (wf.workflow_id == "wf-party-bot" || wf.workflow_id == "party")) {
        if is_classic && wf.inputs.get("party").is_none() {
            static LAST_JOIN_NATIVE: std::sync::OnceLock<Mutex<HashMap<String, std::time::Instant>>> =
                std::sync::OnceLock::new();
            let iid = wf.instance_id.clone();
            let should_send = !iid.is_empty()
                && !iid.starts_with("local-")
                && !iid.starts_with("loading-")
                && LAST_JOIN_NATIVE
                    .get_or_init(|| Mutex::new(HashMap::new()))
                    .lock()
                    .map(|mut map| {
                        let now = std::time::Instant::now();
                        let allow = map
                            .get(&iid)
                            .map(|t| now.duration_since(*t) >= Duration::from_secs(3))
                            .unwrap_or(true);
                        if allow {
                            map.insert(iid.clone(), now);
                        }
                        allow
                    })
                    .unwrap_or(false);
            if should_send {
                let mut payload = std::collections::HashMap::new();
                if let Some(lid) = wf.inputs.get("lobby_id").cloned() {
                    payload.insert("lobby_id".into(), lid);
                }
                on_action("games.classic.join".into(), payload);
            }
        }
        tawks_games::tawkathon_native::mount_native_tawkathon(parent, wf);
        return;
    }
    if !is_table_game {
        minigame_canvas::mount_party_canvas(parent, wf, on_action);
        return;
    }

    if crate::activity_webview::is_embedded_webview_supported() {
        ensure_activity_styles();
        let host = el_col();
        let placeholder = el_text("Loading 3D game...");
        with_ui(|ui| {
            if !ui.has_rule("act::embed_host") {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "act::embed_host",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            h: Some(Size::Fill),
                            min_h: Some(320.0),
                            bg: Some(Color::rgb(0, 0, 0)),
                            align: Some(Align::Center),
                            justify: Some(Justify::Center),
                            overflow: Some(Overflow::Clip),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    }],
                });
            }
            ui.add_class(host, "act::embed_host");
            ui.add_class(placeholder, "act::sub");
            ui.append_child(host, placeholder);
            ui.append_child(parent, host);
        });

        if let Some((session_key, popout_url)) = crate::activity_webview::build_party_popout_url(wf) {
            if crate::activity_webview::open_or_update_direct(host, wf, &session_key, &popout_url) {
                return;
            }
        } else {
            // Request a fresh party pass using the exact server join action (`games.classic.join`,
            // `games.coven.join`, `games.landlord.join`, `games.party.join`), throttled per instance.
            static LAST_JOIN: std::sync::OnceLock<Mutex<HashMap<String, std::time::Instant>>> =
                std::sync::OnceLock::new();
            let iid = wf.instance_id.clone();
            let should_send = !iid.is_empty()
                && !iid.starts_with("local-")
                && !iid.starts_with("loading-")
                && LAST_JOIN
                    .get_or_init(|| Mutex::new(HashMap::new()))
                    .lock()
                    .map(|mut map| {
                        let now = std::time::Instant::now();
                        let allow = map
                            .get(&iid)
                            .map(|t| now.duration_since(*t) >= Duration::from_secs(3))
                            .unwrap_or(true);
                        if allow {
                            map.insert(iid.clone(), now);
                        }
                        allow
                    })
                    .unwrap_or(false);
            if should_send {
                let join_act = party_join_action_for(&wf.workflow_id).to_string();
                let mut payload = std::collections::HashMap::new();
                if let Some(lid) = wf.inputs.get("lobby_id").cloned() {
                    payload.insert("lobby_id".into(), lid);
                }
                eprintln!(
                    "[activity-webview] party pass pending for wf='{}' instance='{}' -> requesting '{}'",
                    wf.workflow_id, wf.instance_id, join_act
                );
                on_action(join_act, payload);
            }
            return;
        }
    }

    minigame_canvas::mount_party_canvas(parent, wf, on_action);
}

pub fn mount_hosted_activity(
    parent: NodeId,
    wf: &WorkflowResource,
    state_key: &str,
    action_id: &str,
    on_action: &WorkflowActionHandler,
) {
    ensure_activity_styles();
    let wf_owned = wf.clone();
    let wf_id = wf.workflow_id.clone();
    let lobby_id = wf
        .inputs
        .get("lobby_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let state_val = crate::activity_webview::resolve_state_value(&wf.inputs, state_key);

    // Full-bleed native Activity surface: on macOS, embeds a real sandboxed WKWebView right
    // over this node's layout rect so Lampfoot, Cards, Outroads, Longtable, Encore, and any
    // community activity run natively inside the lobby!
    let cached_info = crate::activity_webview::get_cached_activity_info(&wf_id);
    if crate::activity_webview::is_embedded_webview_supported() {
        let host = el_col();
        let placeholder = el_text("Loading activity...");
        with_ui(|ui| {
            if !ui.has_rule("act::embed_host") {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "act::embed_host",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            h: Some(Size::Fill),
                            min_h: Some(320.0),
                            bg: Some(Color::rgb(0, 0, 0)),
                            align: Some(Align::Center),
                            justify: Some(Justify::Center),
                            overflow: Some(Overflow::Clip),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    }],
                });
            }
            ui.add_class(host, "act::embed_host");
            ui.add_class(placeholder, "act::sub");
            ui.append_child(host, placeholder);
            ui.append_child(parent, host);
        });

        crate::activity_webview::register_pending_host(&wf_id, host);
        let state_key_s = state_key.to_string();
        let action_s = action_id.to_string();
        if let Some(ref info) = cached_info {
            if let Some(url) = info.get("client_url").and_then(|v| v.as_str()) {
                if crate::activity_webview::open_or_update(
                    host,
                    &wf_owned,
                    url,
                    &state_key_s,
                    &action_s,
                ) {
                    return;
                }
            }
        } else {
            let wf_id_bg = wf_id.clone();
            let wf_bg = wf_owned.clone();
            let sk_bg = state_key_s.clone();
            let act_bg = action_s.clone();
            let gen_at_start = crate::activity_webview::current_session_gen();
            spawn_bg(move || {
                let info = crate::activity_webview::fetch_activity_info_cached(&wf_id_bg);
                post_ui_task(move || {
                    if crate::activity_webview::current_session_gen() != gen_at_start {
                        return;
                    }
                    let live_host = crate::activity_webview::resolve_live_host(&wf_id_bg, host);
                    let host_alive = with_ui(|ui| ui.nodes.contains_key(live_host));
                    if !host_alive {
                        return;
                    }
                    if let Some(url) = info
                        .as_ref()
                        .and_then(|v| v.get("client_url"))
                        .and_then(|v| v.as_str())
                    {
                        if crate::activity_webview::open_or_update(
                            live_host,
                            &wf_bg,
                            url,
                            &sk_bg,
                            &act_bg,
                        ) {
                            return;
                        }
                    }
                    with_ui(|ui| {
                        if ui.nodes.contains_key(placeholder) {
                            ui.set_text(
                                placeholder,
                                "This activity is not registered or has no client URL.".to_string(),
                            );
                        }
                    });
                });
            });
            return;
        }
    }

    let scroll = el_scroll();
    let wrap = el_col();
    let content = el_col();
    with_ui(|ui| {
        ui.add_class(scroll, "act::scroll");
        ui.add_class(wrap, "act::wrap");
        ui.add_class(content, "act::content");
        ui.append_child(wrap, content);
        ui.append_child(scroll, wrap);
        ui.append_child(parent, scroll);
    });

    let info_sig = create_signal::<Option<Value>>(cached_info);
    let controls_open = create_signal(false);
    let pending: Arc<Mutex<Option<Option<Value>>>> = Arc::new(Mutex::new(None));
    let rev = create_signal(0u64);
    let pending_eff = pending.clone();
    create_effect(move || {
        if rev.get() == 0 {
            return;
        }
        if let Some(v) = pending_eff.lock().ok().and_then(|mut g| g.take()) {
            info_sig.set(v);
        }
    });

    let wf_id_bg = wf_id.clone();
    if cfg!(test) {
        info_sig.set(crate::activity_webview::fetch_activity_info_cached(&wf_id_bg));
    } else if info_sig.get_untracked().is_none() {
        let slot = pending.clone();
        spawn_bg(move || {
            let v = crate::activity_webview::fetch_activity_info_cached(&wf_id_bg);
            if let Ok(mut g) = slot.lock() {
                *g = Some(v);
            }
            post_ui_task(move || rev.update(|n| *n = n.wrapping_add(1)));
        });
    }

    let modal_host = el_col();
    with_ui(|ui| ui.append_child(parent, modal_host));
    create_effect(move || {
        with_ui(|ui| ui.clear_children(modal_host));
        if controls_open.get() {
            game_controls::mount_controls_modal(modal_host, Rc::new(move || controls_open.set(false)));
        }
    });

    let on_act = on_action.clone();
    let act_name = action_id.to_string();
    let state_key_owned = state_key.to_string();
    create_effect(move || {
        let info = info_sig.get();
        with_ui(|ui| ui.clear_children(content));

        let name = info
            .as_ref()
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(&wf_id)
            .to_string();
        let desc = info
            .as_ref()
            .and_then(|v| v.get("description"))
            .and_then(|v| v.as_str())
            .unwrap_or("Interactive Tawks Activity with live lobby sync and controller support.")
            .to_string();
        let client_url = info
            .as_ref()
            .and_then(|v| v.get("client_url"))
            .and_then(|v| v.as_str())
            .map(String::from);

        let card = el_col();
        let top = el_row();
        let t = el_text(name.clone());
        let pads = game_controls::connected_pads();
        let pad_badge = el_text(if let Some(p) = pads.first() {
            format!("Controller: {}", p.name)
        } else {
            "Keyboard & Mouse Ready".into()
        });
        let d = el_text(desc);
        let btn_row = el_row();
        let ctrl_btn = el_button("Controls & Controller");
        let sync_btn = el_button("Refresh State");

        let on_act_c = on_act.clone();
        let act_c = act_name.clone();
        with_ui(|ui| {
            ui.add_class(card, "act::card");
            ui.add_class(top, "act::row_between");
            ui.add_class(t, "act::h1");
            ui.add_class(pad_badge, "act::badge");
            ui.add_class(d, "act::sub");
            ui.add_class(btn_row, "act::row_wrap");
            ui.add_class(ctrl_btn, "act::btn_outline");
            ui.add_class(sync_btn, "act::btn_outline");
            ui.set_on_press(ctrl_btn, move || controls_open.set(true));
            ui.set_on_press(sync_btn, move || on_act_c(act_c.clone(), HashMap::new()));

            if let Some(url) = client_url.clone() {
                let web_url = if !lobby_id.is_empty() && !lobby_id.starts_with("local-") {
                    format!("{}/lobby/{lobby_id}", crate::stack::PROD_WEB_URL)
                } else {
                    url.clone()
                };
                let play_btn = ui.mk_button(format!("Launch {name} Activity Window"));
                ui.add_class(play_btn, "act::btn_primary");
                ui.set_on_press(play_btn, move || {
                    crate::activity_webview::open_external_url(&web_url);
                    crate::tawks_runtime::toast_info("Opened interactive activity window");
                });
                ui.append_child(btn_row, play_btn);
            }

            ui.append_child(btn_row, ctrl_btn);
            ui.append_child(btn_row, sync_btn);
            ui.append_child(top, t);
            ui.append_child(top, pad_badge);
            ui.append_child(card, top);
            ui.append_child(card, d);
            if !state_val.is_null() {
                let summary = format!(
                    "Live synced state ({state_key_owned}): {}",
                    state_val.to_string().chars().take(240).collect::<String>()
                );
                let st = ui.mk_text(summary);
                ui.add_class(st, "act::sub");
                ui.append_child(card, st);
            }
            ui.append_child(card, btn_row);
            ui.append_child(content, card);
        });
    });
}
