//! Bottom-anchored border-hover "Hide userlist" pill + bottom-right expand bubble.
//!
//! - When the userlist is open on desktop (`can_show && show_userlist`):
//!   At rest, nothing overlays the UI. Moving the mouse into the 22px border proximity strip
//!   along the left edge of the 280px userlist illuminates the full vertical border hairline
//!   and reveals the `"Hide userlist"` pill anchored at the bottom of the border (staying
//!   visible & highlighted while moving down to click it). Clicking it collapses the userlist.
//! - When the userlist is collapsed on desktop (`can_show && !show_userlist`):
//!   Shows a compact floating glass bubble at the bottom-right corner (`chevron-left` +
//!   `users` + live green dot) that expands the userlist back on click.

use forma_core::{
    create_effect, create_signal, el_col, el_icon, el_row, el_stack, el_text, with_ui, Align,
    Color, Corners, Edges, EnterAnim, Justify, NodeId, Prop, Signal, Size, StylePatch, StyleRule,
    StyleSheet, VariantBlock,
};

fn ensure_edge_styles() {
    if with_ui(|ui| ui.has_rule("ule::root")) {
        return;
    }
    let rules = vec![
        // Transparent full-viewport layer; only interactive children catch hover/clicks.
        StyleRule {
            class: "ule::root",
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
        // Positions the 144px holder centered right over the 280px userlist left border:
        // right padding 208 + 144/2 = 280px from right edge. Top 32px clears the ticker bar.
        StyleRule {
            class: "ule::border_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(32.0, 208.0, 0.0, 0.0)),
                align: Some(Align::End),
                justify: Some(Justify::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // Non-interactive Stack holding both the 22px border proximity strip and the bottom pill.
        // Because it has no hover/press/bg of its own, only the proximity strip and the bottom
        // pill capture mouse events — zero dead zone on adjacent chat or member rows.
        StyleRule {
            class: "ule::holder",
            base: StylePatch {
                w: Some(Size::Px(144.0)),
                h: Some(Size::Fill),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // 22px proximity hit-strip centered on the userlist left border (±11px around seam).
        StyleRule {
            class: "ule::strip",
            base: StylePatch {
                w: Some(Size::Px(22.0)),
                h: Some(Size::Fill),
                align: Some(Align::Center),
                justify: Some(Justify::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // 2px vertical seam indicator that glows softly when the cursor nears the border or button.
        StyleRule {
            class: "ule::hairline",
            base: StylePatch {
                w: Some(Size::Px(2.0)),
                h: Some(Size::Fill),
                bg: Some(Color::TRANSPARENT),
                animate_ms: Some(120.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![VariantBlock {
                name: "near",
                patch: StylePatch {
                    bg: Some(Color::rgba(0x39, 0xff, 0x14, 130)),
                    ..Default::default()
                },
            }],
        },
        // Column pinning the "Hide userlist" pill cleanly at the bottom of the border seam.
        StyleRule {
            class: "ule::pill_col",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(0.0, 0.0, 14.0, 0.0)),
                align: Some(Align::Center),
                justify: Some(Justify::End),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // Bottom-anchored dark frosted glass pill shown when hovering the border area.
        StyleRule {
            class: "ule::hide_pill",
            base: StylePatch {
                h: Some(Size::Px(32.0)),
                pad: Some(Edges::trbl(0.0, 12.0, 0.0, 10.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(24, 28, 26, 248)),
                border_width: Some(1.0),
                border_color: Some(Color::rgba(0x39, 0xff, 0x14, 175)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                enter_anim: Some(EnterAnim::Pop),
                animate_ms: Some(120.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(30, 36, 32, 252)),
                border_color: Some(Color::rgba(0x39, 0xff, 0x14, 230)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.96),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "ule::pill_ico",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                color: Some(Color::rgb(0x39, 0xff, 0x14)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "ule::pill_lbl",
            base: StylePatch {
                font_size: Some(12.0),
                font_weight: Some(600),
                color: Some(Color::rgb(0xf4, 0xf4, 0xf5)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        // Bottom-right floating bubble layer when the userlist is hidden.
        StyleRule {
            class: "ule::bubble_layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(0.0, 14.0, 14.0, 0.0)),
                align: Some(Align::End),
                justify: Some(Justify::End),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "ule::expand_bubble",
            base: StylePatch {
                h: Some(Size::Px(36.0)),
                pad: Some(Edges::trbl(0.0, 12.0, 0.0, 10.0)),
                gap: Some(6.0),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgba(20, 20, 24, 244)),
                border_width: Some(1.0),
                border_color: Some(Color::rgba(255, 255, 255, 42)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                enter_anim: Some(EnterAnim::Pop),
                animate_ms: Some(120.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(30, 30, 38, 252)),
                border_color: Some(Color::rgba(0x39, 0xff, 0x14, 165)),
                ..Default::default()
            }),
            pressed: Some(StylePatch {
                scale: Some(0.95),
                ..Default::default()
            }),
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "ule::bubble_chev",
            base: StylePatch {
                w: Some(Size::Px(13.0)),
                h: Some(Size::Px(13.0)),
                color: Some(Color::rgb(0xa1, 0xa1, 0xaa)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "ule::bubble_users",
            base: StylePatch {
                w: Some(Size::Px(15.0)),
                h: Some(Size::Px(15.0)),
                color: Some(Color::rgb(0xf4, 0xf4, 0xf5)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "ule::bubble_dot",
            base: StylePatch {
                w: Some(Size::Px(7.0)),
                h: Some(Size::Px(7.0)),
                radius: Some(Corners::all(999.0)),
                bg: Some(Color::rgb(0x39, 0xff, 0x14)),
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

pub struct UserlistEdgeHost;

pub struct UserlistEdgeHostProps {
    pub show_userlist: Signal<bool>,
    pub can_show: Prop<bool>,
}

#[derive(Clone, Copy)]
struct EdgeSlots {
    hairline: NodeId,
    pill_col: NodeId,
}

impl UserlistEdgeHost {
    #[allow(dead_code)]
    pub fn mount(props: UserlistEdgeHostProps) -> NodeId {
        ensure_edge_styles();
        let root = el_stack();
        with_ui(|ui| {
            ui.add_class(root, "ule::root");
            ui.root = Some(root);
        });
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: UserlistEdgeHostProps) -> NodeId {
        ensure_edge_styles();
        let root = el_stack();
        let edge_near = create_signal(false);

        with_ui(|ui| {
            ui.add_class(root, "ule::root");
            ui.append_child(parent, root);
        });

        let show_ul = props.show_userlist;
        let can_show = props.can_show;
        let active_slots: std::rc::Rc<std::cell::Cell<Option<EdgeSlots>>> =
            std::rc::Rc::new(std::cell::Cell::new(None));

        let slots_outer = active_slots.clone();
        create_effect(move || {
            let allowed = can_show.get();
            let visible = show_ul.get();

            if !allowed || !visible {
                if edge_near.get_untracked() {
                    edge_near.set(false);
                }
            }

            slots_outer.set(None);
            with_ui(|ui| ui.clear_children(root));
            if !allowed {
                return;
            }

            if visible {
                let border_layer = el_col();
                let holder = el_stack();
                let strip = el_col();
                let hairline = el_col();
                let pill_col = el_col();

                with_ui(|ui| {
                    ui.add_class(border_layer, "ule::border_layer");
                    ui.add_class(holder, "ule::holder");
                    ui.add_class(strip, "ule::strip");
                    ui.add_class(hairline, "ule::hairline");
                    ui.add_class(pill_col, "ule::pill_col");

                    ui.append_child(strip, hairline);
                    ui.append_child(holder, strip);
                    ui.append_child(holder, pill_col);
                    ui.append_child(border_layer, holder);
                    ui.append_child(root, border_layer);

                    // Clicking anywhere along the hovered border strip also collapses the userlist.
                    let show_ul_strip = show_ul;
                    ui.set_on_press(strip, move || {
                        edge_near.set(false);
                        show_ul_strip.set(false);
                    });

                    // Hovering anywhere on the proximity strip OR the bottom button sets `edge_near`
                    // on their shared `holder` ancestor, highlighting the border and revealing the button.
                    let near_sig = edge_near;
                    ui.set_on_hover(holder, move |entered| {
                        if near_sig.get_untracked() != entered {
                            near_sig.set(entered);
                        }
                    });
                });

                slots_outer.set(Some(EdgeSlots { hairline, pill_col }));
            } else {
                let bubble_layer = el_col();
                let bubble = el_row();
                let chev = el_icon("chevron-left");
                let users = el_icon("users");
                let dot = el_col();
                let show_ul_expand = show_ul;

                with_ui(|ui| {
                    ui.add_class(bubble_layer, "ule::bubble_layer");
                    ui.add_class(bubble, "ule::expand_bubble");
                    ui.add_class(chev, "ule::bubble_chev");
                    ui.add_class(users, "ule::bubble_users");
                    ui.add_class(dot, "ule::bubble_dot");
                    ui.set_on_press(bubble, move || {
                        show_ul_expand.set(true);
                    });
                    ui.append_child(bubble, chev);
                    ui.append_child(bubble, users);
                    ui.append_child(bubble, dot);
                    ui.append_child(bubble_layer, bubble);
                    ui.append_child(root, bubble_layer);
                });
            }
        });

        // Highlights the border hairline and mounts/unmounts the bottom-anchored
        // "Hide userlist" button only while hovering near the border or over the button.
        let show_ul_btn = show_ul;
        create_effect(move || {
            let near = edge_near.get();
            let Some(slots) = active_slots.get() else {
                return;
            };
            with_ui(|ui| {
                if !ui.nodes.contains_key(slots.pill_col) {
                    return;
                }
                ui.set_variant(slots.hairline, "near", near);
                ui.clear_children(slots.pill_col);
            });
            if !near {
                return;
            }
            let btn = el_row();
            let ico = el_icon("chevron-right");
            let lbl = el_text("Hide userlist");
            with_ui(|ui| {
                if !ui.nodes.contains_key(slots.pill_col) {
                    return;
                }
                ui.add_class(btn, "ule::hide_pill");
                ui.add_class(ico, "ule::pill_ico");
                ui.add_class(lbl, "ule::pill_lbl");
                ui.set_on_press(btn, move || {
                    edge_near.set(false);
                    show_ul_btn.set(false);
                });
                ui.append_child(btn, ico);
                ui.append_child(btn, lbl);
                ui.append_child(slots.pill_col, btn);
            });
        });

        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forma_core::{compute_layout, reset_runtime, with_ui, ApproxTextMeasurer};

    fn find_by_class(cls: &str) -> Option<NodeId> {
        with_ui(|ui| {
            ui.nodes
                .iter()
                .find(|(_, n)| n.classes.contains(&cls))
                .map(|(id, _)| id)
        })
    }

    fn has_variant(id: NodeId, v: &str) -> bool {
        with_ui(|ui| ui.nodes[id].variants.contains(&v))
    }

    fn do_layout() {
        with_ui(|ui| compute_layout(ui, 1280.0, 800.0, &ApproxTextMeasurer));
    }

    #[test]
    fn userlist_border_hover_toggles_and_bottom_right_bubble_expands() {
        reset_runtime();

        let show_ul = create_signal(true);
        let root = UserlistEdgeHost::mount(UserlistEdgeHostProps {
            show_userlist: show_ul,
            can_show: Prop::Static(true),
        });
        let _ = root;
        do_layout();

        // 1. Userlist open & away from border: no "Hide userlist" pill visible, hairline off.
        let hairline = find_by_class("ule::hairline").expect("Border hairline must be mounted");
        assert!(find_by_class("ule::hide_pill").is_none());
        assert!(find_by_class("ule::expand_bubble").is_none());
        assert!(!has_variant(hairline, "near"));

        // 2. Move cursor near the userlist left border (x=1004, y=260):
        //    highlights the full border hairline AND reveals the pill anchored at the bottom!
        let (_chg, cb) = with_ui(|ui| ui.handle_pointer_move_drag(1004.0, 260.0));
        if let Some(cb) = cb {
            cb();
        }
        do_layout();
        assert!(has_variant(hairline, "near"), "Hovering border area must highlight hairline");
        let pill = find_by_class("ule::hide_pill")
            .expect("Hovering border area must reveal bottom-anchored Hide userlist pill");
        let pill_rect = with_ui(|ui| ui.nodes[pill].rect);
        assert!(
            (pill_rect.x + pill_rect.w * 0.5 - 1000.0).abs() <= 2.0,
            "Hide pill should center on the 280px userlist border (x=1000), got {pill_rect:?}"
        );
        assert!(
            pill_rect.y + pill_rect.h >= 775.0 && pill_rect.y + pill_rect.h <= 790.0,
            "Hide pill should stay anchored at the bottom (~14px margin), got {pill_rect:?}"
        );

        // 3. Moving onto the bottom button keeps both the button and border highlight active.
        let (_chg2, cb2) = with_ui(|ui| {
            ui.handle_pointer_move_drag(pill_rect.x + 12.0, pill_rect.y + pill_rect.h * 0.5)
        });
        if let Some(cb) = cb2 {
            cb();
        }
        assert!(has_variant(hairline, "near"));
        assert!(find_by_class("ule::hide_pill").is_some());

        // 4. Moving away from the border area hides the button and clears the border highlight.
        let (_chg_out, cb_out) = with_ui(|ui| ui.handle_pointer_move_drag(600.0, 260.0));
        if let Some(cb) = cb_out {
            cb();
        }
        assert!(!has_variant(hairline, "near"));
        assert!(find_by_class("ule::hide_pill").is_none());

        // 5. Re-enter border area, click the bottom pill -> hides userlist & shows bottom-right bubble.
        let (_chg3, cb3) = with_ui(|ui| ui.handle_pointer_move_drag(1000.0, 770.0));
        if let Some(cb) = cb3 {
            cb();
        }
        do_layout();
        let pill = find_by_class("ule::hide_pill").unwrap();
        let on_press = with_ui(|ui| ui.nodes[pill].on_press.clone()).unwrap();
        on_press();
        do_layout();
        assert!(!show_ul.get());
        assert!(find_by_class("ule::hide_pill").is_none());

        let bubble = find_by_class("ule::expand_bubble")
            .expect("Hiding userlist must reveal bottom-right expand bubble");
        let bubble_rect = with_ui(|ui| ui.nodes[bubble].rect);
        assert!(
            bubble_rect.x + bubble_rect.w >= 1255.0 && bubble_rect.y + bubble_rect.h >= 775.0,
            "Expand bubble should sit at bottom-right, got {bubble_rect:?}"
        );

        // 6. Clicking the bubble expands the userlist back.
        let expand_press = with_ui(|ui| ui.nodes[bubble].on_press.clone()).unwrap();
        expand_press();
        do_layout();
        assert!(show_ul.get());
        assert!(find_by_class("ule::expand_bubble").is_none());

        // 7. Clicking anywhere on the hovered border strip itself also collapses the userlist.
        let (_chg4, cb4) = with_ui(|ui| ui.handle_pointer_move_drag(1000.0, 260.0));
        if let Some(cb) = cb4 {
            cb();
        }
        let strip = find_by_class("ule::strip").expect("Border strip must be mounted");
        let strip_press = with_ui(|ui| ui.nodes[strip].on_press.clone())
            .expect("Border strip must support click-to-close");
        strip_press();
        do_layout();
        assert!(!show_ul.get(), "Clicking hovered border strip must close userlist");
        assert!(find_by_class("ule::expand_bubble").is_some());
    }
}
