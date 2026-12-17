//! 4-Layer Tauri-vs-Forma Parity Comparator & Interactive HTML Report Generator.
//!
//! Layers:
//!   A. Runtime Health Gate (console/page errors, failed requests, broken images, stuck loaders, blank frames)
//!   B. Semantic & Content Diff (normalized visible text multiset, interactive controls, images, clipping)
//!   C. Layout & Geometry Diff (landmark box deltas, scrollHeight ratio, sibling overlap detection)
//!   D. Region-Aware Perceptual Visual Diff (CIELAB ΔE76, windowed SSIM, 64x64 worst-tile ΔE, waiver masks)

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{Rgb, RgbImage};
use serde::{Deserialize, Serialize};

// ── Snapshot Schema (shared identically by Tauri parity-harness.ts and Forma parity.rs) ──

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct RectBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Viewport {
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ScrollInfo {
    pub y: f64,
    pub content_h: f64,
    pub max_y: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct FailedReq {
    pub url: String,
    pub status: u16,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct SnapshotHealth {
    #[serde(default)]
    pub console_errors: Vec<String>,
    #[serde(default)]
    pub page_errors: Vec<String>,
    #[serde(default)]
    pub failed_requests: Vec<FailedReq>,
    #[serde(default)]
    pub broken_images: Vec<String>,
    #[serde(default)]
    pub loading_indicators: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Landmark {
    pub role: String,
    pub rect: RectBox,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct SnapshotNode {
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub src: Option<String>,
    pub rect: RectBox,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub bg_color: Option<String>,
    #[serde(default)]
    pub clipped: bool,
    #[serde(default)]
    pub interactive: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct UiSnapshot {
    pub app: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub viewport: Viewport,
    #[serde(default)]
    pub scroll: ScrollInfo,
    #[serde(default)]
    pub health: SnapshotHealth,
    #[serde(default)]
    pub landmarks: Vec<Landmark>,
    #[serde(default)]
    pub nodes: Vec<SnapshotNode>,
}

// ── Waivers & Thresholds ──

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Thresholds {
    #[serde(default)]
    pub max_console_errors: usize,
    #[serde(default)]
    pub max_failed_requests: usize,
    #[serde(default = "default_missing_text_ratio")]
    pub max_missing_text_ratio: f64,
    #[serde(default = "default_landmark_delta")]
    pub max_landmark_delta_px: f64,
    #[serde(default = "default_region_de")]
    pub max_region_delta_e: f64,
    #[serde(default = "default_region_ssim")]
    pub min_region_ssim: f64,
    #[serde(default = "default_worst_tile_de")]
    pub max_worst_tile_delta_e: f64,
}

fn default_missing_text_ratio() -> f64 {
    0.05
}
fn default_landmark_delta() -> f64 {
    6.0
}
fn default_region_de() -> f64 {
    14.0
}
fn default_region_ssim() -> f64 {
    0.82
}
fn default_worst_tile_de() -> f64 {
    38.0
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            max_console_errors: 0,
            max_failed_requests: 0,
            max_missing_text_ratio: default_missing_text_ratio(),
            max_landmark_delta_px: default_landmark_delta(),
            max_region_delta_e: default_region_de(),
            min_region_ssim: default_region_ssim(),
            max_worst_tile_delta_e: default_worst_tile_de(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Waiver {
    pub id: String,
    #[serde(default)]
    pub scenes: Vec<String>,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub layer: String,
    #[serde(rename = "maskRect")]
    pub mask_rect: Option<RectBox>,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct WaiversFile {
    #[serde(default)]
    pub global_thresholds: Thresholds,
    #[serde(default)]
    pub waivers: Vec<Waiver>,
}

// ── Diff Output Models ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthDiff {
    pub pass: bool,
    pub tauri_error_count: usize,
    pub forma_error_count: usize,
    pub broken_images: Vec<String>,
    pub forma_loading_indicators: usize,
    pub forma_blank_frame: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticDiff {
    pub pass: bool,
    pub tauri_text_count: usize,
    pub forma_text_count: usize,
    pub missing_texts: Vec<String>,
    pub extra_texts: Vec<String>,
    pub missing_text_ratio: f64,
    pub tauri_buttons: usize,
    pub forma_buttons: usize,
    pub tauri_images: usize,
    pub forma_images: usize,
    pub forma_clipped_texts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LandmarkDelta {
    pub role: String,
    pub dx: f64,
    pub dy: f64,
    pub dw: f64,
    pub dh: f64,
    pub max_abs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeometryDiff {
    pub pass: bool,
    pub landmark_deltas: Vec<LandmarkDelta>,
    pub max_landmark_delta_px: f64,
    pub scroll_height_ratio: f64,
    pub forma_text_overlaps: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionScore {
    pub name: String,
    pub delta_e: f64,
    pub ssim: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PixelDiff {
    pub pass: bool,
    pub full_delta_e: f64,
    pub full_ssim: f64,
    pub worst_tile_delta_e: f64,
    pub worst_tile_box: RectBox,
    pub regions: Vec<RegionScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneReport {
    pub scene: String,
    pub platform: String,
    pub viewport: String,
    pub verdict: String, // PASS | WARN | FAIL
    pub failure_reasons: Vec<String>,
    pub tauri_png: String,
    pub forma_png: String,
    pub heatmap_png: String,
    pub health: HealthDiff,
    pub semantic: SemanticDiff,
    pub geometry: GeometryDiff,
    pub pixel: PixelDiff,
}

// ── Color Space (sRGB -> CIE L*a*b* D65) & Perceptual Metrics ──

fn srgb_to_linear(c: u8) -> f64 {
    let v = (c as f64) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn rgb_to_lab(rgb: Rgb<u8>) -> (f64, f64, f64) {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);

    // sRGB -> XYZ (D65)
    let x = (r * 0.4124564 + g * 0.3575761 + b * 0.1804375) / 0.95047;
    let y = r * 0.2126729 + g * 0.7151522 + b * 0.0721750;
    let z = (r * 0.0193339 + g * 0.1191920 + b * 0.9503041) / 1.08883;

    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

fn delta_e76(a: Rgb<u8>, b: Rgb<u8>) -> f64 {
    let (l1, a1, b1) = rgb_to_lab(a);
    let (l2, a2, b2) = rgb_to_lab(b);
    let dl = l1 - l2;
    let da = a1 - a2;
    let db = b1 - b2;
    (dl * dl + da * da + db * db).sqrt()
}

fn luma(rgb: Rgb<u8>) -> f64 {
    0.299 * (rgb[0] as f64) + 0.587 * (rgb[1] as f64) + 0.114 * (rgb[2] as f64)
}

fn is_masked(x: u32, y: u32, masks: &[RectBox]) -> bool {
    let xf = x as f64;
    let yf = y as f64;
    masks
        .iter()
        .any(|m| xf >= m.x && xf < m.x + m.w && yf >= m.y && yf < m.y + m.h)
}

fn is_blank_frame(img: &RgbImage) -> bool {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return true;
    }
    let first = *img.get_pixel(0, 0);
    let mut diff_px = 0usize;
    let mut sampled = 0usize;
    let step_x = (w / 64).max(1);
    let step_y = (h / 64).max(1);
    for y in (0..h).step_by(step_y as usize) {
        for x in (0..w).step_by(step_x as usize) {
            sampled += 1;
            let p = *img.get_pixel(x, y);
            let d = (p[0] as i32 - first[0] as i32).abs()
                + (p[1] as i32 - first[1] as i32).abs()
                + (p[2] as i32 - first[2] as i32).abs();
            if d > 12 {
                diff_px += 1;
            }
        }
    }
    (diff_px as f64) / (sampled.max(1) as f64) < 0.005
}

fn region_metrics(
    a: &RgbImage,
    b: &RgbImage,
    box_rect: (u32, u32, u32, u32),
    masks: &[RectBox],
    ssim_win: u32,
) -> (f64, f64) {
    let (x0, y0, x1, y1) = box_rect;
    let mut de_sum = 0.0;
    let mut count = 0u64;

    for y in y0..y1 {
        for x in x0..x1 {
            if is_masked(x, y, masks) {
                continue;
            }
            let pa = *a.get_pixel(x, y);
            let pb = *b.get_pixel(x, y);
            de_sum += delta_e76(pa, pb);
            count += 1;
        }
    }

    if count == 0 {
        return (0.0, 1.0);
    }
    let mean_de = de_sum / (count as f64);

    // Local windowed Mean SSIM (8x8 logical px, scaled on HiDPI) — standard perceptual metric that
    // does not collapse to near-zero on sparse dark UI backgrounds.
    let win = ssim_win.max(8);
    let c1 = (0.01_f64 * 255.0).powi(2);
    let c2 = (0.03_f64 * 255.0).powi(2);
    let mut ssim_sum = 0.0;
    let mut ssim_blocks = 0u64;
    let mut by = y0;
    while by < y1 {
        let by1 = (by + win).min(y1);
        let mut bx = x0;
        while bx < x1 {
            let bx1 = (bx + win).min(x1);
            let mut sum_a = 0.0;
            let mut sum_b = 0.0;
            let mut sum_a2 = 0.0;
            let mut sum_b2 = 0.0;
            let mut sum_ab = 0.0;
            let mut bn = 0u64;
            for y in by..by1 {
                for x in bx..bx1 {
                    if is_masked(x, y, masks) {
                        continue;
                    }
                    let la = luma(*a.get_pixel(x, y));
                    let lb = luma(*b.get_pixel(x, y));
                    sum_a += la;
                    sum_b += lb;
                    sum_a2 += la * la;
                    sum_b2 += lb * lb;
                    sum_ab += la * lb;
                    bn += 1;
                }
            }
            if bn > 0 {
                let n = bn as f64;
                let mu_a = sum_a / n;
                let mu_b = sum_b / n;
                let var_a = (sum_a2 / n - mu_a * mu_a).max(0.0);
                let var_b = (sum_b2 / n - mu_b * mu_b).max(0.0);
                let cov_ab = sum_ab / n - mu_a * mu_b;
                let ssim = ((2.0 * mu_a * mu_b + c1) * (2.0 * cov_ab + c2))
                    / ((mu_a * mu_a + mu_b * mu_b + c1) * (var_a + var_b + c2));
                ssim_sum += ssim.clamp(-1.0, 1.0);
                ssim_blocks += 1;
            }
            bx = bx1;
        }
        by = by1;
    }

    let mean_ssim = if ssim_blocks > 0 {
        ssim_sum / (ssim_blocks as f64)
    } else {
        1.0
    };
    ((mean_de * 100.0).round() / 100.0, (mean_ssim * 1000.0).round() / 1000.0)
}

fn active_masks(waivers: &WaiversFile, scene: &str, platform: &str) -> Vec<RectBox> {
    waivers
        .waivers
        .iter()
        .filter(|w| w.layer == "pixel")
        .filter(|w| w.platform.is_empty() || w.platform == "*" || w.platform.eq_ignore_ascii_case(platform))
        .filter(|w| w.scenes.iter().any(|s| s == "*" || s == scene))
        .filter_map(|w| w.mask_rect.clone())
        .collect()
}

fn norm_text(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn rects_overlap_strict(a: &RectBox, b: &RectBox) -> bool {
    let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    ox > 3.0 && oy > 3.0
}

pub fn compare_scene(
    scene: &str,
    platform: &str,
    tauri_png_path: &Path,
    forma_png_path: &Path,
    tauri_snap: &UiSnapshot,
    forma_snap: &UiSnapshot,
    waivers: &WaiversFile,
    heatmap_out: &Path,
) -> Result<SceneReport, String> {
    let t_raw = image::open(tauri_png_path)
        .map_err(|e| format!("open {}: {e}", tauri_png_path.display()))?
        .to_rgb8();
    let f_raw = image::open(forma_png_path)
        .map_err(|e| format!("open {}: {e}", forma_png_path.display()))?
        .to_rgb8();
    // Normalize to logical viewport dimensions (avoids upscaling 1x Forma to 2x Retina Tauri).
    let (tw, th_px) = t_raw.dimensions();
    let (fw, fh_px) = f_raw.dimensions();
    let (w, h) = (tw.min(fw), th_px.min(fh_px));
    let t_img = if (tw, th_px) != (w, h) {
        image::imageops::resize(&t_raw, w, h, FilterType::Lanczos3)
    } else {
        t_raw
    };
    let f_img = if (fw, fh_px) != (w, h) {
        image::imageops::resize(&f_raw, w, h, FilterType::Lanczos3)
    } else {
        f_raw
    };

    let logical_w = tauri_snap.viewport.w.max(forma_snap.viewport.w).max(1);
    let logical_h = tauri_snap.viewport.h.max(forma_snap.viewport.h).max(1);
    let sx = (w as f64 / logical_w as f64).max(1.0);
    let sy = (h as f64 / logical_h as f64).max(1.0);
    let ssim_win = (8.0 * sx.min(sy)).round().max(8.0) as u32;

    let th = &waivers.global_thresholds;
    let masks: Vec<RectBox> = active_masks(waivers, scene, platform)
        .into_iter()
        .map(|m| RectBox {
            x: m.x * sx,
            y: m.y * sy,
            w: m.w * sx,
            h: m.h * sy,
        })
        .collect();
    let mut failure_reasons = Vec::new();

    // ── Layer A: Health Gate ──
    let tauri_err_count = tauri_snap.health.console_errors.len()
        + tauri_snap.health.page_errors.len()
        + tauri_snap.health.failed_requests.len();
    let forma_err_count = forma_snap.health.console_errors.len()
        + forma_snap.health.page_errors.len()
        + forma_snap.health.failed_requests.len();
    let forma_blank = is_blank_frame(&f_img);
    let mut broken_imgs = tauri_snap.health.broken_images.clone();
    broken_imgs.extend(forma_snap.health.broken_images.clone());

    let health_pass = forma_err_count <= th.max_console_errors
        && forma_snap.health.failed_requests.len() <= th.max_failed_requests
        && forma_snap.health.loading_indicators == 0
        && !forma_blank
        && forma_snap.health.broken_images.is_empty();
    if forma_blank {
        failure_reasons.push("Health: Forma rendered a blank/solid-color frame".into());
    }
    if forma_snap.health.loading_indicators > 0 {
        failure_reasons.push(format!(
            "Health: {} loading spinner(s) still visible in Forma",
            forma_snap.health.loading_indicators
        ));
    }
    if forma_err_count > th.max_console_errors {
        failure_reasons.push(format!("Health: {forma_err_count} runtime/request error(s) in Forma"));
    }

    let health = HealthDiff {
        pass: health_pass,
        tauri_error_count: tauri_err_count,
        forma_error_count: forma_err_count,
        broken_images: broken_imgs,
        forma_loading_indicators: forma_snap.health.loading_indicators,
        forma_blank_frame: forma_blank,
    };

    // ── Layer B: Semantic & Content Diff ──
    let mut t_texts: HashSet<String> = HashSet::new();
    let mut f_texts: HashSet<String> = HashSet::new();
    let mut t_orig_map: HashMap<String, String> = HashMap::new();
    let mut f_orig_map: HashMap<String, String> = HashMap::new();

    for n in &tauri_snap.nodes {
        if matches!(n.kind.as_str(), "text" | "button") {
            let k = norm_text(&n.text);
            if k.len() >= 2 {
                t_texts.insert(k.clone());
                t_orig_map.entry(k).or_insert_with(|| n.text.clone());
            }
        }
    }
    for n in &forma_snap.nodes {
        if matches!(n.kind.as_str(), "text" | "button") {
            let k = norm_text(&n.text);
            if k.len() >= 2 {
                f_texts.insert(k.clone());
                f_orig_map.entry(k).or_insert_with(|| n.text.clone());
            }
        }
    }

    let mut missing_texts: Vec<String> = t_texts
        .difference(&f_texts)
        .filter_map(|k| t_orig_map.get(k).cloned())
        .collect();
    missing_texts.sort();
    let mut extra_texts: Vec<String> = f_texts
        .difference(&t_texts)
        .filter_map(|k| f_orig_map.get(k).cloned())
        .collect();
    extra_texts.sort();

    let missing_ratio = if t_texts.is_empty() {
        0.0
    } else {
        (missing_texts.len() as f64) / (t_texts.len() as f64)
    };
    let tauri_buttons = tauri_snap.nodes.iter().filter(|n| n.kind == "button").count();
    let forma_buttons = forma_snap.nodes.iter().filter(|n| n.kind == "button").count();
    let tauri_images = tauri_snap.nodes.iter().filter(|n| n.kind == "image").count();
    let forma_images = forma_snap.nodes.iter().filter(|n| n.kind == "image").count();
    let forma_clipped: Vec<String> = forma_snap
        .nodes
        .iter()
        .filter(|n| n.clipped && !n.text.trim().is_empty())
        .map(|n| n.text.clone())
        .take(25)
        .collect();

    let semantic_pass = missing_ratio <= th.max_missing_text_ratio;
    if !semantic_pass {
        failure_reasons.push(format!(
            "Semantic: {:.1}% of Tauri text missing in Forma ({}/{} items)",
            missing_ratio * 100.0,
            missing_texts.len(),
            t_texts.len()
        ));
    }

    let semantic = SemanticDiff {
        pass: semantic_pass,
        tauri_text_count: t_texts.len(),
        forma_text_count: f_texts.len(),
        missing_texts: missing_texts.into_iter().take(40).collect(),
        extra_texts: extra_texts.into_iter().take(40).collect(),
        missing_text_ratio: (missing_ratio * 1000.0).round() / 1000.0,
        tauri_buttons,
        forma_buttons,
        tauri_images,
        forma_images,
        forma_clipped_texts: forma_clipped,
    };

    // ── Layer C: Layout & Geometry Diff ──
    let t_lm: BTreeMap<&str, &RectBox> = tauri_snap
        .landmarks
        .iter()
        .map(|l| (l.role.as_str(), &l.rect))
        .collect();
    let f_lm: BTreeMap<&str, &RectBox> = forma_snap
        .landmarks
        .iter()
        .map(|l| (l.role.as_str(), &l.rect))
        .collect();

    let mut landmark_deltas = Vec::new();
    let mut max_lm_delta = 0.0f64;
    for (role, tr) in &t_lm {
        if let Some(fr) = f_lm.get(role) {
            let dx = (fr.x - tr.x).round();
            let dy = (fr.y - tr.y).round();
            let dw = (fr.w - tr.w).round();
            let dh = (fr.h - tr.h).round();
            let m = dx.abs().max(dy.abs()).max(dw.abs()).max(dh.abs());
            if m > max_lm_delta {
                max_lm_delta = m;
            }
            landmark_deltas.push(LandmarkDelta {
                role: (*role).to_string(),
                dx,
                dy,
                dw,
                dh,
                max_abs: m,
            });
        }
    }

    // Sibling text overlap detector in Forma (ignore pairs where one node sits under a floating popover/overlay)
    let floating_overlays: Vec<&RectBox> = forma_snap
        .nodes
        .iter()
        .filter(|n| {
            n.kind == "overlay"
                && n.rect.w > 20.0
                && n.rect.h > 20.0
                && !(n.rect.w >= forma_snap.viewport.w as f64 * 0.9
                    && n.rect.h >= forma_snap.viewport.h as f64 * 0.9)
        })
        .map(|n| &n.rect)
        .collect();
    let text_rects: Vec<&RectBox> = forma_snap
        .nodes
        .iter()
        .filter(|n| n.kind == "text" && n.rect.w > 4.0 && n.rect.h > 4.0)
        .map(|n| &n.rect)
        .collect();
    let mut forma_overlaps = 0usize;
    for i in 0..text_rects.len() {
        for j in (i + 1)..text_rects.len() {
            if rects_overlap_strict(text_rects[i], text_rects[j]) {
                let ix = text_rects[i].x.max(text_rects[j].x) + 1.0;
                let iy = text_rects[i].y.max(text_rects[j].y) + 1.0;
                let under_popover = floating_overlays.iter().any(|ov| {
                    ix >= ov.x && ix <= ov.x + ov.w && iy >= ov.y && iy <= ov.y + ov.h
                });
                if !under_popover {
                    forma_overlaps += 1;
                }
            }
        }
    }

    let scroll_ratio = if tauri_snap.scroll.content_h > 0.0 {
        ((forma_snap.scroll.content_h / tauri_snap.scroll.content_h) * 100.0).round() / 100.0
    } else {
        1.0
    };
    let geometry_pass = max_lm_delta <= th.max_landmark_delta_px && forma_overlaps == 0;
    if max_lm_delta > th.max_landmark_delta_px {
        failure_reasons.push(format!(
            "Geometry: landmark shift {:.1}px exceeds {:.1}px threshold",
            max_lm_delta, th.max_landmark_delta_px
        ));
    }
    if forma_overlaps > 0 {
        failure_reasons.push(format!(
            "Geometry: {forma_overlaps} overlapping text box pair(s) in Forma"
        ));
    }

    let geometry = GeometryDiff {
        pass: geometry_pass,
        landmark_deltas,
        max_landmark_delta_px: max_lm_delta,
        scroll_height_ratio: scroll_ratio,
        forma_text_overlaps: forma_overlaps,
    };

    // ── Layer D: Region-Aware CIELAB ΔE + SSIM + 64x64 Worst-Tile + Heatmap ──
    let mut heatmap = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            if is_masked(x, y, &masks) {
                heatmap.put_pixel(x, y, Rgb([40, 44, 52]));
                continue;
            }
            let de = delta_e76(*t_img.get_pixel(x, y), *f_img.get_pixel(x, y));
            let v = (de * 4.5).clamp(0.0, 255.0) as u8;
            // Dark background -> amber -> hot red heatmap
            let r = v;
            let g = if v > 140 { 255 - ((v - 140) * 2).min(200) } else { v / 2 };
            let b = if v < 40 { 24 } else { 0 };
            heatmap.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    if let Some(parent) = heatmap_out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    heatmap
        .save(heatmap_out)
        .map_err(|e| format!("save heatmap {}: {e}", heatmap_out.display()))?;

    let (full_de, full_ssim) = region_metrics(&t_img, &f_img, (0, 0, w, h), &masks, ssim_win);

    // Semantic regions (adapts automatically to desktop vs mobile < 768px and HiDPI Retina scale)
    let mut region_boxes: Vec<(&str, (u32, u32, u32, u32))> = Vec::new();
    let top_h = ((32.0 * sy).round() as u32).min(h);
    region_boxes.push(("topbar", (0, 0, w, top_h)));
    if logical_w >= 768 {
        let side_w = ((352.0 * sx).round() as u32).min(w / 2);
        let right_x = w.saturating_sub((280.0 * sx).round() as u32).max(side_w);
        region_boxes.push(("sidebar", (0, top_h, side_w, h)));
        region_boxes.push(("main", (side_w, top_h, right_x, h)));
        if right_x < w {
            region_boxes.push(("userlist", (right_x, top_h, w, h)));
        }
    } else {
        region_boxes.push(("main", (0, top_h, w, h)));
    }

    let mut regions = Vec::new();
    let mut worst_region_fail = false;
    for (name, rbox) in region_boxes {
        let (de, ssim) = region_metrics(&t_img, &f_img, rbox, &masks, ssim_win);
        if de > th.max_region_delta_e || ssim < th.min_region_ssim {
            worst_region_fail = true;
            failure_reasons.push(format!(
                "Visual[{name}]: ΔE={de:.2} (max {:.1}), SSIM={ssim:.3} (min {:.2})",
                th.max_region_delta_e, th.min_region_ssim
            ));
        }
        regions.push(RegionScore {
            name: name.to_string(),
            delta_e: de,
            ssim,
        });
    }

    // Worst 64x64 logical-px tile scan (catches localized defects hidden in mostly-dark screens)
    let tile_w = ((64.0 * sx).round() as u32).max(16);
    let tile_h = ((64.0 * sy).round() as u32).max(16);
    let mut worst_tile_de = 0.0f64;
    let mut worst_tile_box = RectBox::default();
    for ty in (0..h).step_by(tile_h as usize) {
        for tx in (0..w).step_by(tile_w as usize) {
            let x1 = (tx + tile_w).min(w);
            let y1 = (ty + tile_h).min(h);
            let (t_de, _) = region_metrics(&t_img, &f_img, (tx, ty, x1, y1), &masks, ssim_win);
            if t_de > worst_tile_de {
                worst_tile_de = t_de;
                worst_tile_box = RectBox {
                    x: (tx as f64 / sx).round(),
                    y: (ty as f64 / sy).round(),
                    w: ((x1 - tx) as f64 / sx).round(),
                    h: ((y1 - ty) as f64 / sy).round(),
                };
            }
        }
    }
    if worst_tile_de > th.max_worst_tile_delta_e {
        worst_region_fail = true;
        failure_reasons.push(format!(
            "Visual[worst-tile]: 64x64 patch at ({:.0},{:.0}) has ΔE={worst_tile_de:.1} (max {:.1})",
            worst_tile_box.x, worst_tile_box.y, th.max_worst_tile_delta_e
        ));
    }

    let pixel = PixelDiff {
        pass: !worst_region_fail,
        full_delta_e: full_de,
        full_ssim,
        worst_tile_delta_e: worst_tile_de,
        worst_tile_box,
        regions,
    };

    let verdict = if !health.pass || !semantic.pass || !geometry.pass || !pixel.pass {
        "FAIL"
    } else if full_de > th.max_region_delta_e * 0.75 || !semantic.forma_clipped_texts.is_empty() {
        "WARN"
    } else {
        "PASS"
    }
    .to_string();

    Ok(SceneReport {
        scene: scene.to_string(),
        platform: platform.to_string(),
        viewport: format!("{logical_w}x{logical_h}"),
        verdict,
        failure_reasons,
        tauri_png: tauri_png_path.to_string_lossy().into_owned(),
        forma_png: forma_png_path.to_string_lossy().into_owned(),
        heatmap_png: heatmap_out.to_string_lossy().into_owned(),
        health,
        semantic,
        geometry,
        pixel,
    })
}

pub fn generate_html_report(reports: &[SceneReport], out_html: &Path) -> Result<(), String> {
    let mut sorted = reports.to_vec();
    let rank = |v: &str| match v {
        "FAIL" => 0,
        "WARN" => 1,
        _ => 2,
    };
    sorted.sort_by(|a, b| {
        rank(&a.verdict).cmp(&rank(&b.verdict)).then_with(|| {
            b.pixel
                .worst_tile_delta_e
                .partial_cmp(&a.pixel.worst_tile_delta_e)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    let total = sorted.len();
    let pass_n = sorted.iter().filter(|r| r.verdict == "PASS").count();
    let warn_n = sorted.iter().filter(|r| r.verdict == "WARN").count();
    let fail_n = sorted.iter().filter(|r| r.verdict == "FAIL").count();
    let data_json = serde_json::to_string(&sorted).map_err(|e| e.to_string())?;

    let html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Tauri vs Forma — 4-Layer Parity Report</title>
<style>
  body {{ margin: 0; font-family: -apple-system, BlinkMacSystemFont, Inter, sans-serif; background: #09090b; color: #fafafa; }}
  header {{ padding: 20px 28px; border-bottom: 1px solid #27272a; display: flex; justify-content: space-between; align-items: center; gap: 16px; flex-wrap: wrap; }}
  .kpis {{ display: flex; gap: 12px; }}
  .kpi {{ background: #18181b; border: 1px solid #27272a; border-radius: 10px; padding: 10px 16px; min-width: 90px; }}
  .kpi b {{ display: block; font-size: 22px; }}
  .kpi span {{ font-size: 12px; color: #a1a1aa; }}
  .pass {{ color: #4ade80; }} .warn {{ color: #facc15; }} .fail {{ color: #f87171; }}
  .toolbar {{ padding: 14px 28px; display: flex; gap: 10px; align-items: center; border-bottom: 1px solid #1f1f23; }}
  .toolbar button {{ background: #18181b; color: #e4e4e7; border: 1px solid #27272a; border-radius: 8px; padding: 6px 12px; cursor: pointer; }}
  .toolbar button.active {{ background: #39ff14; color: #050507; border-color: #39ff14; font-weight: 700; }}
  .toolbar input {{ background: #111114; color: #fafafa; border: 1px solid #27272a; border-radius: 8px; padding: 6px 12px; width: 260px; }}
  main {{ padding: 20px 28px; display: flex; flex-direction: column; gap: 18px; }}
  .card {{ background: #111114; border: 1px solid #27272a; border-radius: 14px; overflow: hidden; }}
  .card-head {{ padding: 14px 18px; display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid #1f1f23; flex-wrap: wrap; gap: 10px; }}
  .badge {{ padding: 3px 9px; border-radius: 999px; font-size: 11px; font-weight: 700; }}
  .badge.PASS {{ background: #052e16; color: #4ade80; }}
  .badge.WARN {{ background: #422006; color: #facc15; }}
  .badge.FAIL {{ background: #450a0a; color: #f87171; }}
  * {{ box-sizing: border-box; }}
  .card-body {{ padding: 16px 18px; display: grid; grid-template-columns: minmax(0, 1.6fr) minmax(280px, 1fr); gap: 18px; align-items: start; }}
  @media (max-width: 1024px) {{ .card-body {{ grid-template-columns: 1fr; }} }}
  .viewer {{ position: relative; min-width: 0; }}
  .curtain {{ position: relative; overflow: hidden; border: 1px solid #27272a; border-radius: 10px; background: #000; }}
  .curtain img.base {{ display: block; width: 100%; height: auto; }}
  .curtain img.top-img {{ position: absolute; inset: 0; width: 100%; height: 100%; object-fit: fill; clip-path: inset(0 50% 0 0); pointer-events: none; }}
  .curtain .divider {{ position: absolute; top: 0; bottom: 0; left: 50%; width: 2px; background: #39ff14; box-shadow: 0 0 8px #39ff14aa; pointer-events: none; transform: translateX(-1px); }}
  .curtain .corner-tag {{ position: absolute; top: 8px; padding: 2px 8px; border-radius: 6px; font-size: 11px; font-weight: 700; letter-spacing: .04em; background: rgba(9,9,11,0.82); border: 1px solid rgba(255,255,255,0.16); pointer-events: none; z-index: 2; }}
  .curtain .corner-tag.left {{ left: 8px; color: #39ff14; }}
  .curtain .corner-tag.right {{ right: 8px; color: #38bdf8; }}
  .slider-row {{ margin-top: 8px; display: flex; align-items: center; gap: 8px; font-size: 12px; color: #a1a1aa; flex-wrap: wrap; }}
  .slider-row input {{ flex: 1; min-width: 140px; }}
  .slider-row .mode-btn {{ background: #18181b; color: #e4e4e7; border: 1px solid #27272a; border-radius: 6px; padding: 3px 8px; font-size: 11px; cursor: pointer; }}
  .slider-row .mode-btn:hover {{ background: #27272a; }}
  .metrics {{ font-size: 13px; display: flex; flex-direction: column; gap: 10px; min-width: 0; }}
  .box {{ background: #09090b; border: 1px solid #27272a; border-radius: 10px; padding: 10px 12px; overflow-wrap: anywhere; }}
  .box h4 {{ margin: 0 0 6px; font-size: 12px; text-transform: uppercase; letter-spacing: .04em; color: #a1a1aa; }}
  ul {{ margin: 4px 0 0; padding-left: 18px; }}
  code {{ font-family: ui-monospace, Menlo, monospace; font-size: 12px; color: #e4e4e7; overflow-wrap: anywhere; }}
</style>
</head>
<body>
<header>
  <div>
    <h2 style="margin:0">Tauri (Known Good) vs Forma — 4-Layer Parity Report</h2>
    <div style="color:#a1a1aa;font-size:13px;margin-top:4px">Sorted worst-first: Health Gate · Semantic Text/Elements · Layout Geometry · Region CIELAB ΔE &amp; SSIM</div>
  </div>
  <div class="kpis">
    <div class="kpi"><b>{total}</b><span>Total</span></div>
    <div class="kpi"><b class="pass">{pass_n}</b><span>Pass</span></div>
    <div class="kpi"><b class="warn">{warn_n}</b><span>Warn</span></div>
    <div class="kpi"><b class="fail">{fail_n}</b><span>Fail</span></div>
  </div>
</header>
<div class="toolbar">
  <button class="active" onclick="setFilter('ALL', this)">All</button>
  <button onclick="setFilter('FAIL', this)">Fail ({fail_n})</button>
  <button onclick="setFilter('WARN', this)">Warn ({warn_n})</button>
  <button onclick="setFilter('PASS', this)">Pass ({pass_n})</button>
  <input id="q" placeholder="Filter scene id..." oninput="render()" />
</div>
<main id="list"></main>
<script>
const REPORTS = {data_json};
let filter = 'ALL';
function setFilter(f, btn) {{
  filter = f;
  document.querySelectorAll('.toolbar button').forEach(b => b.classList.remove('active'));
  btn.classList.add('active');
  render();
}}
function setCurtain(idx, val) {{
  const p = Number(val);
  const topEl = document.getElementById('top-' + idx);
  const divEl = document.getElementById('div-' + idx);
  const rngEl = document.getElementById('rng-' + idx);
  if (topEl) topEl.style.clipPath = 'inset(0 ' + (100 - p) + '% 0 0)';
  if (divEl) {{ divEl.style.left = p + '%'; divEl.style.opacity = (p <= 0 || p >= 100) ? '0' : '1'; }}
  if (rngEl && rngEl.value !== String(p)) rngEl.value = String(p);
}}
function esc(s) {{ return String(s).replace(/[&<>"]/g, c => ({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}}[c])); }}
function render() {{
  const q = document.getElementById('q').value.trim().toLowerCase();
  const root = document.getElementById('list');
  const items = REPORTS.filter(r => (filter === 'ALL' || r.verdict === filter) && (!q || r.scene.toLowerCase().includes(q)));
  root.innerHTML = items.map((r, idx) => `
    <section class="card">
      <div class="card-head">
        <div>
          <span class="badge ${{r.verdict}}">${{r.verdict}}</span>
          <strong style="margin-left:8px">${{esc(r.scene)}}</strong>
          <span style="color:#a1a1aa;margin-left:8px">${{esc(r.viewport)}} · ${{esc(r.platform)}}</span>
        </div>
        <div style="font-size:12px;color:#d4d4d8">
          Full ΔE=${{r.pixel.full_delta_e}} · SSIM=${{r.pixel.full_ssim}} · WorstTile=${{r.pixel.worst_tile_delta_e}} · MissingText=${{(r.semantic.missing_text_ratio*100).toFixed(1)}}%
        </div>
      </div>
      <div class="card-body">
        <div class="viewer">
          <div class="curtain">
            <img class="base" src="file://${{esc(r.tauri_png)}}" alt="Tauri" />
            <img class="top-img" id="top-${{idx}}" src="file://${{esc(r.forma_png)}}" alt="Forma" />
            <span class="corner-tag left">FORMA</span>
            <span class="corner-tag right">TAURI</span>
            <div class="divider" id="div-${{idx}}"></div>
          </div>
          <div class="slider-row">
            <button class="mode-btn" onclick="setCurtain(${{idx}}, 0)">Tauri</button>
            <input id="rng-${{idx}}" type="range" min="0" max="100" value="50" oninput="setCurtain(${{idx}}, this.value)" />
            <button class="mode-btn" onclick="setCurtain(${{idx}}, 100)">Forma</button>
            <button class="mode-btn" onclick="setCurtain(${{idx}}, 50)">50/50</button>
            <a href="file://${{esc(r.heatmap_png)}}" target="_blank" style="color:#39ff14">Open 4x ΔE Heatmap</a>
          </div>
        </div>
        <div class="metrics">
          ${{r.failure_reasons.length ? `<div class="box"><h4 class="fail">Failures</h4><ul>${{r.failure_reasons.map(f => `<li>${{esc(f)}}</li>`).join('')}}</ul></div>` : ''}}
          <div class="box">
            <h4>Layer B — Semantic</h4>
            <div>Texts: Tauri=${{r.semantic.tauri_text_count}} · Forma=${{r.semantic.forma_text_count}} · Buttons: ${{r.semantic.tauri_buttons}}/${{r.semantic.forma_buttons}}</div>
            ${{r.semantic.missing_texts.length ? `<div style="margin-top:6px;color:#fca5a5">Missing: <code>${{esc(r.semantic.missing_texts.slice(0,10).join(' | '))}}</code></div>` : ''}}
          </div>
          <div class="box">
            <h4>Layer C — Geometry</h4>
            <div>Max landmark shift: <b>${{r.geometry.max_landmark_delta_px}}px</b> · Scroll ratio: ${{r.geometry.scroll_height_ratio}} · Overlaps: ${{r.geometry.forma_text_overlaps}}</div>
          </div>
          <div class="box">
            <h4>Layer D — Regions</h4>
            ${{r.pixel.regions.map(rg => `<div><code>${{esc(rg.name)}}</code>: ΔE=${{rg.delta_e}} · SSIM=${{rg.ssim}}</div>`).join('')}}
          </div>
        </div>
      </div>
    </section>
  `).join('');
}}
render();
</script>
</body>
</html>
"#
    );

    if let Some(parent) = out_html.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(out_html, html).map_err(|e| format!("write {}: {e}", out_html.display()))
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: forma-parity <diff|report> [flags]");
        std::process::exit(2);
    }
    match args[1].as_str() {
        "diff" => {
            let scene = flag(&args, "--scene").expect("--scene required");
            let platform = flag(&args, "--platform").unwrap_or_else(|| "unknown".into());
            let tauri_png = PathBuf::from(flag(&args, "--tauri-png").expect("--tauri-png required"));
            let forma_png = PathBuf::from(flag(&args, "--forma-png").expect("--forma-png required"));
            let tauri_snap_p = PathBuf::from(flag(&args, "--tauri-snap").expect("--tauri-snap required"));
            let forma_snap_p = PathBuf::from(flag(&args, "--forma-snap").expect("--forma-snap required"));
            let out_dir = PathBuf::from(flag(&args, "--out-dir").expect("--out-dir required"));
            let waivers: WaiversFile = flag(&args, "--waivers")
                .and_then(|p| fs::read_to_string(p).ok())
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();

            let t_snap: UiSnapshot =
                serde_json::from_str(&fs::read_to_string(&tauri_snap_p).expect("read tauri snap"))
                    .expect("parse tauri snap");
            let f_snap: UiSnapshot =
                serde_json::from_str(&fs::read_to_string(&forma_snap_p).expect("read forma snap"))
                    .expect("parse forma snap");

            let heatmap = out_dir.join(format!("{scene}_heatmap.png"));
            let report = compare_scene(
                &scene,
                &platform,
                &tauri_png,
                &forma_png,
                &t_snap,
                &f_snap,
                &waivers,
                &heatmap,
            )
            .unwrap_or_else(|e| {
                eprintln!("diff error: {e}");
                std::process::exit(1);
            });

            fs::create_dir_all(&out_dir).expect("mkdir out_dir");
            let out_json = out_dir.join(format!("{scene}_result.json"));
            fs::write(&out_json, serde_json::to_string_pretty(&report).unwrap()).expect("write result");
            println!(
                "[{}] {} | ΔE={:.2} SSIM={:.3} worst_tile={:.1} missing_text={:.1}% lm_shift={:.1}px",
                report.verdict,
                report.scene,
                report.pixel.full_delta_e,
                report.pixel.full_ssim,
                report.pixel.worst_tile_delta_e,
                report.semantic.missing_text_ratio * 100.0,
                report.geometry.max_landmark_delta_px
            );
        }
        "report" => {
            let results_dir = PathBuf::from(flag(&args, "--results-dir").expect("--results-dir required"));
            let out_html = PathBuf::from(flag(&args, "--out-html").expect("--out-html required"));
            let out_json = PathBuf::from(flag(&args, "--out-json").expect("--out-json required"));
            let mut reports = Vec::new();
            for entry in fs::read_dir(&results_dir).expect("read results_dir").flatten() {
                let p = entry.path();
                if p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.ends_with("_result.json"))
                    .unwrap_or(false)
                {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(r) = serde_json::from_str::<SceneReport>(&raw) {
                            reports.push(r);
                        }
                    }
                }
            }
            fs::write(&out_json, serde_json::to_string_pretty(&reports).unwrap()).expect("write report.json");
            generate_html_report(&reports, &out_html).expect("write report.html");
            let fails = reports.iter().filter(|r| r.verdict == "FAIL").count();
            println!(
                "Report generated: {} scenes ({} FAIL) -> {}",
                reports.len(),
                fails,
                out_html.display()
            );
            if fails > 0 {
                std::process::exit(1);
            }
        }
        other => {
            eprintln!("unknown subcommand: {other}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_solid_with_card(bg: Rgb<u8>, card: Rgb<u8>, card_x: u32, card_y: u32) -> RgbImage {
        let mut img = RgbImage::from_pixel(256, 256, bg);
        for y in card_y..(card_y + 64).min(256) {
            for x in card_x..(card_x + 64).min(256) {
                img.put_pixel(x, y, card);
            }
        }
        img
    }

    fn base_snap(app: &str) -> UiSnapshot {
        UiSnapshot {
            app: app.into(),
            platform: "macos".into(),
            url: "/store".into(),
            viewport: Viewport { w: 256, h: 256 },
            scroll: ScrollInfo { y: 0.0, content_h: 512.0, max_y: 256.0 },
            health: SnapshotHealth::default(),
            landmarks: vec![
                Landmark { role: "topbar".into(), rect: RectBox { x: 0.0, y: 0.0, w: 256.0, h: 32.0 } },
                Landmark { role: "main".into(), rect: RectBox { x: 64.0, y: 32.0, w: 192.0, h: 224.0 } },
            ],
            nodes: vec![
                SnapshotNode {
                    kind: "text".into(),
                    text: "Store".into(),
                    rect: RectBox { x: 80.0, y: 48.0, w: 60.0, h: 20.0 },
                    ..Default::default()
                },
                SnapshotNode {
                    kind: "button".into(),
                    text: "Buy Now".into(),
                    rect: RectBox { x: 80.0, y: 90.0, w: 80.0, h: 32.0 },
                    interactive: true,
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn identical_scenes_pass_all_four_layers() {
        let dir = std::env::temp_dir().join("forma_parity_test_pass");
        let _ = fs::create_dir_all(&dir);
        let img = mk_solid_with_card(Rgb([9, 9, 11]), Rgb([57, 255, 20]), 64, 64);
        let tp = dir.join("t.png");
        let fp = dir.join("f.png");
        let hm = dir.join("h.png");
        img.save(&tp).unwrap();
        img.save(&fp).unwrap();

        let report = compare_scene(
            "store",
            "macos",
            &tp,
            &fp,
            &base_snap("tauri"),
            &base_snap("forma"),
            &WaiversFile::default(),
            &hm,
        )
        .unwrap();
        assert_eq!(report.verdict, "PASS");
        assert!(report.health.pass && report.semantic.pass && report.geometry.pass && report.pixel.pass);
        assert_eq!(report.pixel.full_delta_e, 0.0);
        assert_eq!(report.pixel.full_ssim, 1.0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn catches_hidden_dark_page_defect_missing_text_and_landmark_shift() {
        let dir = std::env::temp_dir().join("forma_parity_test_fail");
        let _ = fs::create_dir_all(&dir);
        // Dark screen where Tauri has a bright neon card and Forma dropped it!
        let t_img = mk_solid_with_card(Rgb([9, 9, 11]), Rgb([57, 255, 20]), 128, 128);
        let f_img = mk_solid_with_card(Rgb([9, 9, 11]), Rgb([9, 9, 11]), 128, 128);
        let tp = dir.join("t.png");
        let fp = dir.join("f.png");
        let hm = dir.join("h.png");
        t_img.save(&tp).unwrap();
        f_img.save(&fp).unwrap();

        let mut f_snap = base_snap("forma");
        f_snap.nodes.pop(); // drop "Buy Now" button
        f_snap.landmarks[1].rect.x += 18.0; // shift main landmark 18px

        let report = compare_scene(
            "store",
            "linux",
            &tp,
            &fp,
            &base_snap("tauri"),
            &f_snap,
            &WaiversFile::default(),
            &hm,
        )
        .unwrap();
        assert_eq!(report.verdict, "FAIL");
        assert!(!report.health.pass, "blank Forma frame must trip health gate");
        assert!(!report.semantic.pass, "missing Buy Now must trip semantic diff");
        assert!(!report.geometry.pass, "18px shift must trip geometry diff");
        assert!(
            report.pixel.worst_tile_delta_e > 50.0,
            "worst 64x64 tile must catch localized missing card even on dark page"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn waiver_mask_suppresses_macos_traffic_lights() {
        let dir = std::env::temp_dir().join("forma_parity_test_waiver");
        let _ = fs::create_dir_all(&dir);
        let mut t_img = mk_solid_with_card(Rgb([9, 9, 11]), Rgb([80, 90, 120]), 100, 100);
        let f_img = mk_solid_with_card(Rgb([9, 9, 11]), Rgb([80, 90, 120]), 100, 100);
        // Paint bright red traffic lights in top-left 0..96 x 0..32 of Tauri only
        for y in 4..20 {
            for x in 8..72 {
                t_img.put_pixel(x, y, Rgb([255, 60, 60]));
            }
        }
        let tp = dir.join("t.png");
        let fp = dir.join("f.png");
        let hm = dir.join("h.png");
        t_img.save(&tp).unwrap();
        f_img.save(&fp).unwrap();

        let waivers = WaiversFile {
            global_thresholds: Thresholds::default(),
            waivers: vec![Waiver {
                id: "macos-lights".into(),
                scenes: vec!["*".into()],
                platform: "macos".into(),
                layer: "pixel".into(),
                mask_rect: Some(RectBox { x: 0.0, y: 0.0, w: 96.0, h: 32.0 }),
                reason: "macOS traffic lights".into(),
            }],
        };

        let report = compare_scene(
            "store",
            "macos",
            &tp,
            &fp,
            &base_snap("tauri"),
            &base_snap("forma"),
            &waivers,
            &hm,
        )
        .unwrap();
        assert_eq!(report.verdict, "PASS");
        assert_eq!(report.pixel.worst_tile_delta_e, 0.0);

        let html_path = dir.join("report.html");
        generate_html_report(&[report], &html_path).unwrap();
        let html = fs::read_to_string(&html_path).unwrap();
        assert!(html.contains("Tauri (Known Good) vs Forma"));
        assert!(html.contains("store"));
        let _ = fs::remove_dir_all(&dir);
    }
}
