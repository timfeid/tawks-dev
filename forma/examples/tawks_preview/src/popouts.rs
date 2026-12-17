//! Source-anchored Notification & Message Popouts (`MessagePopoutHost`) for Tawks Forma.
//!
//! 1:1 port of `apps/tawks/src/lib/components/app-layout/message-popouts.svelte`,
//! `popout-frame.svelte`, and `popout-lines.svelte`:
//! - Pops out directly to the RIGHT of its source anchor (`left = anchor.right + 12`,
//!   `top = clamp(anchor.middle - h/2)`):
//!     - Standalone notices / invites -> beside the Search bar (`data-notice-source`) in `ChannelSidebar`
//!     - Direct messages -> beside the DM avatar tile in `DmRail`
//!     - Channel messages / mentions -> beside the channel row in `ChannelSidebar`
//! - `w: 340`, `bg: #000000`, `border: 1 #ffffff26` (`border-white/15`), `radius: 8` (`rounded-lg`), `pad: 12` (`p-3`).

use forma_core::{
    create_effect, create_signal, el_col, el_image, el_row, el_text, post_ui_task,
    spawn_bg, with_ui, Align, Color, Corners, Edges, EnterAnim, Justify, NodeId, NodeKind,
    Overflow, Rect, Signal, Size, StylePatch, StyleRule, StyleSheet,
};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopoutSource {
    /// Standalone notice/invite -> anchored to the Search bar (`data-notice-source`) in `ChannelSidebar`.
    Notice,
    /// Direct message -> anchored to the matching DM tile in `DmRail` (or top DM tile).
    Dm(String),
    /// Channel message / mention -> anchored to the matching channel row in `ChannelSidebar`.
    #[allow(dead_code)]
    Channel(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopoutItem {
    pub id: u64,
    pub key: String,
    pub source: PopoutSource,
    pub context: String,
    pub title: String,
    pub body: String,
    pub time_label: String,
    pub avatar_url: Option<String>,
    pub chat_id: Option<String>,
    pub message_id: Option<String>,
    pub dm_label: Option<String>,
    pub url: Option<String>,
}

static NEXT_POPOUT_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static POPOUT_SIGNAL: RefCell<Option<Signal<Vec<PopoutItem>>>> = const { RefCell::new(None) };
}

pub fn show_popout(
    key: impl Into<String>,
    source: PopoutSource,
    context: impl Into<String>,
    title: impl Into<String>,
    body: impl Into<String>,
    time_label: impl Into<String>,
    avatar_url: Option<String>,
    chat_id: Option<String>,
    url: Option<String>,
) {
    show_popout_full(
        key.into(),
        source,
        context.into(),
        title.into(),
        body.into(),
        time_label.into(),
        avatar_url,
        chat_id,
        None,
        None,
        url,
    );
}

/// Shows a DM/friend-group notification popout anchored right beside the sender's `DmRail` tile.
/// Matches `dm-unread.svelte.ts` + `message-popouts.svelte`:
/// - Groups messages per `chat_id` into one card
/// - Auto-disappears after 10s and marks the DM as read (`onSeen -> mark_dm_read`)
/// - Clicking opens the DM and marks it as read; replying inline sends and marks it as read.
pub fn show_dm_popout(
    chat_id: String,
    message_id: Option<String>,
    dm_label: String,
    context: String,
    title: String,
    body: String,
    avatar_url: Option<String>,
) {
    show_popout_full(
        chat_id.clone(),
        PopoutSource::Dm(dm_label.clone()),
        context,
        title,
        body,
        "now".into(),
        avatar_url,
        Some(chat_id),
        message_id,
        Some(dm_label),
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn show_popout_full(
    key: String,
    source: PopoutSource,
    context: String,
    title: String,
    body: String,
    time_label: String,
    avatar_url: Option<String>,
    chat_id: Option<String>,
    message_id: Option<String>,
    dm_label: Option<String>,
    url: Option<String>,
) {
    if title.trim().is_empty() && body.trim().is_empty() {
        return;
    }
    let id = NEXT_POPOUT_ID.fetch_add(1, Ordering::Relaxed);
    let item = PopoutItem {
        id,
        key: key.clone(),
        source,
        context,
        title,
        body,
        time_label,
        avatar_url,
        chat_id,
        message_id,
        dm_label,
        url,
    };
    let sig_opt = POPOUT_SIGNAL.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.update(|list| {
            if let Some(pos) = list.iter().position(|p| p.key == key) {
                list[pos] = item;
            } else {
                list.push(item);
                if list.len() > 3 {
                    let drop_n = list.len() - 3;
                    list.drain(0..drop_n);
                }
            }
        });
        if !cfg!(test)
            && std::env::var_os("FORMA_SCREENSHOT").is_none()
            && std::env::var_os("FORMA_PARITY_PORT").is_none()
        {
            spawn_bg(move || {
                std::thread::sleep(Duration::from_millis(10_000));
                post_ui_task(move || dismiss_popout_as_seen(id));
            });
        }
    }
}

pub fn dismiss_popout(id: u64) {
    let sig_opt = POPOUT_SIGNAL.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.update(|list| list.retain(|p| p.id != id));
    }
}

/// Dismisses a popout after its hold window elapsed on screen, marking its DM/chat as read
/// just like `message-popouts.svelte:149` (`messagePopouts.onSeen = markRead`).
pub fn dismiss_popout_as_seen(id: u64) {
    let sig_opt = POPOUT_SIGNAL.with(|s| *s.borrow());
    let mut seen_target: Option<(String, Option<String>)> = None;
    if let Some(sig) = sig_opt {
        sig.update(|list| {
            if let Some(pos) = list.iter().position(|p| p.id == id) {
                let removed = list.remove(pos);
                if let Some(cid) = removed.chat_id {
                    seen_target = Some((cid, removed.message_id));
                }
            }
        });
    }
    if let Some((cid, mid)) = seen_target {
        crate::mark_dm_read(&cid, mid.as_deref());
    }
}

pub fn dismiss_popouts_for_chat(chat_id: &str) {
    if chat_id.is_empty() {
        return;
    }
    let sig_opt = POPOUT_SIGNAL.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.update(|list| list.retain(|p| p.chat_id.as_deref() != Some(chat_id)));
    }
}

#[cfg(test)]
pub fn active_popout_ids() -> Vec<u64> {
    POPOUT_SIGNAL
        .with(|s| *s.borrow())
        .map(|sig| sig.get_untracked().into_iter().map(|p| p.id).collect())
        .unwrap_or_default()
}

pub fn clear_popouts() {
    let sig_opt = POPOUT_SIGNAL.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.set(Vec::new());
    }
}

/// Deterministic notification popout matching Tauri's `overlay_notification_popout` parity scene.
/// Anchors directly to the `#Tawksin` channel row in `ChannelSidebar` (just like Tauri's `placeOf()`
/// resolving `url: "/niche/tawks/general"` -> channel link -> hub fallback -> Search notice source).
pub fn show_parity_sample_popout() {
    clear_popouts();
    show_popout(
        "parity-notice",
        PopoutSource::Channel("Tawksin".into()),
        "TAWKS · #TAWKSIN",
        "Tawks",
        "Welcome back! Notifications pop out right beside their source.",
        "now",
        None,
        None,
        Some("/niche/tawks/general".into()),
    );
}

fn find_anchor_rect(source: &PopoutSource) -> Option<Rect> {
    with_ui(|ui| {
        match source {
            PopoutSource::Notice => {
                // Exact Tauri `data-notice-source`: the Search button at the top of `ChannelSidebar` (`x ∈ [64..352], y < 90`)
                for (_, n) in ui.nodes.iter() {
                    if matches!(&n.kind, NodeKind::Text(s) if s.trim() == "Search")
                        && n.rect.x >= 64.0
                        && n.rect.x < 320.0
                        && n.rect.y >= 24.0
                        && n.rect.y < 96.0
                    {
                        // Walk up to the full Search bar button (`w >= 140`, `h >= 32`)
                        let mut cur = n.parent;
                        while let Some(pid) = cur {
                            let pn = &ui.nodes[pid];
                            if pn.rect.w >= 140.0 && pn.rect.h >= 32.0 && pn.rect.w <= 300.0 {
                                return Some(pn.rect);
                            }
                            cur = pn.parent;
                        }
                        return Some(Rect {
                            x: 74.0,
                            y: 34.0,
                            w: 224.0,
                            h: 40.0,
                        });
                    }
                }
                // Fallback: top of ChannelSidebar search row
                Some(Rect {
                    x: 74.0,
                    y: 34.0,
                    w: 224.0,
                    h: 40.0,
                })
            }
            PopoutSource::Channel(name) => {
                let needle = name.trim().to_ascii_lowercase();
                for (_, n) in ui.nodes.iter() {
                    if let NodeKind::Text(s) = &n.kind {
                        if s.trim().eq_ignore_ascii_case(&needle)
                            && n.rect.x >= 64.0
                            && n.rect.x < 352.0
                            && n.rect.h > 0.0
                        {
                            let mut cur = n.parent;
                            while let Some(pid) = cur {
                                let pn = &ui.nodes[pid];
                                if pn.rect.w >= 180.0 && pn.rect.h >= 24.0 && pn.rect.w <= 300.0 {
                                    return Some(pn.rect);
                                }
                                cur = pn.parent;
                            }
                            return Some(n.rect);
                        }
                    }
                }
                Some(Rect {
                    x: 74.0,
                    y: 34.0,
                    w: 224.0,
                    h: 40.0,
                })
            }
            PopoutSource::Dm(name) => {
                let needle = name.trim().to_ascii_lowercase();
                for (_, n) in ui.nodes.iter() {
                    if let NodeKind::Text(s) = &n.kind {
                        if !needle.is_empty()
                            && s.trim().to_ascii_lowercase().contains(&needle)
                            && n.rect.x < 64.0
                            && n.rect.h > 0.0
                        {
                            // Walk up to `DmRail::dm_slot` so the popout centers cleanly on the 40x40 avatar
                            let mut cur = n.parent;
                            while let Some(pid) = cur {
                                let pn = &ui.nodes[pid];
                                if pn.classes.iter().any(|c| *c == "DmRail::dm_slot") {
                                    return Some(Rect {
                                        x: 0.0,
                                        y: pn.rect.y,
                                        w: 56.0,
                                        h: 44.0,
                                    });
                                }
                                cur = pn.parent;
                            }
                            return Some(Rect {
                                x: 0.0,
                                y: (n.rect.y - 38.0).max(32.0),
                                w: 56.0,
                                h: 44.0,
                            });
                        }
                    }
                }
                Some(Rect {
                    x: 0.0,
                    y: 44.0,
                    w: 56.0,
                    h: 44.0,
                })
            }
        }
    })
}

fn ensure_popout_styles() {
    if with_ui(|ui| ui.has_rule("pop::layer")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "pop::layer",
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
            class: "pop::slot",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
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
            class: "pop::card",
            base: StylePatch {
                w: Some(Size::Px(340.0)),
                pad: Some(Edges::all(12.0)),
                gap: Some(12.0),
                radius: Some(Corners::all(8.0)),
                bg: Some(Color::rgb(0, 0, 0)),
                border_color: Some(Color::rgba(255, 255, 255, 38)),
                border_width: Some(1.0),
                overflow: Some(Overflow::Clip),
                enter_anim: Some(EnterAnim::SlideRight),
                animate_ms: Some(180.0),
                ..Default::default()
            },
            hover: Some(StylePatch {
                border_color: Some(Color::rgba(255, 255, 255, 58)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::ctx",
            base: StylePatch {
                font_size: Some(11.0),
                font_weight: Some(600),
                tracking: Some(0.6),
                color: Some(Color::rgb(113, 113, 122)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::line_row",
            base: StylePatch {
                w: Some(Size::Fill),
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
            class: "pop::av_img",
            base: StylePatch {
                w: Some(Size::Px(32.0)),
                h: Some(Size::Px(32.0)),
                radius: Some(Corners::all(4.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::av_init",
            base: StylePatch {
                w: Some(Size::Px(32.0)),
                h: Some(Size::Px(32.0)),
                radius: Some(Corners::all(4.0)),
                bg: Some(Color::rgba(255, 255, 255, 26)),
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
            class: "pop::av_init_txt",
            base: StylePatch {
                font_size: Some(14.0),
                font_weight: Some(700),
                color: Some(Color::WHITE),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::text_col",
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
            class: "pop::head_row",
            base: StylePatch {
                w: Some(Size::Fill),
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
            class: "pop::title",
            base: StylePatch {
                font_size: Some(15.0),
                font_weight: Some(500),
                color: Some(Color::WHITE),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::clock",
            base: StylePatch {
                font_size: Some(11.0),
                color: Some(Color::rgb(113, 113, 122)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::body",
            base: StylePatch {
                w: Some(Size::Fill),
                font_size: Some(15.0),
                color: Some(Color::rgb(228, 228, 231)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::reply_sep",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(1.0)),
                bg: Some(Color::rgba(255, 255, 255, 26)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pop::reply_input",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Px(34.0)),
                pad: Some(Edges::xy(0.0, 12.0)),
                radius: Some(Corners::all(4.0)),
                bg: Some(Color::rgba(255, 255, 255, 13)),
                border_color: Some(Color::rgba(255, 255, 255, 26)),
                border_width: Some(1.0),
                font_size: Some(14.0),
                color: Some(Color::WHITE),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: Some(StylePatch {
                border_color: Some(Color::rgba(255, 255, 255, 76)),
                ..Default::default()
            }),
            variants: vec![],
        },
    ];
    with_ui(|ui| ui.register_sheet(StyleSheet { rules }));
}

pub struct MessagePopoutHost;

pub struct MessagePopoutHostProps {
    pub active_hub: Signal<String>,
    pub active_channel: Signal<String>,
    pub settings_open: Signal<bool>,
}

impl MessagePopoutHost {
    #[allow(dead_code)]
    pub fn mount(props: MessagePopoutHostProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: MessagePopoutHostProps) -> NodeId {
        ensure_popout_styles();
        let sig = create_signal(Vec::<PopoutItem>::new());
        POPOUT_SIGNAL.with(|s| *s.borrow_mut() = Some(sig));

        let layer = forma_core::el_stack();
        with_ui(|ui| {
            ui.add_class(layer, "pop::layer");
            ui.append_child(parent, layer);
        });

        let active_hub = props.active_hub;
        let active_channel = props.active_channel;
        let settings_open = props.settings_open;

        create_effect(move || {
            let items = sig.get();
            let covered = settings_open.get();
            with_ui(|ui| ui.clear_children(layer));
            if covered || items.is_empty() {
                return;
            }
            let (vw, vh) = forma_core::viewport_size();
            let mut floor = 8.0f32;
            const WIDTH: f32 = 340.0;
            const GAP: f32 = 21.0;
            const SPACING: f32 = 8.0;

            for it in items {
                let anchor = find_anchor_rect(&it.source).unwrap_or(Rect {
                    x: 74.0,
                    y: 34.0,
                    w: 224.0,
                    h: 40.0,
                });
                let est_h: f32 = if it.chat_id.is_some() { 156.0 } else { 126.0 };
                let left = (anchor.x + anchor.w + GAP)
                    .min((vw - WIDTH - 8.0).max(8.0))
                    .max(8.0);
                let middle = anchor.y + anchor.h * 0.5;
                let top = (middle - est_h * 0.5)
                    .max(floor)
                    .min((vh - est_h - 8.0).max(8.0));
                floor = top + est_h + SPACING;

                let slot = el_col();
                let card = el_col();
                let ctx_txt = el_text(it.context.to_uppercase());
                let row = el_row();
                let text_col = el_col();
                let head_row = el_row();
                let title_n = el_text(it.title.clone());
                let clock_n = el_text(it.time_label.clone());
                let body_n = el_text(it.body.clone());

                let av_node = if let Some(ref url) = it.avatar_url {
                    let img = el_image(url.clone());
                    with_ui(|ui| ui.add_class(img, "pop::av_img"));
                    img
                } else {
                    let badge = el_col();
                    let ch = it
                        .title
                        .trim()
                        .chars()
                        .next()
                        .unwrap_or('T')
                        .to_ascii_uppercase()
                        .to_string();
                    let ch_n = el_text(ch);
                    with_ui(|ui| {
                        ui.add_class(badge, "pop::av_init");
                        ui.add_class(ch_n, "pop::av_init_txt");
                        ui.append_child(badge, ch_n);
                    });
                    badge
                };

                let pop_id = it.id;
                let url_opt = it.url.clone();
                let dm_label_opt = it.dm_label.clone();
                let cid_click = it.chat_id.clone();
                let mid_click = it.message_id.clone();
                with_ui(|ui| {
                    ui.add_class(slot, "pop::slot");
                    ui.set_pad(slot, Edges::trbl(top, 0.0, 0.0, left));
                    ui.add_class(card, "pop::card");
                    ui.add_class(ctx_txt, "pop::ctx");
                    ui.add_class(row, "pop::line_row");
                    ui.add_class(text_col, "pop::text_col");
                    ui.add_class(head_row, "pop::head_row");
                    ui.add_class(title_n, "pop::title");
                    ui.add_class(clock_n, "pop::clock");
                    ui.add_class(body_n, "pop::body");

                    ui.set_on_press(row, move || {
                        dismiss_popout(pop_id);
                        if let Some(ref cid) = cid_click {
                            crate::mark_dm_read(cid, mid_click.as_deref());
                        }
                        if let Some(ref dm_lbl) = dm_label_opt {
                            active_hub.set("dm".into());
                            active_channel.set(dm_lbl.clone());
                        } else if let Some(ref href) = url_opt {
                            if let Some((h, c)) = crate::resolve_href_to_channel(href) {
                                active_hub.set(h);
                                active_channel.set(c);
                            }
                        }
                    });

                    ui.append_child(head_row, title_n);
                    if !it.time_label.is_empty() {
                        ui.append_child(head_row, clock_n);
                    }
                    ui.append_child(text_col, head_row);
                    if !it.body.is_empty() {
                        ui.append_child(text_col, body_n);
                    }
                    ui.append_child(row, av_node);
                    ui.append_child(row, text_col);
                    if !it.context.is_empty() {
                        ui.append_child(card, ctx_txt);
                    }
                    ui.append_child(card, row);

                    if let Some(ref cid) = it.chat_id {
                        let sep = ui.create_col();
                        let inp = ui.create_input();
                        let draft = create_signal(String::new());
                        let cid_owned = cid.clone();
                        let mid_reply = it.message_id.clone();
                        let title_for_ph = it.title.clone();
                        ui.add_class(sep, "pop::reply_sep");
                        ui.add_class(inp, "pop::reply_input");
                        ui.bind_input(inp, draft);
                        ui.set_placeholder(
                            inp,
                            if title_for_ph.is_empty() {
                                "Reply".into()
                            } else {
                                format!("Reply to {title_for_ph}")
                            },
                        );
                        ui.set_on_submit(inp, move || {
                            let body = draft.get_untracked().trim().to_string();
                            if body.is_empty() {
                                return;
                            }
                            draft.set(String::new());
                            crate::mark_dm_read(&cid_owned, mid_reply.as_deref());
                            let chat_id = cid_owned.clone();
                            spawn_bg(move || {
                                let _ = crate::stack::send_chat_message(&chat_id, &body);
                            });
                            dismiss_popout(pop_id);
                        });
                        ui.append_child(card, sep);
                        ui.append_child(card, inp);
                    }

                    ui.append_child(slot, card);
                    ui.append_child(layer, slot);
                });
            }
        });

        layer
    }
}
