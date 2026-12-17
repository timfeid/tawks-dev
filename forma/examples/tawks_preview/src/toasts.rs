//! Live reactive floating glass Toast Notification Host (`ToastHost`) for Tawks Forma.
//!
//! Renders bottom-right frosted dark glass toasts (`success`, `error`, `info`) with crisp Lucide
//! icons, click-to-dismiss, and automatic 3.6s expiry without blocking pointer events anywhere else
//! in the app!

use forma_core::{
    create_effect, create_signal, el_col, el_icon, el_row, el_text, post_ui_task, spawn_bg,
    with_ui, Align, Color, Corners, Edges, EnterAnim, Justify, NodeId, Overflow, Signal, Size,
    StylePatch, StyleRule, StyleSheet, VariantBlock,
};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastItem {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
}

static NEXT_TOAST_ID: AtomicU64 = AtomicU64::new(1);
static TOAST_HOST_MOUNTED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static TOAST_SIGNAL: RefCell<Option<Signal<Vec<ToastItem>>>> = const { RefCell::new(None) };
}

pub fn push_toast(kind: ToastKind, message: impl Into<String>) {
    let text = message.into();
    if text.trim().is_empty() {
        return;
    }
    let sig_opt = TOAST_SIGNAL.with(|s| *s.borrow());
    let Some(sig) = sig_opt else {
        // Called from a background thread (e.g. Soundhouse / async RPC): bounce onto UI thread!
        if TOAST_HOST_MOUNTED.load(Ordering::Acquire) {
            post_ui_task(move || push_toast(kind, text));
        }
        return;
    };
    let id = NEXT_TOAST_ID.fetch_add(1, Ordering::Relaxed);
    let item = ToastItem {
        id,
        kind,
        message: text,
    };
    sig.update(|list| {
        list.push(item);
        if list.len() > 4 {
            let drop_n = list.len() - 4;
            list.drain(0..drop_n);
        }
    });
    // Auto-dismiss after 7s matching `open/web/ui/src/lib/sonner/sonner.svelte` (`duration: 7000`)
    if !cfg!(test) && std::env::var_os("FORMA_SCREENSHOT").is_none() {
        spawn_bg(move || {
            std::thread::sleep(Duration::from_millis(7000));
            post_ui_task(move || dismiss_toast(id));
        });
    }
}

pub fn dismiss_toast(id: u64) {
    let sig_opt = TOAST_SIGNAL.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.update(|list| list.retain(|t| t.id != id));
    }
}

#[allow(dead_code)]
pub fn active_toast_count() -> usize {
    TOAST_SIGNAL
        .with(|s| *s.borrow())
        .map(|sig| sig.get_untracked().len())
        .unwrap_or(0)
}

fn ensure_toast_styles() {
    if with_ui(|ui| ui.has_rule("tst::layer")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "tst::layer",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::trbl(0.0, 24.0, 24.0, 24.0)),
                align: Some(Align::End),
                justify: Some(Justify::End),
                gap: Some(10.0),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "tst::card",
            base: StylePatch {
                w: Some(Size::Px(356.0)),
                pad: Some(Edges::trbl(16.0, 16.0, 16.0, 16.0)),
                radius: Some(Corners::all(16.0)),
                bg: Some(Color::rgba(9, 9, 11, 224)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                border_width: Some(1.0),
                gap: Some(10.0),
                align: Some(Align::Center),
                overflow: Some(Overflow::Clip),
                enter_anim: Some(EnterAnim::SlideUp),
                animate_ms: Some(180.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgba(18, 18, 22, 238)),
                border_color: Some(Color::rgba(255, 255, 255, 42)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![
                VariantBlock {
                    name: "success",
                    patch: StylePatch::default(),
                },
                VariantBlock {
                    name: "error",
                    patch: StylePatch::default(),
                },
            ],
        },
        StyleRule {
            class: "tst::ico_ok",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                color: Some(Color::rgb(0x4a, 0xde, 0x80)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "tst::ico_err",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                color: Some(Color::rgb(0xf8, 0x71, 0x71)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "tst::ico_info",
            base: StylePatch {
                w: Some(Size::Px(16.0)),
                h: Some(Size::Px(16.0)),
                color: Some(Color::rgb(0xe4, 0xe4, 0xe7)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "tst::msg",
            base: StylePatch {
                w: Some(Size::Fill),
                font_size: Some(13.0),
                font_weight: Some(500),
                line_height: Some(18.0),
                color: Some(Color::rgb(0xff, 0xff, 0xff)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "tst::close",
            base: StylePatch {
                w: Some(Size::Px(14.0)),
                h: Some(Size::Px(14.0)),
                color: Some(Color::rgb(0x8b, 0x8b, 0x95)),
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

pub struct ToastHost;

#[derive(Default)]
pub struct ToastHostProps {}

impl ToastHost {
    #[allow(dead_code)]
    pub fn mount(props: ToastHostProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, _props: ToastHostProps) -> NodeId {
        ensure_toast_styles();
        let sig = create_signal(Vec::<ToastItem>::new());
        TOAST_SIGNAL.with(|s| *s.borrow_mut() = Some(sig));
        TOAST_HOST_MOUNTED.store(true, Ordering::Release);

        // Optional env var to preview a live toast in screenshot tests (`FORMA_PREVIEW_TOAST=...`)
        if let Ok(msg) = std::env::var("FORMA_PREVIEW_TOAST") {
            if !msg.trim().is_empty() {
                push_toast(ToastKind::Success, msg);
            }
        }

        let layer = el_col();
        with_ui(|ui| {
            ui.add_class(layer, "tst::layer");
            ui.append_child(parent, layer);
        });

        create_effect(move || {
            let items = sig.get();
            let built: Vec<(NodeId, NodeId, NodeId, NodeId, u64, ToastKind)> = items
                .into_iter()
                .map(|it| {
                    let ico_name = match it.kind {
                        ToastKind::Success => "check-circle",
                        ToastKind::Error => "alert-circle",
                        ToastKind::Info => "info",
                    };
                    (
                        el_row(),
                        el_icon(ico_name),
                        el_text(it.message),
                        el_icon("x"),
                        it.id,
                        it.kind,
                    )
                })
                .collect();

            with_ui(|ui| {
                ui.clear_children(layer);
                for (card, ico, msg, x_ico, id, kind) in built {
                    ui.add_class(card, "tst::card");
                    match kind {
                        ToastKind::Success => {
                            ui.set_variant(card, "success", true);
                            ui.add_class(ico, "tst::ico_ok");
                        }
                        ToastKind::Error => {
                            ui.set_variant(card, "error", true);
                            ui.add_class(ico, "tst::ico_err");
                        }
                        ToastKind::Info => {
                            ui.add_class(ico, "tst::ico_info");
                        }
                    }
                    ui.add_class(msg, "tst::msg");
                    ui.set_on_press(card, move || dismiss_toast(id));
                    ui.append_child(card, ico);
                    ui.append_child(card, msg);
                    ui.append_child(layer, card);
                    let _ = x_ico;
                }
            });
        });

        layer
    }
}
