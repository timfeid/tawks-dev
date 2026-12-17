//! Web-exact Shift-to-skip Confirmation Modal (`shift-confirm.svelte` + `shift-confirm.svelte.ts`).
//!
//! Calling `shift_confirm::confirm(...)` on any destructive or risky button (Delete message,
//! Delete group, Leave lobby, Kick/Ban, Dismiss card, Rollback release, Reset shortcuts, etc.):
//! - If **Shift** is held (`forma_core::is_shift_held()`), executes the action immediately with zero modal!
//! - Otherwise presents a clean centered AlertDialog with Cancel / Continue and the hint:
//!   *"Holding Shift when performing actions can skip this modal."*

use forma_core::{
    create_effect, create_signal, el_button, el_col, el_overlay, el_row, el_text, with_ui, Align,
    Color, Corners, Edges, EnterAnim, Justify, NodeId, Overflow, Signal, Size, StylePatch,
    StyleRule, StyleSheet, VariantBlock,
};
use std::cell::RefCell;

struct PendingConfirm {
    title: String,
    body: String,
    confirm_label: String,
    danger: bool,
    on_confirm: Option<Box<dyn FnOnce()>>,
}

thread_local! {
    static PENDING_CONFIRM: RefCell<Option<PendingConfirm>> = const { RefCell::new(None) };
    static CONFIRM_REV: RefCell<Option<Signal<u64>>> = const { RefCell::new(None) };
}

fn bump_rev() {
    let sig_opt = CONFIRM_REV.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.update(|v| *v = v.wrapping_add(1));
    }
}

/// Ask for confirmation before running a risky/destructive action, unless **Shift** is held.
/// When Shift is held (or when no `ShiftConfirmHost` is mounted in headless unit tests), runs
/// `on_confirm` immediately.
pub fn confirm(
    title: impl Into<String>,
    body: impl Into<String>,
    confirm_label: impl Into<String>,
    danger: bool,
    on_confirm: impl FnOnce() + 'static,
) {
    if forma_core::is_shift_held() {
        on_confirm();
        return;
    }
    let has_host = CONFIRM_REV.with(|s| s.borrow().is_some());
    if !has_host {
        on_confirm();
        return;
    }
    PENDING_CONFIRM.with(|slot| {
        *slot.borrow_mut() = Some(PendingConfirm {
            title: title.into(),
            body: body.into(),
            confirm_label: confirm_label.into(),
            danger,
            on_confirm: Some(Box::new(on_confirm)),
        });
    });
    bump_rev();
}

pub fn cancel_active() {
    PENDING_CONFIRM.with(|slot| {
        *slot.borrow_mut() = None;
    });
    bump_rev();
}

pub fn accept_active() {
    let cb = PENDING_CONFIRM.with(|slot| slot.borrow_mut().take().and_then(|mut p| p.on_confirm.take()));
    bump_rev();
    if let Some(f) = cb {
        f();
    }
}

#[allow(dead_code)]
pub fn is_open() -> bool {
    PENDING_CONFIRM.with(|slot| slot.borrow().is_some())
}

fn ensure_styles() {
    if with_ui(|ui| ui.has_rule("shc::backdrop")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "shc::backdrop",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                bg: Some(Color::rgba(0, 0, 0, 178)),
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
            class: "shc::card",
            base: StylePatch {
                w: Some(Size::Px(420.0)),
                max_w: Some(460.0),
                pad: Some(Edges::all(22.0)),
                gap: Some(12.0),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgb(18, 18, 22)),
                border_width: Some(1.0),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                enter_anim: Some(EnterAnim::Pop),
                overflow: Some(Overflow::Clip),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "shc::title",
            base: StylePatch {
                w: Some(Size::Fill),
                font_size: Some(16.0),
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
            class: "shc::body",
            base: StylePatch {
                w: Some(Size::Fill),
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
            class: "shc::hint",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(6.0, 0.0, 2.0, 0.0)),
                font_size: Some(12.0),
                italic: Some(true),
                color: Some(Color::rgba(115, 115, 128, 220)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "shc::footer",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(6.0, 0.0, 0.0, 0.0)),
                gap: Some(8.0),
                justify: Some(Justify::End),
                align: Some(Align::Center),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "shc::cancel_btn",
            base: StylePatch {
                h: Some(Size::Px(34.0)),
                pad: Some(Edges::xy(0.0, 14.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgba(255, 255, 255, 12)),
                border_width: Some(1.0),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                font_size: Some(13.0),
                font_weight: Some(500),
                color: Some(Color::rgb(228, 228, 231)),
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
            class: "shc::confirm_btn",
            base: StylePatch {
                h: Some(Size::Px(34.0)),
                pad: Some(Edges::xy(0.0, 16.0)),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                font_size: Some(13.0),
                font_weight: Some(600),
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
            variants: vec![VariantBlock {
                name: "danger",
                patch: StylePatch {
                    bg: Some(Color::rgb(220, 38, 38)),
                    color: Some(Color::rgb(255, 255, 255)),
                    ..Default::default()
                },
            }],
        },
    ];
    with_ui(|ui| ui.register_sheet(StyleSheet { rules }));
}

pub struct ShiftConfirmHost;
pub struct ShiftConfirmHostProps {}

impl ShiftConfirmHost {
    #[allow(dead_code)]
    pub fn mount(props: ShiftConfirmHostProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, _props: ShiftConfirmHostProps) -> NodeId {
        ensure_styles();
        let host = el_col();
        with_ui(|ui| ui.append_child(parent, host));

        let rev = create_signal(0u64);
        CONFIRM_REV.with(|s| *s.borrow_mut() = Some(rev));
        forma_core::on_cleanup(|| {
            CONFIRM_REV.with(|s| *s.borrow_mut() = None);
            PENDING_CONFIRM.with(|slot| *slot.borrow_mut() = None);
        });

        create_effect(move || {
            let _ = rev.get();
            with_ui(|ui| ui.clear_children(host));
            let snapshot = PENDING_CONFIRM.with(|slot| {
                slot.borrow().as_ref().map(|p| {
                    (
                        p.title.clone(),
                        p.body.clone(),
                        p.confirm_label.clone(),
                        p.danger,
                    )
                })
            });
            let Some((title, body, confirm_label, danger)) = snapshot else {
                return;
            };

            let ov = el_overlay();
            let card = el_col();
            let title_n = el_text(title);
            let body_n = el_text(body);
            let hint_n = el_text("Holding Shift when performing actions can skip this modal.");
            let footer = el_row();
            let cancel_btn = el_button("Cancel");
            let ok_btn = el_button(confirm_label);

            with_ui(|ui| {
                ui.add_class(ov, "shc::backdrop");
                ui.set_on_dismiss(ov, cancel_active);
                ui.add_class(card, "shc::card");
                ui.add_class(title_n, "shc::title");
                ui.add_class(body_n, "shc::body");
                ui.add_class(hint_n, "shc::hint");
                ui.add_class(footer, "shc::footer");
                ui.add_class(cancel_btn, "shc::cancel_btn");
                ui.add_class(ok_btn, "shc::confirm_btn");
                ui.set_variant(ok_btn, "danger", danger);
                ui.set_on_press(cancel_btn, cancel_active);
                ui.set_on_press(ok_btn, accept_active);

                ui.append_child(footer, cancel_btn);
                ui.append_child(footer, ok_btn);
                ui.append_child(card, title_n);
                ui.append_child(card, body_n);
                ui.append_child(card, hint_n);
                ui.append_child(card, footer);
                ui.append_child(ov, card);
                ui.append_child(host, ov);
            });
        });

        host
    }
}
