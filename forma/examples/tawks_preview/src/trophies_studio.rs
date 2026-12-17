//! 1:1 Native Forma `Medals`, `Trophies` (Interactive 3D Trophy Studio powered by `arcade_3d`),
//! and `Keepsakes` (`Medals | Trophies | Keepsakes` unified awards surface matching `tawks.app`).

use crate::arcade_3d::{Camera3D, Scene3D, Vec3};
use forma_core::{
    create_effect, create_signal, el_button, el_canvas, el_col, el_icon, el_input, el_row,
    el_scroll, el_text, update_canvas_rgba, with_ui, Align, Color, Corners, Edges, FontFamily,
    Justify, NodeId, Overflow, Signal, Size, StylePatch, StyleRule, StyleSheet, VariantBlock,
};

pub struct AwardsView;

pub struct AwardsViewProps {
    pub active_channel: Signal<String>,
    pub show_userlist: Signal<bool>,
}

fn ensure_awards_styles() {
    if with_ui(|ui| ui.has_rule("aw::pane")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "aw::pane",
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
            class: "aw::top_bar",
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
            class: "aw::pill_wrap",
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
            class: "aw::tab",
            base: StylePatch {
                pad: Some(Edges::xy(6.0, 16.0)),
                radius: Some(Corners::all(999.0)),
                font_size: Some(13.0),
                font_weight: Some(600),
                color: Some(Color::rgb(161, 161, 170)),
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
                    bg: Some(Color::rgb(57, 255, 20)),
                    color: Some(Color::rgb(9, 9, 11)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "aw::scroll",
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
            class: "aw::body",
            base: StylePatch {
                w: Some(Size::Fill),
                max_w: Some(820.0),
                gap: Some(16.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "aw::hdr_row",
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
            class: "aw::hdr_ico",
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
            class: "aw::hdr_title",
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
            class: "aw::sub",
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
            class: "aw::studio_card",
            base: StylePatch {
                w: Some(Size::Fill),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 20)),
                border_width: Some(1.0),
                radius: Some(Corners::all(16.0)),
                pad: Some(Edges::all(20.0)),
                gap: Some(16.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "aw::studio_split",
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
            class: "aw::stage_box",
            base: StylePatch {
                w: Some(Size::Px(340.0)),
                h: Some(Size::Px(360.0)),
                radius: Some(Corners::all(12.0)),
                overflow: Some(Overflow::Clip),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
                border_width: Some(1.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "aw::controls",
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
            class: "aw::sec_lbl",
            base: StylePatch {
                font_size: Some(13.0),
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
            class: "aw::preset_grid",
            base: StylePatch {
                w: Some(Size::Fill),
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
            class: "aw::preset_btn",
            base: StylePatch {
                w: Some(Size::Px(102.0)),
                pad: Some(Edges::xy(10.0, 8.0)),
                radius: Some(Corners::all(10.0)),
                bg: Some(Color::rgba(255, 255, 255, 8)),
                border_color: Some(Color::rgba(255, 255, 255, 22)),
                border_width: Some(1.0),
                color: Some(Color::rgb(228, 228, 231)),
                font_size: Some(12.0),
                font_weight: Some(600),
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
            variants: vec![VariantBlock {
                name: "active",
                patch: StylePatch {
                    border_color: Some(Color::rgb(57, 255, 20)),
                    bg: Some(Color::rgba(57, 255, 20, 22)),
                    color: Some(Color::rgb(255, 255, 255)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "aw::part_pill",
            base: StylePatch {
                pad: Some(Edges::xy(5.0, 11.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 10)),
                color: Some(Color::rgb(161, 161, 170)),
                font_size: Some(12.0),
                font_weight: Some(700),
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
                    bg: Some(Color::rgb(57, 255, 20)),
                    color: Some(Color::rgb(9, 9, 11)),
                    ..Default::default()
                },
            }],
        },
        StyleRule {
            class: "aw::medal_row",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::xy(12.0, 16.0)),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_color: Some(Color::rgba(255, 255, 255, 18)),
                border_width: Some(1.0),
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
            class: "aw::badge",
            base: StylePatch {
                pad: Some(Edges::xy(3.0, 9.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(57, 255, 20, 26)),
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
    ];
    with_ui(|ui| ui.register_sheet(StyleSheet { rules }));
}

fn render_trophy_3d(preset: &str, finish: &str, w: u32, h: u32) -> Vec<u8> {
    let mut f = Scene3D::new(w, h);
    f.sun_dir = Vec3::new(0.55, 0.72, 0.42).norm();
    f.fill_sky(
        [0.08, 0.09, 0.11],
        [0.12, 0.13, 0.16],
        [0.16, 0.17, 0.21],
        [0.07, 0.08, 0.10],
        0.72,
    );
    let cam = Camera3D::look_at(
        Vec3::new(0.0, 2.35, 5.4),
        Vec3::new(0.0, 1.45, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        34.0,
        w,
        h,
    );

    let metal: [f32; 3] = match finish {
        "Silver" => [0.83, 0.86, 0.90],
        "Bronze" => [0.73, 0.48, 0.27],
        "Neon" => [0.22, 1.0, 0.08],
        "Glass" => [0.57, 0.88, 0.96],
        _ => [0.92, 0.72, 0.23], // Gold
    };
    let metal_hi = [
        (metal[0] * 1.15).min(1.0),
        (metal[1] * 1.15).min(1.0),
        (metal[2] * 1.15).min(1.0),
    ];
    let accent: [f32; 3] = match preset {
        "Halo" | "Clear Cut" => [0.22, 0.74, 0.97],
        "Afterglow" => [0.93, 0.28, 0.60],
        "Iron Puck" => [0.13, 0.83, 0.93],
        "Ascent" => [0.22, 1.0, 0.08],
        _ => [0.80, 0.14, 0.19], // Classic Founders crimson band
    };

    // Marble pedestal base
    f.box_lit(
        &cam,
        Vec3::new(0.0, 0.17, 0.0),
        Vec3::new(0.82, 0.17, 0.82),
        [0.17, 0.18, 0.21],
        [0.24, 0.25, 0.29],
        1.0,
    );
    f.box_lit(
        &cam,
        Vec3::new(0.0, 0.42, 0.0),
        Vec3::new(0.62, 0.08, 0.62),
        [0.24, 0.25, 0.29],
        [0.31, 0.32, 0.37],
        1.0,
    );
    // Plaque front plate
    f.box_lit(
        &cam,
        Vec3::new(0.0, 0.17, 0.83),
        Vec3::new(0.46, 0.09, 0.02),
        [0.85, 0.68, 0.24],
        [0.95, 0.78, 0.34],
        1.0,
    );

    // Stem / Riser
    f.cylinder_lit(&cam, Vec3::new(0.0, 0.50, 0.0), 0.34, 0.14, 14, metal, metal_hi);
    f.cylinder_lit(&cam, Vec3::new(0.0, 0.64, 0.0), 0.14, 0.72, 14, metal, metal_hi);

    // Main body shape per preset
    match preset {
        "Halo" => {
            f.octahedron_lit(&cam, Vec3::new(0.0, 2.0, 0.0), 0.72, 0.72, 0.72, metal, false);
            f.glow_3d(&cam, Vec3::new(0.0, 2.0, 0.0), 0.9, accent, 0.35);
        }
        "Title Belt" => {
            f.box_lit(&cam, Vec3::new(0.0, 1.70, 0.0), Vec3::new(1.1, 0.35, 0.18), [0.11, 0.11, 0.13], [0.16, 0.16, 0.19], 1.0);
            f.box_lit(&cam, Vec3::new(0.0, 1.70, 0.0), Vec3::new(0.55, 0.42, 0.22), metal, metal_hi, 1.0);
            f.box_lit(&cam, Vec3::new(0.0, 1.71, 0.23), Vec3::new(0.22, 0.17, 0.03), accent, accent, 1.0);
        }
        "Iron Puck" => {
            f.cylinder_lit(&cam, Vec3::new(0.0, 1.42, 0.0), 0.72, 0.36, 18, [0.10, 0.12, 0.15], [0.16, 0.19, 0.24]);
            f.cylinder_lit(&cam, Vec3::new(0.0, 1.78, 0.0), 0.66, 0.08, 18, accent, accent);
        }
        _ => {
            // Classic Founders Cup / Laureate / Afterglow / Ascent chalice + lid + spire
            f.cylinder_lit(&cam, Vec3::new(0.0, 1.32, 0.0), 0.44, 0.26, 16, metal, metal_hi);
            f.cylinder_lit(&cam, Vec3::new(0.0, 1.58, 0.0), 0.64, 0.68, 18, metal, metal_hi);
            // Accent band around cup
            f.cylinder_lit(&cam, Vec3::new(0.0, 2.02, 0.0), 0.66, 0.14, 18, accent, accent);
            // Handles
            f.box_lit(&cam, Vec3::new(-0.75, 1.85, 0.0), Vec3::new(0.13, 0.27, 0.07), metal, metal_hi, 1.0);
            f.box_lit(&cam, Vec3::new(0.75, 1.85, 0.0), Vec3::new(0.13, 0.27, 0.07), metal, metal_hi, 1.0);
            // Domed lid + finial spire
            f.cylinder_lit(&cam, Vec3::new(0.0, 2.26, 0.0), 0.56, 0.22, 16, metal, metal_hi);
            f.octahedron_lit(&cam, Vec3::new(0.0, 2.66, 0.0), 0.14, 0.28, 0.14, metal_hi, false);
        }
    }
    f.glow_3d(&cam, Vec3::new(0.0, 2.0, 0.4), 1.2, metal_hi, 0.18);
    f.px
}

impl AwardsView {
    #[allow(dead_code)]
    pub fn mount(props: AwardsViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: AwardsViewProps) -> NodeId {
        ensure_awards_styles();
        let active_channel = props.active_channel;
        let _show_userlist = props.show_userlist;
        let reload_sig = create_signal(0u64);

        // Trophy studio signals
        let preset_sig = create_signal("Founders Cup".to_string());
        let part_sig = create_signal("Body".to_string());
        let finish_sig = create_signal("Gold".to_string());
        let trim_sig = create_signal("Silver".to_string());
        let plaque_name_sig = create_signal(String::new());
        let plaque_line_sig = create_signal(String::new());
        let plaque_font_sig = create_signal("cinzel".to_string());
        let selected_trophy_id = create_signal(String::new());
        let trophy_detail_sig: forma_core::Signal<Option<serde_json::Value>> = create_signal(None);
        let my_trophies_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let trophy_catalog_sig: forma_core::Signal<Option<serde_json::Value>> = create_signal(None);

        // Medals signals
        let medal_tab_sig = create_signal("browse".to_string());
        let medal_search_sig = create_signal(String::new());
        let medal_rarity_sig = create_signal("ALL".to_string());
        let selected_medal_key = create_signal(String::new());
        let medal_progress_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let medal_pins_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let medal_holders_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());

        // Keepsakes signals
        let keepsakes_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let maker_kind_sig = create_signal(String::new());
        let maker_sources_sig: forma_core::Signal<Vec<serde_json::Value>> = create_signal(Vec::new());
        let maker_design_sig = create_signal("classic".to_string());
        let ks_detail_sig: forma_core::Signal<Option<serde_json::Value>> = create_signal(None);

        let pane = el_col();
        let top_bar = el_row();
        let pill_wrap = el_row();
        let tab_medals = el_button("Medals");
        let tab_trophies = el_button("Trophies");
        let tab_keepsakes = el_button("Keepsakes");
        let scroll = el_scroll();
        let body = el_col();

        let trophy_canvas_key = "awards-trophy-3d".to_string();
        update_canvas_rgba(
            trophy_canvas_key.clone(),
            340,
            360,
            render_trophy_3d("Founders Cup", "Gold", 340, 360),
        );

        with_ui(|ui| {
            ui.add_class(pane, "aw::pane");
            ui.add_class(top_bar, "aw::top_bar");
            ui.add_class(pill_wrap, "aw::pill_wrap");
            ui.add_class(tab_medals, "aw::tab");
            ui.add_class(tab_trophies, "aw::tab");
            ui.add_class(tab_keepsakes, "aw::tab");
            ui.add_class(scroll, "aw::scroll");
            ui.add_class(body, "aw::body");
            ui.set_on_press(tab_medals, move || active_channel.set("Medals".into()));
            ui.set_on_press(tab_trophies, move || active_channel.set("Trophies".into()));
            ui.set_on_press(tab_keepsakes, move || active_channel.set("Keepsakes".into()));
            ui.append_child(pill_wrap, tab_medals);
            ui.append_child(pill_wrap, tab_trophies);
            ui.append_child(pill_wrap, tab_keepsakes);
            ui.append_child(top_bar, pill_wrap);
            ui.append_child(scroll, body);
            ui.append_child(pane, top_bar);
            ui.append_child(pane, scroll);
            ui.append_child(parent, pane);
        });

        let milestones = crate::shell_data::load_milestones();
        let milestones_rc = std::rc::Rc::new(milestones);

        // Background loader for user medals progress, showcase pins, trophies, and keepsakes
        create_effect(move || {
            let _rev = reload_sig.get();
            let ch = active_channel.get();
            if cfg!(test) {
                return;
            }
            let ks_target = if ch == "Keepsake" {
                crate::keepsake_target_id()
            } else {
                String::new()
            };
            forma_core::spawn_bg(move || {
                let prog = crate::stack::fetch_milestone_progress_user()
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default();
                let pins = crate::stack::fetch_milestone_showcase_pins()
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default();
                let tcat = crate::stack::fetch_trophy_catalog();
                let tmine = crate::stack::fetch_trophy_mine()
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default();
                let kmine = crate::stack::fetch_keepsakes_mine()
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default();
                let kdet = if !ks_target.is_empty() {
                    crate::stack::fetch_keepsake_get(&ks_target)
                } else {
                    None
                };
                forma_core::post_ui_task(move || {
                    medal_progress_sig.set(prog);
                    medal_pins_sig.set(pins);
                    trophy_catalog_sig.set(tcat);
                    my_trophies_sig.set(tmine);
                    keepsakes_sig.set(kmine);
                    if kdet.is_some() {
                        ks_detail_sig.set(kdet);
                    }
                });
            });
        });

        create_effect(move || {
            let ch = active_channel.get();
            let cur_preset = preset_sig.get();
            let cur_part = part_sig.get();
            let cur_finish = finish_sig.get();
            let cur_trim = trim_sig.get();
            let cur_font = plaque_font_sig.get();
            let sel_tid = selected_trophy_id.get();
            let tdetail = trophy_detail_sig.get();
            let my_trophies = my_trophies_sig.get();
            let tcat = trophy_catalog_sig.get();

            let mtab = medal_tab_sig.get();
            let mq = medal_search_sig.get().trim().to_ascii_lowercase();
            let mrar = medal_rarity_sig.get();
            let sel_mkey = selected_medal_key.get();
            let mprog = medal_progress_sig.get();
            let mpins = medal_pins_sig.get();
            let mholders = medal_holders_sig.get();

            let ks_list = keepsakes_sig.get();
            let mkind = maker_kind_sig.get();
            let msources = maker_sources_sig.get();
            let mdesign = maker_design_sig.get();
            let ks_det = ks_detail_sig.get();

            let tk = trophy_canvas_key.clone();
            let ms = milestones_rc.clone();

            let is_mob = forma_core::is_mobile_viewport();
            let (tw, th) = if is_mob { (300u32, 300u32) } else { (340u32, 360u32) };
            update_canvas_rgba(
                tk.clone(),
                tw,
                th,
                render_trophy_3d(&cur_preset, &cur_finish, tw, th),
            );

            with_ui(|ui| {
                ui.set_variant(tab_medals, "active", ch == "Medals");
                ui.set_variant(tab_trophies, "active", ch == "Trophies");
                ui.set_variant(tab_keepsakes, "active", ch == "Keepsakes" || ch == "Keepsake");
                ui.set_variant(scroll, "mobile", is_mob);
                ui.clear_children(body);
            });

            let hrow = el_row();
            let hico = el_icon(if ch == "Trophies" {
                "trophy"
            } else if ch == "Keepsakes" || ch == "Keepsake" {
                "sparkles"
            } else {
                "medal"
            });
            let htitle = el_text("Medals and trophies");
            let hsub = el_text(if ch == "Trophies" {
                "Design a trophy, mint it with tickets, then put it up as the prize at a Cup with your group."
            } else if ch == "Keepsakes" || ch == "Keepsake" {
                "Posters, cards and wraps you made."
            } else {
                "Earn medals by playing. Show off your best four."
            });
            with_ui(|ui| {
                ui.add_class(hrow, "aw::hdr_row");
                ui.add_class(hico, "aw::hdr_ico");
                ui.add_class(htitle, "aw::hdr_title");
                ui.add_class(hsub, "aw::sub");
                ui.append_child(hrow, hico);
                ui.append_child(hrow, htitle);
                ui.append_child(body, hrow);
                ui.append_child(body, hsub);
            });

            if ch == "Trophies" {
                let mint_price = tcat
                    .as_ref()
                    .and_then(|c| c.get("base_price").or_else(|| c.get("mint_price")).and_then(|v| v.as_i64()))
                    .unwrap_or(15);
                let studio = el_col();
                let st_title = el_text("Build a trophy");
                let st_sub = el_text("Designing is free. You pay once, when you mint.");
                let split = if is_mob { el_col() } else { el_row() };
                let stage_box = el_col();
                let stage_canvas = el_canvas(tk, tw, th);
                let controls = el_col();

                let p_lbl = el_text("Start from");
                let p_grid = el_row();
                let presets = [
                    "Founders Cup",
                    "Halo",
                    "Title Belt",
                    "Clear Cut",
                    "Afterglow",
                    "Laureate",
                    "Iron Puck",
                    "Ascent",
                ];
                let preset_nodes: Vec<(NodeId, String)> = presets
                    .iter()
                    .map(|&name| (el_button(name), name.to_string()))
                    .collect();

                let parts_lbl = el_text(format!("Parts · {cur_part}"));
                let parts_row = el_row();
                let parts = ["Body", "Base", "Riser", "Sides", "Topper"];
                let part_nodes: Vec<(NodeId, String)> = parts
                    .iter()
                    .map(|&name| (el_button(name), name.to_string()))
                    .collect();

                let fin_lbl = el_text("Finish & Second Metal");
                let fin_row = el_row();
                let finishes = ["Gold", "Silver", "Bronze", "Glass", "Neon"];
                let fin_nodes: Vec<(NodeId, String)> = finishes
                    .iter()
                    .map(|&name| (el_button(name), name.to_string()))
                    .collect();

                let trim_row = el_row();
                let trim_nodes: Vec<(NodeId, String)> = finishes
                    .iter()
                    .map(|&name| (el_button(format!("Trim: {name}")), name.to_string()))
                    .collect();

                let plq_lbl = el_text("Plaque engraving");
                let plq_name = el_input();
                let plq_line = el_input();
                let font_row = el_row();
                let mint_btn = el_button(format!("Mint trophy ({mint_price} tickets)"));

                with_ui(|ui| {
                    ui.add_class(studio, "aw::studio_card");
                    ui.add_class(st_title, "aw::sec_lbl");
                    ui.add_class(st_sub, "aw::sub");
                    ui.add_class(split, "aw::studio_split");
                    ui.add_class(stage_box, "aw::stage_box");
                    ui.add_class(controls, "aw::controls");
                    ui.add_class(p_lbl, "aw::sec_lbl");
                    ui.add_class(p_grid, "aw::preset_grid");
                    ui.add_class(parts_lbl, "aw::sec_lbl");
                    ui.add_class(parts_row, "aw::preset_grid");
                    ui.add_class(fin_lbl, "aw::sec_lbl");
                    ui.add_class(fin_row, "aw::preset_grid");
                    ui.add_class(trim_row, "aw::preset_grid");
                    ui.add_class(plq_lbl, "aw::sec_lbl");
                    ui.bind_input(plq_name, plaque_name_sig);
                    ui.bind_input(plq_line, plaque_line_sig);
                    ui.set_placeholder(plq_name, "Trophy title (required)".into());
                    ui.set_placeholder(plq_line, "Optional engraving line".into());
                    ui.add_class(font_row, "aw::preset_grid");
                    ui.add_class(mint_btn, "aw::preset_btn");
                    ui.set_variant(mint_btn, "active", true);

                    for (b, name) in preset_nodes {
                        ui.add_class(b, "aw::preset_btn");
                        ui.set_variant(b, "active", name == cur_preset);
                        let n_c = name.clone();
                        ui.set_on_press(b, move || preset_sig.set(n_c.clone()));
                        ui.append_child(p_grid, b);
                    }
                    for (b, name) in part_nodes {
                        ui.add_class(b, "aw::part_pill");
                        ui.set_variant(b, "active", name == cur_part);
                        let n_c = name.clone();
                        ui.set_on_press(b, move || part_sig.set(n_c.clone()));
                        ui.append_child(parts_row, b);
                    }
                    for (b, name) in fin_nodes {
                        ui.add_class(b, "aw::part_pill");
                        ui.set_variant(b, "active", name == cur_finish);
                        let n_c = name.clone();
                        ui.set_on_press(b, move || finish_sig.set(n_c.clone()));
                        ui.append_child(fin_row, b);
                    }
                    for (b, name) in trim_nodes {
                        ui.add_class(b, "aw::part_pill");
                        ui.set_variant(b, "active", name == cur_trim);
                        let n_c = name.clone();
                        ui.set_on_press(b, move || trim_sig.set(n_c.clone()));
                        ui.append_child(trim_row, b);
                    }
                    for &(fid, flbl) in &[("cinzel", "Cinzel"), ("jost", "Jost"), ("oswald", "Oswald")] {
                        let fb = ui.create_button(flbl);
                        let f_s = fid.to_string();
                        ui.add_class(fb, "aw::part_pill");
                        ui.set_variant(fb, "active", cur_font == fid);
                        ui.set_on_press(fb, move || plaque_font_sig.set(f_s.clone()));
                        ui.append_child(font_row, fb);
                    }
                    let pr_c = cur_preset.clone();
                    let fn_c = cur_finish.clone();
                    let tr_c = cur_trim.clone();
                    let ft_c = cur_font.clone();
                    ui.set_on_press(mint_btn, move || {
                        let nm = plaque_name_sig.try_get().unwrap_or_default();
                        if nm.trim().is_empty() {
                            crate::tawks_runtime::toast_info("Enter a trophy title before minting.");
                            return;
                        }
                        let ln = plaque_line_sig.try_get().unwrap_or_default();
                        let design = serde_json::json!({
                            "preset": pr_c.to_ascii_lowercase().replace(' ', "_"),
                            "finish": fn_c.to_ascii_lowercase(),
                            "trim": tr_c.to_ascii_lowercase(),
                            "font": ft_c,
                        });
                        forma_core::spawn_bg(move || {
                            let res = crate::stack::mint_trophy(
                                &design,
                                nm.trim(),
                                if ln.trim().is_empty() { None } else { Some(ln.trim()) },
                                Some(mint_price),
                            );
                            forma_core::post_ui_task(move || match res {
                                Ok(_) => {
                                    plaque_name_sig.set(String::new());
                                    plaque_line_sig.set(String::new());
                                    reload_sig.update(|v| *v = v.wrapping_add(1));
                                    crate::tawks_runtime::toast_success("Trophy minted!");
                                }
                                Err(e) => crate::tawks_runtime::toast_error(&format!("Mint failed: {e}")),
                            });
                        });
                    });

                    ui.append_child(stage_box, stage_canvas);
                    ui.append_child(controls, p_lbl);
                    ui.append_child(controls, p_grid);
                    ui.append_child(controls, parts_lbl);
                    ui.append_child(controls, parts_row);
                    ui.append_child(controls, fin_lbl);
                    ui.append_child(controls, fin_row);
                    ui.append_child(controls, trim_row);
                    ui.append_child(controls, plq_lbl);
                    ui.append_child(controls, plq_name);
                    ui.append_child(controls, plq_line);
                    ui.append_child(controls, font_row);
                    ui.append_child(controls, mint_btn);
                    ui.append_child(split, stage_box);
                    ui.append_child(split, controls);
                    ui.append_child(studio, st_title);
                    ui.append_child(studio, st_sub);
                    ui.append_child(studio, split);
                    ui.append_child(body, studio);
                });

                // Owned Trophies Case (`trophy_mine`) + Trophy Detail Panel (`trophy_detail`)
                let case_hdr = el_text(format!("Your trophies ({})", my_trophies.len()));
                with_ui(|ui| {
                    ui.add_class(case_hdr, "aw::sec_lbl");
                    ui.append_child(body, case_hdr);
                });
                if my_trophies.is_empty() {
                    let emp = el_text("No minted trophies yet — design one above to put up at your next Cup.");
                    with_ui(|ui| {
                        ui.add_class(emp, "aw::sub");
                        ui.append_child(body, emp);
                    });
                } else {
                    for tr in &my_trophies {
                        let tid = tr.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let tname = tr.get("name").and_then(|v| v.as_str()).unwrap_or("Trophy");
                        let hidden = tr.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
                        let row = el_row();
                        let col = el_col();
                        let tn = el_text(tname);
                        let ts = el_text(if hidden { "Hidden from profile" } else { "Shown on profile" });
                        let vis_btn = el_button(if hidden { "Show" } else { "Hide" });
                        let det_btn = el_button("Details");
                        let tid_v = tid.clone();
                        let tid_d = tid.clone();
                        with_ui(|ui| {
                            ui.add_class(row, "aw::medal_row");
                            ui.add_class(tn, "aw::sec_lbl");
                            ui.add_class(ts, "aw::sub");
                            ui.add_class(vis_btn, "aw::part_pill");
                            ui.add_class(det_btn, "aw::part_pill");
                            ui.set_on_press(vis_btn, move || {
                                let id_c = tid_v.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::set_trophy_hidden(&id_c, !hidden);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_success("Trophy visibility updated");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                            ui.set_on_press(det_btn, move || {
                                let id_c = tid_d.clone();
                                selected_trophy_id.set(id_c.clone());
                                forma_core::spawn_bg(move || {
                                    let det = crate::stack::fetch_trophy_detail(&id_c);
                                    forma_core::post_ui_task(move || trophy_detail_sig.set(det));
                                });
                            });
                            ui.append_child(col, tn);
                            ui.append_child(col, ts);
                            ui.append_child(row, col);
                            ui.append_child(row, vis_btn);
                            ui.append_child(row, det_btn);
                            ui.append_child(body, row);
                        });
                    }
                }
                if !sel_tid.is_empty() {
                    if let Some(det) = tdetail {
                        let dcard = el_col();
                        let dname = det.get("name").and_then(|v| v.as_str()).unwrap_or("Trophy");
                        let dline = det.get("line").and_then(|v| v.as_str()).unwrap_or("");
                        let dt = el_text(format!("Trophy details · {dname}"));
                        let dl = el_text(dline);
                        let close_b = el_button("Close details");
                        with_ui(|ui| {
                            ui.add_class(dcard, "aw::studio_card");
                            ui.add_class(dt, "aw::sec_lbl");
                            ui.add_class(dl, "aw::sub");
                            ui.add_class(close_b, "aw::part_pill");
                            ui.set_on_press(close_b, move || selected_trophy_id.set(String::new()));
                            ui.append_child(dcard, dt);
                            if !dline.is_empty() {
                                ui.append_child(dcard, dl);
                            }
                            ui.append_child(dcard, close_b);
                            ui.append_child(body, dcard);
                        });
                    }
                }
            } else if ch == "Medals" {
                // Build progress map by milestone_id / key
                let mut prog_by_key: std::collections::HashMap<String, (String, bool, i64, i64)> =
                    std::collections::HashMap::new();
                for p in &mprog {
                    let pid = p.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let key = p
                        .pointer("/milestone/key")
                        .or_else(|| p.get("milestone_key"))
                        .or_else(|| p.get("milestone_id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let name = p
                        .pointer("/milestone/name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let earned = p.get("earned_at").is_some_and(|v| !v.is_null())
                        || p.get("completed").and_then(|v| v.as_bool()).unwrap_or(false);
                    let cur_v = p.get("current_value").and_then(|v| v.as_i64()).unwrap_or(0);
                    let thr = p
                        .pointer("/milestone/threshold")
                        .or_else(|| p.get("threshold"))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(1);
                    if !key.is_empty() {
                        prog_by_key.insert(key, (pid.clone(), earned, cur_v, thr));
                    }
                    if !name.is_empty() {
                        prog_by_key.insert(name.to_ascii_lowercase(), (pid, earned, cur_v, thr));
                    }
                }
                let earned_count = mprog
                    .iter()
                    .filter(|p| {
                        p.get("earned_at").is_some_and(|v| !v.is_null())
                            || p.get("completed").and_then(|v| v.as_bool()).unwrap_or(false)
                    })
                    .count();

                // 4-Slot Showcase Strip (`milestone_showcase_pins`)
                let sc_card = el_col();
                let sc_h = el_text(format!("Showcase ({} / 4 slots) · Earned {earned_count} of {}", mpins.len(), ms.len()));
                let sc_row = el_row();
                with_ui(|ui| {
                    ui.add_class(sc_card, "aw::studio_card");
                    ui.add_class(sc_h, "aw::sec_lbl");
                    ui.add_class(sc_row, "aw::preset_grid");
                    for slot_i in 1..=4i32 {
                        let pin = mpins
                            .iter()
                            .find(|p| p.get("position").and_then(|v| v.as_i64()) == Some(slot_i as i64));
                        let lbl = pin
                            .and_then(|p| p.pointer("/milestone/name").or_else(|| p.get("name")).and_then(|v| v.as_str()))
                            .map(|n| format!("#{slot_i} {n} ×"))
                            .unwrap_or_else(|| format!("Slot {slot_i} · Empty"));
                        let sb = ui.create_button(lbl);
                        ui.add_class(sb, "aw::part_pill");
                        ui.set_variant(sb, "active", pin.is_some());
                        if pin.is_some() {
                            ui.set_on_press(sb, move || {
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::remove_milestone_showcase_pin(slot_i);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_info("Removed medal from showcase");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                        } else {
                            ui.set_on_press(sb, move || {
                                medal_tab_sig.set("earned".into());
                                crate::tawks_runtime::toast_info(&format!(
                                    "Click any earned medal below to pin it to Slot #{slot_i}"
                                ));
                            });
                        }
                        ui.append_child(sc_row, sb);
                    }
                    ui.append_child(sc_card, sc_h);
                    ui.append_child(sc_card, sc_row);
                    ui.append_child(body, sc_card);
                });

                // Browse / Earned + Search + Rarity filters
                let flt_row = el_row();
                let btn_all = el_button("Browse");
                let btn_earned = el_button(format!("Earned ({earned_count})"));
                let sin = el_input();
                with_ui(|ui| {
                    ui.add_class(flt_row, "aw::preset_grid");
                    ui.add_class(btn_all, "aw::part_pill");
                    ui.add_class(btn_earned, "aw::part_pill");
                    ui.set_variant(btn_all, "active", mtab == "browse");
                    ui.set_variant(btn_earned, "active", mtab == "earned");
                    ui.set_on_press(btn_all, move || medal_tab_sig.set("browse".into()));
                    ui.set_on_press(btn_earned, move || medal_tab_sig.set("earned".into()));
                    ui.bind_input(sin, medal_search_sig);
                    ui.set_placeholder(sin, "Filter medals…".into());
                    ui.append_child(flt_row, btn_all);
                    ui.append_child(flt_row, btn_earned);
                    ui.append_child(flt_row, sin);
                    ui.append_child(body, flt_row);
                });

                let rar_row = el_row();
                with_ui(|ui| {
                    ui.add_class(rar_row, "aw::preset_grid");
                    for &rk in &["ALL", "PUBLIC", "PRIVATE", "RESTRICTED", "CLASSIFIED", "SINGULARITY"] {
                        let rb = ui.create_button(if rk == "ALL" { "Any rarity" } else { rk });
                        let r_s = rk.to_string();
                        ui.add_class(rb, "aw::part_pill");
                        ui.set_variant(rb, "active", mrar == rk);
                        ui.set_on_press(rb, move || medal_rarity_sig.set(r_s.clone()));
                        ui.append_child(rar_row, rb);
                    }
                    ui.append_child(body, rar_row);
                });

                // Selected Medal Detail Panel with Pin to Slot 1-4 & Traveling Holders
                if !sel_mkey.is_empty() {
                    if let Some(m) = ms.iter().find(|x| x.name == sel_mkey) {
                        let pinfo = prog_by_key.get(&m.name.to_ascii_lowercase());
                        let dcard = el_col();
                        let dt = el_text(format!("{} · {}", m.name, m.reward_label));
                        let dd = el_text(m.description.clone());
                        let pin_row = el_row();
                        let close_b = el_button("Close");
                        with_ui(|ui| {
                            ui.add_class(dcard, "aw::studio_card");
                            ui.add_class(dt, "aw::sec_lbl");
                            ui.add_class(dd, "aw::sub");
                            ui.add_class(pin_row, "aw::preset_grid");
                            ui.add_class(close_b, "aw::part_pill");
                            ui.set_on_press(close_b, move || selected_medal_key.set(String::new()));
                            if let Some((prog_id, earned, cur_v, thr)) = pinfo {
                                let status_t = ui.create_text(if *earned {
                                    "Earned! Pin to your card showcase:".to_string()
                                } else {
                                    format!("Progress: {cur_v} / {thr}")
                                });
                                ui.add_class(status_t, "aw::sub");
                                ui.append_child(dcard, status_t);
                                if *earned && !prog_id.is_empty() {
                                    for slot_i in 1..=4i32 {
                                        let pb = ui.create_button(format!("Pin Slot {slot_i}"));
                                        let pid_c = prog_id.clone();
                                        ui.add_class(pb, "aw::part_pill");
                                        ui.set_on_press(pb, move || {
                                            let p = pid_c.clone();
                                            forma_core::spawn_bg(move || {
                                                let res = crate::stack::set_milestone_showcase_pin(&p, slot_i);
                                                forma_core::post_ui_task(move || match res {
                                                    Ok(_) => {
                                                        reload_sig.update(|v| *v = v.wrapping_add(1));
                                                        crate::tawks_runtime::toast_success(&format!("Pinned to slot {slot_i}"));
                                                    }
                                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                                });
                                            });
                                        });
                                        ui.append_child(pin_row, pb);
                                    }
                                }
                            }
                            if !mholders.is_empty() {
                                let h_lbl = ui.create_text(format!("Recent holders: {}", mholders.len()));
                                ui.add_class(h_lbl, "aw::sub");
                                ui.append_child(dcard, h_lbl);
                            }
                            ui.append_child(pin_row, close_b);
                            ui.append_child(dcard, dt);
                            ui.append_child(dcard, dd);
                            ui.append_child(dcard, pin_row);
                            ui.append_child(body, dcard);
                        });
                    }
                }

                // Full Medals list (NO 12-item truncation!)
                for m in ms.iter() {
                    let pinfo = prog_by_key.get(&m.name.to_ascii_lowercase());
                    let is_earned = pinfo.map(|x| x.1).unwrap_or(false);
                    if mtab == "earned" && !is_earned {
                        continue;
                    }
                    if mrar != "ALL" && m.rarity != mrar && !m.reward_label.to_ascii_uppercase().contains(&mrar) {
                        continue;
                    }
                    if !mq.is_empty()
                        && !m.name.to_ascii_lowercase().contains(&mq)
                        && !m.description.to_ascii_lowercase().contains(&mq)
                    {
                        continue;
                    }
                    let row = el_row();
                    let col = el_col();
                    let t = el_text(m.name.clone());
                    let s = el_text(if let Some((_, earned, cur_v, thr)) = pinfo {
                        if *earned {
                            format!("{} · Earned", m.description)
                        } else {
                            format!("{} ({cur_v}/{thr})", m.description)
                        }
                    } else {
                        m.description.clone()
                    });
                    let b = el_text(if is_earned {
                        format!("✓ {}", m.reward_label)
                    } else {
                        m.reward_label.clone()
                    });
                    let mkey_sel = if m.key.is_empty() { m.name.clone() } else { m.key.clone() };
                    with_ui(|ui| {
                        ui.add_class(row, "aw::medal_row");
                        ui.add_class(t, "aw::sec_lbl");
                        ui.add_class(s, "aw::sub");
                        ui.add_class(b, "aw::badge");
                        ui.set_on_press(row, move || {
                            let mk = mkey_sel.clone();
                            selected_medal_key.set(mk.clone());
                            forma_core::spawn_bg(move || {
                                let h = crate::stack::fetch_milestone_holders(&mk)
                                    .and_then(|v| v.as_array().cloned())
                                    .unwrap_or_default();
                                forma_core::post_ui_task(move || medal_holders_sig.set(h));
                            });
                        });
                        ui.append_child(col, t);
                        ui.append_child(col, s);
                        ui.append_child(row, col);
                        ui.append_child(row, b);
                        ui.append_child(body, row);
                    });
                }
            } else if ch == "Keepsake" {
                // `/keepsake/[id]` detail view (`keepsakes_get` + `keepsakes_withdraw` + `report_file`)
                let back_btn = el_button("← Back to Keepsakes");
                with_ui(|ui| {
                    ui.add_class(back_btn, "aw::part_pill");
                    ui.set_on_press(back_btn, move || active_channel.set("Keepsakes".into()));
                    ui.append_child(body, back_btn);
                });
                let card = el_col();
                if let Some(det) = ks_det {
                    let kid = det.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let title = det.get("title").or_else(|| det.get("kind")).and_then(|v| v.as_str()).unwrap_or("Keepsake");
                    let design = det.get("design").and_then(|v| v.as_str()).unwrap_or("classic");
                    let can_withdraw = det.get("can_withdraw").and_then(|v| v.as_bool()).unwrap_or(false);
                    let t = el_text(format!("{title} ({design})"));
                    let s = el_text(det.get("standing_note").and_then(|v| v.as_str()).unwrap_or("Shared Tawks keepsake"));
                    let act_row = el_row();
                    let rep_btn = el_button("Report");
                    let kid_r = kid.clone();
                    with_ui(|ui| {
                        ui.add_class(card, "aw::studio_card");
                        ui.add_class(t, "aw::sec_lbl");
                        ui.add_class(s, "aw::sub");
                        ui.add_class(act_row, "aw::preset_grid");
                        ui.add_class(rep_btn, "aw::part_pill");
                        ui.set_on_press(rep_btn, move || {
                            let id_c = kid_r.clone();
                            forma_core::spawn_bg(move || {
                                let res = crate::stack::file_report("keepsake", &id_c, "inappropriate", None);
                                forma_core::post_ui_task(move || match res {
                                    Ok(_) => crate::tawks_runtime::toast_info("Report submitted"),
                                    Err(e) => crate::tawks_runtime::toast_error(&e),
                                });
                            });
                        });
                        if can_withdraw {
                            let wd_btn = ui.create_button("Take my words out");
                            let kid_w = kid.clone();
                            ui.add_class(wd_btn, "aw::part_pill");
                            ui.set_on_press(wd_btn, move || {
                                let id_c = kid_w.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::withdraw_keepsake(Some(&id_c), None);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_info("Words withdrawn from keepsake");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                            ui.append_child(act_row, wd_btn);
                        }
                        ui.append_child(act_row, rep_btn);
                        ui.append_child(card, t);
                        ui.append_child(card, s);
                        ui.append_child(card, act_row);
                        ui.append_child(body, card);
                    });
                } else {
                    let emp = el_text("This keepsake is unavailable or still loading.");
                    with_ui(|ui| {
                        ui.add_class(card, "aw::studio_card");
                        ui.add_class(emp, "aw::sub");
                        ui.append_child(card, emp);
                        ui.append_child(body, card);
                    });
                }
            } else {
                // Real Keepsakes Collection + 6-Kind Keepsake Maker (`keepsakes_*`)
                let pinned_n = ks_list
                    .iter()
                    .filter(|k| k.get("profile_slot").is_some_and(|v| !v.is_null()))
                    .count();
                let count_t = el_text(format!("{pinned_n} of 6 pinned to your profile · {} total keepsakes", ks_list.len()));
                let create_row = el_row();
                with_ui(|ui| {
                    ui.add_class(count_t, "aw::sub");
                    ui.add_class(create_row, "aw::preset_grid");
                    for &(kind_id, kind_lbl) in &[
                        ("poster", "+ Game night poster"),
                        ("rivalry", "+ Rivalry card"),
                        ("season", "+ Season wrap"),
                        ("frame", "+ Framed moment"),
                        ("slip", "+ Bet slip frame"),
                        ("programme", "+ Cup programme"),
                    ] {
                        let kb = ui.create_button(kind_lbl);
                        let k_s = kind_id.to_string();
                        ui.add_class(kb, "aw::part_pill");
                        ui.set_variant(kb, "active", mkind == kind_id);
                        ui.set_on_press(kb, move || {
                            let k = k_s.clone();
                            maker_kind_sig.set(k.clone());
                            forma_core::spawn_bg(move || {
                                let srcs = crate::stack::fetch_keepsakes_sources(&k, None)
                                    .and_then(|v| v.as_array().cloned())
                                    .unwrap_or_default();
                                forma_core::post_ui_task(move || maker_sources_sig.set(srcs));
                            });
                        });
                        ui.append_child(create_row, kb);
                    }
                    ui.append_child(body, count_t);
                    ui.append_child(body, create_row);
                });

                // Inline Keepsake Maker when a kind is selected
                if !mkind.is_empty() {
                    let mcard = el_col();
                    let mh = el_text(format!("Make a {mkind} keepsake"));
                    let drow = el_row();
                    let close_m = el_button("Close maker");
                    with_ui(|ui| {
                        ui.add_class(mcard, "aw::studio_card");
                        ui.add_class(mh, "aw::sec_lbl");
                        ui.add_class(drow, "aw::preset_grid");
                        ui.add_class(close_m, "aw::part_pill");
                        ui.set_on_press(close_m, move || maker_kind_sig.set(String::new()));
                        for &dopt in &["classic", "foil", "retro", "noir"] {
                            let db = ui.create_button(format!("Design: {dopt}"));
                            let d_s = dopt.to_string();
                            ui.add_class(db, "aw::part_pill");
                            ui.set_variant(db, "active", mdesign == dopt);
                            ui.set_on_press(db, move || maker_design_sig.set(d_s.clone()));
                            ui.append_child(drow, db);
                        }
                        ui.append_child(mcard, mh);
                        ui.append_child(mcard, drow);
                        if msources.is_empty() {
                            let emp = ui.create_text("No eligible memories found for this keepsake kind yet.");
                            ui.add_class(emp, "aw::sub");
                            ui.append_child(mcard, emp);
                        } else {
                            for src in msources.iter().take(6) {
                                let sid = src
                                    .get("source")
                                    .or_else(|| src.get("id"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let slbl = src
                                    .get("label")
                                    .or_else(|| src.get("title"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&sid);
                                let price = src.get("price").and_then(|v| v.as_i64()).unwrap_or(5);
                                let sbtn = ui.create_button(format!("Make '{slbl}' ({price} tickets)"));
                                let mk_c = mkind.clone();
                                let md_c = mdesign.clone();
                                ui.add_class(sbtn, "aw::preset_btn");
                                ui.set_on_press(sbtn, move || {
                                    let k = mk_c.clone();
                                    let s = sid.clone();
                                    let d = md_c.clone();
                                    forma_core::spawn_bg(move || {
                                        let res = crate::stack::make_keepsake(&k, &s, &d, price);
                                        forma_core::post_ui_task(move || match res {
                                            Ok(_) => {
                                                maker_kind_sig.set(String::new());
                                                reload_sig.update(|v| *v = v.wrapping_add(1));
                                                crate::tawks_runtime::toast_success("Keepsake created!");
                                            }
                                            Err(e) => crate::tawks_runtime::toast_error(&format!("Failed: {e}")),
                                        });
                                    });
                                });
                                ui.append_child(mcard, sbtn);
                            }
                        }
                        ui.append_child(mcard, close_m);
                        ui.append_child(body, mcard);
                    });
                }

                // Owned keepsakes grid with Open, Pin/Unpin, Remove
                if ks_list.is_empty() {
                    let card = el_col();
                    let t = el_text("No keepsakes yet");
                    let s = el_text("Pick one of the + buttons above to turn a game night, rivalry, cup, or framed message into a keepsake.");
                    with_ui(|ui| {
                        ui.add_class(card, "aw::studio_card");
                        ui.add_class(t, "aw::sec_lbl");
                        ui.add_class(s, "aw::sub");
                        ui.append_child(card, t);
                        ui.append_child(card, s);
                        ui.append_child(body, card);
                    });
                } else {
                    for ks in &ks_list {
                        let kid = ks.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let title = ks
                            .get("title")
                            .or_else(|| ks.get("kind"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Keepsake");
                        let design = ks.get("design").and_then(|v| v.as_str()).unwrap_or("classic");
                        let is_pinned = ks.get("profile_slot").is_some_and(|v| !v.is_null());
                        let row = el_row();
                        let col = el_col();
                        let t = el_text(format!("{title} · {design}"));
                        let s = el_text(if is_pinned { "Pinned to profile" } else { "In collection" });
                        let open_b = el_button("Open");
                        let pin_b = el_button(if is_pinned { "Unpin" } else { "Pin" });
                        let rem_b = el_button("Remove");
                        let kid_o = kid.clone();
                        let kid_p = kid.clone();
                        let kid_r = kid.clone();
                        let used_slots: std::collections::HashSet<i32> = ks_list
                            .iter()
                            .filter_map(|item| item.get("profile_slot").and_then(|v| v.as_i64()).map(|n| n as i32))
                            .collect();
                        let first_free_slot = (1..=6).find(|slot| !used_slots.contains(slot));
                        let next_slot = if is_pinned { None } else { first_free_slot };
                        with_ui(|ui| {
                            ui.add_class(row, "aw::medal_row");
                            ui.add_class(t, "aw::sec_lbl");
                            ui.add_class(s, "aw::sub");
                            ui.add_class(open_b, "aw::part_pill");
                            ui.add_class(pin_b, "aw::part_pill");
                            ui.add_class(rem_b, "aw::part_pill");
                            ui.set_on_press(open_b, move || {
                                crate::set_keepsake_target_id(&kid_o);
                                active_channel.set("Keepsake".into());
                            });
                            ui.set_on_press(pin_b, move || {
                                if !is_pinned && next_slot.is_none() {
                                    crate::tawks_runtime::toast_info("All 6 profile keepsake slots are full — unpin one first.");
                                    return;
                                }
                                let id_c = kid_p.clone();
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
                            ui.set_on_press(rem_b, move || {
                                let id_c = kid_r.clone();
                                forma_core::spawn_bg(move || {
                                    let res = crate::stack::remove_keepsake(&id_c);
                                    forma_core::post_ui_task(move || match res {
                                        Ok(_) => {
                                            reload_sig.update(|v| *v = v.wrapping_add(1));
                                            crate::tawks_runtime::toast_info("Keepsake removed");
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&e),
                                    });
                                });
                            });
                            ui.append_child(col, t);
                            ui.append_child(col, s);
                            ui.append_child(row, col);
                            ui.append_child(row, open_b);
                            ui.append_child(row, pin_b);
                            ui.append_child(row, rem_b);
                            ui.append_child(body, row);
                        });
                    }
                }
            }
        });

        pane
    }
}
