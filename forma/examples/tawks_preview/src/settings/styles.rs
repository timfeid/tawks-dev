//! Settings modal stylesheet rules (`set::*`).

use forma_core::{
    with_ui, Align, Color, Corners, Edges, FontFamily, Justify, LoopAnim, Overflow, Size,
    StylePatch, StyleRule, StyleSheet, VariantBlock,
};

pub(super) fn ensure_settings_styles() {
    if with_ui(|ui| ui.has_rule("set::overlay")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "set::overlay",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                bg: Some(Color::rgb(13, 13, 13)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::shell",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                bg: Some(Color::rgb(13, 13, 13)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sidebar",
            base: StylePatch {
                w: Some(Size::Pct(40.0)),
                h: Some(Size::Fill),
                bg: Some(Color::rgb(24, 24, 24)),
                pad: Some(Edges::trbl(61.0, 16.0, 24.0, 16.0)),
                align: Some(Align::End),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    w: Some(Size::Fill),
                    align: Some(Align::Stretch),
                    pad: Some(Edges::trbl(18.0, 16.0, 28.0, 16.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::sidebar_inner",
            base: StylePatch {
                w: Some(Size::Px(272.0)),
                gap: Some(13.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    w: Some(Size::Fill),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::split_divider",
            base: StylePatch {
                w: Some(Size::Px(0.0)),
                h: Some(Size::Fill),
                bg: Some(Color::rgba(0, 0, 0, 0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sidebar_title",
            base: StylePatch {
                font_size: Some(16.0),
                font_weight: Some(600),
                tracking: Some(0.8),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::mode_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(6.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::mode_pill",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(5.0, 8.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 8)),
                color: Some(Color::rgb(161, 161, 170)),
                font_size: Some(11.0),
                font_weight: Some(600),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 16)),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgba(57, 255, 20, 32)),
                    color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::group_wrap",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::group_hdr",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.0),
                font_weight: Some(500),
                tracking: Some(0.4),
                color: Some(Color::rgba(255, 255, 255, 128)),
                pad: Some(Edges::trbl(2.0, 0.0, 8.0, 0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::nav_item",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(37.0)),
                pad: Some(Edges::xy(0.0, 10.0)),
                radius: Some(Corners::all(6.0)),
                border_widths: Some(Edges::trbl(0.0, 0.0, 1.0, 0.0)),
                border_color: Some(Color::rgb(29, 27, 27)),
                gap: Some(8.0),
                align: Some(Align::Center),
                color: Some(Color::rgb(244, 244, 245)),
                font_size: Some(14.0),
                font_weight: Some(500),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(38, 38, 38, 140)),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.98),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgb(38, 38, 38)),
                    color: Some(Color::rgb(255, 255, 255)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::nav_ico",
            base: StylePatch {
                w: Some(Size::Px(20.0)),
                h: Some(Size::Px(20.0)),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ver_footer_row",
            base: StylePatch {
                gap: Some(4.0),
                align: Some(Align::Center),
                pad: Some(Edges::trbl(14.0, 0.0, 4.0, 0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ver_footer",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(11.0),
                color: Some(Color::rgba(255, 255, 255, 90)),
                ..Default::default()
            },
            hover: Some(StylePatch {
                color: Some(Color::rgba(255, 255, 255, 160)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::dpdf_box",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(8.0),
                pad: Some(Edges::all(12.0)),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::dpdf_model_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(10.0),
                pad: Some(Edges::xy(8.0, 10.0)),
                radius: Some(Corners::all(8.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                bg: Some(Color::rgba(255, 255, 255, 5)),
                border_color: Some(Color::rgba(255, 255, 255, 14)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "selected",
                patch: StylePatch {
                    bg: Some(Color::rgba(57, 255, 20, 18)),
                    border_color: Some(Color::rgba(57, 255, 20, 90)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::dpdf_info",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::dpdf_actions",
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
            class: "set::dpdf_badge",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(11.0),
                color: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "warn",
                patch: StylePatch {
                    color: Some(Color::rgb(251, 146, 60)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::main_col",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                bg: Some(Color::rgb(13, 13, 13)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::main_hdr_wrap",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgb(13, 13, 13)),
                pad: Some(Edges::trbl(58.0, 0.0, 14.0, 24.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    pad: Some(Edges::trbl(0.0, 16.0, 8.0, 16.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::main_scroll",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                bg: Some(Color::rgb(13, 13, 13)),
                pad: Some(Edges::trbl(10.0, 24.0, 32.0, 24.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    pad: Some(Edges::trbl(13.0, 16.0, 32.0, 16.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::main_footer_wrap",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgb(13, 13, 13)),
                border_widths: Some(Edges::trbl(1.0, 0.0, 0.0, 0.0)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                pad: Some(Edges::trbl(0.0, 24.0, 14.0, 24.0)),
                gap: Some(0.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    pad: Some(Edges::trbl(0.0, 16.0, 12.0, 16.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::page_col",
            base: StylePatch {
                w: Some(Size::Fill),
                max_w: Some(720.0),
                gap: Some(16.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    gap: Some(20.0),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::page_hdr",
            base: StylePatch {
                w: Some(Size::Fill),
                max_w: Some(744.0),
                align: Some(Align::Start),
                justify: Some(Justify::Between),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::page_title_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(10.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    gap: Some(0.0),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::page_title",
            base: StylePatch {
                font_size: Some(20.0),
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
            class: "set::page_desc",
            base: StylePatch {
                font_size: Some(14.0),
                color: Some(Color::rgb(163, 163, 163)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "compact",
                patch: StylePatch {
                    font_size: Some(14.0),
                    line_height: Some(20.0),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::mob_top_bar",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(52.0)),
                pad: Some(Edges::trbl(0.0, 0.0, 0.0, 0.0)),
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
            class: "set::mob_hdr_spacer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(31.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::mob_icon_btn",
            base: StylePatch {
                w: Some(Size::Px(28.0)),
                h: Some(Size::Px(36.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::TRANSPARENT),
                color: Some(Color::rgb(212, 212, 216)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 16)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::mob_top_title",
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
            class: "set::mob_btn_ico",
            base: StylePatch {
                w: Some(Size::Px(15.0)),
                h: Some(Size::Px(15.0)),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::close_col",
            base: StylePatch {
                align: Some(Align::Center),
                gap: Some(4.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::close_btn",
            base: StylePatch {
                w: Some(Size::Px(36.0)),
                h: Some(Size::Px(36.0)),
                radius: Some(Corners::all(6.0)),
                border_color: Some(Color::rgb(38, 38, 38)),
                border_width: Some(1.0),
                bg: Some(Color::rgb(13, 13, 13)),
                color: Some(Color::rgb(212, 212, 216)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 20)),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.93),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sec_hdr",
            base: StylePatch {
                font_size: Some(12.0),
                font_weight: Some(500),
                tracking: Some(0.6),
                color: Some(Color::rgb(163, 163, 163)),
                pad: Some(Edges::all(0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::radio_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(12.0),
                pad: Some(Edges::xy(4.0, 2.0)),
                align: Some(Align::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::radio_outer",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                radius: Some(Corners::all(999.0)),
                border_color: Some(Color::rgba(255, 255, 255, 58)),
                border_width: Some(1.5),
                bg: Some(Color::TRANSPARENT),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                border_color: Some(Color::rgba(255, 255, 255, 110)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.92),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "on",
                patch: StylePatch {
                    border_color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::radio_dot",
            base: StylePatch {
                w: Some(Size::Px(7.0)),
                h: Some(Size::Px(7.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::TRANSPARENT),
                scale: Some(0.01),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "on",
                patch: StylePatch {
                    bg: Some(Color::rgb(57, 255, 20)),
                    scale: Some(1.0),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::opt_grid_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::opt_grid",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(12.0),
                align: Some(Align::Stretch),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::opt_card",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fit),
                pad: Some(Edges::xy(12.0, 14.0)),
                gap: Some(12.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 4)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Start),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 9)),
                border_color: Some(Color::rgba(255, 255, 255, 52)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.985),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgba(16, 185, 129, 18)),
                    border_color: Some(Color::rgba(16, 185, 129, 153)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::opt_ico",
            base: StylePatch {
                w: Some(Size::Px(18.0)),
                h: Some(Size::Px(18.0)),
                color: Some(Color::rgb(163, 163, 163)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    color: Some(Color::rgb(52, 211, 153)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::opt_text_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::opt_title",
            base: StylePatch {
                w: Some(Size::Fill),
                font_size: Some(13.5),
                font_weight: Some(500),
                color: Some(Color::rgb(245, 245, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::opt_hint",
            base: StylePatch {
                w: Some(Size::Fill),
                font_size: Some(12.0),
                color: Some(Color::rgb(138, 138, 146)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ns_grid",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(4.0)),
                gap: Some(4.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(0, 0, 0, 76)),
                align: Some(Align::Stretch),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ns_btn",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(8.0, 8.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::TRANSPARENT),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 13)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    bg: Some(Color::rgba(255, 255, 255, 26)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::ns_bars",
            base: StylePatch {
                h: Some(Size::Px(12.0)),
                gap: Some(2.0),
                align: Some(Align::End),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ns_bar_1",
            base: StylePatch {
                w: Some(Size::Px(4.0)),
                h: Some(Size::Px(4.0)),
                radius: Some(Corners::all(1.5)),
                bg: Some(Color::rgba(255, 255, 255, 26)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "filled",
                    patch: StylePatch {
                        bg: Some(Color::rgb(163, 163, 163)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "active",
                    patch: StylePatch {
                        bg: Some(Color::rgb(52, 211, 153)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::ns_bar_2",
            base: StylePatch {
                w: Some(Size::Px(4.0)),
                h: Some(Size::Px(8.0)),
                radius: Some(Corners::all(1.5)),
                bg: Some(Color::rgba(255, 255, 255, 26)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "filled",
                    patch: StylePatch {
                        bg: Some(Color::rgb(163, 163, 163)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "active",
                    patch: StylePatch {
                        bg: Some(Color::rgb(52, 211, 153)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::ns_bar_3",
            base: StylePatch {
                w: Some(Size::Px(4.0)),
                h: Some(Size::Px(12.0)),
                radius: Some(Corners::all(1.5)),
                bg: Some(Color::rgba(255, 255, 255, 26)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "filled",
                    patch: StylePatch {
                        bg: Some(Color::rgb(163, 163, 163)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "active",
                    patch: StylePatch {
                        bg: Some(Color::rgb(52, 211, 153)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::ns_lbl",
            base: StylePatch {
                font_size: Some(12.0),
                font_weight: Some(500),
                color: Some(Color::rgb(163, 163, 163)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    color: Some(Color::WHITE),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::card_divider",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(1.0)),
                bg: Some(Color::rgba(255, 255, 255, 13)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::test_btn",
            base: StylePatch {
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(13, 13, 13)),
                border_color: Some(Color::rgb(38, 38, 38)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 20)),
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
            class: "set::out_vol_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(12.0),
                align: Some(Align::End),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::opt_head",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(7.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_hit",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(18.0)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_stack",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(18.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_knob_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(0.0, 14.0, 0.0, 0.0)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_track",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(6.0)),
                pad: Some(Edges::trbl(0.0, 14.0, 0.0, 0.0)),
                radius: Some(Corners::all(999.0)),
                overflow: Some(Overflow::Clip),
                bg: Some(Color::rgba(255, 255, 255, 26)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_fill",
            base: StylePatch {
                w: Some(Size::Pct(50.0)),
                h: Some(Size::Fill),
                radius: Some(Corners::new(999.0, 0.0, 0.0, 999.0)),
                bg: Some(Color::rgb(57, 255, 20)),
                animate_ms: Some(60.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_fill_cap",
            base: StylePatch {
                w: Some(Size::Px(7.0)),
                h: Some(Size::Fill),
                bg: Some(Color::rgb(57, 255, 20)),
                animate_ms: Some(60.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::slider_knob",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(12, 12, 15)),
                border_color: Some(Color::rgb(57, 255, 20)),
                border_width: Some(2.0),
                animate_ms: Some(60.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                scale: Some(1.16),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(1.06),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::mic_pill",
            base: StylePatch {
                pad: Some(Edges::xy(4.0, 10.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                align: Some(Align::Center),
                animate_ms: Some(120.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "open",
                patch: StylePatch {
                    bg: Some(Color::rgba(16, 185, 129, 36)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::mic_dot",
            base: StylePatch {
                w: Some(Size::Px(6.0)),
                h: Some(Size::Px(6.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(113, 113, 122)),
                animate_ms: Some(100.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "open",
                patch: StylePatch {
                    bg: Some(Color::rgb(52, 211, 153)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::mic_meter_stack",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(12.0)),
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
            class: "set::mic_meter_fill",
            base: StylePatch {
                w: Some(Size::Pct(0.0)),
                h: Some(Size::Fill),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(113, 113, 122)),
                animate_ms: Some(60.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "open",
                patch: StylePatch {
                    bg: Some(Color::rgb(16, 185, 129)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::mic_tick",
            base: StylePatch {
                w: Some(Size::Px(2.0)),
                h: Some(Size::Fill),
                radius: Some(Corners::all(2.0)),
                bg: Some(Color::rgb(250, 204, 21)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::select_menu",
            base: StylePatch {
                min_w: Some(260.0),
                max_h: Some(260.0),
                pad: Some(Edges::all(4.0)),
                gap: Some(2.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(10, 10, 12)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "wide",
                patch: StylePatch {
                    w: Some(Size::Px(696.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::select_list",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::select_opt",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(7.0, 10.0)),
                gap: Some(8.0),
                radius: Some(Corners::all(6.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Start),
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
                    bg: Some(Color::rgba(255, 255, 255, 16)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::select_chk_slot",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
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
            class: "set::select_chk",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::select_opt_lbl",
            base: StylePatch {
                font_size: Some(14.0),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    color: Some(Color::WHITE),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::select_chev",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::err_text",
            base: StylePatch {
                font_size: Some(12.0),
                color: Some(Color::rgb(248, 113, 113)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::voice_mute_banner",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(11.0, 14.0)),
                gap: Some(12.0),
                align: Some(Align::Center),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgba(245, 158, 11, 28)),
                border_color: Some(Color::rgba(245, 158, 11, 88)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::voice_mute_ico",
            base: StylePatch {
                w: Some(Size::Px(18.0)),
                h: Some(Size::Px(18.0)),
                color: Some(Color::rgb(251, 191, 36)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::voice_mute_title",
            base: StylePatch {
                font_size: Some(13.0),
                font_weight: Some(600),
                color: Some(Color::rgb(254, 243, 199)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::voice_mute_sub",
            base: StylePatch {
                font_size: Some(12.0),
                color: Some(Color::rgba(253, 230, 138, 210)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sub_panel",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(16.0)),
                gap: Some(10.0),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgba(0, 0, 0, 90)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::select_box",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(38.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(13, 13, 13)),
                border_color: Some(Color::rgb(38, 38, 38)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                border_color: Some(Color::rgba(255, 255, 255, 48)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ticker_preview",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(32.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                gap: Some(12.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgb(0, 0, 0)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ticker_chip",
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
            class: "set::ticker_team",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(11.5),
                font_weight: Some(700),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ticker_meta",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(11.0),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::esc_lbl",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.0),
                font_weight: Some(600),
                color: Some(Color::rgb(113, 113, 122)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::kbd_row",
            base: StylePatch {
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
            class: "set::kbd_cap",
            base: StylePatch {
                h: Some(Size::Px(24.0)),
                min_w: Some(24.0),
                pad: Some(Edges::xy(0.0, 5.25)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 15)),
                border_color: Some(Color::rgba(255, 255, 255, 38)),
                border_width: Some(1.0),
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.9),
                font_weight: Some(500),
                color: Some(Color::rgb(229, 229, 229)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "tactile",
                    patch: StylePatch {
                        h: Some(Size::Px(26.0)),
                        min_w: Some(26.0),
                        pad: Some(Edges::xy(0.0, 7.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgb(34, 36, 44)),
                        border_color: Some(Color::rgba(255, 255, 255, 58)),
                        border_widths: Some(Edges::trbl(1.0, 1.0, 3.0, 1.0)),
                        font_weight: Some(700),
                        color: Some(Color::rgb(244, 244, 250)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "lit",
                    patch: StylePatch {
                        bg: Some(Color::rgba(57, 255, 20, 44)),
                        border_color: Some(Color::rgb(57, 255, 20)),
                        border_widths: Some(Edges::trbl(2.0, 1.0, 1.0, 1.0)),
                        color: Some(Color::rgb(220, 255, 210)),
                        scale: Some(0.96),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::sc_not_set",
            base: StylePatch {
                font_size: Some(12.0),
                color: Some(Color::rgb(115, 115, 115)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sc_actions",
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
            class: "set::sc_btn",
            base: StylePatch {
                min_w: Some(128.0),
                h: Some(Size::Px(32.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgb(13, 13, 13)),
                border_color: Some(Color::rgb(38, 38, 38)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::End),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 18)),
                border_color: Some(Color::rgba(255, 255, 255, 56)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "recording",
                patch: StylePatch {
                    border_color: Some(Color::rgb(57, 255, 20)),
                    bg: Some(Color::rgba(57, 255, 20, 18)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::sc_btn_txt",
            base: StylePatch {
                font_size: Some(12.5),
                color: Some(Color::rgb(228, 228, 231)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "mobile",
                    patch: StylePatch {
                        font_size: Some(13.5),
                        font_weight: Some(600),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "reset",
                    patch: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(500),
                        color: Some(Color::rgb(163, 163, 163)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::sc_undo_btn",
            base: StylePatch {
                w: Some(Size::Px(32.0)),
                h: Some(Size::Px(32.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::TRANSPARENT),
                color: Some(Color::rgb(161, 161, 170)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(130.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 18)),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.92),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sc_conflict_btn",
            base: StylePatch {
                h: Some(Size::Px(32.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                border_color: Some(Color::rgba(255, 255, 255, 36)),
                border_width: Some(1.0),
                font_size: Some(12.5),
                font_weight: Some(500),
                color: Some(Color::rgb(244, 244, 245)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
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
            class: "set::sc_cancel_btn",
            base: StylePatch {
                h: Some(Size::Px(32.0)),
                pad: Some(Edges::xy(0.0, 10.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::TRANSPARENT),
                font_size: Some(12.5),
                color: Some(Color::rgb(161, 161, 170)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 14)),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sc_footer_row",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(12.0, 0.0, 2.0, 0.0)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sc_footer_btn",
            base: StylePatch {
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                gap: Some(8.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::TRANSPARENT),
                color: Some(Color::rgb(212, 212, 216)),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 16)),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "disabled",
                patch: StylePatch {
                    opacity: Some(0.42),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::sc_ico_sm",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::card",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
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
            class: "set::card_hdr",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(14.0, 20.0)),
                gap: Some(12.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    pad: Some(Edges::xy(12.0, 21.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::card_ico",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                color: Some(Color::rgb(212, 212, 216)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::card_sep",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(1.0)),
                bg: Some(Color::rgba(255, 255, 255, 13)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::card_ico_box",
            base: StylePatch {
                w: Some(Size::Px(32.0)),
                h: Some(Size::Px(32.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 14)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                color: Some(Color::rgb(212, 212, 216)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::card_hdr_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(0.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::card_title",
            base: StylePatch {
                font_size: Some(14.0),
                font_weight: Some(600),
                color: Some(Color::rgb(250, 250, 250)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "mobile",
                    patch: StylePatch {
                        line_height: Some(20.0),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "tight",
                    patch: StylePatch {
                        line_height: Some(20.0),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::card_sub",
            base: StylePatch {
                font_size: Some(12.0),
                color: Some(Color::rgb(120, 120, 130)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "mobile",
                    patch: StylePatch {
                        line_height: Some(16.0),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "tight",
                    patch: StylePatch {
                        line_height: Some(16.0),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::card_body",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(14.0, 20.0)),
                gap: Some(15.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "mobile",
                patch: StylePatch {
                    pad: Some(Edges::trbl(22.0, 20.0, 20.0, 20.0)),
                    gap: Some(20.0),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::voice_mode_body",
            base: StylePatch {
                pad: Some(Edges::xy(17.0, 20.0)),
                gap: Some(18.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::mic_test_panel",
            base: StylePatch {
                pad: Some(Edges::xy(13.0, 14.0)),
                gap: Some(10.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::desktop_card_body",
            base: StylePatch {
                pad: Some(Edges::xy(20.0, 21.0)),
                gap: Some(20.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::card_body_flush",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(0.0)),
                gap: Some(0.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::err_card_row",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(66.0)),
                pad: Some(Edges::xy(0.0, 16.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::flush_row",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(12.0, 20.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::kv_mono",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.0),
                color: Some(Color::rgb(163, 163, 163)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::compact_list",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::gk_list",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(18.0, 17.0, 4.0, 17.0)),
                gap: Some(11.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::row",
            base: StylePatch {
                w: Some(Size::Fill),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                gap: Some(14.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::row_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::field_col",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(5.5),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sound_row_wrap",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(0.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sound_trail",
            base: StylePatch {
                gap: Some(12.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sound_play_btn",
            base: StylePatch {
                w: Some(Size::Px(32.0)),
                h: Some(Size::Px(32.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::TRANSPARENT),
                color: Some(Color::rgb(212, 212, 216)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 16)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sound_pick_btn",
            base: StylePatch {
                h: Some(Size::Px(32.0)),
                pad: Some(Edges::xy(0.0, 10.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 16)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::row_title",
            base: StylePatch {
                font_size: Some(13.5),
                font_weight: Some(500),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "clip",
                    patch: StylePatch {
                        w: Some(Size::Fill),
                        overflow: Some(Overflow::Clip),
                        font_size: Some(13.8),
                        font_weight: Some(400),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "sm",
                    patch: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        font_weight: Some(400),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "sm_med",
                    patch: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        font_weight: Some(500),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::row_hint",
            base: StylePatch {
                font_size: Some(12.0),
                color: Some(Color::rgb(115, 115, 115)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "tight",
                    patch: StylePatch {
                        font_size: Some(12.0),
                        line_height: Some(16.0),
                        color: Some(Color::rgb(115, 115, 115)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "clip",
                    patch: StylePatch {
                        w: Some(Size::Px(228.0)),
                        line_height: Some(19.0),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::chk_row",
            base: StylePatch {
                w: Some(Size::Fill),
                align: Some(Align::Start),
                gap: Some(12.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "indent",
                patch: StylePatch {
                    pad: Some(Edges::trbl(0.0, 0.0, 0.0, 28.0)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::chk_box",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                radius: Some(Corners::all(4.0)),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 40)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "on",
                patch: StylePatch {
                    bg: Some(Color::rgb(57, 255, 20)),
                    border_color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::chk_ico",
            base: StylePatch {
                w: Some(Size::Px(12.0)),
                h: Some(Size::Px(12.0)),
                color: Some(Color::rgb(9, 9, 11)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::switch_track",
            base: StylePatch {
                w: Some(Size::Px(32.0)),
                h: Some(Size::Px(18.4)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(38, 38, 42)),
                pad: Some(Edges::all(1.2)),
                align: Some(Align::Center),
                justify: Some(Justify::Start),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(52, 52, 55)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "on",
                patch: StylePatch {
                    bg: Some(Color::rgb(57, 255, 20)),
                    justify: Some(Justify::End),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::switch_thumb",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(228, 228, 231)),
                animate_ms: Some(160.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "on",
                patch: StylePatch {
                    bg: Some(Color::rgb(12, 12, 14)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::choice_row",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(8.0),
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
            class: "set::choice_pill",
            base: StylePatch {
                pad: Some(Edges::xy(6.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
                border_width: Some(1.0),
                color: Some(Color::rgb(212, 212, 216)),
                font_size: Some(12.5),
                font_weight: Some(600),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 20)),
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
                    bg: Some(Color::rgba(57, 255, 20, 28)),
                    border_color: Some(Color::rgb(57, 255, 20)),
                    color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::input",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(16, 16, 20)),
                border_color: Some(Color::rgba(255, 255, 255, 36)),
                border_width: Some(1.0),
                font_size: Some(13.0),
                color: Some(Color::rgb(250, 250, 250)),
                animate_ms: Some(150.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: Some(StylePatch {
                border_color: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            }),
            variants: vec![],
        },
        StyleRule {
            class: "set::btn_primary",
            base: StylePatch {
                pad: Some(Edges::xy(8.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(57, 255, 20)),
                color: Some(Color::rgb(9, 9, 11)),
                font_size: Some(13.0),
                font_weight: Some(700),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(90, 255, 60)),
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
            class: "set::btn_sec",
            base: StylePatch {
                pad: Some(Edges::xy(8.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 14)),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
                border_width: Some(1.0),
                color: Some(Color::rgb(244, 244, 245)),
                font_size: Some(13.0),
                font_weight: Some(600),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(255, 255, 255, 24)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.97),
                ..Default::default()
            }),
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "mobile",
                    patch: StylePatch {
                        h: Some(Size::Px(36.0)),
                        pad: Some(Edges::xy(8.0, 12.0)),
                        gap: Some(6.0),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        font_size: Some(13.8),
                        bg: Some(Color::rgb(39, 39, 42)),
                        border_width: Some(0.0),
                        color: Some(Color::rgb(250, 250, 250)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "sm",
                    patch: StylePatch {
                        h: Some(Size::Px(32.0)),
                        pad: Some(Edges::xy(6.0, 11.0)),
                        font_size: Some(12.5),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::btn_danger",
            base: StylePatch {
                pad: Some(Edges::xy(8.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(244, 63, 94, 32)),
                border_color: Some(Color::rgba(244, 63, 94, 110)),
                border_width: Some(1.0),
                color: Some(Color::rgb(253, 164, 175)),
                font_size: Some(13.0),
                font_weight: Some(600),
                animate_ms: Some(140.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(244, 63, 94, 52)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::keycap",
            base: StylePatch {
                pad: Some(Edges::xy(4.0, 9.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 12)),
                border_color: Some(Color::rgba(255, 255, 255, 36)),
                border_width: Some(1.0),
                font_family: Some(FontFamily::Mono),
                font_size: Some(11.5),
                font_weight: Some(700),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::empty_box",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(36.0, 24.0)),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgba(255, 255, 255, 5)),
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
            variants: vec![],
        },
        StyleRule {
            class: "set::status_badge",
            base: StylePatch {
                pad: Some(Edges::xy(3.0, 9.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(57, 255, 20, 32)),
                color: Some(Color::rgb(57, 255, 20)),
                font_family: Some(FontFamily::Mono),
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
            class: "set::note_ok",
            base: StylePatch {
                font_size: Some(12.5),
                color: Some(Color::rgb(110, 231, 183)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_card",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(12.0)),
                gap: Some(8.0),
                bg: Some(Color::rgb(13, 14, 19)),
                border_color: Some(Color::rgba(255, 255, 255, 24)),
                border_width: Some(1.0),
                radius: Some(Corners::all(10.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_hdr",
            base: StylePatch {
                w: Some(Size::Fill),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                gap: Some(8.0),
                wrap: Some(true),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_legend",
            base: StylePatch {
                gap: Some(10.0),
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
            class: "set::scope_leg_item",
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
            class: "set::scope_dot_raw",
            base: StylePatch {
                w: Some(Size::Px(7.0)),
                h: Some(Size::Px(7.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(251, 113, 133)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_dot_clean",
            base: StylePatch {
                w: Some(Size::Px(7.0)),
                h: Some(Size::Px(7.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_dot_spk",
            base: StylePatch {
                w: Some(Size::Px(7.0)),
                h: Some(Size::Px(7.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(56, 189, 248)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_leg_txt",
            base: StylePatch {
                font_size: Some(11.0),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_db_txt",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.5),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_canvas",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(104.0)),
                radius: Some(Corners::all(8.0)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::scope_pills",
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
            class: "set::scope_pill",
            base: StylePatch {
                pad: Some(Edges::xy(3.0, 8.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                border_color: Some(Color::rgba(255, 255, 255, 20)),
                border_width: Some(1.0),
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.5),
                font_weight: Some(600),
                color: Some(Color::rgb(180, 180, 190)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "active",
                    patch: StylePatch {
                        bg: Some(Color::rgba(57, 255, 20, 26)),
                        border_color: Some(Color::rgba(57, 255, 20, 110)),
                        color: Some(Color::rgb(134, 255, 108)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "cyan",
                    patch: StylePatch {
                        bg: Some(Color::rgba(56, 189, 248, 24)),
                        border_color: Some(Color::rgba(56, 189, 248, 105)),
                        color: Some(Color::rgb(125, 211, 252)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "warn",
                    patch: StylePatch {
                        bg: Some(Color::rgba(244, 63, 94, 28)),
                        border_color: Some(Color::rgba(244, 63, 94, 120)),
                        color: Some(Color::rgb(253, 164, 175)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::scope_seg",
            base: StylePatch {
                gap: Some(2.0),
                pad: Some(Edges::all(2.0)),
                radius: Some(Corners::all(7.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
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
            class: "set::scope_seg_btn",
            base: StylePatch {
                pad: Some(Edges::xy(3.0, 8.0)),
                radius: Some(Corners::all(5.0)),
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.5),
                font_weight: Some(600),
                color: Some(Color::rgb(161, 161, 170)),
                ..Default::default()
            },
            hover: Some(StylePatch {
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "on",
                patch: StylePatch {
                    bg: Some(Color::rgba(57, 255, 20, 32)),
                    color: Some(Color::rgb(134, 255, 108)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::ptt_keycap_btn",
            base: StylePatch {
                h: Some(Size::Px(34.0)),
                min_w: Some(74.0),
                pad: Some(Edges::xy(0.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(32, 34, 42)),
                border_color: Some(Color::rgba(255, 255, 255, 62)),
                border_widths: Some(Edges::trbl(1.0, 1.0, 4.0, 1.0)),
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.5),
                font_weight: Some(700),
                color: Some(Color::rgb(244, 244, 250)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                animate_ms: Some(90.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(42, 45, 56)),
                border_color: Some(Color::rgba(255, 255, 255, 92)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.96),
                border_widths: Some(Edges::trbl(2.0, 1.0, 1.0, 1.0)),
                ..Default::default()
            }),
            focus: None,
            variants: vec![VariantBlock {
                name: "held",
                patch: StylePatch {
                    bg: Some(Color::rgba(57, 255, 20, 46)),
                    border_color: Some(Color::rgb(57, 255, 20)),
                    border_widths: Some(Edges::trbl(2.0, 1.0, 1.0, 1.0)),
                    color: Some(Color::rgb(220, 255, 210)),
                    scale: Some(0.96),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::sound_wave_canvas",
            base: StylePatch {
                w: Some(Size::Px(104.0)),
                h: Some(Size::Px(28.0)),
                radius: Some(Corners::all(6.0)),
                border_color: Some(Color::rgba(255, 255, 255, 18)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                border_color: Some(Color::rgba(57, 255, 20, 110)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sound_wave_mini",
            base: StylePatch {
                w: Some(Size::Px(72.0)),
                h: Some(Size::Px(22.0)),
                radius: Some(Corners::all(5.0)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::timeline_canvas",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(32.0)),
                radius: Some(Corners::all(6.0)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tl_axis",
            base: StylePatch {
                w: Some(Size::Fill),
                justify: Some(Justify::Between),
                pad: Some(Edges::xy(0.0, 4.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tl_lbl",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.0),
                color: Some(Color::rgb(138, 138, 148)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::perf_canvas",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(82.0)),
                radius: Some(Corners::all(8.0)),
                border_color: Some(Color::rgba(255, 255, 255, 18)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // Authentic 1:1 Tawks "Other people's looks" preview matching `ChatPane.forma` & `LobbyPane.forma`
        StyleRule {
            class: "set::lk_grid",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(12.0),
                align: Some(Align::Stretch),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::lk_chat_pane",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::all(12.0)),
                gap: Some(10.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgb(10, 10, 10)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                justify: Some(Justify::Between),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::lk_chat_msg_box",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(10.0, 10.0)),
                gap: Some(12.0),
                radius: Some(Corners::all(6.0)),
                align: Some(Align::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "styled",
                    patch: StylePatch {
                        bg: Some(Color::rgba(20, 25, 34, 170)),
                        border_color: Some(Color::rgba(56, 189, 248, 51)),
                        border_width: Some(1.0),
                        radius: Some(Corners::all(10.0)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "animated",
                    patch: StylePatch {
                        bg: Some(Color::rgba(20, 25, 34, 195)),
                        border_color: Some(Color::rgba(56, 189, 248, 92)),
                        border_width: Some(1.0),
                        radius: Some(Corners::all(10.0)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::lk_tag_row",
            base: StylePatch {
                w: Some(Size::Fill),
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
            class: "set::lk_tag",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(10.0),
                font_weight: Some(600),
                tracking: Some(0.6),
                color: Some(Color::rgb(138, 138, 148)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "live",
                patch: StylePatch {
                    color: Some(Color::rgb(57, 255, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::lk_av_img",
            base: StylePatch {
                w: Some(Size::Px(36.0)),
                h: Some(Size::Px(36.0)),
                radius: Some(Corners::all(8.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::lk_chat_name",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(13.0),
                font_weight: Some(500),
                color: Some(Color::rgba(255, 255, 255, 153)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "styled",
                    patch: StylePatch {
                        font_weight: Some(700),
                        color: Some(Color::rgb(232, 121, 249)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "animated",
                    patch: StylePatch {
                        font_weight: Some(700),
                        color: Some(Color::rgb(232, 121, 249)),
                        loop_anim: Some(LoopAnim::Pulse),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::lk_flair_pill",
            base: StylePatch {
                pad: Some(Edges::xy(1.0, 6.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(168, 85, 247, 36)),
                border_color: Some(Color::rgba(168, 85, 247, 85)),
                border_width: Some(1.0),
                font_family: Some(FontFamily::Mono),
                font_size: Some(9.5),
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
            class: "set::lk_chat_body",
            base: StylePatch {
                font_size: Some(14.0),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // Exact `LobbyPane.forma` `.stage_tile` (square-rounded avatar + `radius: 12` ring + dark `#00000066` bottom caption)
        StyleRule {
            class: "set::lk_seat_tile",
            base: StylePatch {
                w: Some(Size::Px(220.0)),
                radius: Some(Corners::all(6.0)),
                overflow: Some(Overflow::Clip),
                bg: Some(Color::rgb(24, 24, 27)),
                border_color: Some(Color::rgba(255, 255, 255, 16)),
                border_width: Some(1.0),
                justify: Some(Justify::Between),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "styled",
                    patch: StylePatch {
                        border_color: Some(Color::rgba(57, 255, 20, 102)),
                        border_width: Some(1.0),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "animated",
                    patch: StylePatch {
                        border_color: Some(Color::rgb(57, 255, 20)),
                        border_width: Some(2.0),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::lk_seat_center",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(12.0, 10.0, 8.0, 10.0)),
                gap: Some(6.0),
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
            class: "set::lk_seat_ring",
            base: StylePatch {
                pad: Some(Edges::all(3.0)),
                radius: Some(Corners::all(12.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                border_color: Some(Color::rgba(0, 0, 0, 0)),
                border_width: Some(2.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "styled",
                    patch: StylePatch {
                        border_color: Some(Color::rgb(192, 132, 252)),
                        bg: Some(Color::rgba(192, 132, 252, 26)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "animated",
                    patch: StylePatch {
                        border_color: Some(Color::rgb(57, 255, 20)),
                        bg: Some(Color::rgba(57, 255, 20, 26)),
                        loop_anim: Some(LoopAnim::Pulse),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::lk_seat_av",
            base: StylePatch {
                w: Some(Size::Px(48.0)),
                h: Some(Size::Px(48.0)),
                radius: Some(Corners::all(8.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::lk_seat_caption",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(7.0, 10.0)),
                gap: Some(6.0),
                bg: Some(Color::rgba(0, 0, 0, 102)),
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
            class: "set::lk_speak_dot",
            base: StylePatch {
                w: Some(Size::Px(8.0)),
                h: Some(Size::Px(8.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(255, 255, 255, 77)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "styled",
                    patch: StylePatch {
                        bg: Some(Color::rgb(57, 255, 20)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "animated",
                    patch: StylePatch {
                        bg: Some(Color::rgb(57, 255, 20)),
                        loop_anim: Some(LoopAnim::Pulse),
                        ..Default::default()
                    },
                },
            ],
        },
        // Authentic Tawks TopTicker Preview (matches `BotTicker.forma` 1:1!)
        StyleRule {
            class: "set::tk_bar",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(34.0)),
                pad: Some(Edges::xy(0.0, 10.0)),
                gap: Some(14.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(0, 0, 0)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "compact",
                    patch: StylePatch {
                        h: Some(Size::Px(28.0)),
                        gap: Some(10.0),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "single",
                    patch: StylePatch {
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::tk_track",
            base: StylePatch {
                gap: Some(14.0),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "compact",
                patch: StylePatch {
                    gap: Some(10.0),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::tk_item",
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
            class: "set::tk_side",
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
            class: "set::tk_logo",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tk_team_bar",
            base: StylePatch {
                w: Some(Size::Px(3.0)),
                h: Some(Size::Px(9.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tk_live_dot",
            base: StylePatch {
                w: Some(Size::Px(6.0)),
                h: Some(Size::Px(6.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(239, 68, 68)),
                loop_anim: Some(LoopAnim::Pulse),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tk_score",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.5),
                font_weight: Some(700),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tk_team",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.5),
                font_weight: Some(400),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tk_status",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.0),
                color: Some(Color::rgb(180, 180, 190)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::tk_prog_track",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(2.0)),
                radius: Some(Corners::all(2.0)),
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
            class: "set::tk_prog_fill",
            base: StylePatch {
                h: Some(Size::Fill),
                bg: Some(Color::rgb(57, 255, 20)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // Mechanical Solari Split-Flap Ticker Tiles (exact in-place JetBrains Mono + logo width so settling has ZERO jump!)
        StyleRule {
            class: "set::flap_group",
            base: StylePatch {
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
            class: "set::flap_cell",
            base: StylePatch {
                w: Some(Size::Fit),
                h: Some(Size::Px(18.0)),
                radius: Some(Corners::all(2.0)),
                bg: Some(Color::rgb(22, 24, 31)),
                border_color: Some(Color::rgba(255, 255, 255, 30)),
                border_widths: Some(Edges::trbl(0.5, 0.0, 1.0, 0.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "compact",
                    patch: StylePatch {
                        h: Some(Size::Px(16.0)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "logo",
                    patch: StylePatch {
                        w: Some(Size::Px(14.0)),
                        h: Some(Size::Px(16.0)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "logo_compact",
                    patch: StylePatch {
                        w: Some(Size::Px(14.0)),
                        h: Some(Size::Px(15.0)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "score",
                    patch: StylePatch {
                        bg: Some(Color::rgb(30, 33, 44)),
                        border_color: Some(Color::rgba(255, 255, 255, 52)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "live",
                    patch: StylePatch {
                        bg: Some(Color::rgb(18, 30, 22)),
                        border_color: Some(Color::rgba(57, 255, 20, 68)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "flipping",
                    patch: StylePatch {
                        bg: Some(Color::rgb(34, 38, 50)),
                        border_color: Some(Color::rgba(57, 255, 20, 120)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "settled",
                    patch: StylePatch {
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        border_color: Some(Color::rgba(0, 0, 0, 0)),
                        border_widths: Some(Edges::all(0.0)),
                        animate_ms: Some(140.0),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::flap_char",
            base: StylePatch {
                font_family: Some(FontFamily::Mono),
                font_size: Some(12.5),
                font_weight: Some(400),
                color: Some(Color::rgb(255, 255, 255)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "score",
                    patch: StylePatch {
                        font_weight: Some(700),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "dim",
                    patch: StylePatch {
                        font_size: Some(12.0),
                        font_weight: Some(400),
                        color: Some(Color::rgb(180, 180, 190)),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "flipping",
                    patch: StylePatch {
                        color: Some(Color::rgb(205, 255, 190)),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::flap_seam_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::flap_seam",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(1.5)),
                bg: Some(Color::rgba(0, 0, 0, 210)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::overlay_stage",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(220.0)),
                radius: Some(Corners::all(10.0)),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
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
            class: "set::overlay_canvas",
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
            class: "set::ov_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::all(14.0)),
                align: Some(Align::Start),
                justify: Some(Justify::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "right",
                    patch: StylePatch {
                        align: Some(Align::End),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "bottom",
                    patch: StylePatch {
                        justify: Some(Justify::End),
                        ..Default::default()
                    },
                },
                VariantBlock {
                    name: "center",
                    patch: StylePatch {
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                },
            ],
        },
        StyleRule {
            class: "set::ov_card",
            base: StylePatch {
                w: Some(Size::Px(204.0)),
                pad: Some(Edges::all(9.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgba(14, 16, 22, 232)),
                border_color: Some(Color::rgba(57, 255, 20, 110)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::ov_toast",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(5.0, 8.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(7.0)),
                bg: Some(Color::rgba(57, 255, 20, 26)),
                border_color: Some(Color::rgba(57, 255, 20, 96)),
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
            class: "set::ov_sp_row",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(3.0, 6.0)),
                gap: Some(7.0),
                radius: Some(Corners::all(6.0)),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "talking",
                patch: StylePatch {
                    bg: Some(Color::rgba(57, 255, 20, 20)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "set::ov_chat_box",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(5.0, 7.0)),
                gap: Some(2.0),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::overlay_hotspots_col",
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
            class: "set::overlay_hotspots_row",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Pct(50.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::overlay_quad",
            base: StylePatch {
                w: Some(Size::Pct(50.0)),
                h: Some(Size::Fill),
                bg: Some(Color::rgba(0, 0, 0, 0)),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(57, 255, 20, 12)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                bg: Some(Color::rgba(57, 255, 20, 24)),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "set::sc_tester_bar",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(10.0, 14.0)),
                gap: Some(10.0),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgb(16, 18, 24)),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
                border_width: Some(1.0),
                align: Some(Align::Center),
                justify: Some(Justify::Between),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    border_color: Some(Color::rgba(57, 255, 20, 120)),
                    bg: Some(Color::rgba(57, 255, 20, 14)),
                    ..Default::default()
                },
            }],
        },
    ];
    with_ui(|ui| ui.register_sheet(StyleSheet { rules }));
}

