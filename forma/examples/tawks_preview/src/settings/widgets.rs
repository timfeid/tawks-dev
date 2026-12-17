//! Reusable settings form widgets (cards, toggles, choice pills, sliders, device pickers, KV rows).

use forma_core::{
    create_effect, create_signal, el_button, el_col, el_icon, el_popover, el_row, el_scroll,
    el_stack, el_text, mount_if, with_ui, NodeId, Signal,
};

pub(super) fn add_card(parent: NodeId, icon: &str, title: &str, subtitle: &str) -> NodeId {
    add_card_inner(parent, icon, title, subtitle, false, false)
}

pub(super) fn add_card_tight(parent: NodeId, icon: &str, title: &str, subtitle: &str) -> NodeId {
    add_card_inner(parent, icon, title, subtitle, false, true)
}

pub(super) fn add_card_flush(parent: NodeId, icon: &str, title: &str, subtitle: &str) -> NodeId {
    add_card_inner(parent, icon, title, subtitle, true, false)
}

fn add_card_inner(
    parent: NodeId,
    icon: &str,
    title: &str,
    subtitle: &str,
    flush: bool,
    tight_hdr: bool,
) -> NodeId {
    let card = el_col();
    let hdr = el_row();
    let ico_box = el_row();
    let ico = el_icon(icon);
    let hcol = el_col();
    let t = el_text(title);
    let sub_opt = if !subtitle.is_empty() {
        Some(el_text(subtitle))
    } else {
        None
    };
    let sep = el_col();
    let body = el_col();
    with_ui(|ui| {
        ui.add_class(card, "set::card");
        ui.add_class(hdr, "set::card_hdr");
        ui.set_variant(hdr, "mobile", forma_core::is_mobile_viewport());
        ui.add_class(sep, "set::card_sep");
        ui.add_class(ico_box, "set::card_ico_box");
        ui.add_class(ico, "set::card_ico");
        ui.add_class(hcol, "set::card_hdr_col");
        ui.add_class(t, "set::card_title");
        ui.set_variant(t, "mobile", forma_core::is_mobile_viewport());
        if tight_hdr {
            ui.set_variant(t, "tight", true);
        }
        ui.add_class(body, if flush { "set::card_body_flush" } else { "set::card_body" });
        if !flush {
            ui.set_variant(body, "mobile", forma_core::is_mobile_viewport());
        }
        ui.append_child(ico_box, ico);
        ui.append_child(hdr, ico_box);
        ui.append_child(hcol, t);
        if let Some(sub) = sub_opt {
            ui.add_class(sub, "set::card_sub");
            ui.set_variant(sub, "mobile", forma_core::is_mobile_viewport());
            if tight_hdr {
                ui.set_variant(sub, "tight", true);
            }
            ui.append_child(hcol, sub);
        }
        ui.append_child(hdr, hcol);
        ui.append_child(card, hdr);
        ui.append_child(card, sep);
        ui.append_child(card, body);
        ui.append_child(parent, card);
    });
    body
}

pub(super) fn add_toggle_row(
    parent: NodeId,
    title: &str,
    hint: &str,
    sig: Signal<bool>,
    on_change: Option<Box<dyn Fn(bool) + 'static>>,
) -> NodeId {
    add_toggle_row_inner(parent, title, hint, sig, on_change, false)
}

pub(super) fn add_toggle_row_sm_med(
    parent: NodeId,
    title: &str,
    hint: &str,
    sig: Signal<bool>,
    on_change: Option<Box<dyn Fn(bool) + 'static>>,
) -> NodeId {
    add_toggle_row_inner(parent, title, hint, sig, on_change, true)
}

fn add_toggle_row_inner(
    parent: NodeId,
    title: &str,
    hint: &str,
    sig: Signal<bool>,
    on_change: Option<Box<dyn Fn(bool) + 'static>>,
    sm_med: bool,
) -> NodeId {
    let row = el_row();
    let col = el_col();
    let t = el_text(title);
    let h = el_text(hint);
    let track = el_row();
    let thumb = el_col();
    let title_toast = title.to_string();
    with_ui(|ui| {
        ui.add_class(row, "set::row");
        ui.add_class(col, "set::row_col");
        ui.add_class(t, "set::row_title");
        if sm_med {
            ui.set_variant(t, "sm_med", true);
        }
        ui.add_class(h, "set::row_hint");
        ui.add_class(track, "set::switch_track");
        ui.add_class(thumb, "set::switch_thumb");
        let init_on = sig.try_get().unwrap_or(false);
        ui.set_variant(track, "on", init_on);
        ui.set_variant(thumb, "on", init_on);
        ui.set_on_press(track, move || {
            let Some(cur) = sig.try_get() else {
                return;
            };
            let next = !cur;
            sig.set(next);
            if let Some(cb) = &on_change {
                cb(next);
            }
            crate::tawks_runtime::toast_info(&format!(
                "{}: {}",
                title_toast,
                if next { "Enabled" } else { "Disabled" }
            ));
        });
        ui.append_child(col, t);
        if !hint.is_empty() {
            ui.append_child(col, h);
        }
        ui.append_child(track, thumb);
        ui.append_child(row, col);
        ui.append_child(row, track);
        ui.append_child(parent, row);
    });
    create_effect(move || {
        let on = sig.get();
        with_ui(|ui| {
            ui.set_variant(track, "on", on);
            ui.set_variant(thumb, "on", on);
        });
    });
    h
}

pub(super) fn add_choice_pills(
    parent: NodeId,
    label: &str,
    hint: &str,
    options: &[(&str, &str)],
    sig: Signal<String>,
    on_pick: Option<std::rc::Rc<dyn Fn(String)>>,
) {
    let col = el_col();
    let t = el_text(label);
    let h_opt = if !hint.is_empty() {
        Some(el_text(hint))
    } else {
        None
    };
    let row = el_row();
    with_ui(|ui| {
        ui.add_class(col, "set::row_col");
        ui.add_class(t, "set::row_title");
        ui.add_class(row, "set::choice_row");
        ui.append_child(col, t);
        if let Some(h) = h_opt {
            ui.add_class(h, "set::row_hint");
            ui.append_child(col, h);
        }
        ui.append_child(col, row);
        ui.append_child(parent, col);
    });
    let mut pill_nodes: Vec<(NodeId, String)> = Vec::new();
    for &(val, txt) in options {
        let btn = el_button(txt);
        let val_s = val.to_string();
        let val_click = val_s.clone();
        let lbl_toast = format!("{label}: {txt}");
        let cb_c = on_pick.clone();
        with_ui(|ui| {
            ui.add_class(btn, "set::choice_pill");
            ui.set_variant(btn, "active", sig.get_untracked() == val);
            ui.set_on_press(btn, move || {
                sig.set(val_click.clone());
                if let Some(cb) = &cb_c {
                    cb(val_click.clone());
                }
                crate::tawks_runtime::toast_info(&lbl_toast);
            });
            ui.append_child(row, btn);
        });
        pill_nodes.push((btn, val_s));
    }
    create_effect(move || {
        let cur = sig.get();
        with_ui(|ui| {
            for (n, v) in &pill_nodes {
                ui.set_variant(*n, "active", *v == cur);
            }
        });
    });
}

pub(super) fn add_section_hdr(parent: NodeId, text: &str) {
    let h = el_text(text);
    with_ui(|ui| {
        ui.add_class(h, "set::sec_hdr");
        ui.append_child(parent, h);
    });
}

pub(super) fn add_radio_group(
    parent: NodeId,
    options: &[(&str, &str, &str)],
    sig: Signal<String>,
    on_pick: Option<std::rc::Rc<dyn Fn(String)>>,
) {
    let mut items: Vec<(NodeId, NodeId, String)> = Vec::new();
    for &(val, title, hint) in options {
        let row = el_row();
        let outer = el_row();
        let dot = el_col();
        let col = el_col();
        let t = el_text(title);
        let h = el_text(hint);
        let val_s = val.to_string();
        let val_click = val_s.clone();
        let title_toast = title.to_string();
        let cb_c = on_pick.clone();
        let active = sig.get_untracked() == val;
        with_ui(|ui| {
            ui.add_class(row, "set::radio_row");
            ui.add_class(outer, "set::radio_outer");
            ui.add_class(dot, "set::radio_dot");
            ui.add_class(col, "set::row_col");
            ui.add_class(t, "set::row_title");
            ui.add_class(h, "set::row_hint");
            ui.set_variant(outer, "on", active);
            ui.set_variant(dot, "on", active);
            ui.set_on_press(row, move || {
                sig.set(val_click.clone());
                if let Some(cb) = &cb_c {
                    cb(val_click.clone());
                }
                crate::tawks_runtime::toast_info(&format!("Saved: {title_toast}"));
            });
            ui.append_child(outer, dot);
            ui.append_child(col, t);
            if !hint.is_empty() {
                ui.append_child(col, h);
            }
            ui.append_child(row, outer);
            ui.append_child(row, col);
            ui.append_child(parent, row);
        });
        items.push((outer, dot, val_s));
    }
    create_effect(move || {
        let cur = sig.get();
        with_ui(|ui| {
            for (o, d, v) in &items {
                let on = *v == cur;
                ui.set_variant(*o, "on", on);
                ui.set_variant(*d, "on", on);
            }
        });
    });
}

pub(super) fn add_option_cards(
    parent: NodeId,
    options: &[(&str, &str, &str, &str)],
    sig: Signal<String>,
    on_pick: Option<std::rc::Rc<dyn Fn(String)>>,
) {
    let chunk_size = if options.len() >= 4 { 2 } else { options.len().max(1) };
    let container = if options.len() >= 4 {
        let col = el_col();
        with_ui(|ui| {
            ui.add_class(col, "set::opt_grid_col");
            ui.append_child(parent, col);
        });
        col
    } else {
        parent
    };

    let mut cards: Vec<(NodeId, NodeId, String)> = Vec::new();
    for row_opts in options.chunks(chunk_size) {
        let grid = el_row();
        with_ui(|ui| {
            ui.add_class(grid, "set::opt_grid");
            ui.append_child(container, grid);
        });
        for &(val, ico_name, title, hint) in row_opts {
            let card = el_row();
            let ico = el_icon(ico_name);
            let text_col = el_col();
            let t = el_text(title);
            let h = el_text(hint);
            let val_s = val.to_string();
            let val_click = val_s.clone();
            let toast_lbl = title.to_string();
            let cb_c = on_pick.clone();
            let init_active = sig.get_untracked() == val;
            with_ui(|ui| {
                ui.add_class(card, "set::opt_card");
                ui.add_class(ico, "set::opt_ico");
                ui.add_class(text_col, "set::opt_text_col");
                ui.add_class(t, "set::opt_title");
                ui.add_class(h, "set::opt_hint");
                ui.set_variant(card, "active", init_active);
                ui.set_variant(ico, "active", init_active);
                ui.set_on_press(card, move || {
                    sig.set(val_click.clone());
                    if let Some(cb) = &cb_c {
                        cb(val_click.clone());
                    }
                    crate::tawks_runtime::toast_info(&format!("Selected: {toast_lbl}"));
                });
                ui.append_child(text_col, t);
                ui.append_child(text_col, h);
                ui.append_child(card, ico);
                ui.append_child(card, text_col);
                ui.append_child(grid, card);
            });
            cards.push((card, ico, val_s));
        }
    }
    create_effect(move || {
        let cur = sig.get();
        with_ui(|ui| {
            for (c, ico, v) in &cards {
                let on = *v == cur;
                ui.set_variant(*c, "active", on);
                ui.set_variant(*ico, "active", on);
            }
        });
    });
}

pub(super) fn add_slider_row(
    parent: NodeId,
    label: &str,
    sig: Signal<f32>,
    min_v: f32,
    max_v: f32,
    fmt: fn(f32) -> String,
) {
    let wrap = el_col();
    let top = el_row();
    let lbl = el_text(label);
    let val = el_text(fmt(sig.get_untracked()));
    let hit = el_row();
    let stack = el_stack();
    let track_layer = el_row();
    let track = el_row();
    let fill = el_col();
    let fill_cap = el_col();
    let knob_layer = el_row();
    let knob_spacer = el_col();
    let knob = el_col();
    let span = (max_v - min_v).max(1.0);
    let dragging = std::rc::Rc::new(std::cell::Cell::new(false));
    with_ui(|ui| {
        ui.add_class(wrap, "set::field_col");
        ui.add_class(top, "set::row");
        ui.add_class(lbl, "set::sec_hdr");
        ui.add_class(val, "set::row_hint");
        ui.add_class(hit, "set::slider_hit");
        ui.add_class(stack, "set::slider_stack");
        ui.add_class(track_layer, "set::slider_layer");
        ui.add_class(track, "set::slider_track");
        ui.add_class(fill, "set::slider_fill");
        ui.add_class(fill_cap, "set::slider_fill_cap");
        ui.add_class(knob_layer, "set::slider_knob_layer");
        ui.add_class(knob, "set::slider_knob");
        ui.set_on_pointer(hit, move |kind, lx, _ly| {
            match kind {
                forma_core::PointerEventKind::Down => dragging.set(true),
                forma_core::PointerEventKind::Up => {
                    dragging.set(false);
                    return;
                }
                forma_core::PointerEventKind::Move => {
                    if !dragging.get() {
                        return;
                    }
                }
            }
            let w = with_ui(|u| u.nodes.get(hit).map(|n| n.rect.w).unwrap_or(200.0)).max(15.0);
            let frac = ((lx - 7.0) / (w - 14.0).max(1.0)).clamp(0.0, 1.0);
            let next = (min_v + frac * span).round();
            sig.set(next);
        });
        ui.append_child(top, lbl);
        ui.append_child(top, val);
        ui.append_child(track, fill);
        ui.append_child(track, fill_cap);
        ui.append_child(track_layer, track);
        ui.append_child(knob_layer, knob_spacer);
        ui.append_child(knob_layer, knob);
        ui.append_child(stack, track_layer);
        ui.append_child(stack, knob_layer);
        ui.append_child(hit, stack);
        ui.append_child(wrap, top);
        ui.append_child(wrap, hit);
        ui.append_child(parent, wrap);
    });
    create_effect(move || {
        let cur = sig.get().clamp(min_v, max_v);
        let pct = (((cur - min_v) / span) * 100.0).clamp(0.0, 100.0);
        with_ui(|ui| {
            ui.set_w_pct(fill, pct);
            ui.set_w_pct(knob_spacer, pct);
            ui.set_text(val, fmt(cur));
        });
    });
}

pub(super) fn add_device_select(
    parent: NodeId,
    label: &str,
    current: Signal<String>,
    devices: Vec<String>,
    toast_prefix: &'static str,
) {
    let col = el_col();
    let lbl = el_text(label);
    let trigger = el_row();
    let val_txt = el_text(current.get_untracked());
    let chev = el_icon("chevron-down");
    let open_sig = create_signal(false);
    let devs_rc = std::rc::Rc::new(devices);
    with_ui(|ui| {
        ui.add_class(col, "set::field_col");
        ui.add_class(lbl, "set::sec_hdr");
        ui.add_class(trigger, "set::select_box");
        ui.add_class(val_txt, "set::row_title");
        ui.add_class(chev, "set::select_chev");
        ui.set_on_press(trigger, move || {
            open_sig.update(|v| *v = !*v);
        });
        ui.append_child(trigger, val_txt);
        ui.append_child(trigger, chev);
        ui.append_child(col, lbl);
        ui.append_child(col, trigger);
        ui.append_child(parent, col);
    });
    create_effect(move || {
        let cur = current.get();
        with_ui(|ui| ui.set_text(val_txt, cur));
    });
    mount_if(
        trigger,
        move || open_sig.get(),
        move |slot| {
            let pop = el_popover();
            let list = el_scroll();
            let trigger_w = with_ui(|ui| ui.nodes.get(trigger).map(|n| n.rect.w).unwrap_or(0.0));
            with_ui(|ui| {
                ui.set_popover_side(pop, "bottom");
                ui.set_on_dismiss(pop, move || open_sig.set(false));
                ui.add_class(pop, "set::select_menu");
                ui.set_variant(pop, "wide", trigger_w > 420.0);
                ui.add_class(list, "set::select_list");
                ui.append_child(pop, list);
                ui.append_child(slot, pop);
            });
            let cur_val = current.get_untracked();
            for dev in devs_rc.iter() {
                let row = el_row();
                let chk_slot = el_row();
                let txt = el_text(dev.clone());
                let is_active = *dev == cur_val;
                let chk_opt = if is_active {
                    Some(el_icon("check"))
                } else {
                    None
                };
                let dev_pick = dev.clone();
                with_ui(|ui| {
                    ui.add_class(row, "set::select_opt");
                    ui.add_class(chk_slot, "set::select_chk_slot");
                    ui.add_class(txt, "set::select_opt_lbl");
                    ui.set_variant(row, "active", is_active);
                    ui.set_variant(txt, "active", is_active);
                    ui.set_on_press(row, move || {
                        current.set(dev_pick.clone());
                        open_sig.set(false);
                        crate::tawks_runtime::toast_info(&format!("{toast_prefix}: {dev_pick}"));
                    });
                    if let Some(chk) = chk_opt {
                        ui.add_class(chk, "set::select_chk");
                        ui.append_child(chk_slot, chk);
                    }
                    ui.append_child(row, chk_slot);
                    ui.append_child(row, txt);
                    ui.append_child(list, row);
                });
            }
        },
        None,
    );
}

pub(super) fn add_checkbox_row(
    parent: NodeId,
    title: &str,
    hint: &str,
    sig: Signal<bool>,
    indented: bool,
    on_change: Option<Box<dyn Fn(bool) + 'static>>,
) -> NodeId {
    let row = el_row();
    let box_n = el_row();
    let ico = el_icon("check");
    let col = el_col();
    let t = el_text(title);
    let h = el_text(hint);
    let title_toast = title.to_string();
    with_ui(|ui| {
        ui.add_class(row, "set::chk_row");
        ui.set_variant(row, "indent", indented);
        ui.add_class(box_n, "set::chk_box");
        ui.add_class(ico, "set::chk_ico");
        ui.add_class(col, "set::row_col");
        ui.add_class(t, "set::row_title");
        ui.set_variant(t, "sm", true);
        ui.add_class(h, "set::row_hint");
        let init_on = sig.try_get().unwrap_or(false);
        ui.set_variant(box_n, "on", init_on);
        if init_on {
            ui.append_child(box_n, ico);
        }
        ui.set_on_press(row, move || {
            let Some(cur) = sig.try_get() else {
                return;
            };
            let next = !cur;
            sig.set(next);
            if let Some(cb) = &on_change {
                cb(next);
            }
            crate::tawks_runtime::toast_info(&format!(
                "{}: {}",
                title_toast,
                if next { "Enabled" } else { "Disabled" }
            ));
        });
        ui.append_child(col, t);
        if !hint.is_empty() {
            ui.append_child(col, h);
        }
        ui.append_child(row, box_n);
        ui.append_child(row, col);
        ui.append_child(parent, row);
    });
    create_effect(move || {
        let on = sig.get();
        with_ui(|ui| {
            ui.set_variant(box_n, "on", on);
            ui.detach_children(box_n);
            if on {
                ui.append_child(box_n, ico);
            }
        });
    });
    h
}

pub(super) fn add_kv_row(parent: NodeId, title: &str, hint: &str, badge: &str) {
    let row = el_row();
    let col = el_col();
    let t = el_text(title);
    let h_opt = if !hint.is_empty() {
        Some(el_text(hint))
    } else {
        None
    };
    let b_opt = if !badge.is_empty() {
        Some(el_text(badge))
    } else {
        None
    };
    with_ui(|ui| {
        ui.add_class(row, "set::row");
        ui.add_class(col, "set::row_col");
        ui.add_class(t, "set::row_title");
        ui.append_child(col, t);
        if let Some(h) = h_opt {
            ui.add_class(h, "set::row_hint");
            ui.append_child(col, h);
        }
        ui.append_child(row, col);
        if let Some(b) = b_opt {
            ui.add_class(b, "set::keycap");
            ui.append_child(row, b);
        }
        ui.append_child(parent, row);
    });
}

pub(super) const USER_GROUPS: &[(&str, &[(&str, &str, &str)])] = &[
    (
        "YOU",
        &[
            ("account", "Account", "user"),
            ("privacy", "Privacy", "eye-off"),
        ],
    ),
    (
        "SOUND AND ALERTS",
        &[
            ("voice", "Voice", "speaker"),
            ("notifications", "Notifications", "bell"),
        ],
    ),
    (
        "APP",
        &[
            ("ticker", "Ticker", "panel-top"),
            ("performance", "Performance", "gauge"),
            ("shortcuts", "Keyboard shortcuts", "keyboard"),
            ("desktop", "Desktop", "app-window"),
            ("overlay", "In-game overlay", "layers"),
        ],
    ),
    ("DEVELOPER", &[("bots", "Bots", "bot")]),
    (
        "TAWKS TEAM",
        &[
            ("team", "Team permissions", "shield"),
            ("reports", "Reports", "flag"),
            ("encore-reports", "Encore reports", "music"),
            ("contracts", "NHL contracts", "file-text"),
        ],
    ),
];

pub(super) const HUB_GROUPS: &[(&str, &[(&str, &str, &str)])] = &[
    (
        "YOU IN THIS HUB",
        &[
            ("hub:notifications", "Notifications", "bell"),
            ("hub:flair", "Your flair", "tag"),
            ("hub:leave", "Leave hub", "log-out"),
        ],
    ),
    (
        "MANAGE HUB",
        &[
            ("hub:overview", "Overview", "info"),
            ("hub:profile", "Hub profile", "image"),
            ("hub:roles", "Roles", "shield"),
            ("hub:bans", "Bans", "ban"),
            ("hub:channels", "Channels", "hash"),
            ("hub:flairs", "Flairs", "tags"),
            ("hub:emojis", "Emojis", "smile"),
        ],
    ),
];

