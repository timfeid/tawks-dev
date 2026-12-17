//! In-app Photo Viewer Lightbox (`chat-attachment.svelte:375-423`).
//!
//! Clicking any photo attachment, inline image URL, or GIF in chat opens this modal lightbox
//! instead of launching an external browser window. Supports:
//! - Lossless aspect-ratio `object-contain` rendering centered on a pure black stage
//! - Filename + MIME/dimensions footer
//! - `Open original` button (launches external browser) & `Close` button
//! - Click-outside backdrop dismiss and `Escape` key dismiss

use forma_core::{
    create_effect, create_signal, el_button, el_col, el_image, el_overlay, el_row, el_text,
    with_ui, Align, Color, Corners, Edges, EnterAnim, Justify, NodeId, Overflow, Signal, Size,
    StylePatch, StyleRule, StyleSheet,
};
use std::cell::RefCell;

#[derive(Clone, Debug, PartialEq)]
pub struct PhotoViewerItem {
    pub url: String,
    pub filename: String,
    pub subtitle: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl PhotoViewerItem {
    pub fn from_media(
        url: impl Into<String>,
        filename: Option<&str>,
        content_type: Option<&str>,
        width: Option<u32>,
        height: Option<u32>,
    ) -> Self {
        let url = url.into();
        let clean_name = filename
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| derive_filename_from_url(&url));
        let subtitle = format_subtitle(content_type.unwrap_or(""), &clean_name, &url, width, height);
        Self {
            url,
            filename: clean_name,
            subtitle,
            width,
            height,
        }
    }
}

thread_local! {
    static ACTIVE_PHOTO: RefCell<Option<PhotoViewerItem>> = const { RefCell::new(None) };
    static PHOTO_REV: RefCell<Option<Signal<u64>>> = const { RefCell::new(None) };
}

fn bump_rev() {
    let sig_opt = PHOTO_REV.with(|s| *s.borrow());
    if let Some(sig) = sig_opt {
        sig.update(|v| *v = v.wrapping_add(1));
    }
}

/// Open the in-app photo viewer lightbox for `item`.
pub fn open_photo_viewer(item: PhotoViewerItem) {
    if item.url.trim().is_empty() {
        return;
    }
    ACTIVE_PHOTO.with(|slot| {
        *slot.borrow_mut() = Some(item);
    });
    bump_rev();
}

/// Close the active photo viewer lightbox if open.
pub fn close_photo_viewer() {
    let had = ACTIVE_PHOTO.with(|slot| slot.borrow_mut().take().is_some());
    if had {
        bump_rev();
    }
}

#[allow(dead_code)]
pub fn is_photo_viewer_open() -> bool {
    ACTIVE_PHOTO.with(|slot| slot.borrow().is_some())
}

#[cfg(test)]
pub fn active_photo_viewer_url() -> Option<String> {
    ACTIVE_PHOTO.with(|slot| slot.borrow().as_ref().map(|p| p.url.clone()))
}

pub fn is_image_file(filename: &str, url: &str) -> bool {
    let check = |s: &str| {
        let path = s
            .split('#')
            .next()
            .unwrap_or(s)
            .split('?')
            .next()
            .unwrap_or(s)
            .to_ascii_lowercase();
        [".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif", ".bmp", ".heic"]
            .iter()
            .any(|ext| path.ends_with(ext))
    };
    check(filename) || check(url)
}

pub fn derive_filename_from_url(url: &str) -> String {
    let stripped = url
        .split('#')
        .next()
        .unwrap_or(url)
        .split('?')
        .next()
        .unwrap_or(url);
    let last = stripped
        .rsplit('/')
        .find(|seg| !seg.trim().is_empty())
        .unwrap_or("Image");
    let decoded = last.replace("%20", " ");
    if decoded.is_empty() {
        "Image".to_string()
    } else {
        decoded
    }
}

fn infer_mime_type(filename: &str, url: &str) -> &'static str {
    let pick = |s: &str| -> Option<&'static str> {
        let path = s
            .split('#')
            .next()
            .unwrap_or(s)
            .split('?')
            .next()
            .unwrap_or(s)
            .to_ascii_lowercase();
        if path.ends_with(".png") {
            Some("image/png")
        } else if path.ends_with(".jpg") || path.ends_with(".jpeg") {
            Some("image/jpeg")
        } else if path.ends_with(".webp") {
            Some("image/webp")
        } else if path.ends_with(".gif") {
            Some("image/gif")
        } else if path.ends_with(".avif") {
            Some("image/avif")
        } else if path.ends_with(".bmp") {
            Some("image/bmp")
        } else if path.ends_with(".heic") {
            Some("image/heic")
        } else {
            None
        }
    };
    pick(filename).or_else(|| pick(url)).unwrap_or("image")
}

fn format_subtitle(
    content_type: &str,
    filename: &str,
    url: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> String {
    let ct = content_type.trim();
    let label = if !ct.is_empty() {
        ct.to_string()
    } else {
        infer_mime_type(filename, url).to_string()
    };
    match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => format!("{label} · {w} × {h}"),
        _ => label,
    }
}

/// Compute `(card_w, stage_w, stage_h, img_w, img_h)` matching Tauri's
/// `max-w-[min(96vw,1200px)]` + `max-h-[82vh]` image viewport.
fn compute_lightbox_dims(
    vw: f32,
    vh: f32,
    width: Option<u32>,
    height: Option<u32>,
) -> (f32, f32, f32, f32, f32) {
    let vw = vw.max(360.0);
    let vh = vh.max(320.0);
    let max_card_w = (vw * 0.96).min(1200.0).max(320.0);
    let max_stage_w = (max_card_w - 24.0).max(280.0);
    let max_stage_h = (vh * 0.82).max(200.0);

    let (img_w, img_h) = match (width, height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let fw = w as f32;
            let fh = h as f32;
            let scale = (max_stage_w / fw).min(max_stage_h / fh).min(1.0);
            ((fw * scale).round().max(1.0), (fh * scale).round().max(1.0))
        }
        _ => {
            let iw = (max_stage_w * 0.86).clamp(320.0, 960.0).round();
            let mut ih = (max_stage_h * 0.90).clamp(220.0, 680.0).round();
            if (iw - ih).abs() <= 4.0 {
                ih = (ih - 8.0).max(200.0);
            }
            (iw, ih)
        }
    };

    let stage_w = img_w.max(360.0).min(max_stage_w);
    let stage_h = img_h.max(160.0).min(max_stage_h);
    let card_w = (stage_w + 24.0).min(max_card_w);
    (card_w, stage_w, stage_h, img_w, img_h)
}

fn ensure_styles() {
    if with_ui(|ui| ui.has_rule("pv::backdrop")) {
        return;
    }
    let rules = vec![
        StyleRule {
            class: "pv::backdrop",
            base: StylePatch {
                w: Some(Size::Fill),
                h: Some(Size::Fill),
                pad: Some(Edges::all(16.0)),
                bg: Some(Color::rgba(0, 0, 0, 212)),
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
            class: "pv::card",
            base: StylePatch {
                pad: Some(Edges::all(12.0)),
                gap: Some(8.0),
                radius: Some(Corners::all(12.0)),
                bg: Some(Color::rgb(0, 0, 0)),
                border_width: Some(1.0),
                border_color: Some(Color::rgba(255, 255, 255, 28)),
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
            class: "pv::stage",
            base: StylePatch {
                bg: Some(Color::rgb(0, 0, 0)),
                radius: Some(Corners::all(6.0)),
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
            class: "pv::img",
            base: StylePatch {
                // Keep radius 0 & overflow Visible so `forma-render` always uses lossless `object-contain`!
                radius: Some(Corners::all(0.0)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pv::footer",
            base: StylePatch {
                w: Some(Size::Fill),
                pad: Some(Edges::trbl(4.0, 4.0, 2.0, 4.0)),
                gap: Some(12.0),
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
            class: "pv::meta",
            base: StylePatch {
                w: Some(Size::Fill),
                gap: Some(2.0),
                align: Some(Align::Start),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pv::filename",
            base: StylePatch {
                font_size: Some(14.0),
                font_weight: Some(500),
                color: Some(Color::rgb(244, 244, 245)),
                ..Default::default()
            },
            hover: None,
            pressed: None,
            focus: None,
            variants: vec![],
        },
        StyleRule {
            class: "pv::subtitle",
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
            class: "pv::actions",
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
            class: "pv::btn",
            base: StylePatch {
                h: Some(Size::Px(30.0)),
                pad: Some(Edges::xy(0.0, 10.0)),
                radius: Some(Corners::all(6.0)),
                bg: Some(Color::rgba(255, 255, 255, 6)),
                border_width: Some(1.0),
                border_color: Some(Color::rgb(63, 63, 70)),
                font_size: Some(12.0),
                font_weight: Some(500),
                color: Some(Color::rgb(244, 244, 245)),
                align: Some(Align::Center),
                justify: Some(Justify::Center),
                ..Default::default()
            },
            hover: Some(StylePatch {
                bg: Some(Color::rgb(39, 39, 42)),
                ..Default::default()
            }),
            pressed: None,
            focus: None,
            variants: vec![],
        },
    ];
    with_ui(|ui| ui.register_sheet(StyleSheet { rules }));
}

pub struct PhotoViewerHost;
pub struct PhotoViewerHostProps {}

impl PhotoViewerHost {
    #[allow(dead_code)]
    pub fn mount(props: PhotoViewerHostProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, _props: PhotoViewerHostProps) -> NodeId {
        ensure_styles();
        let host = el_col();
        with_ui(|ui| ui.append_child(parent, host));

        let rev = create_signal(0u64);
        let vp_sig = create_signal(forma_core::viewport_size());
        PHOTO_REV.with(|s| *s.borrow_mut() = Some(rev));
        forma_core::on_viewport_resize(move |w, h| {
            vp_sig.set((w, h));
        });
        forma_core::on_cleanup(|| {
            PHOTO_REV.with(|s| *s.borrow_mut() = None);
            ACTIVE_PHOTO.with(|slot| *slot.borrow_mut() = None);
        });

        create_effect(move || {
            let _ = rev.get();
            let (vw, vh) = vp_sig.get();
            with_ui(|ui| ui.clear_children(host));
            let Some(item) = ACTIVE_PHOTO.with(|slot| slot.borrow().clone()) else {
                return;
            };

            let (card_w, stage_w, stage_h, img_w, img_h) =
                compute_lightbox_dims(vw, vh, item.width, item.height);

            let ov = el_overlay();
            let card = el_col();
            let stage = el_row();
            let img = el_image(item.url.clone());
            let footer = el_row();
            let meta = el_col();
            let filename_n = el_text(item.filename.clone());
            let subtitle_n = el_text(item.subtitle.clone());
            let actions = el_row();
            let open_btn = el_button("Open original");
            let close_btn = el_button("Close");
            let open_url = item.url.clone();

            with_ui(|ui| {
                ui.add_class(ov, "pv::backdrop");
                ui.set_on_dismiss(ov, close_photo_viewer);

                ui.add_class(card, "pv::card");
                ui.set_w_px(card, card_w);

                ui.add_class(stage, "pv::stage");
                ui.set_w_px(stage, stage_w);
                ui.set_h_px(stage, stage_h);

                ui.add_class(img, "pv::img");
                ui.set_w_px(img, img_w);
                ui.set_h_px(img, img_h);

                ui.add_class(footer, "pv::footer");
                ui.add_class(meta, "pv::meta");
                ui.add_class(filename_n, "pv::filename");
                ui.add_class(subtitle_n, "pv::subtitle");
                ui.add_class(actions, "pv::actions");
                ui.add_class(open_btn, "pv::btn");
                ui.add_class(close_btn, "pv::btn");

                ui.set_on_press(open_btn, move || {
                    crate::activity_webview::open_external_url(&open_url);
                });
                ui.set_on_press(close_btn, close_photo_viewer);

                ui.append_child(stage, img);
                ui.append_child(meta, filename_n);
                ui.append_child(meta, subtitle_n);
                ui.append_child(actions, open_btn);
                ui.append_child(actions, close_btn);
                ui.append_child(footer, meta);
                ui.append_child(footer, actions);
                ui.append_child(card, stage);
                ui.append_child(card, footer);
                ui.append_child(ov, card);
                ui.append_child(host, ov);
            });
        });

        host
    }
}
