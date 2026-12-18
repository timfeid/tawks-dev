//! AAA "Play Snowdrift" Storefront, Marketing Showcase, Installer & Launcher in Forma Tawks.
//!
//! Snowdrift runs as a standalone native OS app (`tawkathon-native`) with Bevy 3D rendering,
//! in-game parties, matchmaking, Ranked 5v5 (3v3 bans & MMR tiers), configurable Rush (1v1–5v5),
//! Cops & Robbers, Tawkathon board night, and Arcade (with minigame practice).
//!
//! Forma Tawks handles downloading, SHA-256 verification, auto-updating from
//! `https://cdn.tawks.app/downloads/tawkathon/latest.json`, and launching the native client
//! directly — no voice lobby required.

use forma_core::{
    create_effect, create_signal, el_col, el_row, on_cleanup, post_ui_task, spawn_bg, with_ui,
    Align, Color, Corners, Edges, Justify, NodeId, NodeKind, Overflow, Signal, Size, StylePatch,
    StyleRule, StyleSheet, UiTree, VariantBlock,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tawks_games::tawkathon_native::{self, InstallProgress, NativeStatus};

// ── Bundled AAA Storefront Media (materialized once into OS temp cache for instant cross-platform load) ──

const IMG_HERO: &[u8] = include_bytes!("../assets/snowdrift/hero_banner.jpg");
const IMG_SUMMIT_COMBAT: &[u8] = include_bytes!("../assets/snowdrift/mode_summit_combat.jpg");
const IMG_RUSH: &[u8] = include_bytes!("../assets/snowdrift/mode_rush.jpg");
const IMG_COPS: &[u8] = include_bytes!("../assets/snowdrift/mode_cops_robbers.jpg");
const IMG_TAWKATHON: &[u8] = include_bytes!("../assets/snowdrift/mode_tawkathon.jpg");

const PORTRAIT_MAKO: &[u8] = include_bytes!("../assets/snowdrift/portraits/sleetjaw.png");
const PORTRAIT_CINDERFOX: &[u8] = include_bytes!("../assets/snowdrift/portraits/cinderfox.png");
const PORTRAIT_RIMEBULL: &[u8] = include_bytes!("../assets/snowdrift/portraits/rimebull.png");
const PORTRAIT_BOREALIS: &[u8] = include_bytes!("../assets/snowdrift/portraits/borealis.png");
const PORTRAIT_VOLTKIT: &[u8] = include_bytes!("../assets/snowdrift/portraits/voltkit.png");
const PORTRAIT_SUNHOUND: &[u8] = include_bytes!("../assets/snowdrift/portraits/sunhound.png");

struct MediaPaths {
    hero: String,
    summit_combat: String,
    rush: String,
    cops: String,
    tawkathon: String,
    portraits: [String; 6],
}

fn ensure_media_paths() -> &'static MediaPaths {
    static PATHS: OnceLock<MediaPaths> = OnceLock::new();
    PATHS.get_or_init(|| {
        let dir = std::env::temp_dir().join("tawks_snowdrift_media_v6");
        let _ = std::fs::create_dir_all(&dir);
        let write = |name: &str, bytes: &[u8]| -> String {
            let p: PathBuf = dir.join(name);
            let needs_write = std::fs::metadata(&p)
                .map(|m| m.len() != bytes.len() as u64)
                .unwrap_or(true);
            if needs_write {
                let _ = std::fs::write(&p, bytes);
            }
            p.to_string_lossy().to_string()
        };
        MediaPaths {
            hero: write("hero_banner.jpg", IMG_HERO),
            summit_combat: write("mode_summit_combat.jpg", IMG_SUMMIT_COMBAT),
            rush: write("mode_rush.jpg", IMG_RUSH),
            cops: write("mode_cops_robbers.jpg", IMG_COPS),
            tawkathon: write("mode_tawkathon.jpg", IMG_TAWKATHON),
            portraits: [
                write("p_mako.png", PORTRAIT_MAKO),
                write("p_cinderfox.png", PORTRAIT_CINDERFOX),
                write("p_rimebull.png", PORTRAIT_RIMEBULL),
                write("p_borealis.png", PORTRAIT_BOREALIS),
                write("p_voltkit.png", PORTRAIT_VOLTKIT),
                write("p_sunhound.png", PORTRAIT_SUNHOUND),
            ],
        }
    })
}

struct GallerySlide {
    title: &'static str,
    short_title: &'static str,
    badge: &'static str,
    caption: &'static str,
    image_idx: usize,
}

const GALLERY_SLIDES: &[GallerySlide] = &[
    GallerySlide {
        title: "Snowdrift Summit 5v5",
        short_title: "Summit 5v5",
        badge: "RANKED & CASUAL MOBA",
        caption: "Three snow-lit alpine lanes, the NW River Rift pit, alternating 3v3 bans in Ranked, and 38+ unique champions.",
        image_idx: 0,
    },
    GallerySlide {
        title: "Champion Select & Snowdrift Rush",
        short_title: "Draft & Rush",
        badge: "38+ CHAMPIONS · 1V1–5V5",
        caption: "Pick roles, lock champions with live builds, or configure Snowdrift Rush from 1v1 to 5v5 with boosted gold.",
        image_idx: 1,
    },
    GallerySlide {
        title: "Cops & Robbers",
        short_title: "Cops & Robbers",
        badge: "CITY HEIST PURSUIT",
        caption: "Pull off twilight vault heists across a neon-lit snowy metropolis or lock down the streets in squad cruisers.",
        image_idx: 2,
    },
    GallerySlide {
        title: "Tawkathon & Arcade",
        short_title: "Tawkathon & Arcade",
        badge: "BOARD NIGHT + MINIGAMES",
        caption: "Roll golden dice across a festive alpine board village, clash in 20+ party bouts, or practice any minigame in Arcade.",
        image_idx: 3,
    },
];

struct ModeCardSpec {
    title: &'static str,
    players: &'static str,
    tag: &'static str,
    summary: &'static str,
    image_idx: usize,
    slide_idx: usize,
    accent_var: &'static str,
}

// Row 1: 2 flagship MOBA modes (equal 50/50 split)
const FEATURED_MODES: &[ModeCardSpec] = &[
    ModeCardSpec {
        title: "Snowdrift Summit",
        players: "5v5 · Casual & Ranked",
        tag: "FLAGSHIP MOBA",
        summary: "Three alpine lanes, NW River Rift objectives, alternating 3v3 bans, and the Season 1 MMR ladder.",
        image_idx: 0,
        slide_idx: 0,
        accent_var: "gold",
    },
    ModeCardSpec {
        title: "Snowdrift Rush",
        players: "1v1 to 5v5 · Single Lane",
        tag: "CONFIGURABLE BRAWL",
        summary: "Set any team size from 1v1 up to 5v5 for non-stop teamfights across the frozen bridge.",
        image_idx: 1,
        slide_idx: 1,
        accent_var: "cyan",
    },
];

// Row 2: 3 party & pursuit modes (equal 33/33/33 split — zero orphan cards!)
const EXTRA_MODES: &[ModeCardSpec] = &[
    ModeCardSpec {
        title: "Cops & Robbers",
        players: "Squad Heist",
        tag: "PURSUIT",
        summary: "Crack vaults across a snowy city or intercept getaways in squad cruisers.",
        image_idx: 2,
        slide_idx: 2,
        accent_var: "rose",
    },
    ModeCardSpec {
        title: "Tawkathon",
        players: "Board Night",
        tag: "PARTY CLASSIC",
        summary: "Roll golden dice around the winter village with a bout after every round.",
        image_idx: 3,
        slide_idx: 3,
        accent_var: "emerald",
    },
    ModeCardSpec {
        title: "Arcade",
        players: "20+ Bouts · Practice",
        tag: "MINIGAMES",
        summary: "Play any party minigame with friends or sharpen mechanics solo.",
        image_idx: 3,
        slide_idx: 3,
        accent_var: "purple",
    },
];

struct ChampSpotlight {
    name: &'static str,
    role: &'static str,
    hook: &'static str,
    portrait_idx: usize,
    role_var: &'static str,
}

const CHAMP_SPOTLIGHTS: &[ChampSpotlight] = &[
    ChampSpotlight {
        name: "Mako-9",
        role: "SUPPORT · MID",
        hook: "Soak enemies, shield allies, and sweep fights with Tidal Surge.",
        portrait_idx: 0,
        role_var: "cyan",
    },
    ChampSpotlight {
        name: "Cinderfox",
        role: "MAGE · MID",
        hook: "Weaves blazing spirit orbs into explosive multi-tail burst combos.",
        portrait_idx: 1,
        role_var: "gold",
    },
    ChampSpotlight {
        name: "Rimebull",
        role: "FRONTLINE · TOP",
        hook: "Shatters frozen earth to smash backlines and anchor every engage.",
        portrait_idx: 2,
        role_var: "cyan",
    },
    ChampSpotlight {
        name: "Borealis",
        role: "CONTROL · MID",
        hook: "Commands aurora rifts to zone objectives and lock down river fights.",
        portrait_idx: 3,
        role_var: "emerald",
    },
    ChampSpotlight {
        name: "Voltkit",
        role: "ASSASSIN · ROAMER",
        hook: "High-voltage stalker who blinks across lanes to delete carries.",
        portrait_idx: 4,
        role_var: "gold",
    },
    ChampSpotlight {
        name: "Sunhound",
        role: "CARRY · BOT",
        hook: "Relentless ranged carry scaling into a late-game teamfight shredder.",
        portrait_idx: 5,
        role_var: "rose",
    },
];

const fn hex(v: u32) -> Color {
    Color::rgb(
        ((v >> 16) & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        (v & 0xFF) as u8,
    )
}

const fn hex_a(v: u32, a: u8) -> Color {
    Color::rgba(
        ((v >> 16) & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        (v & 0xFF) as u8,
        a,
    )
}

const fn pad_hv(h: f32, v: f32) -> Edges {
    Edges::trbl(v, h, v, h)
}

fn rule(class: &'static str, base: StylePatch) -> StyleRule {
    StyleRule {
        class,
        base,
        hover: None,
        pressed: None,
        focus: None,
        variants: Vec::new(),
    }
}

fn rule_hv(
    class: &'static str,
    base: StylePatch,
    hover: Option<StylePatch>,
    variants: Vec<VariantBlock>,
) -> StyleRule {
    StyleRule {
        class,
        base,
        hover,
        pressed: None,
        focus: None,
        variants,
    }
}

fn tk_sheet() -> StyleSheet {
    let bg = forma_core::resolve_token("tawks.bg").unwrap_or(hex(0x0D0D0D));
    let surface = forma_core::resolve_token("tawks.bg").unwrap_or(hex(0x0D0D0D));
    let card = hex(0x14161B);
    let card_hover = hex(0x1B1E26);
    let border = Color::rgba(255, 255, 255, 20);
    let topbar_border = forma_core::resolve_token("tawks.border").unwrap_or(hex(0x1D1B1B));
    let border_gold = hex_a(0xE8B949, 130);
    let accent = hex(0x39FF14);
    let gold = hex(0xE8B949);
    let cyan = hex(0x38BDF8);
    let txt = hex(0xF5F8FD);
    let muted = hex(0x94A6C2);

    StyleSheet {
        rules: vec![
            rule(
                "tk_root",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    bg: Some(bg),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_topbar",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(50.0)),
                    pad: Some(pad_hv(20.0, 0.0)),
                    gap: Some(10.0),
                    align: Some(Align::Center),
                    justify: Some(Justify::Between),
                    bg: Some(surface),
                    border_color: Some(topbar_border),
                    border_widths: Some(Edges::trbl(0.0, 0.0, 1.0, 0.0)),
                    ..Default::default()
                },
            ),
            rule(
                "tk_body_host",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_scroll",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    pad: Some(Edges::all(0.0)),
                    gap: Some(0.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_content",
                StylePatch {
                    w: Some(Size::Fill),
                    pad: Some(Edges::trbl(24.0, 28.0, 44.0, 28.0)),
                    gap: Some(26.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_row",
                StylePatch {
                    gap: Some(8.0),
                    align: Some(Align::Center),
                    ..Default::default()
                },
            ),
            rule(
                "tk_row_between",
                StylePatch {
                    w: Some(Size::Fill),
                    gap: Some(14.0),
                    align: Some(Align::Center),
                    justify: Some(Justify::Between),
                    ..Default::default()
                },
            ),
            rule(
                "tk_grid_row",
                StylePatch {
                    w: Some(Size::Fill),
                    gap: Some(14.0),
                    align: Some(Align::Start),
                    ..Default::default()
                },
            ),
            rule(
                "tk_col_tight",
                StylePatch {
                    gap: Some(3.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_col_fill",
                StylePatch {
                    w: Some(Size::Fill),
                    gap: Some(4.0),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            // ── Full-Bleed Edge-to-Edge Cinematic Hero (true object-cover, seamless floor fade!) ──
            rule(
                "tk_hero_stack",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(430.0)),
                    bg: Some(bg),
                    border_color: Some(border),
                    border_widths: Some(Edges::trbl(0.0, 0.0, 1.0, 0.0)),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_hero_img",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_hero_scrim",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    justify: Some(Justify::End),
                    ..Default::default()
                },
            ),
            rule(
                "tk_hero_fade_mid",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(64.0)),
                    bg: Some(Color::rgba(13, 13, 13, 96)),
                    ..Default::default()
                },
            ),
            rule(
                "tk_hero_bottom",
                StylePatch {
                    w: Some(Size::Fill),
                    bg: Some(Color::rgba(13, 13, 13, 224)),
                    pad: Some(Edges::trbl(20.0, 28.0, 22.0, 28.0)),
                    gap: Some(12.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_hero_title",
                StylePatch {
                    color: Some(txt),
                    font_size: Some(40.0),
                    font_weight: Some(800),
                    tracking: Some(2.6),
                    ..Default::default()
                },
            ),
            rule(
                "tk_hero_tagline",
                StylePatch {
                    w: Some(Size::Fill),
                    color: Some(hex(0xCBD5E1)),
                    font_size: Some(13.5),
                    line_height: Some(19.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_cta_col",
                StylePatch {
                    gap: Some(6.0),
                    align: Some(Align::End),
                    ..Default::default()
                },
            ),
            // ── Buttons ──
            rule_hv(
                "tk_btn",
                StylePatch {
                    h: Some(Size::Px(38.0)),
                    pad: Some(pad_hv(14.0, 0.0)),
                    gap: Some(8.0),
                    align: Some(Align::Center),
                    justify: Some(Justify::Center),
                    radius: Some(Corners::all(9.0)),
                    bg: Some(Color::rgba(18, 26, 44, 225)),
                    border_color: Some(Color::rgba(180, 210, 255, 42)),
                    border_width: Some(1.0),
                    color: Some(txt),
                    font_size: Some(12.5),
                    font_weight: Some(700),
                    ..Default::default()
                },
                Some(StylePatch {
                    bg: Some(Color::rgba(30, 42, 68, 240)),
                    border_color: Some(Color::rgba(200, 225, 255, 76)),
                    ..Default::default()
                }),
                vec![
                    VariantBlock {
                        name: "play",
                        patch: StylePatch {
                            h: Some(Size::Px(48.0)),
                            pad: Some(pad_hv(30.0, 0.0)),
                            bg: Some(accent),
                            border_color: Some(accent),
                            color: Some(hex(0x061006)),
                            font_size: Some(15.0),
                            font_weight: Some(800),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "install",
                        patch: StylePatch {
                            h: Some(Size::Px(48.0)),
                            pad: Some(pad_hv(30.0, 0.0)),
                            bg: Some(gold),
                            border_color: Some(gold),
                            color: Some(hex(0x140E02)),
                            font_size: Some(15.0),
                            font_weight: Some(800),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "update",
                        patch: StylePatch {
                            h: Some(Size::Px(48.0)),
                            pad: Some(pad_hv(24.0, 0.0)),
                            bg: Some(cyan),
                            border_color: Some(cyan),
                            color: Some(hex(0x04131E)),
                            font_size: Some(14.5),
                            font_weight: Some(800),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "danger",
                        patch: StylePatch {
                            h: Some(Size::Px(38.0)),
                            pad: Some(pad_hv(14.0, 0.0)),
                            bg: Some(hex_a(0xEF4444, 42)),
                            border_color: Some(hex_a(0xEF4444, 130)),
                            color: Some(hex(0xFCA5A5)),
                            font_size: Some(12.5),
                            font_weight: Some(700),
                            ..Default::default()
                        },
                    },
                ],
            ),
            // ── Download Progress Box ──
            rule_hv(
                "tk_prog_box",
                StylePatch {
                    w: Some(Size::Fill),
                    bg: Some(hex(0x0D1322)),
                    border_color: Some(hex_a(0xE8B949, 110)),
                    border_width: Some(1.0),
                    radius: Some(Corners::all(12.0)),
                    pad: Some(Edges::all(14.0)),
                    gap: Some(8.0),
                    ..Default::default()
                },
                None,
                vec![VariantBlock {
                    name: "hidden",
                    patch: StylePatch {
                        h: Some(Size::Px(0.0)),
                        pad: Some(Edges::all(0.0)),
                        border_width: Some(0.0),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                }],
            ),
            rule(
                "tk_prog_track",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(10.0)),
                    radius: Some(Corners::all(999.0)),
                    bg: Some(hex(0x1E293B)),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_prog_fill",
                StylePatch {
                    w: Some(Size::Pct(0.0)),
                    h: Some(Size::Fill),
                    radius: Some(Corners::all(999.0)),
                    bg: Some(gold),
                    ..Default::default()
                },
            ),
            rule(
                "tk_prog_phase",
                StylePatch {
                    color: Some(txt),
                    font_size: Some(12.5),
                    font_weight: Some(700),
                    ..Default::default()
                },
            ),
            rule(
                "tk_prog_pct",
                StylePatch {
                    color: Some(gold),
                    font_size: Some(13.0),
                    font_weight: Some(800),
                    ..Default::default()
                },
            ),
            // ── Screenshot Carousel (full-bleed object-cover + flush bottom caption bar!) ──
            rule(
                "tk_gallery_stage",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(420.0)),
                    radius: Some(Corners::all(14.0)),
                    bg: Some(card),
                    border_color: Some(border),
                    border_width: Some(1.0),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_gallery_overlay",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    justify: Some(Justify::End),
                    ..Default::default()
                },
            ),
            rule(
                "tk_gallery_caption_bar",
                StylePatch {
                    w: Some(Size::Fill),
                    bg: Some(Color::rgba(7, 10, 17, 226)),
                    pad: Some(Edges::trbl(14.0, 20.0, 14.0, 20.0)),
                    gap: Some(4.0),
                    ..Default::default()
                },
            ),
            rule_hv(
                "tk_thumb_card",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(108.0)),
                    radius: Some(Corners::all(10.0)),
                    bg: Some(card),
                    border_color: Some(border),
                    border_width: Some(1.5),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
                Some(StylePatch {
                    border_color: Some(Color::rgba(232, 185, 73, 185)),
                    ..Default::default()
                }),
                vec![VariantBlock {
                    name: "active",
                    patch: StylePatch {
                        border_color: Some(gold),
                        border_width: Some(2.0),
                        ..Default::default()
                    },
                }],
            ),
            rule(
                "tk_thumb_overlay",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    justify: Some(Justify::End),
                    ..Default::default()
                },
            ),
            rule(
                "tk_thumb_bar",
                StylePatch {
                    w: Some(Size::Fill),
                    bg: Some(Color::rgba(7, 11, 20, 212)),
                    pad: Some(Edges::trbl(6.0, 10.0, 6.0, 10.0)),
                    ..Default::default()
                },
            ),
            rule(
                "tk_thumb_label",
                StylePatch {
                    w: Some(Size::Fill),
                    color: Some(txt),
                    font_size: Some(12.0),
                    font_weight: Some(700),
                    max_lines: Some(1),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            // ── Feature Pillars (equal height, icon badge) ──
            rule(
                "tk_pillar_card",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(122.0)),
                    bg: Some(card),
                    border_color: Some(border),
                    border_width: Some(1.0),
                    radius: Some(Corners::all(12.0)),
                    pad: Some(Edges::all(16.0)),
                    gap: Some(8.0),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_icon_badge",
                StylePatch {
                    w: Some(Size::Px(32.0)),
                    h: Some(Size::Px(32.0)),
                    radius: Some(Corners::all(8.0)),
                    bg: Some(hex_a(0xE8B949, 28)),
                    border_color: Some(hex_a(0xE8B949, 90)),
                    border_width: Some(1.0),
                    align: Some(Align::Center),
                    justify: Some(Justify::Center),
                    ..Default::default()
                },
            ),
            // ── Art-Backed Mode Cards (2-up featured row + 3-up secondary row, zero orphans!) ──
            rule_hv(
                "tk_mode_card",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(262.0)),
                    bg: Some(card),
                    border_color: Some(border),
                    border_width: Some(1.0),
                    radius: Some(Corners::all(14.0)),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
                Some(StylePatch {
                    bg: Some(card_hover),
                    border_color: Some(border_gold),
                    ..Default::default()
                }),
                vec![VariantBlock {
                    name: "compact",
                    patch: StylePatch {
                        h: Some(Size::Px(236.0)),
                        ..Default::default()
                    },
                }],
            ),
            rule(
                "tk_mode_art_box",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(134.0)),
                    bg: Some(hex(0x0A0F1A)),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_mode_art_box_sm",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(112.0)),
                    bg: Some(hex(0x0A0F1A)),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_mode_art_overlay",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Fill),
                    pad: Some(Edges::all(10.0)),
                    justify: Some(Justify::End),
                    bg: Some(Color::rgba(7, 11, 20, 68)),
                    ..Default::default()
                },
            ),
            rule(
                "tk_mode_body",
                StylePatch {
                    w: Some(Size::Fill),
                    pad: Some(Edges::trbl(12.0, 14.0, 14.0, 14.0)),
                    gap: Some(5.0),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            // ── Champion Cards (2 balanced rows of 3, equal Size::Fill widths, strict clip!) ──
            rule_hv(
                "tk_champ_card",
                StylePatch {
                    w: Some(Size::Fill),
                    h: Some(Size::Px(114.0)),
                    bg: Some(card),
                    border_color: Some(border),
                    border_width: Some(1.0),
                    radius: Some(Corners::all(12.0)),
                    pad: Some(Edges::all(12.0)),
                    gap: Some(12.0),
                    align: Some(Align::Center),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
                Some(StylePatch {
                    bg: Some(card_hover),
                    border_color: Some(hex_a(0x38BDF8, 130)),
                    ..Default::default()
                }),
                vec![],
            ),
            rule(
                "tk_champ_portrait",
                StylePatch {
                    w: Some(Size::Px(84.0)),
                    h: Some(Size::Px(84.0)),
                    radius: Some(Corners::all(10.0)),
                    border_color: Some(border_gold),
                    border_width: Some(1.5),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_champ_hook",
                StylePatch {
                    w: Some(Size::Fill),
                    color: Some(muted),
                    font_size: Some(12.0),
                    line_height: Some(16.5),
                    max_lines: Some(2),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            // ── Minimal Footer Bar ──
            rule(
                "tk_footer_bar",
                StylePatch {
                    w: Some(Size::Fill),
                    bg: Some(surface),
                    border_color: Some(border),
                    border_width: Some(1.0),
                    radius: Some(Corners::all(10.0)),
                    pad: Some(Edges::trbl(10.0, 16.0, 10.0, 16.0)),
                    align: Some(Align::Center),
                    justify: Some(Justify::Between),
                    ..Default::default()
                },
            ),
            // ── Badges & Typography ──
            rule_hv(
                "tk_pill",
                StylePatch {
                    h: Some(Size::Px(24.0)),
                    pad: Some(pad_hv(10.0, 0.0)),
                    gap: Some(5.0),
                    align: Some(Align::Center),
                    radius: Some(Corners::all(999.0)),
                    bg: Some(Color::rgba(11, 18, 32, 220)),
                    border_color: Some(border),
                    border_width: Some(1.0),
                    color: Some(muted),
                    font_size: Some(11.0),
                    font_weight: Some(700),
                    ..Default::default()
                },
                None,
                vec![
                    VariantBlock {
                        name: "live",
                        patch: StylePatch {
                            bg: Some(hex_a(0x39FF14, 34)),
                            border_color: Some(hex_a(0x39FF14, 120)),
                            color: Some(accent),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "gold",
                        patch: StylePatch {
                            bg: Some(hex_a(0xE8B949, 36)),
                            border_color: Some(hex_a(0xE8B949, 140)),
                            color: Some(gold),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "cyan",
                        patch: StylePatch {
                            bg: Some(hex_a(0x38BDF8, 34)),
                            border_color: Some(hex_a(0x38BDF8, 120)),
                            color: Some(cyan),
                            ..Default::default()
                        },
                    },
                ],
            ),
            rule(
                "tk_h1",
                StylePatch {
                    color: Some(txt),
                    font_size: Some(16.0),
                    font_weight: Some(800),
                    ..Default::default()
                },
            ),
            rule(
                "tk_h2",
                StylePatch {
                    color: Some(txt),
                    font_size: Some(15.0),
                    font_weight: Some(800),
                    ..Default::default()
                },
            ),
            rule(
                "tk_card_title",
                StylePatch {
                    w: Some(Size::Fill),
                    color: Some(txt),
                    font_size: Some(15.5),
                    font_weight: Some(800),
                    max_lines: Some(1),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule_hv(
                "tk_section_eyebrow",
                StylePatch {
                    color: Some(gold),
                    font_size: Some(11.0),
                    font_weight: Some(800),
                    tracking: Some(1.2),
                    ..Default::default()
                },
                None,
                vec![
                    VariantBlock {
                        name: "gold",
                        patch: StylePatch {
                            color: Some(gold),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "cyan",
                        patch: StylePatch {
                            color: Some(cyan),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "rose",
                        patch: StylePatch {
                            color: Some(hex(0xFB7185)),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "emerald",
                        patch: StylePatch {
                            color: Some(hex(0x34D399)),
                            ..Default::default()
                        },
                    },
                    VariantBlock {
                        name: "purple",
                        patch: StylePatch {
                            color: Some(hex(0xC084FC)),
                            ..Default::default()
                        },
                    },
                ],
            ),
            rule(
                "tk_body",
                StylePatch {
                    w: Some(Size::Fill),
                    color: Some(hex(0xD4DEEE)),
                    font_size: Some(13.0),
                    line_height: Some(19.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_muted",
                StylePatch {
                    w: Some(Size::Fill),
                    color: Some(muted),
                    font_size: Some(12.0),
                    line_height: Some(17.5),
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                },
            ),
            rule(
                "tk_muted_inline",
                StylePatch {
                    color: Some(muted),
                    font_size: Some(12.0),
                    ..Default::default()
                },
            ),
            rule(
                "tk_notice",
                StylePatch {
                    w: Some(Size::Fill),
                    bg: Some(hex_a(0x38BDF8, 22)),
                    border_color: Some(hex_a(0x38BDF8, 95)),
                    border_width: Some(1.0),
                    radius: Some(Corners::all(10.0)),
                    pad: Some(Edges::trbl(10.0, 14.0, 10.0, 14.0)),
                    color: Some(hex(0xE0F2FE)),
                    font_size: Some(12.5),
                    font_weight: Some(600),
                    ..Default::default()
                },
            ),
            rule(
                "tk_icon",
                StylePatch {
                    w: Some(Size::Px(15.0)),
                    h: Some(Size::Px(15.0)),
                    ..Default::default()
                },
            ),
            rule(
                "tk_icon_lg",
                StylePatch {
                    w: Some(Size::Px(17.0)),
                    h: Some(Size::Px(17.0)),
                    color: Some(gold),
                    ..Default::default()
                },
            ),
        ],
    }
}

fn mk_text(ui: &mut UiTree, text: &str, class: &'static str) -> NodeId {
    let n = ui.mk_text(text);
    ui.add_class(n, class);
    n
}

fn add_text(ui: &mut UiTree, parent: NodeId, text: &str, class: &'static str) -> NodeId {
    let n = mk_text(ui, text, class);
    ui.append_child(parent, n);
    n
}

fn mk_icon(ui: &mut UiTree, name: &str, class: &'static str) -> NodeId {
    let n = ui.create_node(NodeKind::Icon(name.to_string()));
    ui.add_class(n, class);
    n
}

fn mk_pill(ui: &mut UiTree, text: &str, variant: Option<&'static str>) -> NodeId {
    let row = ui.mk_row();
    ui.add_class(row, "tk_pill");
    if let Some(v) = variant {
        ui.set_variant(row, v, true);
    }
    let t = ui.mk_text(text);
    ui.append_child(row, t);
    row
}

fn add_pill(
    ui: &mut UiTree,
    parent: NodeId,
    text: &str,
    variant: Option<&'static str>,
) -> NodeId {
    let n = mk_pill(ui, text, variant);
    ui.append_child(parent, n);
    n
}

fn mk_btn(ui: &mut UiTree, icon: &str, label: &str, variant: Option<&'static str>) -> NodeId {
    let btn = ui.mk_row();
    ui.add_class(btn, "tk_btn");
    if let Some(v) = variant {
        ui.set_variant(btn, v, true);
    }
    if !icon.is_empty() {
        let ic = mk_icon(ui, icon, "tk_icon");
        ui.append_child(btn, ic);
    }
    let t = ui.mk_text(label);
    ui.append_child(btn, t);
    btn
}

fn render_mode_card(
    ui: &mut UiTree,
    parent: NodeId,
    m: &ModeCardSpec,
    img_path: &str,
    compact: bool,
    slide_idx_sig: Signal<usize>,
) {
    let card = ui.mk_col();
    ui.add_class(card, "tk_mode_card");
    if compact {
        ui.set_variant(card, "compact", true);
    }

    let art_stack = ui.create_node(NodeKind::Stack);
    ui.add_class(
        art_stack,
        if compact {
            "tk_mode_art_box_sm"
        } else {
            "tk_mode_art_box"
        },
    );
    let img = ui.create_node(NodeKind::Image(img_path.to_string()));
    ui.add_class(img, "tk_hero_img");
    ui.append_child(art_stack, img);

    let overlay = ui.mk_col();
    ui.add_class(overlay, "tk_mode_art_overlay");
    let badge_row = ui.mk_row();
    ui.add_class(badge_row, "tk_row");
    add_pill(ui, badge_row, m.players, None);
    ui.append_child(overlay, badge_row);
    ui.append_child(art_stack, overlay);
    ui.append_child(card, art_stack);

    let body = ui.mk_col();
    ui.add_class(body, "tk_mode_body");
    let tag = ui.mk_text(m.tag);
    ui.add_class(tag, "tk_section_eyebrow");
    ui.set_variant(tag, m.accent_var, true);
    ui.append_child(body, tag);
    add_text(ui, body, m.title, "tk_card_title");
    add_text(ui, body, m.summary, "tk_muted");
    ui.append_child(card, body);

    let target_slide = m.slide_idx;
    ui.set_on_press(card, move || {
        slide_idx_sig.set(target_slide);
    });
    ui.append_child(parent, card);
}

#[derive(Clone)]
struct GalleryNodes {
    stage: NodeId,
    stage_img: NodeId,
    title: NodeId,
    badge: NodeId,
    caption: NodeId,
    thumbs: Vec<NodeId>,
}

fn apply_gallery_nodes(ui: &mut UiTree, nodes: &GalleryNodes, active_slide: usize, media: &MediaPaths) {
    let slide_images = [
        media.summit_combat.as_str(),
        media.rush.as_str(),
        media.cops.as_str(),
        media.tawkathon.as_str(),
    ];
    let idx = active_slide.min(GALLERY_SLIDES.len() - 1);
    let slide = &GALLERY_SLIDES[idx];
    let img_path = slide_images[slide.image_idx].to_string();

    ui.set_text(nodes.stage_img, img_path.clone());
    ui.set_text(nodes.title, slide.title.to_string());
    ui.set_text(nodes.badge, slide.badge.to_string());
    ui.set_text(nodes.caption, slide.caption.to_string());

    let expand_img = img_path;
    let expand_title = slide.title.to_string();
    ui.set_on_press(nodes.stage, move || {
        crate::photo_viewer::open_photo_viewer(
            crate::photo_viewer::PhotoViewerItem::from_media(
                expand_img.clone(),
                Some(&expand_title),
                Some("image/jpeg"),
                Some(1280),
                Some(720),
            ),
        );
    });

    for (i, &thumb) in nodes.thumbs.iter().enumerate() {
        ui.set_variant(thumb, "active", i == idx);
    }
}

#[derive(Clone, Copy)]
struct ProgNodes {
    box_node: NodeId,
    phase: NodeId,
    pct: NodeId,
    fill: NodeId,
    left: NodeId,
    right: NodeId,
}

fn apply_progress_nodes(ui: &mut UiTree, nodes: ProgNodes, prog: Option<&InstallProgress>) {
    match prog {
        Some(p) => {
            let pct = p.percent();
            ui.set_variant(nodes.box_node, "hidden", false);
            ui.set_text(nodes.phase, p.phase_label());
            ui.set_text(nodes.pct, format!("{:.0}%", pct));
            ui.set_w_pct(nodes.fill, pct);
            ui.set_text(nodes.left, p.detail_left());
            ui.set_text(nodes.right, p.detail_right());
        }
        None => {
            ui.set_variant(nodes.box_node, "hidden", true);
            ui.set_w_pct(nodes.fill, 0.0);
        }
    }
}

pub struct TawkathonPaneProps {
    pub active_channel: Signal<String>,
    pub show_userlist: Signal<bool>,
}

pub struct TawkathonPane;

impl TawkathonPane {
    pub fn mount(props: TawkathonPaneProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: TawkathonPaneProps) -> NodeId {
        let media = ensure_media_paths();
        let status_sig = create_signal(NativeStatus::default());
        let checking_sig = create_signal(false);
        let initial_prog = tawkathon_native::active_install_progress();
        let updating_sig = create_signal(initial_prog.is_some());
        let progress_sig = create_signal::<Option<InstallProgress>>(initial_prog);
        let notice_sig = create_signal(String::new());
        let slide_idx_sig = create_signal(0usize);
        let prog_nodes: Rc<RefCell<Option<ProgNodes>>> = Rc::new(RefCell::new(None));
        let gallery_nodes: Rc<RefCell<Option<GalleryNodes>>> = Rc::new(RefCell::new(None));

        let alive = Arc::new(AtomicBool::new(true));
        let alive_drop = alive.clone();
        on_cleanup(move || {
            alive_drop.store(false, Ordering::SeqCst);
        });

        let check_updates = {
            let alive_c = alive.clone();
            move |check_remote: bool| {
                if cfg!(test) {
                    return;
                }
                checking_sig.set(true);
                let alive_bg = alive_c.clone();
                spawn_bg(move || {
                    let st = tawkathon_native::tawkathon_root()
                        .map(|r| tawkathon_native::check_status(&r, check_remote))
                        .unwrap_or_default();
                    post_ui_task(move || {
                        if alive_bg.load(Ordering::Relaxed) {
                            status_sig.set(st);
                            checking_sig.set(false);
                        }
                    });
                });
            }
        };

        check_updates(true);

        let root = el_col();
        let topbar = el_row();
        let body_host = el_col();
        let scroll_host = with_ui(|ui| {
            if !ui.has_rule("tk_root") {
                ui.register_sheet(tk_sheet());
            }
            ui.add_class(root, "tk_root");
            ui.add_class(topbar, "tk_topbar");
            ui.add_class(body_host, "tk_body_host");

            let scroll = ui.mk_scroll();
            ui.add_class(scroll, "tk_scroll");

            let left = ui.mk_row();
            ui.add_class(left, "tk_row");
            let ico = mk_icon(ui, "snowflake", "tk_icon_lg");
            let title = mk_text(ui, "Play Snowdrift", "tk_h1");
            ui.append_child(left, ico);
            ui.append_child(left, title);

            let _ = props.show_userlist;

            ui.append_child(topbar, left);
            ui.append_child(root, topbar);
            ui.append_child(body_host, scroll);
            ui.append_child(root, body_host);
            ui.append_child(parent, root);
            scroll
        });

        let prog_nodes_fx = prog_nodes.clone();
        create_effect(move || {
            let prog = progress_sig.get();
            if let Some(nodes) = *prog_nodes_fx.borrow() {
                with_ui(|ui| apply_progress_nodes(ui, nodes, prog.as_ref()));
            }
        });

        let gallery_nodes_fx = gallery_nodes.clone();
        create_effect(move || {
            let active_slide = slide_idx_sig.get();
            if let Some(nodes) = gallery_nodes_fx.borrow().as_ref() {
                with_ui(|ui| apply_gallery_nodes(ui, nodes, active_slide, media));
            }
        });

        let check_updates_fx = check_updates.clone();
        let alive_fx = alive.clone();
        let prog_nodes_mount = prog_nodes.clone();
        let gallery_nodes_mount = gallery_nodes.clone();
        create_effect(move || {
            let _ch = props.active_channel.get();
            let st = status_sig.get();
            let checking = checking_sig.get();
            let updating = updating_sig.get();
            let notice = notice_sig.get();
            let active_slide = slide_idx_sig.try_get().unwrap_or(0).min(GALLERY_SLIDES.len() - 1);

            let run_install_or_update = {
                let alive_bg = alive_fx.clone();
                move |auto_launch: bool| {
                    updating_sig.set(true);
                    progress_sig.set(Some(InstallProgress::fetching()));
                    notice_sig.set(String::new());
                    let alive_t = alive_bg.clone();
                    let do_launch = auto_launch;
                    spawn_bg(move || {
                        let alive_p = alive_t.clone();
                        let cancel = Arc::new(AtomicBool::new(false));
                        let res = tawkathon_native::install_latest_with_progress(
                            cancel,
                            move |prog| {
                                let alive_u = alive_p.clone();
                                post_ui_task(move || {
                                    if alive_u.load(Ordering::Relaxed) {
                                        progress_sig.set(Some(prog));
                                    }
                                });
                            },
                        );
                        post_ui_task(move || {
                            if !alive_t.load(Ordering::Relaxed) {
                                return;
                            }
                            updating_sig.set(false);
                            progress_sig.set(None);
                            match res {
                                Ok(new_st) => {
                                    let ver = new_st
                                        .installed_version
                                        .clone()
                                        .unwrap_or_else(|| "latest".into());
                                    status_sig.set(new_st);
                                    if do_launch {
                                        if let Err(e) = tawkathon_native::launch_standalone_window()
                                        {
                                            notice_sig.set(format!("Installed v{ver}. {e}"));
                                        } else {
                                            notice_sig.set(format!("Snowdrift v{ver} launched."));
                                        }
                                    } else {
                                        notice_sig.set(format!(
                                            "Snowdrift v{ver} installed and verified. Ready to play!"
                                        ));
                                    }
                                }
                                Err(e) => {
                                    notice_sig.set(format!("Download unavailable: {e}"));
                                }
                            }
                        });
                    });
                }
            };

            let run_launch = {
                let check_c = check_updates_fx.clone();
                let do_upd = run_install_or_update.clone();
                let alive_bg = alive_fx.clone();
                move || {
                    notice_sig.set(String::new());
                    checking_sig.set(true);
                    let alive_t = alive_bg.clone();
                    let check_after = check_c.clone();
                    let update_and_play = do_upd.clone();
                    spawn_bg(move || {
                        let fresh = tawkathon_native::tawkathon_root()
                            .map(|r| tawkathon_native::check_status(&r, true))
                            .unwrap_or_default();
                        post_ui_task(move || {
                            if !alive_t.load(Ordering::Relaxed) {
                                return;
                            }
                            checking_sig.set(false);
                            let needs_download = fresh.update_available
                                || (fresh.installed_version.is_none()
                                    && fresh.available_version.is_some());
                            status_sig.set(fresh);
                            if needs_download {
                                update_and_play(true);
                                return;
                            }
                            match tawkathon_native::launch_standalone_window() {
                                Ok(()) => {
                                    notice_sig.set("Snowdrift launched in its own window.".into());
                                    check_after(false);
                                }
                                Err(e) => notice_sig.set(e),
                            }
                        });
                    });
                }
            };

            let run_uninstall = {
                let alive_bg = alive_fx.clone();
                move || {
                    updating_sig.set(true);
                    notice_sig.set("Removing Snowdrift installation...".into());
                    let alive_t = alive_bg.clone();
                    spawn_bg(move || {
                        let res = tawkathon_native::tawkathon_root().and_then(|r| {
                            let rel = r.join("releases");
                            if rel.exists() {
                                std::fs::remove_dir_all(&rel)
                                    .map_err(|e| format!("Failed removing releases: {e}"))?;
                            }
                            Ok(tawkathon_native::check_status(&r, false))
                        });
                        post_ui_task(move || {
                            if !alive_t.load(Ordering::Relaxed) {
                                return;
                            }
                            updating_sig.set(false);
                            match res {
                                Ok(new_st) => {
                                    status_sig.set(new_st);
                                    notice_sig.set("Snowdrift uninstalled cleanly.".into());
                                }
                                Err(e) => notice_sig.set(format!("Uninstall failed: {e}")),
                            }
                        });
                    });
                }
            };

            let slide_images = [
                media.summit_combat.as_str(),
                media.rush.as_str(),
                media.cops.as_str(),
                media.tawkathon.as_str(),
            ];
            let current_slide = &GALLERY_SLIDES[active_slide];
            let current_img = slide_images[current_slide.image_idx].to_string();

            let installed = st.installed_version.is_some();
            let update_avail = st.update_available;
            let running = st.running;

            with_ui(|ui| {
                ui.clear_children(scroll_host);
                let scroll = scroll_host;

                // ── 1. EDGE-TO-EDGE FULL-BLEED CINEMATIC HERO ──
                let hero_stack = ui.create_node(NodeKind::Stack);
                ui.add_class(hero_stack, "tk_hero_stack");

                let hero_img = ui.create_node(NodeKind::Image(media.hero.clone()));
                ui.add_class(hero_img, "tk_hero_img");
                ui.append_child(hero_stack, hero_img);

                let scrim = ui.mk_col();
                ui.add_class(scrim, "tk_hero_scrim");

                let fade_mid = ui.mk_row();
                ui.add_class(fade_mid, "tk_hero_fade_mid");
                ui.append_child(scrim, fade_mid);

                let hero_bottom = ui.mk_col();
                ui.add_class(hero_bottom, "tk_hero_bottom");

                let title_and_cta = ui.mk_row();
                ui.add_class(title_and_cta, "tk_row_between");

                let brand_col = ui.mk_col();
                ui.add_class(brand_col, "tk_col_fill");
                add_text(
                    ui,
                    brand_col,
                    "SEASON 1 · ALPINE RIFT · FREE TO PLAY",
                    "tk_section_eyebrow",
                );
                add_text(ui, brand_col, "SNOWDRIFT", "tk_hero_title");
                add_text(
                    ui,
                    brand_col,
                    "5v5 Alpine MOBA · Configurable 1v1–5v5 Rush · Cops & Robbers · Tawkathon & Arcade",
                    "tk_hero_tagline",
                );
                ui.append_child(title_and_cta, brand_col);

                let cta_col = ui.mk_col();
                ui.add_class(cta_col, "tk_cta_col");

                let cta_row = ui.mk_row();
                ui.add_class(cta_row, "tk_row");

                if updating {
                    let cancel_btn = mk_btn(ui, "x", "Cancel", Some("danger"));
                    ui.set_on_press(cancel_btn, || {
                        tawkathon_native::cancel_active_install();
                    });
                    ui.append_child(cta_row, cancel_btn);
                } else if running {
                    let running_btn = mk_btn(ui, "play", "PLAYING", Some("play"));
                    ui.append_child(cta_row, running_btn);
                } else if !installed {
                    let install_btn = mk_btn(ui, "download", "INSTALL", Some("install"));
                    let do_inst = run_install_or_update.clone();
                    ui.set_on_press(install_btn, move || do_inst(false));
                    ui.append_child(cta_row, install_btn);
                } else if update_avail {
                    let upd_btn = mk_btn(ui, "download", "UPDATE & PLAY", Some("update"));
                    let do_upd = run_install_or_update.clone();
                    ui.set_on_press(upd_btn, move || do_upd(true));
                    ui.append_child(cta_row, upd_btn);

                    let play_now = mk_btn(ui, "play", "Play", None);
                    let do_play = run_launch.clone();
                    ui.set_on_press(play_now, move || do_play());
                    ui.append_child(cta_row, play_now);
                } else {
                    let play_btn = mk_btn(ui, "play", "PLAY", Some("play"));
                    let do_play = run_launch.clone();
                    ui.set_on_press(play_btn, move || do_play());
                    ui.append_child(cta_row, play_btn);
                }
                ui.append_child(cta_col, cta_row);

                let status_sub = if running {
                    "Running in standalone window".to_string()
                } else if update_avail {
                    format!(
                        "Update v{} ready to download",
                        st.available_version.as_deref().unwrap_or("new")
                    )
                } else if let Some(ver) = &st.installed_version {
                    format!("Installed ({ver}) · Ready to play")
                } else if checking {
                    "Checking latest release…".to_string()
                } else {
                    "Free download · macOS & Windows".to_string()
                };
                add_text(ui, cta_col, &status_sub, "tk_muted_inline");

                ui.append_child(title_and_cta, cta_col);
                ui.append_child(hero_bottom, title_and_cta);
                ui.append_child(scrim, hero_bottom);
                ui.append_child(hero_stack, scrim);
                ui.append_child(scroll, hero_stack);

                // Padded storefront body below the edge-to-edge hero
                let content = ui.mk_col();
                ui.add_class(content, "tk_content");
                ui.append_child(scroll, content);
                let scroll = content;

                // Inline Download / Update Progress Bar
                let pbox = ui.mk_col();
                ui.add_class(pbox, "tk_prog_box");
                let ptop = ui.mk_row();
                ui.add_class(ptop, "tk_row_between");
                let p_phase = mk_text(ui, "Preparing download…", "tk_prog_phase");
                let p_pct = mk_text(ui, "0%", "tk_prog_pct");
                ui.append_child(ptop, p_phase);
                ui.append_child(ptop, p_pct);

                let ptrack = ui.mk_row();
                ui.add_class(ptrack, "tk_prog_track");
                let pfill = ui.mk_row();
                ui.add_class(pfill, "tk_prog_fill");
                ui.append_child(ptrack, pfill);

                let pbot = ui.mk_row();
                ui.add_class(pbot, "tk_row_between");
                let p_left = mk_text(ui, "", "tk_muted_inline");
                let p_right = mk_text(ui, "", "tk_muted_inline");
                ui.append_child(pbot, p_left);
                ui.append_child(pbot, p_right);

                ui.append_child(pbox, ptop);
                ui.append_child(pbox, ptrack);
                ui.append_child(pbox, pbot);
                ui.append_child(scroll, pbox);

                let nodes = ProgNodes {
                    box_node: pbox,
                    phase: p_phase,
                    pct: p_pct,
                    fill: pfill,
                    left: p_left,
                    right: p_right,
                };
                *prog_nodes_mount.borrow_mut() = Some(nodes);
                let cur_prog = progress_sig.try_get().flatten();
                apply_progress_nodes(ui, nodes, cur_prog.as_ref());

                if !notice.is_empty() {
                    let nb = ui.mk_row();
                    ui.add_class(nb, "tk_notice");
                    let nt = ui.mk_text(notice.clone());
                    ui.append_child(nb, nt);
                    ui.append_child(scroll, nb);
                }

                // ── 2. INTERACTIVE SCREENSHOT & MODE SHOWCASE CAROUSEL ──
                let gal_hdr = ui.mk_col();
                ui.add_class(gal_hdr, "tk_col_tight");
                add_text(ui, gal_hdr, "SCREENSHOTS & SPOTLIGHT", "tk_section_eyebrow");
                add_text(ui, gal_hdr, "See Snowdrift in action", "tk_h2");
                ui.append_child(scroll, gal_hdr);

                let stage = ui.create_node(NodeKind::Stack);
                ui.add_class(stage, "tk_gallery_stage");
                let stage_img = ui.create_node(NodeKind::Image(current_img.clone()));
                ui.add_class(stage_img, "tk_hero_img");
                ui.append_child(stage, stage_img);

                let stage_overlay = ui.mk_col();
                ui.add_class(stage_overlay, "tk_gallery_overlay");
                let cap_bar = ui.mk_col();
                ui.add_class(cap_bar, "tk_gallery_caption_bar");
                let cap_top = ui.mk_row();
                ui.add_class(cap_top, "tk_row_between");
                let cap_left = ui.mk_row();
                ui.add_class(cap_left, "tk_row");
                let cap_title = add_text(ui, cap_left, current_slide.title, "tk_h2");
                let cap_badge_pill = ui.mk_row();
                ui.add_class(cap_badge_pill, "tk_pill");
                ui.set_variant(cap_badge_pill, "gold", true);
                let cap_badge_txt = ui.mk_text(current_slide.badge);
                ui.append_child(cap_badge_pill, cap_badge_txt);
                ui.append_child(cap_left, cap_badge_pill);
                ui.append_child(cap_top, cap_left);
                add_pill(ui, cap_top, "Click to expand", None);
                ui.append_child(cap_bar, cap_top);
                let cap_body = add_text(ui, cap_bar, current_slide.caption, "tk_body");
                ui.append_child(stage_overlay, cap_bar);
                ui.append_child(stage, stage_overlay);

                let expand_img = current_img.clone();
                let expand_title = current_slide.title.to_string();
                ui.set_on_press(stage, move || {
                    crate::photo_viewer::open_photo_viewer(
                        crate::photo_viewer::PhotoViewerItem::from_media(
                            expand_img.clone(),
                            Some(&expand_title),
                            Some("image/jpeg"),
                            Some(1280),
                            Some(720),
                        ),
                    );
                });
                ui.append_child(scroll, stage);

                let thumbs = ui.mk_row();
                ui.add_class(thumbs, "tk_grid_row");
                let mut thumb_nodes = Vec::with_capacity(GALLERY_SLIDES.len());
                for (i, slide) in GALLERY_SLIDES.iter().enumerate() {
                    let tcard = ui.create_node(NodeKind::Stack);
                    ui.add_class(tcard, "tk_thumb_card");
                    if i == active_slide {
                        ui.set_variant(tcard, "active", true);
                    }
                    let timg = ui.create_node(NodeKind::Image(
                        slide_images[slide.image_idx].to_string(),
                    ));
                    ui.add_class(timg, "tk_hero_img");
                    ui.append_child(tcard, timg);

                    let tov = ui.mk_col();
                    ui.add_class(tov, "tk_thumb_overlay");
                    let tbar = ui.mk_col();
                    ui.add_class(tbar, "tk_thumb_bar");
                    add_text(ui, tbar, slide.short_title, "tk_thumb_label");
                    ui.append_child(tov, tbar);
                    ui.append_child(tcard, tov);

                    ui.set_on_press(tcard, move || {
                        slide_idx_sig.set(i);
                    });
                    ui.append_child(thumbs, tcard);
                    thumb_nodes.push(tcard);
                }
                ui.append_child(scroll, thumbs);

                *gallery_nodes_mount.borrow_mut() = Some(GalleryNodes {
                    stage,
                    stage_img,
                    title: cap_title,
                    badge: cap_badge_txt,
                    caption: cap_body,
                    thumbs: thumb_nodes,
                });

                // ── 3. PLAYER-FACING FEATURE PILLARS (3 equal-width, equal-height cards) ──
                let pillars = ui.mk_row();
                ui.add_class(pillars, "tk_grid_row");
                for (ico_name, heading, desc) in [
                    (
                        "trophy",
                        "Ranked 5v5 Ladder",
                        "Alternating 3v3 bans, Match Found ready checks, seasonal tiers, and live MMR leaderboards.",
                    ),
                    (
                        "users",
                        "In-Game Parties & Queue",
                        "No voice lobby required — launch straight into Snowdrift, squad up, and find matches in one click.",
                    ),
                    (
                        "zap",
                        "High-FPS 3D Combat",
                        "Crisp alpine 3D visuals, responsive low-latency netcode, and seamless automatic updates.",
                    ),
                ] {
                    let p = ui.mk_col();
                    ui.add_class(p, "tk_pillar_card");
                    let ph = ui.mk_row();
                    ui.add_class(ph, "tk_row");
                    let badge = ui.mk_row();
                    ui.add_class(badge, "tk_icon_badge");
                    let ic = mk_icon(ui, ico_name, "tk_icon_lg");
                    ui.append_child(badge, ic);
                    ui.append_child(ph, badge);
                    add_text(ui, ph, heading, "tk_h2");
                    ui.append_child(p, ph);
                    add_text(ui, p, desc, "tk_muted");
                    ui.append_child(pillars, p);
                }
                ui.append_child(scroll, pillars);

                // ── 4. ART-BACKED GAME MODES (2-up Featured + 3-up Secondary — ZERO orphans!) ──
                let modes_hdr = ui.mk_col();
                ui.add_class(modes_hdr, "tk_col_tight");
                add_text(ui, modes_hdr, "GAME MODES", "tk_section_eyebrow");
                add_text(ui, modes_hdr, "Five ways to play inside Snowdrift", "tk_h2");
                ui.append_child(scroll, modes_hdr);

                let modes_row1 = ui.mk_row();
                ui.add_class(modes_row1, "tk_grid_row");
                for m in FEATURED_MODES {
                    render_mode_card(
                        ui,
                        modes_row1,
                        m,
                        slide_images[m.image_idx],
                        false,
                        slide_idx_sig,
                    );
                }
                ui.append_child(scroll, modes_row1);

                let modes_row2 = ui.mk_row();
                ui.add_class(modes_row2, "tk_grid_row");
                for m in EXTRA_MODES {
                    render_mode_card(
                        ui,
                        modes_row2,
                        m,
                        slide_images[m.image_idx],
                        true,
                        slide_idx_sig,
                    );
                }
                ui.append_child(scroll, modes_row2);

                // ── 5. CHAMPION ROSTER SPOTLIGHT (2 balanced rows of 3 — strict clipping, ZERO overflow!) ──
                let ch_hdr = ui.mk_col();
                ui.add_class(ch_hdr, "tk_col_tight");
                add_text(
                    ui,
                    ch_hdr,
                    "CHAMPION ROSTER · 38+ HEROES",
                    "tk_section_eyebrow",
                );
                add_text(
                    ui,
                    ch_hdr,
                    "Featured Champions of Snowdrift Summit",
                    "tk_h2",
                );
                ui.append_child(scroll, ch_hdr);

                for chunk in CHAMP_SPOTLIGHTS.chunks(3) {
                    let row = ui.mk_row();
                    ui.add_class(row, "tk_grid_row");
                    for champ in chunk {
                        let c = ui.mk_row();
                        ui.add_class(c, "tk_champ_card");

                        let pimg = ui.create_node(NodeKind::Image(
                            media.portraits[champ.portrait_idx].clone(),
                        ));
                        ui.add_class(pimg, "tk_champ_portrait");
                        ui.append_child(c, pimg);

                        let info = ui.mk_col();
                        ui.add_class(info, "tk_col_fill");
                        add_text(ui, info, champ.name, "tk_card_title");
                        let role = ui.mk_text(champ.role);
                        ui.add_class(role, "tk_section_eyebrow");
                        ui.set_variant(role, champ.role_var, true);
                        ui.append_child(info, role);
                        add_text(ui, info, champ.hook, "tk_champ_hook");
                        ui.append_child(c, info);

                        ui.append_child(row, c);
                    }
                    ui.append_child(scroll, row);
                }

                // ── 6. CLEAN MINIMAL FOOTER (Check Updates / Uninstall) ──
                let foot = ui.mk_row();
                ui.add_class(foot, "tk_footer_bar");
                let ver_label = match &st.installed_version {
                    Some(v) => format!("Snowdrift · Installed ({v}) · Auto-updated via Tawks"),
                    None => "Snowdrift · Free to play on macOS & Windows · Auto-updated via Tawks"
                        .to_string(),
                };
                add_text(ui, foot, &ver_label, "tk_muted_inline");

                let foot_actions = ui.mk_row();
                ui.add_class(foot_actions, "tk_row");
                if !updating {
                    let check_btn = mk_btn(
                        ui,
                        "refresh-cw",
                        if checking { "Checking…" } else { "Check for updates" },
                        None,
                    );
                    let chk = check_updates_fx.clone();
                    ui.set_on_press(check_btn, move || chk(true));
                    ui.append_child(foot_actions, check_btn);

                    if installed && st.installed_version.as_deref() != Some("dev-local") && !running
                    {
                        let uninst_btn = mk_btn(ui, "trash-2", "Uninstall", Some("danger"));
                        let do_u = run_uninstall.clone();
                        ui.set_on_press(uninst_btn, move || do_u());
                        ui.append_child(foot_actions, uninst_btn);
                    }
                }
                ui.append_child(foot, foot_actions);
                ui.append_child(scroll, foot);
            });
        });

        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_snowdrift_storefront_cards_have_zero_text_overflow_and_balanced_rows() {
        forma_core::reset_runtime();
        forma_core::reset_ui();
        let ch = create_signal("Play Snowdrift".to_string());
        let ul = create_signal(true);
        let root = TawkathonPane::mount(TawkathonPaneProps {
            active_channel: ch,
            show_userlist: ul,
        });
        with_ui(|ui| {
            ui.root = Some(root);
            forma_core::compute_layout(ui, 1080.0, 900.0, &forma_core::ApproxTextMeasurer);

            // Every banner/gallery/mode/thumbnail image MUST have Overflow::Clip so forma-render
            // renders full-bleed object-cover with zero black pillarbox bars.
            let cover_imgs: Vec<_> = ui
                .nodes
                .values()
                .filter(|n| n.classes.iter().any(|&c| c == "tk_hero_img"))
                .collect();
            assert!(cover_imgs.len() >= 11, "expected hero + stage + 4 thumbs + 5 mode arts");
            for img in cover_imgs {
                assert_eq!(
                    img.style.overflow,
                    Overflow::Clip,
                    "Every Play Snowdrift banner/gallery image must use Overflow::Clip for object-cover"
                );
            }

            // Every Champion card and Mode card must strictly contain all descendant text horizontally!
            let cards: Vec<(NodeId, forma_core::Rect)> = ui
                .nodes
                .iter()
                .filter(|(_, n)| {
                    n.classes
                        .iter()
                        .any(|&c| c == "tk_champ_card" || c == "tk_mode_card" || c == "tk_pillar_card")
                })
                .map(|(id, n)| (id, n.rect))
                .collect();
            assert_eq!(cards.len(), 14, "3 pillars + 5 modes + 6 champion cards");

            fn collect_descendants(ui: &UiTree, id: NodeId, out: &mut Vec<NodeId>) {
                for &c in &ui.nodes[id].children {
                    out.push(c);
                    collect_descendants(ui, c, out);
                }
            }

            for (card_id, crect) in &cards {
                assert!(
                    crect.w >= 260.0,
                    "Storefront card {:?} must expand cleanly (got {:.1}px)",
                    ui.nodes[*card_id].classes,
                    crect.w
                );
                let mut desc = Vec::new();
                collect_descendants(ui, *card_id, &mut desc);
                for cid in desc {
                    let n = &ui.nodes[cid];
                    if let NodeKind::Text(ref txt) = n.kind {
                        assert!(
                            n.rect.x + n.rect.w <= crect.x + crect.w + 1.5,
                            "Text {:?} ({:.1}..{:.1}) overflowed card ({:.1}..{:.1})",
                            txt,
                            n.rect.x,
                            n.rect.x + n.rect.w,
                            crect.x,
                            crect.x + crect.w
                        );
                    }
                }
            }
            // Clicking a thumbnail must NOT reset scroll position!
            let scroll_id = ui
                .nodes
                .iter()
                .find(|(_, n)| matches!(n.kind, NodeKind::Scroll { .. }))
                .map(|(id, _)| id)
                .expect("scroll container");
            if let NodeKind::Scroll { scroll_y, .. } = &mut ui.nodes[scroll_id].kind {
                *scroll_y = 420.0;
            }
            let thumb_cb = ui
                .nodes
                .values()
                .filter(|n| n.classes.iter().any(|&c| c == "tk_thumb_card"))
                .nth(2)
                .and_then(|n| n.on_press.clone())
                .expect("thumbnail click handler");
            drop(thumb_cb); // verify click outside with_ui below
        });
        let thumb_cb = with_ui(|ui| {
            ui.nodes
                .values()
                .filter(|n| n.classes.iter().any(|&c| c == "tk_thumb_card"))
                .nth(2)
                .and_then(|n| n.on_press.clone())
                .expect("thumbnail click handler")
        });
        thumb_cb();
        with_ui(|ui| {
            let scroll_y = ui
                .nodes
                .values()
                .find_map(|n| match n.kind {
                    NodeKind::Scroll { scroll_y, .. } => Some(scroll_y),
                    _ => None,
                })
                .expect("scroll container after click");
            assert_eq!(
                scroll_y, 420.0,
                "Clicking a thumbnail or mode card must preserve scroll_y without jumping to top"
            );
        });
    }
}
