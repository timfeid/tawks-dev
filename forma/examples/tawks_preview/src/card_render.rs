//! Web-parity ShowcaseCard & LobbyCard animated compositor:
//! - `CardBackdrop`: `banner_url` (object-cover) + cached static layers (`dots`, `checker`, `grid`,
//!   `stripes`, `flannel`, W3C HSL `tint`, `duotone`, `scanlines`, `vignette`) + animated drifting/
//!   spinning particles (`leaves`, `maple-fall`, `flurries`, `blizzard`, `sparks`, `confetti-drift`,
//!   `bubbles`, `starfield`, `rain`) + animated `CardEffect` (`aurora`, `embers`, `snowfall`,
//!   `gilded`, `holo-shimmer`) + smooth bottom `h-16` fade to `#09090b`.
//! - `ShowcaseMedalView`: animated 148px featured showcase strip with radial accent glow, bottom
//!   accent bar, pulsing `TrophyDisplay` (`trophy-spotlight`, `trophy-pedestal`, etc.), and a
//!   3D turntable-rotating metallic medal with beveled rim thickness, sweeping specular glare,
//!   and floating shimmer motes.
//! - `ProfileCharView`: animated character + full `party_costume_of` costume parity (all hats,
//!   seasonal heads, glasses, headphones, halo, scarf, jersey/hoodie, tints, `CardStand`, and
//!   animated character).

use crate::shell_data::{CardLookSpec, CharacterLookSpec};
use forma_core::{
    create_effect, el_canvas, el_col, el_stack, el_text, on_cleanup, spawn_bg, update_canvas_rgba,
    with_ui, Align, Color, Corners, Edges, FontFamily, Justify, NodeId, Overflow, Prop, Size,
    StylePatch, StyleRule, StyleSheet,
};
use image::imageops::FilterType;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static BANNER_IMG_CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<image::DynamicImage>>>>> =
    OnceLock::new();
static BANNER_FETCHING: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
static CANVAS_ANIM_GENS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();

fn claim_canvas_anim_gen(key: &str) -> u64 {
    let map = CANVAS_ANIM_GENS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut g) = map.lock() {
        let next = g.get(key).copied().unwrap_or(0).wrapping_add(1).max(1);
        g.insert(key.to_string(), next);
        next
    } else {
        1
    }
}

fn is_canvas_anim_gen(key: &str, gen: u64) -> bool {
    CANVAS_ANIM_GENS
        .get()
        .and_then(|m| m.lock().ok())
        .and_then(|g| g.get(key).copied())
        == Some(gen)
}

fn release_canvas_anim_gen(key: &str, gen: u64) {
    if let Some(m) = CANVAS_ANIM_GENS.get() {
        if let Ok(mut g) = m.lock() {
            if g.get(key).copied() == Some(gen) {
                g.insert(key.to_string(), gen.wrapping_add(1));
            }
        }
    }
}

pub fn parse_hex_rgb(hex: &str, fallback: (f32, f32, f32)) -> (f32, f32, f32) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        let r = u8::from_str_radix(&h[0..2], 16).ok();
        let g = u8::from_str_radix(&h[2..4], 16).ok();
        let b = u8::from_str_radix(&h[4..6], 16).ok();
        if let (Some(r), Some(g), Some(b)) = (r, g, b) {
            return (r as f32, g as f32, b as f32);
        }
    }
    fallback
}

fn cached_banner_image(url: &str) -> Option<Arc<image::DynamicImage>> {
    if url.is_empty() {
        return None;
    }
    BANNER_IMG_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|g| g.get(url).cloned().flatten())
}

fn ensure_banner_downloaded(
    url: String,
    on_ready: impl FnOnce(Arc<image::DynamicImage>) + Send + 'static,
) {
    if url.is_empty() || cfg!(test) {
        return;
    }
    if let Some(img) = cached_banner_image(&url) {
        on_ready(img);
        return;
    }
    let already = BANNER_FETCHING
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
        .map(|mut s| !s.insert(url.clone()))
        .unwrap_or(true);
    if already {
        return;
    }
    spawn_bg(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(8))
            .build();
        let decoded = agent
            .get(&url)
            .set("User-Agent", "TawksForma/1.0")
            .call()
            .ok()
            .and_then(|resp| {
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).ok()?;
                image::load_from_memory(&bytes).ok().map(Arc::new)
            });
        if let Ok(mut c) = BANNER_IMG_CACHE
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
        {
            c.insert(url.clone(), decoded.clone());
        }
        if let Ok(mut s) = BANNER_FETCHING
            .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
            .lock()
        {
            s.remove(&url);
        }
        if let Some(img) = decoded {
            on_ready(img);
        }
    });
}

// ── W3C CSS `mix-blend-mode: color` (`SetLum(src, Lum(dst))`) ──
fn w3c_lum(r: f32, g: f32, b: f32) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

fn w3c_clip_color(mut r: f32, mut g: f32, mut b: f32) -> (f32, f32, f32) {
    let l = w3c_lum(r, g, b);
    let n = r.min(g).min(b);
    let x = r.max(g).max(b);
    if n < 0.0 && (l - n).abs() > 1e-5 {
        r = l + (((r - l) * l) / (l - n));
        g = l + (((g - l) * l) / (l - n));
        b = l + (((b - l) * l) / (l - n));
    }
    if x > 1.0 && (x - l).abs() > 1e-5 {
        r = l + (((r - l) * (1.0 - l)) / (x - l));
        g = l + (((g - l) * (1.0 - l)) / (x - l));
        b = l + (((b - l) * (1.0 - l)) / (x - l));
    }
    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

fn blend_color_mode(base: (f32, f32, f32), tint: (f32, f32, f32), opacity: f32) -> (f32, f32, f32) {
    let br = base.0 / 255.0;
    let bg = base.1 / 255.0;
    let bb = base.2 / 255.0;
    let tr = tint.0 / 255.0;
    let tg = tint.1 / 255.0;
    let tb = tint.2 / 255.0;
    let d = w3c_lum(br, bg, bb) - w3c_lum(tr, tg, tb);
    let (cr, cg, cb) = w3c_clip_color(tr + d, tg + d, tb + d);
    let a = opacity.clamp(0.0, 1.0);
    (
        (br * (1.0 - a) + cr * a) * 255.0,
        (bg * (1.0 - a) + cg * a) * 255.0,
        (bb * (1.0 - a) + cb * a) * 255.0,
    )
}

fn alpha_over(dst: &mut [u8], idx: usize, sr: f32, sg: f32, sb: f32, sa: f32) {
    if sa <= 0.001 || idx + 3 >= dst.len() {
        return;
    }
    let a = sa.clamp(0.0, 1.0);
    let dr = dst[idx] as f32;
    let dg = dst[idx + 1] as f32;
    let db = dst[idx + 2] as f32;
    dst[idx] = (dr * (1.0 - a) + sr * a).clamp(0.0, 255.0) as u8;
    dst[idx + 1] = (dg * (1.0 - a) + sg * a).clamp(0.0, 255.0) as u8;
    dst[idx + 2] = (db * (1.0 - a) + sb * a).clamp(0.0, 255.0) as u8;
}

fn cover_crop_rgba(img: &image::DynamicImage, tw: u32, th: u32) -> Vec<u8> {
    let (iw, ih) = (img.width().max(1) as f32, img.height().max(1) as f32);
    let scale = (tw as f32 / iw).max(th as f32 / ih);
    let rw = (iw * scale).ceil().max(tw as f32) as u32;
    let rh = (ih * scale).ceil().max(th as f32) as u32;
    let resized = img.resize_exact(rw, rh, FilterType::Lanczos3).to_rgba8();
    let ox = (rw.saturating_sub(tw)) / 2;
    let oy = (rh.saturating_sub(th)) / 2;
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        let src_off = (((oy + y) * rw + ox) * 4) as usize;
        let dst_off = ((y * tw) * 4) as usize;
        let row_bytes = (tw * 4) as usize;
        if src_off + row_bytes <= resized.as_raw().len() {
            out[dst_off..dst_off + row_bytes]
                .copy_from_slice(&resized.as_raw()[src_off..src_off + row_bytes]);
        }
    }
    out
}

/// Deterministic PRNG matching `card-particles.svelte`.
struct ParkMiller(u64);
impl ParkMiller {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_f32(&mut self) -> f32 {
        self.0 = (self.0 * 16807) % 2_147_483_647;
        ((self.0 - 1) as f64 / 2_147_483_646.0) as f32
    }
}

fn has_animated_backdrop(look: &CardLookSpec) -> bool {
    if !look.effect.is_empty() {
        return true;
    }
    look.backdrop.iter().any(|l| {
        matches!(
            l.id.as_str(),
            "leaves"
                | "maple-fall"
                | "acorns"
                | "gingerbread"
                | "flurries"
                | "blizzard"
                | "sparks"
                | "confetti-drift"
                | "bubbles"
                | "starfield"
                | "rain"
                | "rain-on-glass"
                | "tree-lights"
                | "pucks"
                | "holo-sheen"
                | "bokeh"
                | "aurora-veil"
                | "nebula"
                | "northern-sky"
                | "neon-grid"
                | "lava-lamp"
                | "ocean-swell"
                | "drifting-clouds"
                | "meteor-shower"
                | "colour-flow"
                | "light-leaks"
                | "grain"
                | "parallax-drift"
        )
    })
}

/// Pre-computes the static backdrop base (banner/wash + patterns + tint + scanlines + vignette).
fn build_static_backdrop_base(
    banner_img: Option<&image::DynamicImage>,
    look: &CardLookSpec,
    is_gold: bool,
    w: u32,
    h: u32,
    logical_w: f32,
    logical_h: f32,
) -> Vec<u8> {
    let default_accent = if is_gold {
        (234.0, 179.0, 8.0)
    } else {
        (57.0, 255.0, 20.0)
    };
    let accent = parse_hex_rgb(&look.accent, default_accent);
    let wf = w as f32;
    let hf = h as f32;
    let sx = wf / logical_w.max(1.0);
    let sy = hf / logical_h.max(1.0);

    let use_banner = banner_img.is_some()
        && !matches!(look.base.as_str(), "wash" | "gradient" | "plain");
    let mut px = if let (true, Some(img)) = (use_banner, banner_img) {
        cover_crop_rgba(img, w, h)
    } else if look.base == "gradient" {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            let ny = y as f32 / hf;
            for x in 0..w {
                let nx = x as f32 / wf;
                let t = (nx * 0.65 + ny * 0.65).clamp(0.0, 1.0);
                let r = accent.0 * (1.0 - t) * 0.80 + 12.0 * t;
                let g = accent.1 * (1.0 - t) * 0.80 + 14.0 * t;
                let b = accent.2 * (1.0 - t) * 0.80 + 22.0 * t;
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = r.clamp(0.0, 255.0) as u8;
                buf[idx + 1] = g.clamp(0.0, 255.0) as u8;
                buf[idx + 2] = b.clamp(0.0, 255.0) as u8;
                buf[idx + 3] = 255;
            }
        }
        buf
    } else {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let r1 = wf.hypot(hf) * 0.56;
        let r2 = wf.hypot(hf) * 0.50;
        let (c1x, c1y) = (wf * 0.20, hf * 0.30);
        let (c2x, c2y) = (wf * 0.85, hf * 0.80);
        for y in 0..h {
            let yf = y as f32 + 0.5;
            for x in 0..w {
                let xf = x as f32 + 0.5;
                let d1 = ((xf - c1x).hypot(yf - c1y) / r1).clamp(0.0, 1.0);
                let a1 = (1.0 - d1) * (0x55 as f32 / 255.0);
                let d2 = ((xf - c2x).hypot(yf - c2y) / r2).clamp(0.0, 1.0);
                let a2 = (1.0 - d2) * (0x33 as f32 / 255.0);
                let mut r = 10.0f32;
                let mut g = 13.0f32;
                let mut b = 11.0f32;
                r = r * (1.0 - a2) + accent.0 * a2;
                g = g * (1.0 - a2) + accent.1 * a2;
                b = b * (1.0 - a2) + accent.2 * a2;
                r = r * (1.0 - a1) + accent.0 * a1;
                g = g * (1.0 - a1) + accent.1 * a1;
                b = b * (1.0 - a1) + accent.2 * a1;
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = r.clamp(0.0, 255.0) as u8;
                buf[idx + 1] = g.clamp(0.0, 255.0) as u8;
                buf[idx + 2] = b.clamp(0.0, 255.0) as u8;
                buf[idx + 3] = 255;
            }
        }
        buf
    };

    for layer in &look.backdrop {
        let k = (layer.intensity / 100.0).clamp(0.0, 1.0);
        let col = parse_hex_rgb(&layer.color, accent);
        match layer.id.as_str() {
            "dots" => {
                for y in 0..h {
                    let ly = (y as f32 + 0.5) / sy;
                    let cy = ly.rem_euclid(10.0) - 5.0;
                    for x in 0..w {
                        let lx = (x as f32 + 0.5) / sx;
                        let cx = lx.rem_euclid(10.0) - 5.0;
                        let d = cx.hypot(cy);
                        if d < 1.65 {
                            let cov = ((1.65 - d) / 0.45).clamp(0.0, 1.0) * k;
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, cov);
                        }
                    }
                }
            }
            "checker" => {
                for y in 0..h {
                    let cy = (((y as f32) / sy).floor() as i32).div_euclid(8);
                    for x in 0..w {
                        let cx = (((x as f32) / sx).floor() as i32).div_euclid(8);
                        if (cx + cy) & 1 == 0 {
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, k);
                        }
                    }
                }
            }
            "grid" => {
                for y in 0..h {
                    let ly = (y as f32 / sy).rem_euclid(14.0);
                    let hline = ly < 1.0;
                    for x in 0..w {
                        let lx = (x as f32 / sx).rem_euclid(14.0);
                        if hline || lx < 1.0 {
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, k);
                        }
                    }
                }
            }
            "stripes" => {
                let period = 12.0 * std::f32::consts::SQRT_2;
                for y in 0..h {
                    let ly = y as f32 / sy;
                    for x in 0..w {
                        let lx = x as f32 / sx;
                        let u = (lx + ly).rem_euclid(period);
                        if u < 2.4 {
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, k);
                        }
                    }
                }
            }
            "flannel" => {
                for y in 0..h {
                    let ly = (y as f32 / sy).rem_euclid(20.0);
                    let hy = ly < 6.0 || (ly >= 10.0 && ly < 11.0);
                    for x in 0..w {
                        let lx = (x as f32 / sx).rem_euclid(20.0);
                        let hx = lx < 6.0 || (lx >= 10.0 && lx < 11.0);
                        if hy {
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, k * 0.45);
                        }
                        if hx {
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, k * 0.45);
                        }
                    }
                }
            }
            "tint" => {
                for i in (0..px.len()).step_by(4) {
                    let base = (px[i] as f32, px[i + 1] as f32, px[i + 2] as f32);
                    let (r, g, b) = blend_color_mode(base, col, k);
                    px[i] = r.clamp(0.0, 255.0) as u8;
                    px[i + 1] = g.clamp(0.0, 255.0) as u8;
                    px[i + 2] = b.clamp(0.0, 255.0) as u8;
                }
            }
            "duotone" => {
                for i in (0..px.len()).step_by(4) {
                    let l = w3c_lum(
                        px[i] as f32 / 255.0,
                        px[i + 1] as f32 / 255.0,
                        px[i + 2] as f32 / 255.0,
                    );
                    let dr = (col.0 * 0.20 * (1.0 - l) + (col.0 * 0.6 + 100.0).min(255.0) * l)
                        .clamp(0.0, 255.0);
                    let dg = (col.1 * 0.20 * (1.0 - l) + (col.1 * 0.6 + 100.0).min(255.0) * l)
                        .clamp(0.0, 255.0);
                    let db = (col.2 * 0.20 * (1.0 - l) + (col.2 * 0.6 + 100.0).min(255.0) * l)
                        .clamp(0.0, 255.0);
                    px[i] = (px[i] as f32 * (1.0 - k) + dr * k) as u8;
                    px[i + 1] = (px[i + 1] as f32 * (1.0 - k) + dg * k) as u8;
                    px[i + 2] = (px[i + 2] as f32 * (1.0 - k) + db * k) as u8;
                }
            }
            "scanlines" => {
                let has_color = !layer.color.is_empty();
                let sc = if has_color { col } else { (0.0, 0.0, 0.0) };
                let op = (0.2 + 0.6 * k) * if has_color { 0.45 } else { 0.38 };
                for y in 0..h {
                    let ly = (y as f32 / sy).rem_euclid(3.0);
                    if ly < 1.0 {
                        for x in 0..w {
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, sc.0, sc.1, sc.2, op);
                        }
                    }
                }
            }
            "vignette" => {
                let inner = (0.60 - k * 0.35).max(0.15);
                let vc = if !layer.color.is_empty() { col } else { (0.0, 0.0, 0.0) };
                for y in 0..h {
                    let ny = (y as f32 / hf - 0.5) * 2.0;
                    for x in 0..w {
                        let nx = (x as f32 / wf - 0.5) * 2.0;
                        let r = nx.hypot(ny);
                        if r > inner {
                            let t = ((r - inner) / (1.42 - inner)).clamp(0.0, 1.0);
                            alpha_over(
                                &mut px,
                                ((y * w + x) * 4) as usize,
                                vc.0,
                                vc.1,
                                vc.2,
                                t * (0.4 + k * 0.5),
                            );
                        }
                    }
                }
            }
            "light-leaks" => {
                let op = 0.25 + 0.45 * k;
                for y in 0..h {
                    let ny = y as f32 / hf;
                    for x in 0..w {
                        let nx = x as f32 / wf;
                        let d0 = nx.hypot(ny);
                        if d0 < 0.55 {
                            let a = ((0.55 - d0) / 0.55).powi(2) * op;
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, col.0, col.1, col.2, a);
                        }
                    }
                }
            }
            "dawn-haze"
            | "mesh-glow"
            | "deep-ocean"
            | "starry-night"
            | "card-felt"
            | "kraft-paper"
            | "bokeh"
            | "ice-rink"
            | "turf-field"
            | "snowy-hills"
            | "autumn-canopy"
            | "spring-meadow"
            | "desert-dunes"
            | "sunset-bands"
            | "blueprint"
            | "chalkboard"
            | "aurora-veil"
            | "nebula"
            | "rain-on-glass"
            | "neon-grid"
            | "hardwood-court"
            | "cherry-blossom"
            | "lava-lamp"
            | "ocean-swell"
            | "city-night"
            | "arcade-carpet"
            | "drifting-clouds"
            | "meteor-shower"
            | "colour-flow"
            | "autumn-dusk"
            | "harvest-moon"
            | "northern-sky"
            | "pine-ridge" => {
                // Named scenic card backdrops (`profile-card/catalog.ts`)
                let (top_c, mid_c, bot_c, glow_c): ((f32, f32, f32), (f32, f32, f32), (f32, f32, f32), (f32, f32, f32)) = match layer.id.as_str() {
                    "dawn-haze" => ((251.0, 146.0, 60.0), (244.0, 114.0, 182.0), (49.0, 46.0, 129.0), (253.0, 224.0, 71.0)),
                    "mesh-glow" => ((16.0, 185.0, 129.0), (56.0, 189.0, 248.0), (139.0, 92.0, 246.0), (57.0, 255.0, 20.0)),
                    "deep-ocean" | "ocean-swell" => ((8.0, 47.0, 73.0), (14.0, 116.0, 144.0), (6.0, 28.0, 48.0), (56.0, 189.0, 248.0)),
                    "starry-night" | "meteor-shower" | "northern-sky" => ((15.0, 23.0, 42.0), (30.0, 27.0, 75.0), (9.0, 13.0, 28.0), (165.0, 180.0, 252.0)),
                    "card-felt" => ((6.0, 78.0, 59.0), (4.0, 120.0, 87.0), (6.0, 60.0, 45.0), (52.0, 211.0, 153.0)),
                    "kraft-paper" => ((146.0, 113.0, 79.0), (120.0, 90.0, 62.0), (88.0, 66.0, 46.0), (217.0, 185.0, 145.0)),
                    "bokeh" => ((30.0, 27.0, 75.0), (88.0, 28.0, 135.0), (17.0, 24.0, 39.0), (250.0, 204.0, 21.0)),
                    "ice-rink" => ((186.0, 230.0, 253.0), (125.0, 211.0, 252.0), (56.0, 189.0, 248.0), (239.0, 68.0, 68.0)),
                    "turf-field" => ((22.0, 101.0, 52.0), (21.0, 128.0, 61.0), (20.0, 83.0, 45.0), (134.0, 239.0, 172.0)),
                    "snowy-hills" | "pine-ridge" => ((30.0, 58.0, 138.0), (96.0, 165.0, 250.0), (226.0, 232.0, 240.0), (248.0, 250.0, 252.0)),
                    "autumn-canopy" | "autumn-dusk" | "harvest-moon" => ((154.0, 52.0, 18.0), (217.0, 119.0, 6.0), (67.0, 20.0, 7.0), (251.0, 191.0, 36.0)),
                    "spring-meadow" => ((56.0, 189.0, 248.0), (74.0, 222.0, 128.0), (22.0, 101.0, 52.0), (253.0, 224.0, 71.0)),
                    "desert-dunes" => ((245.0, 158.0, 11.0), (217.0, 119.0, 6.0), (146.0, 64.0, 14.0), (254.0, 240.0, 138.0)),
                    "sunset-bands" => ((239.0, 68.0, 68.0), (249.0, 115.0, 22.0), (88.0, 28.0, 135.0), (253.0, 224.0, 71.0)),
                    "blueprint" => ((23.0, 37.0, 84.0), (30.0, 64.0, 175.0), (17.0, 29.0, 68.0), (147.0, 197.0, 253.0)),
                    "chalkboard" => ((24.0, 36.0, 32.0), (31.0, 46.0, 40.0), (18.0, 27.0, 24.0), (226.0, 232.0, 240.0)),
                    "aurora-veil" => ((15.0, 23.0, 42.0), (16.0, 185.0, 129.0), (76.0, 29.0, 149.0), (52.0, 211.0, 153.0)),
                    "nebula" | "colour-flow" => ((88.0, 28.0, 135.0), (219.0, 39.0, 119.0), (15.0, 23.0, 42.0), (56.0, 189.0, 248.0)),
                    "neon-grid" | "arcade-carpet" => ((17.0, 12.0, 44.0), (76.0, 29.0, 149.0), (12.0, 10.0, 28.0), (236.0, 72.0, 153.0)),
                    "hardwood-court" => ((180.0, 120.0, 64.0), (146.0, 92.0, 46.0), (110.0, 68.0, 34.0), (245.0, 198.0, 130.0)),
                    "cherry-blossom" => ((244.0, 114.0, 182.0), (251.0, 207.0, 232.0), (131.0, 24.0, 67.0), (255.0, 241.0, 242.0)),
                    "lava-lamp" => ((153.0, 27.0, 27.0), (234.0, 88.0, 12.0), (69.0, 10.0, 10.0), (250.0, 204.0, 21.0)),
                    "city-night" => ((15.0, 23.0, 42.0), (30.0, 41.0, 59.0), (9.0, 13.0, 24.0), (250.0, 204.0, 21.0)),
                    _ => ((30.0, 58.0, 138.0), (56.0, 189.0, 248.0), (15.0, 23.0, 42.0), col),
                };
                let op = (0.55 + 0.45 * k).clamp(0.0, 1.0);
                for y in 0..h {
                    let ny = y as f32 / hf;
                    let (mut gr, mut gg, mut gb) = if ny < 0.5 {
                        let t = ny * 2.0;
                        (
                            top_c.0 * (1.0 - t) + mid_c.0 * t,
                            top_c.1 * (1.0 - t) + mid_c.1 * t,
                            top_c.2 * (1.0 - t) + mid_c.2 * t,
                        )
                    } else {
                        let t = (ny - 0.5) * 2.0;
                        (
                            mid_c.0 * (1.0 - t) + bot_c.0 * t,
                            mid_c.1 * (1.0 - t) + bot_c.1 * t,
                            mid_c.2 * (1.0 - t) + bot_c.2 * t,
                        )
                    };
                    if layer.id == "sunset-bands" {
                        let band = ((ny * 6.0).floor() / 6.0).clamp(0.0, 1.0);
                        gr = top_c.0 * (1.0 - band) + bot_c.0 * band;
                        gg = top_c.1 * (1.0 - band) + bot_c.1 * band;
                        gb = top_c.2 * (1.0 - band) + bot_c.2 * band;
                    }
                    for x in 0..w {
                        let nx = x as f32 / wf;
                        let mut r = gr;
                        let mut g = gg;
                        let mut b = gb;
                        // Radial scenic glow orb
                        let gd = ((nx - 0.25) * 1.4).hypot(ny - 0.35);
                        if gd < 0.65 {
                            let ga = ((0.65 - gd) / 0.65).powi(2) * 0.38;
                            r = r * (1.0 - ga) + glow_c.0 * ga;
                            g = g * (1.0 - ga) + glow_c.1 * ga;
                            b = b * (1.0 - ga) + glow_c.2 * ga;
                        }
                        // Signature texture accents
                        match layer.id.as_str() {
                            "blueprint" | "neon-grid" => {
                                let lx = (x as f32 / sx).rem_euclid(16.0);
                                let ly = (y as f32 / sy).rem_euclid(16.0);
                                if lx < 1.0 || ly < 1.0 {
                                    r = r * 0.65 + glow_c.0 * 0.35;
                                    g = g * 0.65 + glow_c.1 * 0.35;
                                    b = b * 0.65 + glow_c.2 * 0.35;
                                }
                            }
                            "ice-rink" => {
                                let mid_red = (nx - 0.5).abs() < 0.012;
                                let blue_line = (nx - 0.28).abs() < 0.008 || (nx - 0.72).abs() < 0.008;
                                if mid_red {
                                    r = 220.0; g = 38.0; b = 38.0;
                                } else if blue_line {
                                    r = 37.0; g = 99.0; b = 235.0;
                                }
                            }
                            "turf-field" => {
                                if (((nx * 10.0).floor() as i32) & 1) == 0 {
                                    r += 10.0; g += 18.0; b += 8.0;
                                }
                            }
                            "starry-night" | "northern-sky" | "meteor-shower" | "bokeh" => {
                                let h1 = ((x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263)) & 0xfff) as f32;
                                if h1 < 8.0 {
                                    r = 255.0; g = 252.0; b = 230.0;
                                }
                            }
                            _ => {}
                        }
                        alpha_over(&mut px, ((y * w + x) * 4) as usize, r, g, b, op);
                    }
                }
            }
            _ => {}
        }
    }
    px
}

/// Fast per-frame animated particle + CardEffect + bottom `h-16` fade pass over the cached static base.
fn render_backdrop_frame_at(
    base_px: &[u8],
    look: &CardLookSpec,
    is_gold: bool,
    w: u32,
    h: u32,
    logical_w: f32,
    logical_h: f32,
    t: f32,
) -> Vec<u8> {
    let mut px = forma_core::take_canvas_buffer(base_px.len());
    px.copy_from_slice(base_px);
    let default_accent = if is_gold {
        (234.0, 179.0, 8.0)
    } else {
        (57.0, 255.0, 20.0)
    };
    let accent = parse_hex_rgb(&look.accent, default_accent);
    let wf = w as f32;
    let hf = h as f32;
    let sx = wf / logical_w.max(1.0);
    let sy = hf / logical_h.max(1.0);

    // 1. Animated `holo-sheen` & particle layers (`card-particles.svelte`)
    const LEAVES: [(f32, f32, f32); 4] = [
        (234.0, 88.0, 12.0),
        (180.0, 83.0, 9.0),
        (202.0, 138.0, 4.0),
        (154.0, 52.0, 18.0),
    ];
    const CONFETTI: [(f32, f32, f32); 5] = [
        (244.0, 63.0, 94.0),
        (250.0, 204.0, 21.0),
        (34.0, 197.0, 94.0),
        (56.0, 189.0, 248.0),
        (217.0, 70.0, 239.0),
    ];

    let mut rng = ParkMiller::new(1);
    for layer in &look.backdrop {
        let k = (layer.intensity / 100.0).clamp(0.0, 1.0);
        let col = parse_hex_rgb(&layer.color, accent);
        if matches!(
            layer.id.as_str(),
            "holo-sheen"
                | "aurora-veil"
                | "northern-sky"
                | "colour-flow"
                | "light-leaks"
                | "nebula"
                | "lava-lamp"
                | "ocean-swell"
                | "drifting-clouds"
                | "neon-grid"
                | "parallax-drift"
                | "grain"
        ) {
            let sweep = (t * 0.35).rem_euclid(1.6) - 0.3;
            let wave_phase = t * 0.65;
            let op = 0.16 + 0.38 * k;
            for y in 0..h {
                let ny = y as f32 / hf;
                for x in 0..w {
                    let nx = x as f32 / wf;
                    let a = match layer.id.as_str() {
                        "holo-sheen" | "light-leaks" => {
                            let d = (nx * 0.8 + ny * 0.3 - sweep).abs();
                            if d < 0.22 {
                                ((0.22 - d) / 0.22).powi(2) * op
                            } else {
                                0.0
                            }
                        }
                        "aurora-veil" | "northern-sky" | "ocean-swell" => {
                            let band = (nx * 4.5 + wave_phase + (ny * 2.5).sin()).sin() * 0.5 + 0.5;
                            let mask = (1.0 - (ny - 0.38).abs() * 1.6).clamp(0.0, 1.0);
                            band * mask * op * 0.72
                        }
                        _ => {
                            let glow = ((nx * 3.0 + wave_phase).sin() * (ny * 2.4 - wave_phase * 0.7).cos()) * 0.5 + 0.5;
                            glow * op * 0.45
                        }
                    };
                    if a > 0.008 {
                        alpha_over(
                            &mut px,
                            ((y * w + x) * 4) as usize,
                            col.0 * 0.65 + 80.0,
                            col.1 * 0.65 + 80.0,
                            col.2 * 0.65 + 80.0,
                            a,
                        );
                    }
                }
            }
            continue;
        }
        if !matches!(
            layer.id.as_str(),
            "leaves"
                | "maple-fall"
                | "acorns"
                | "gingerbread"
                | "flurries"
                | "blizzard"
                | "sparks"
                | "confetti-drift"
                | "bubbles"
                | "bokeh"
                | "starfield"
                | "rain"
                | "rain-on-glass"
                | "meteor-shower"
                | "tree-lights"
                | "pucks"
        ) {
            continue;
        }
        let kind = layer.id.as_str();
        let count = ((12.0 + k * 24.0) * (logical_w / 494.0).clamp(0.8, 2.0)) as usize;
        for _ in 0..count {
            let x0_l = rng.next_f32() * logical_w;
            let y0_l = rng.next_f32() * logical_h;
            let sz = rng.next_f32();
            let phase = rng.next_f32() * std::f32::consts::TAU;
            let spin = (rng.next_f32() - 0.5) * 3.4;
            let speed = rng.next_f32();
            let pcol = match kind {
                "leaves" | "maple-fall" => LEAVES[(rng.next_f32() * 4.0) as usize % 4],
                "acorns" => (180.0, 118.0, 56.0),
                "gingerbread" => (205.0, 138.0, 74.0),
                "confetti-drift" => CONFETTI[(rng.next_f32() * 5.0) as usize % 5],
                "flurries" | "blizzard" | "starfield" | "meteor-shower" => (255.0, 255.0, 255.0),
                "sparks" => (251.0, 146.0, 60.0),
                "bubbles" | "bokeh" => (186.0, 230.0, 253.0),
                "rain" | "rain-on-glass" => (147.0, 197.0, 253.0),
                _ => col,
            };
            let (vy, vx_base, sway_amp) = match kind {
                "leaves" | "maple-fall" | "acorns" | "gingerbread" => (12.0 + speed * 12.0, 3.0, 14.0),
                "flurries" => (10.0 + speed * 14.0, 2.0, 10.0),
                "blizzard" => (38.0 + speed * 42.0, 28.0, 8.0),
                "sparks" => (-(16.0 + speed * 20.0), 0.0, 10.0),
                "bubbles" | "bokeh" => (-(10.0 + speed * 12.0), 0.0, 8.0),
                "confetti-drift" => (16.0 + speed * 18.0, 0.0, 14.0),
                "rain" | "rain-on-glass" => (120.0 + speed * 70.0, -18.0, 0.0),
                "meteor-shower" => (65.0 + speed * 55.0, -75.0, 0.0),
                "starfield" | "tree-lights" => (0.0, 0.0, 0.0),
                _ => (18.0 + speed * 14.0, 0.0, 6.0),
            };
            let mx = (x0_l + vx_base * t + (t * 1.3 + phase).sin() * sway_amp).rem_euclid(logical_w);
            let my = (y0_l + vy * t).rem_euclid(logical_h + 12.0) - 6.0;
            let ang = phase + spin * t;
            let twinkle = if matches!(kind, "starfield" | "tree-lights") {
                0.45 + 0.55 * (t * 2.4 + phase).sin().abs()
            } else {
                1.0
            };
            let (rx_l, ry_l) = match kind {
                "leaves" | "maple-fall" => (3.4 + sz * 2.4, 1.8 + sz * 1.3),
                "confetti-drift" => (2.6 + sz * 1.8, 1.4 + sz * 1.0),
                "rain" => (0.8, 5.5 + sz * 4.0),
                _ => (1.2 + sz * 1.8, 1.2 + sz * 1.8),
            };
            let cx = mx * sx;
            let cy = my * sy;
            let rx = rx_l * sx;
            let ry = ry_l * sy;
            let r_bound = rx.max(ry).ceil() as i32 + 2;
            let (ca, sa) = (ang.cos(), ang.sin());
            let x0 = (cx as i32 - r_bound).max(0) as u32;
            let x1 = (cx as i32 + r_bound).min(w as i32 - 1) as u32;
            let y0 = (cy as i32 - r_bound).max(0) as u32;
            let y1 = (cy as i32 + r_bound).min(h as i32 - 1) as u32;
            for py in y0..=y1 {
                for px_x in x0..=x1 {
                    let dx = px_x as f32 + 0.5 - cx;
                    let dy = py as f32 + 0.5 - cy;
                    let u = (dx * ca + dy * sa) / rx.max(0.5);
                    let v = (-dx * sa + dy * ca) / ry.max(0.5);
                    let d = u.hypot(v);
                    if d < 1.15 {
                        let cov = ((1.15 - d) / 0.35).clamp(0.0, 1.0) * (0.68 + k * 0.28) * twinkle;
                        alpha_over(&mut px, ((py * w + px_x) * 4) as usize, pcol.0, pcol.1, pcol.2, cov);
                    }
                }
            }
        }
    }

    // 2. Animated `CardEffect` (`aurora`, `embers`, `snowfall`, `gilded`, `holo-shimmer`)
    if !look.effect.is_empty() {
        let e_col = parse_hex_rgb(&look.effect_colour, accent);
        match look.effect.as_str() {
            "aurora" => {
                let d_shift = (t * 0.55).sin() * 0.16;
                for y in 0..h {
                    let ny = y as f32 / hf;
                    for x in 0..w {
                        let nx = x as f32 / wf;
                        let d1 = ((nx - (0.25 + d_shift)) * 1.4).hypot(ny - 0.3);
                        let d2 = ((nx - (0.78 - d_shift)) * 1.4).hypot(ny - 0.45);
                        if d1 < 0.75 {
                            let a = ((0.75 - d1) / 0.75).powi(2) * 0.32;
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, 34.0, 211.0, 238.0, a);
                        }
                        if d2 < 0.75 {
                            let a = ((0.75 - d2) / 0.75).powi(2) * 0.28;
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, 168.0, 85.0, 247.0, a);
                        }
                    }
                }
            }
            "gilded" => {
                let sweep = (t * 0.42).rem_euclid(1.6) - 0.3;
                for y in 0..h {
                    let ny = y as f32 / hf;
                    for x in 0..w {
                        let nx = x as f32 / wf;
                        let d = (nx - ny * 0.35 - sweep).abs();
                        if d < 0.16 {
                            let a = ((0.16 - d) / 0.16).powi(2) * 0.34;
                            alpha_over(&mut px, ((y * w + x) * 4) as usize, 250.0, 204.0, 21.0, a);
                        }
                    }
                }
            }
            "embers" | "snowfall" => {
                let mut erng = ParkMiller::new(77);
                let is_ember = look.effect == "embers";
                let mc = if is_ember {
                    parse_hex_rgb(&look.effect_colour, (251.0, 146.0, 60.0))
                } else {
                    parse_hex_rgb(&look.effect_colour, (255.0, 255.0, 255.0))
                };
                for _ in 0..18 {
                    let x0 = erng.next_f32() * logical_w;
                    let y0 = erng.next_f32() * logical_h;
                    let ph = erng.next_f32() * std::f32::consts::TAU;
                    let spd = 12.0 + erng.next_f32() * 14.0;
                    let cx = (x0 + (t * 1.4 + ph).sin() * 12.0).rem_euclid(logical_w) * sx;
                    let cy = (if is_ember { y0 - spd * t } else { y0 + spd * t })
                        .rem_euclid(logical_h)
                        * sy;
                    let r = (1.5 + erng.next_f32() * 2.2) * sx;
                    let rb = r.ceil() as i32 + 1;
                    let x0i = (cx as i32 - rb).max(0) as u32;
                    let x1i = (cx as i32 + rb).min(w as i32 - 1) as u32;
                    let y0i = (cy as i32 - rb).max(0) as u32;
                    let y1i = (cy as i32 + rb).min(h as i32 - 1) as u32;
                    for py in y0i..=y1i {
                        for px_x in x0i..=x1i {
                            let d = (px_x as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy);
                            if d < r {
                                let a = ((r - d) / r).powf(0.7) * 0.85;
                                alpha_over(&mut px, ((py * w + px_x) * 4) as usize, mc.0, mc.1, mc.2, a);
                            }
                        }
                    }
                }
            }
            "holo-shimmer" => {
                for y in 0..h {
                    let ny = y as f32 / hf;
                    for x in 0..w {
                        let nx = x as f32 / wf;
                        let band = ((nx * 1.4 + ny * 0.5 + t * 0.5) * std::f32::consts::PI)
                            .sin()
                            .abs();
                        alpha_over(&mut px, ((y * w + x) * 4) as usize, e_col.0, e_col.1, e_col.2, band * 0.16);
                    }
                }
            }
            _ => {}
        }
    }

    // 3. Smooth bottom `h-16` fade into `#09090b` (corners handled natively by GPU SDF radius!)
    for y in 0..h {
        let yf = y as f32 + 0.5;
        let fade = ((yf - hf * 0.484) / (hf * 0.516)).clamp(0.0, 1.0);
        if fade > 0.001 {
            let fade_curve = fade * fade * (3.0 - 2.0 * fade);
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                px[idx] = (px[idx] as f32 * (1.0 - fade_curve) + 9.0 * fade_curve) as u8;
                px[idx + 1] = (px[idx + 1] as f32 * (1.0 - fade_curve) + 9.0 * fade_curve) as u8;
                px[idx + 2] = (px[idx + 2] as f32 * (1.0 - fade_curve) + 11.0 * fade_curve) as u8;
            }
        }
    }
    px
}

/// Mounts a composited (and live-animated when particles/effects are present!) `CardBackdrop` canvas.
pub fn mount_composited_banner(
    parent: NodeId,
    canvas_key: String,
    banner_url: String,
    look: CardLookSpec,
    is_gold: bool,
    logical_w: u32,
    logical_h: u32,
    scale: u32,
) -> NodeId {
    let pw = (logical_w * scale).min(1280);
    let ph = (logical_h * scale).min(512);
    let existing = cached_banner_image(&banner_url);
    let initial_base = Arc::new(Mutex::new(build_static_backdrop_base(
        existing.as_deref(),
        &look,
        is_gold,
        pw,
        ph,
        logical_w as f32,
        logical_h as f32,
    )));
    {
        if let Ok(base) = initial_base.lock() {
            let first = render_backdrop_frame_at(
                &base,
                &look,
                is_gold,
                pw,
                ph,
                logical_w as f32,
                logical_h as f32,
                0.0,
            );
            update_canvas_rgba(canvas_key.clone(), pw, ph, first);
        }
    }

    if existing.is_none() && !banner_url.is_empty() {
        let key_bg = canvas_key.clone();
        let look_bg = look.clone();
        let base_slot = initial_base.clone();
        ensure_banner_downloaded(banner_url, move |img| {
            let upgraded_base = build_static_backdrop_base(
                Some(&img),
                &look_bg,
                is_gold,
                pw,
                ph,
                logical_w as f32,
                logical_h as f32,
            );
            let frame = render_backdrop_frame_at(
                &upgraded_base,
                &look_bg,
                is_gold,
                pw,
                ph,
                logical_w as f32,
                logical_h as f32,
                0.0,
            );
            if let Ok(mut g) = base_slot.lock() {
                *g = upgraded_base;
            }
            update_canvas_rgba(key_bg, pw, ph, frame);
        });
    }

    // Live deadline-paced 60fps animation for drifting particles (`leaves`, `flurries`, `sparks`, etc.) and `CardEffect`!
    if has_animated_backdrop(&look)
        && !cfg!(test)
        && std::env::var_os("FORMA_SCREENSHOT").is_none()
    {
        let gen = claim_canvas_anim_gen(&canvas_key);
        let alive = Arc::new(AtomicBool::new(true));
        let alive_stop = alive.clone();
        let key_rel = canvas_key.clone();
        on_cleanup(move || {
            alive_stop.store(false, Ordering::SeqCst);
            release_canvas_anim_gen(&key_rel, gen);
        });
        let key_anim = canvas_key.clone();
        let look_anim = look;
        let base_anim = initial_base;
        spawn_bg(move || {
            let start = Instant::now();
            // Smooth 30fps animation for lobby banners and profile cards; never deadlock
            // against `is_canvas_recently_visible` (1500ms TTL) by polling every 120ms when paused.
            let frame_budget = Duration::from_millis(33);
            let mut was_paused = false;
            while alive.load(Ordering::SeqCst) && is_canvas_anim_gen(&key_anim, gen) {
                let focused = forma_core::is_window_focused();
                let reduced = forma_core::is_reduced_motion();
                let visible = start.elapsed() <= Duration::from_millis(1200)
                    || forma_core::is_canvas_recently_visible(&key_anim);
                if !focused || reduced || (!visible && !was_paused) {
                    if !focused || reduced || !visible {
                        was_paused = true;
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }
                }
                was_paused = false;
                let tick = Instant::now();
                let t = start.elapsed().as_secs_f32();
                let frame = base_anim.lock().ok().map(|b| {
                    render_backdrop_frame_at(
                        &b,
                        &look_anim,
                        is_gold,
                        pw,
                        ph,
                        logical_w as f32,
                        logical_h as f32,
                        t,
                    )
                });
                if !alive.load(Ordering::SeqCst) || !is_canvas_anim_gen(&key_anim, gen) {
                    break;
                }
                if let Some(rgba) = frame {
                    update_canvas_rgba(key_anim.clone(), pw, ph, rgba);
                }
                if !alive.load(Ordering::SeqCst) || !is_canvas_anim_gen(&key_anim, gen) {
                    break;
                }
                let rem = frame_budget.saturating_sub(tick.elapsed());
                if !rem.is_zero() {
                    std::thread::sleep(rem);
                }
            }
        });
    }

    let canvas = el_canvas(canvas_key, logical_w, logical_h);
    with_ui(|ui| {
        ui.append_child(parent, canvas);
    });
    canvas
}

// ── LobbyBannerView (for LobbyCardHeader.forma) ──

/// Renders a crisp static thumbnail preview of a card base, backdrop/pattern layer, or card effect
/// for Customize's `LookTileGrid` (`store-tile.svelte` + `look-thumbnail.svelte`).
pub fn render_look_thumbnail_rgba(
    item_id: &str,
    accent_hex: &str,
    base_kind: &str,
    is_effect: bool,
    w: u32,
    h: u32,
) -> Vec<u8> {
    if item_id == "base-gradient" {
        let acc = parse_hex_rgb(accent_hex, (34.0, 197.0, 94.0));
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;
        for y in 0..h {
            let ny = y as f32 / hf;
            for x in 0..w {
                let nx = x as f32 / wf;
                let t = (nx * 0.65 + ny * 0.65).clamp(0.0, 1.0);
                let r = acc.0 * (1.0 - t) * 0.85 + 14.0 * t;
                let g = acc.1 * (1.0 - t) * 0.85 + 16.0 * t;
                let b = acc.2 * (1.0 - t) * 0.85 + 24.0 * t;
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = r.clamp(0.0, 255.0) as u8;
                buf[idx + 1] = g.clamp(0.0, 255.0) as u8;
                buf[idx + 2] = b.clamp(0.0, 255.0) as u8;
                buf[idx + 3] = 255;
            }
        }
        return buf;
    }
    if item_id == "base-banner" {
        let acc = parse_hex_rgb(accent_hex, (34.0, 197.0, 94.0));
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let wf = w.max(1) as f32;
        let hf = h.max(1) as f32;
        for y in 0..h {
            let ny = y as f32 / hf;
            for x in 0..w {
                let nx = x as f32 / wf;
                // Sky + clean layered silhouette hills + sun disc to convey "Uploaded Banner Image"
                let mut r = 20.0 + acc.0 * 0.14 * (1.0 - ny);
                let mut g = 22.0 + acc.1 * 0.14 * (1.0 - ny);
                let mut b = 28.0 + acc.2 * 0.14 * (1.0 - ny);
                let sun_d = ((nx - 0.74) * (wf / hf)).hypot(ny - 0.30);
                if sun_d < 0.16 {
                    r = acc.0 * 0.85 + 40.0;
                    g = acc.1 * 0.85 + 40.0;
                    b = acc.2 * 0.85 + 40.0;
                }
                let ridge1 = 0.74 - 0.28 * (1.0 - ((nx - 0.32).abs() * 2.4).min(1.0));
                let ridge2 = 0.78 - 0.20 * (1.0 - ((nx - 0.68).abs() * 2.6).min(1.0));
                if ny > ridge1 {
                    r = 38.0; g = 42.0; b = 50.0;
                }
                if ny > ridge2 {
                    r = 28.0; g = 31.0; b = 38.0;
                }
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = r.clamp(0.0, 255.0) as u8;
                buf[idx + 1] = g.clamp(0.0, 255.0) as u8;
                buf[idx + 2] = b.clamp(0.0, 255.0) as u8;
                buf[idx + 3] = 255;
            }
        }
        return buf;
    }
    let mut look = CardLookSpec {
        accent: accent_hex.to_string(),
        base: base_kind.to_string(),
        ..Default::default()
    };
    if is_effect {
        look.effect = item_id.to_string();
    } else if !item_id.is_empty() && !item_id.starts_with("base-") {
        look.backdrop.push(crate::shell_data::CardLayerSpec {
            id: item_id.to_string(),
            intensity: 90.0,
            color: String::new(),
            blend: String::new(),
        });
    }
    let static_base = build_static_backdrop_base(None, &look, false, w, h, w as f32, h as f32);
    if is_effect
        || matches!(
            item_id,
            "leaves"
                | "maple-fall"
                | "flurries"
                | "blizzard"
                | "sparks"
                | "confetti-drift"
                | "bubbles"
                | "starfield"
                | "rain"
                | "holo-sheen"
        )
    {
        render_backdrop_frame_at(&static_base, &look, false, w, h, w as f32, h as f32, 1.35)
    } else {
        static_base
    }
}

/// Renders genuinely distinct preview art for Chat & Lobby cosmetics tiles (`cosmetic-tile-art.svelte`
/// + `chat-looks/looks.ts` `BUBBLE_INK`, `NAME_INK`, `MENTION_INK`, typing, entrances, bursts, rings, sounds).
pub fn render_cosmetic_tile_rgba(
    id: &str,
    slot: &str,
    name: &str,
    style_hint: &str,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    let s = (wf / 134.0).min(hf / 74.0).max(0.5);
    let key = format!("{id} {name} {style_hint}").to_ascii_lowercase();
    let sl = slot.to_ascii_lowercase();

    // Base subtle dark studio backdrop (`#121216` -> `#18181f`)
    for y in 0..h {
        let ny = y as f32 / hf;
        for x in 0..w {
            let nx = x as f32 / wf;
            let idx = ((y * w + x) * 4) as usize;
            let v = 16.0 + (nx * 0.4 + ny * 0.6) * 8.0;
            px[idx] = v as u8;
            px[idx + 1] = v as u8;
            px[idx + 2] = (v + 3.0) as u8;
            px[idx + 3] = 255;
        }
    }

    let put = |buf: &mut [u8], x: i32, y: i32, r: f32, g: f32, b: f32, a: f32| {
        if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
            alpha_over(buf, ((y as u32 * w + x as u32) * 4) as usize, r, g, b, a);
        }
    };
    let fill_rrect = |buf: &mut [u8], x0: f32, y0: f32, rw: f32, rh: f32, rad: f32, r: f32, g: f32, b: f32, a: f32| {
        let rad = rad.min(rw * 0.5).min(rh * 0.5);
        let ix0 = ((x0 - 1.0).floor() as i32).max(0);
        let iy0 = ((y0 - 1.0).floor() as i32).max(0);
        let ix1 = ((x0 + rw + 1.0).ceil() as i32).min(w as i32);
        let iy1 = ((y0 + rh + 1.0).ceil() as i32).min(h as i32);
        let cx = x0 + rw * 0.5;
        let cy = y0 + rh * 0.5;
        let hx = (rw * 0.5 - rad).max(0.0);
        let hy = (rh * 0.5 - rad).max(0.0);
        for y in iy0..iy1 {
            let dy = ((y as f32 + 0.5 - cy).abs() - hy).max(0.0);
            for x in ix0..ix1 {
                let dx = ((x as f32 + 0.5 - cx).abs() - hx).max(0.0);
                let d = dx.hypot(dy);
                if d < rad + 1.0 {
                    let cov = (rad + 0.5 - d).clamp(0.0, 1.0) * a;
                    if cov > 0.001 {
                        alpha_over(buf, ((y as u32 * w + x as u32) * 4) as usize, r, g, b, cov);
                    }
                }
            }
        }
    };
    let stroke_rrect = |buf: &mut [u8], x0: f32, y0: f32, rw: f32, rh: f32, rad: f32, thick: f32, r: f32, g: f32, b: f32, a: f32| {
        let rad = rad.min(rw * 0.5).min(rh * 0.5);
        let ix0 = ((x0 - 1.0).floor() as i32).max(0);
        let iy0 = ((y0 - 1.0).floor() as i32).max(0);
        let ix1 = ((x0 + rw + 1.0).ceil() as i32).min(w as i32);
        let iy1 = ((y0 + rh + 1.0).ceil() as i32).min(h as i32);
        let cx = x0 + rw * 0.5;
        let cy = y0 + rh * 0.5;
        let hx = (rw * 0.5 - rad).max(0.0);
        let hy = (rh * 0.5 - rad).max(0.0);
        let inner = (rad - thick).max(0.0);
        for y in iy0..iy1 {
            let dy = ((y as f32 + 0.5 - cy).abs() - hy).max(0.0);
            for x in ix0..ix1 {
                let dx = ((x as f32 + 0.5 - cx).abs() - hx).max(0.0);
                let d = dx.hypot(dy);
                if d < rad + 1.0 && d > inner - 1.0 {
                    let outer_cov = (rad + 0.5 - d).clamp(0.0, 1.0);
                    let inner_cov = (d - (inner - 0.5)).clamp(0.0, 1.0);
                    let cov = outer_cov * inner_cov * a;
                    if cov > 0.001 {
                        alpha_over(buf, ((y as u32 * w + x as u32) * 4) as usize, r, g, b, cov);
                    }
                }
            }
        }
    };
    let fill_disc = |buf: &mut [u8], cx: f32, cy: f32, rad: f32, r: f32, g: f32, b: f32, a: f32| {
        let ix0 = ((cx - rad - 1.0).floor() as i32).max(0);
        let iy0 = ((cy - rad - 1.0).floor() as i32).max(0);
        let ix1 = ((cx + rad + 1.0).ceil() as i32).min(w as i32);
        let iy1 = ((cy + rad + 1.0).ceil() as i32).min(h as i32);
        for y in iy0..iy1 {
            for x in ix0..ix1 {
                let d = ((x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy)).max(0.0);
                if d < rad {
                    let cov = ((rad - d).min(1.0)) * a;
                    alpha_over(buf, ((y as u32 * w + x as u32) * 4) as usize, r, g, b, cov);
                }
            }
        }
    };

    if sl.contains("bubble") {
        // Exact `BUBBLE_INK` surfaces & borders
        let (surf, edge, dashed, thick) = if key.contains("paper") {
            ((43.0, 36.0, 28.0), (160.0, 136.0, 102.0), false, 1.8 * s)
        } else if key.contains("comic") {
            ((23.0, 23.0, 31.0), (242.0, 242.0, 242.0), false, 2.6 * s)
        } else if key.contains("terminal") {
            ((7.0, 21.0, 13.0), (57.0, 255.0, 20.0), false, 1.8 * s)
        } else if key.contains("neon") {
            ((20.0, 10.0, 28.0), (255.0, 79.0, 216.0), false, 2.2 * s)
        } else if key.contains("chalk") {
            ((31.0, 43.0, 38.0), (217.0, 214.0, 200.0), true, 1.8 * s)
        } else {
            ((29.0, 32.0, 37.0), (143.0, 163.0, 184.0), false, 1.6 * s)
        };
        // Subtle glow behind bubble
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.65, edge.0, edge.1, edge.2, 0.14);
        // Bubble card
        let bx = wf * 0.12;
        let by = hf * 0.22;
        let bw = wf * 0.76;
        let bh = hf * 0.56;
        fill_rrect(&mut px, bx, by, bw, bh, 8.0 * s, surf.0, surf.1, surf.2, 0.96);
        stroke_rrect(&mut px, bx, by, bw, bh, 8.0 * s, thick, edge.0, edge.1, edge.2, if dashed { 0.7 } else { 0.95 });
        // Simulated text lines inside bubble
        fill_rrect(&mut px, bx + 10.0 * s, by + bh * 0.28, bw * 0.58, 4.5 * s, 2.0 * s, 245.0, 245.0, 248.0, 0.85);
        fill_rrect(&mut px, bx + 10.0 * s, by + bh * 0.56, bw * 0.36, 4.0 * s, 2.0 * s, edge.0, edge.1, edge.2, 0.75);
    } else if sl.contains("name_effect") || sl.contains("name") {
        // Exact `NAME_INK` glow + stylized username bar
        let (c1, c2) = if key.contains("shimmer") {
            ((155.0, 233.0, 138.0), (57.0, 255.0, 20.0))
        } else if key.contains("glow") {
            ((255.0, 213.0, 154.0), (245.0, 158.0, 11.0))
        } else if key.contains("sweep") || key.contains("gradient") {
            ((255.0, 255.0, 255.0), (56.0, 189.0, 248.0))
        } else if key.contains("flicker") {
            ((255.0, 155.0, 224.0), (236.0, 72.0, 153.0))
        } else if key.contains("engraved") {
            ((201.0, 206.0, 214.0), (113.0, 113.0, 122.0))
        } else {
            ((205.0, 238.0, 255.0), (56.0, 189.0, 248.0))
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.48, hf * 0.62, c2.0, c2.1, c2.2, 0.24);
        // Avatar mini square + glowing name pill + subtle chat line
        fill_rrect(&mut px, wf * 0.14, hf * 0.30, 18.0 * s, 18.0 * s, 5.0 * s, 46.0, 48.0, 58.0, 0.95);
        let nx0 = (wf * 0.33) as i32;
        let nx1 = (wf * 0.82) as i32;
        let ny0 = (hf * 0.33) as i32;
        let ny1 = (hf * 0.45) as i32;
        for y in ny0..ny1 {
            for x in nx0..nx1 {
                let t = ((x - nx0) as f32 / (nx1 - nx0).max(1) as f32).clamp(0.0, 1.0);
                let r = c1.0 * (1.0 - t) + c2.0 * t;
                let g = c1.1 * (1.0 - t) + c2.1 * t;
                let b = c1.2 * (1.0 - t) + c2.2 * t;
                put(&mut px, x, y, r, g, b, 0.96);
            }
        }
        fill_rrect(&mut px, wf * 0.33, hf * 0.56, wf * 0.42, 4.0 * s, 2.0 * s, 160.0, 160.0, 175.0, 0.55);
    } else if sl.contains("typing") {
        let accent = if key.contains("puck") {
            (56.0, 189.0, 248.0)
        } else if key.contains("quill") {
            (251.0, 191.0, 36.0)
        } else if key.contains("radar") {
            (57.0, 255.0, 20.0)
        } else if key.contains("drum") {
            (244.0, 63.0, 94.0)
        } else {
            (192.0, 132.0, 252.0)
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.55, accent.0, accent.1, accent.2, 0.16);
        fill_rrect(&mut px, wf * 0.18, hf * 0.30, wf * 0.64, hf * 0.40, 14.0 * s, 26.0, 28.0, 36.0, 0.95);
        stroke_rrect(&mut px, wf * 0.18, hf * 0.30, wf * 0.64, hf * 0.40, 14.0 * s, 1.5 * s, accent.0, accent.1, accent.2, 0.65);
        // Three staggered dots showing live typing rhythm
        let offsets = [(-14.0 * s, 3.0 * s), (0.0, -4.0 * s), (14.0 * s, 2.0 * s)];
        for (ox, oy) in offsets {
            fill_disc(&mut px, wf * 0.5 + ox, hf * 0.5 + oy, 4.2 * s, accent.0, accent.1, accent.2, 0.95);
        }
    } else if sl.contains("entrance") {
        let accent = if key.contains("slide") {
            (56.0, 189.0, 248.0)
        } else if key.contains("drop") {
            (250.0, 204.0, 21.0)
        } else if key.contains("stamp") {
            (244.0, 63.0, 94.0)
        } else if key.contains("type") {
            (57.0, 255.0, 20.0)
        } else {
            (168.0, 85.0, 247.0)
        };
        fill_disc(&mut px, wf * 0.62, hf * 0.5, hf * 0.52, accent.0, accent.1, accent.2, 0.18);
        // Motion trails
        for i in 0..3 {
            let y = hf * (0.34 + i as f32 * 0.15);
            let len = wf * (0.16 + i as f32 * 0.04);
            fill_rrect(&mut px, wf * 0.10, y, len, 3.0 * s, 1.5 * s, accent.0, accent.1, accent.2, 0.65);
        }
        fill_rrect(&mut px, wf * 0.38, hf * 0.28, wf * 0.48, hf * 0.44, 7.0 * s, 30.0, 32.0, 42.0, 0.96);
        stroke_rrect(&mut px, wf * 0.38, hf * 0.28, wf * 0.48, hf * 0.44, 7.0 * s, 1.6 * s, accent.0, accent.1, accent.2, 0.9);
    } else if sl.contains("burst") || sl.contains("reaction") {
        let cols: [(f32, f32, f32); 4] = if key.contains("spark") {
            [(250.0, 204.0, 21.0), (249.0, 115.0, 22.0), (254.0, 240.0, 138.0), (239.0, 68.0, 68.0)]
        } else if key.contains("bubble") {
            [(56.0, 189.0, 248.0), (165.0, 243.0, 252.0), (129.0, 140.0, 248.0), (240.0, 249.0, 255.0)]
        } else if key.contains("ice") || key.contains("frost") {
            [(186.0, 230.0, 253.0), (56.0, 189.0, 248.0), (224.0, 242.0, 254.0), (147.0, 197.0, 253.0)]
        } else {
            [(244.0, 63.0, 94.0), (250.0, 204.0, 21.0), (57.0, 255.0, 20.0), (56.0, 189.0, 248.0)]
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.58, cols[0].0, cols[0].1, cols[0].2, 0.18);
        fill_disc(&mut px, wf * 0.5, hf * 0.5, 9.0 * s, cols[1].0, cols[1].1, cols[1].2, 0.9);
        for i in 0..12 {
            let ang = (i as f32 / 12.0) * std::f32::consts::TAU;
            let dist = (if i % 2 == 0 { 22.0 } else { 15.0 }) * s;
            let c = cols[i % 4];
            fill_disc(
                &mut px,
                wf * 0.5 + ang.cos() * dist * 1.35,
                hf * 0.5 + ang.sin() * dist * 0.85,
                (if i % 2 == 0 { 3.2 } else { 2.4 }) * s,
                c.0,
                c.1,
                c.2,
                0.95,
            );
        }
    } else if sl.contains("mention") {
        let (fill_c, text_c) = if key.contains("ribbon") {
            ((91.0, 23.0, 48.0), (255.0, 227.0, 236.0))
        } else if key.contains("ticket") {
            ((58.0, 42.0, 12.0), (255.0, 226.0, 166.0))
        } else if key.contains("enamel") {
            ((20.0, 40.0, 74.0), (232.0, 240.0, 255.0))
        } else {
            ((6.0, 42.0, 46.0), (168.0, 251.0, 255.0))
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.55, text_c.0, text_c.1, text_c.2, 0.14);
        fill_rrect(&mut px, wf * 0.22, hf * 0.30, wf * 0.56, hf * 0.40, 10.0 * s, fill_c.0, fill_c.1, fill_c.2, 0.98);
        stroke_rrect(&mut px, wf * 0.22, hf * 0.30, wf * 0.56, hf * 0.40, 10.0 * s, 1.5 * s, text_c.0, text_c.1, text_c.2, 0.85);
        fill_rrect(&mut px, wf * 0.34, hf * 0.45, wf * 0.32, 5.0 * s, 2.5 * s, text_c.0, text_c.1, text_c.2, 0.95);
    } else if sl.contains("sound") {
        let col = match crate::shell_data::classify_cosmetic_color_key(&key).as_str() {
            "gold" => (250.0, 204.0, 21.0),
            "rose" => (251.0, 113.0, 133.0),
            "purple" => (192.0, 132.0, 252.0),
            "emerald" => (57.0, 255.0, 20.0),
            _ => (56.0, 189.0, 248.0),
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.58, col.0, col.1, col.2, 0.16);
        let heights = [0.22, 0.48, 0.34, 0.64, 0.42, 0.56, 0.26];
        for (i, &bh) in heights.iter().enumerate() {
            let bx = wf * (0.20 + i as f32 * 0.095);
            let h_px = hf * bh;
            fill_rrect(&mut px, bx, (hf - h_px) * 0.5, 6.0 * s, h_px, 3.0 * s, col.0, col.1, col.2, 0.92);
        }
    } else if sl.contains("ring") || sl.contains("lobby") {
        let col = match crate::shell_data::classify_cosmetic_color_key(&key).as_str() {
            "gold" => (250.0, 204.0, 21.0),
            "rose" => (251.0, 113.0, 133.0),
            "purple" => (192.0, 132.0, 252.0),
            "emerald" => (57.0, 255.0, 20.0),
            _ => (56.0, 189.0, 248.0),
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.52, col.0, col.1, col.2, 0.22);
        let ring_r = 22.0 * s;
        stroke_rrect(&mut px, wf * 0.5 - ring_r, hf * 0.5 - ring_r, ring_r * 2.0, ring_r * 2.0, ring_r, 3.5 * s, col.0, col.1, col.2, 0.98);
        fill_disc(&mut px, wf * 0.5, hf * 0.5, 16.0 * s, 34.0, 36.0, 44.0, 0.98);
        fill_disc(&mut px, wf * 0.5, hf * 0.45, 5.5 * s, 180.0, 185.0, 200.0, 0.85);
    } else {
        // Title plate / status / fallback
        let col = match crate::shell_data::classify_cosmetic_color_key(&key).as_str() {
            "gold" => (250.0, 204.0, 21.0),
            "rose" => (251.0, 113.0, 133.0),
            "purple" => (192.0, 132.0, 252.0),
            "emerald" => (57.0, 255.0, 20.0),
            _ => (56.0, 189.0, 248.0),
        };
        fill_disc(&mut px, wf * 0.5, hf * 0.5, hf * 0.55, col.0, col.1, col.2, 0.18);
        fill_rrect(&mut px, wf * 0.16, hf * 0.34, wf * 0.68, hf * 0.32, 12.0 * s, col.0 * 0.22, col.1 * 0.22, col.2 * 0.22, 0.95);
        stroke_rrect(&mut px, wf * 0.16, hf * 0.34, wf * 0.68, hf * 0.32, 12.0 * s, 1.5 * s, col.0, col.1, col.2, 0.9);
        fill_rrect(&mut px, wf * 0.28, hf * 0.47, wf * 0.44, 4.5 * s, 2.0 * s, col.0, col.1, col.2, 0.95);
    }
    px
}

pub struct LobbyBannerView;

pub struct LobbyBannerViewProps {
    pub lobby_id: Prop<String>,
    pub banner_url: Prop<String>,
    pub look: Prop<CardLookSpec>,
}

impl LobbyBannerView {
    #[allow(dead_code)]
    pub fn mount(props: LobbyBannerViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: LobbyBannerViewProps) -> NodeId {
        let host = el_col();
        if !with_ui(|ui| ui.has_rule("lban::host")) {
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![
                        StyleRule {
                            class: "lban::host",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                h: Some(Size::Px(124.0)),
                                overflow: Some(Overflow::Clip),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "lban::canvas",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                h: Some(Size::Px(124.0)),
                                radius: Some(Corners::new(12.0, 12.0, 0.0, 0.0)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                    ],
                });
            });
        }
        with_ui(|ui| {
            ui.add_class(host, "lban::host");
            ui.append_child(parent, host);
        });
        let lid_p = props.lobby_id;
        let url_p = props.banner_url;
        let look_p = props.look;
        let child_scope: std::rc::Rc<std::cell::RefCell<Option<forma_core::ScopeId>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let sc_cleanup = child_scope.clone();
        on_cleanup(move || {
            if let Some(old) = sc_cleanup.borrow_mut().take() {
                forma_core::dispose_scope(old);
            }
        });
        let last_rendered: std::rc::Rc<std::cell::RefCell<Option<(String, String, CardLookSpec)>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        create_effect(move || {
            let lid = lid_p.get();
            let url = url_p.get();
            let look = look_p.get();
            let next_key = (lid.clone(), url.clone(), look.clone());
            if last_rendered.borrow().as_ref() == Some(&next_key) {
                return;
            }
            *last_rendered.borrow_mut() = Some(next_key);
            if let Some(old) = child_scope.borrow_mut().take() {
                forma_core::dispose_scope(old);
            }
            with_ui(|ui| ui.clear_children(host));
            let sc = forma_core::create_scope();
            *child_scope.borrow_mut() = Some(sc);
            forma_core::with_scope(sc, || {
                let key = format!("lobby-banner-{}", if lid.is_empty() { "default" } else { &lid });
                let canvas = mount_composited_banner(host, key, url, look, false, 640, 124, 1);
                with_ui(|ui| ui.add_class(canvas, "lban::canvas"));
            });
        });
        host
    }
}

// ── Animated 3D Showcase Medal + Spotlight Strip (`showcase-card.svelte:435-465`) ──

fn build_showcase_strip_base(accent_hex: &str, w: u32, h: u32) -> Vec<u8> {
    let accent = parse_hex_rgb(accent_hex, (56.0, 189.0, 248.0));
    let wf = w as f32;
    let hf = h as f32;
    let s = hf / 148.0;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let rad_px = 12.0 * s;
    for y in 0..h {
        let yf = y as f32 + 0.5;
        let ny = yf / hf;
        let base_sheen = 0.03 + ny * 0.035;
        let bottom_edge = yf >= hf - 2.0 * s;
        for x in 0..w {
            let xf = x as f32 + 0.5;
            let nx = xf / wf;
            let ca = if xf < rad_px && yf < rad_px {
                (0.5 - ((rad_px - xf).hypot(rad_px - yf) - rad_px)).clamp(0.0, 1.0)
            } else if xf > wf - rad_px && yf < rad_px {
                (0.5 - ((xf - (wf - rad_px)).hypot(rad_px - yf) - rad_px)).clamp(0.0, 1.0)
            } else if xf < rad_px && yf > hf - rad_px {
                (0.5 - ((rad_px - xf).hypot(yf - (hf - rad_px)) - rad_px)).clamp(0.0, 1.0)
            } else if xf > wf - rad_px && yf > hf - rad_px {
                (0.5 - ((xf - (wf - rad_px)).hypot(yf - (hf - rad_px)) - rad_px)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if ca <= 0.001 {
                continue;
            }
            let mut r = 9.0 + 255.0 * base_sheen;
            let mut g = 9.0 + 255.0 * base_sheen;
            let mut b = 11.0 + 255.0 * base_sheen;

            let gx = (nx - 0.22) / 0.34;
            let gy = (ny - 1.0) / 0.68;
            let gd = gx.hypot(gy);
            if gd < 1.0 {
                let ga = (1.0 - gd).powf(1.5) * 0.26;
                r = r * (1.0 - ga) + accent.0 * ga;
                g = g * (1.0 - ga) + accent.1 * ga;
                b = b * (1.0 - ga) + accent.2 * ga;
            }
            if bottom_edge {
                let ea = 0.44;
                r = r * (1.0 - ea) + accent.0 * ea;
                g = g * (1.0 - ea) + accent.1 * ea;
                b = b * (1.0 - ea) + accent.2 * ea;
            }
            let idx = ((y * w + x) * 4) as usize;
            px[idx] = r.clamp(0.0, 255.0) as u8;
            px[idx + 1] = g.clamp(0.0, 255.0) as u8;
            px[idx + 2] = b.clamp(0.0, 255.0) as u8;
            px[idx + 3] = (ca * 255.0).clamp(0.0, 255.0) as u8;
        }
    }
    px
}

fn render_showcase_strip_rgba_at_with_base(
    base_px: &[u8],
    accent_hex: &str,
    trophy_display: &str,
    icon_name: &str,
    rarity: &str,
    w: u32,
    h: u32,
    t: f32,
) -> Vec<u8> {
    let accent = parse_hex_rgb(accent_hex, (56.0, 189.0, 248.0));
    let wf = w as f32;
    let hf = h as f32;
    let s = hf / 148.0;
    let mut px = forma_core::take_canvas_buffer(base_px.len());
    px.copy_from_slice(base_px);

    // 2. Pulsing `TrophyDisplay` (`trophy-spotlight` / `trophy-pedestal`)
    let stage_cx = 88.0 * s;
    let stage_w = 176.0 * s;
    let beam_pulse = 0.86 + 0.14 * (t * 1.5).sin();
    if trophy_display == "trophy-spotlight" || trophy_display.is_empty() {
        let x_left_base = stage_cx - stage_w * 0.44;
        let beam_w = stage_w * 0.88;
        for y in 0..h {
            let yf = y as f32 + 0.5;
            let t_y = (yf / (hf * 0.96)).clamp(0.0, 1.0);
            let half = (0.08 + 0.42 * t_y) * beam_w;
            let intensity = t_y.powf(0.85) * 0.30 * beam_pulse;
            let x0 = (stage_cx - half - 4.0 * s).max(0.0) as u32;
            let x1 = (stage_cx + half + 4.0 * s).min(w as f32 - 1.0) as u32;
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - stage_cx).abs();
                let edge = ((half - dx) / (6.0 * s) + 0.5).clamp(0.0, 1.0);
                if edge > 0.001 && x as f32 >= x_left_base - 8.0 * s {
                    let a = intensity * edge;
                    alpha_over(&mut px, ((y * w + x) * 4) as usize, 255.0, 247.0, 237.0, a);
                }
            }
        }
        let py_c = hf * 0.91;
        let rx = stage_w * 0.36;
        let ry = hf * 0.055;
        for y in ((py_c - ry * 1.5).max(0.0) as u32)..=((py_c + ry * 1.5).min(hf - 1.0) as u32) {
            for x in ((stage_cx - rx * 1.2).max(0.0) as u32)..=((stage_cx + rx * 1.2).min(wf - 1.0) as u32) {
                let d = ((x as f32 + 0.5 - stage_cx) / rx).hypot((y as f32 + 0.5 - py_c) / ry);
                if d < 1.0 {
                    let a = (1.0 - d).powf(1.4) * 0.42 * beam_pulse;
                    alpha_over(&mut px, ((y * w + x) * 4) as usize, 255.0, 247.0, 237.0, a);
                }
            }
        }
    }

    // 3. Animated 3D Turntable-Rotating Metallic Medal (`TrophyView`)!
    let bob = (t * 2.0).sin() * 2.6 * s;
    let yaw = (t * 0.95).sin() * 0.52; // Smooth 3D turntable swing (-30° .. +30°)
    let cos_y = yaw.cos().max(0.35);
    let sin_y = yaw.sin();
    let edge_dx = sin_y * 6.5 * s;

    let mcx = stage_cx;
    let mcy = hf * 0.55 + bob;
    let outer_r = 39.0 * s;
    let rx_m = outer_r * cos_y;

    // 3a. Dynamic floor shadow (breathes slightly with bob)
    let sh_y = hf * 0.89;
    let sh_rx = (30.0 * cos_y + 6.0) * s;
    for y in ((sh_y - 9.0 * s).max(0.0) as u32)..=((sh_y + 9.0 * s).min(hf - 1.0) as u32) {
        for x in ((mcx - sh_rx * 1.2).max(0.0) as u32)..=((mcx + sh_rx * 1.2).min(wf - 1.0) as u32) {
            let d = ((x as f32 + 0.5 - mcx) / sh_rx).hypot((y as f32 + 0.5 - sh_y) / (6.5 * s));
            if d < 1.0 {
                alpha_over(&mut px, ((y * w + x) * 4) as usize, 0.0, 0.0, 0.0, (1.0 - d).powi(2) * 0.52);
            }
        }
    }

    // 3b. V-shaped woven ribbon swaying subtly with yaw
    let rib_top_y = hf * 0.07;
    let rib_bot_y = mcy - outer_r + 3.0 * s;
    for y in (rib_top_y as u32)..=(rib_bot_y as u32).min(h - 1) {
        let ty = (y as f32 - rib_top_y) / (rib_bot_y - rib_top_y).max(1.0);
        let spread = (1.0 - ty) * 18.0 * s * (0.65 + 0.35 * cos_y);
        let half_w = 10.5 * s * (0.7 + 0.3 * cos_y);
        for side in [-1.0f32, 1.0f32] {
            let rc = mcx + side * (spread + 3.5 * s * (1.0 - ty)) + edge_dx * 0.35 * ty;
            let x0 = (rc - half_w).max(0.0) as u32;
            let x1 = (rc + half_w).min(w as f32 - 1.0) as u32;
            for x in x0..=x1 {
                let u = ((x as f32 + 0.5 - rc) / half_w).abs();
                let shade = 0.68 + (1.0 - u) * 0.25 + if side < 0.0 { 0.08 } else { -0.05 };
                let is_stripe = u > 0.62 && u < 0.80;
                let (rr, rg, rb) = if is_stripe {
                    (205.0 * shade, 224.0 * shade, 240.0 * shade)
                } else {
                    (48.0 * shade, 64.0 * shade, 84.0 * shade)
                };
                alpha_over(&mut px, ((y * w + x) * 4) as usize, rr, rg, rb, 0.96);
            }
        }
    }

    // 3c. Medal 3D extruded metallic edge thickness (visible on the turning side!)
    let is_gold_medal = rarity == "RESTRICTED";
    let (rim_r, rim_g, rim_b) = if is_gold_medal {
        (246.0, 206.0, 112.0)
    } else {
        (216.0, 228.0, 240.0)
    };
    let (core_r, core_g, core_b) = if rarity == "SINGULARITY" {
        (28.0, 52.0, 74.0)
    } else {
        (30.0, 38.0, 52.0)
    };

    if edge_dx.abs() > 0.4 {
        let back_cx = mcx - edge_dx;
        let y0 = (mcy - outer_r - 2.0 * s).max(0.0) as u32;
        let y1 = (mcy + outer_r + 2.0 * s).min(hf - 1.0) as u32;
        let x0 = (back_cx - rx_m - 2.0 * s).max(0.0) as u32;
        let x1 = (back_cx + rx_m + 2.0 * s).min(wf - 1.0) as u32;
        for y in y0..=y1 {
            let dy = (y as f32 + 0.5 - mcy) / outer_r;
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - back_cx) / rx_m.max(1.0);
                let dist = dx.hypot(dy);
                if dist <= 1.02 {
                    let aa = ((1.02 - dist) / 0.05).clamp(0.0, 1.0);
                    let sh = 0.48 + (1.0 - dy.abs()) * 0.28;
                    alpha_over(&mut px, ((y * w + x) * 4) as usize, rim_r * sh, rim_g * sh, rim_b * sh, aa);
                }
            }
        }
    }

    // 3d. Front 3D beveled medal face with sweeping animated specular reflection!
    let glint_pos = (t * 0.72).sin() * 0.95;
    let y0 = (mcy - outer_r - 3.0 * s).max(0.0) as u32;
    let y1 = (mcy + outer_r + 3.0 * s).min(hf - 1.0) as u32;
    let x0 = (mcx - rx_m - 3.0 * s).max(0.0) as u32;
    let x1 = (mcx + rx_m + 3.0 * s).min(wf - 1.0) as u32;
    for y in y0..=y1 {
        let dy_n = (y as f32 + 0.5 - mcy) / outer_r;
        for x in x0..=x1 {
            let dx_n = (x as f32 + 0.5 - mcx) / rx_m.max(1.0);
            let nr = dx_n.hypot(dy_n);
            if nr > 1.03 {
                continue;
            }
            let aa = ((1.02 - nr) / 0.045).clamp(0.0, 1.0);
            let ang = dy_n.atan2(dx_n);
            let light = (0.64 - dx_n * 0.30 - dy_n * 0.36 + sin_y * 0.18).clamp(0.30, 1.28);
            let diag = (dx_n * 0.65 + dy_n * 0.75 - glint_pos).abs();
            let spec = ((0.26 - diag) / 0.26).clamp(0.0, 1.0).powi(2) * 0.52;

            let (mut r, mut g, mut b) = if nr > 0.72 {
                let ridge = ((ang * 24.0).cos() * 0.5 + 0.5) * 0.14;
                let bevel = if nr > 0.90 { 0.85 } else if nr < 0.78 { 0.75 } else { 1.05 };
                let sh = (light + ridge) * bevel;
                (
                    rim_r * sh + 255.0 * spec,
                    rim_g * sh + 255.0 * spec,
                    rim_b * sh + 255.0 * spec,
                )
            } else if nr > 0.64 {
                let sh = light * 0.98;
                (
                    (accent.0 * 0.68 + rim_r * 0.32) * sh + 255.0 * spec * 0.65,
                    (accent.1 * 0.68 + rim_g * 0.32) * sh + 255.0 * spec * 0.65,
                    (accent.2 * 0.68 + rim_b * 0.32) * sh + 255.0 * spec * 0.65,
                )
            } else {
                let dish = 0.74 + (1.0 - nr / 0.64) * 0.38;
                let sh = light * dish;
                (
                    core_r * sh + accent.0 * 0.18 * (1.0 - nr) + 225.0 * spec * 0.40,
                    core_g * sh + accent.1 * 0.22 * (1.0 - nr) + 242.0 * spec * 0.40,
                    core_b * sh + accent.2 * 0.28 * (1.0 - nr) + 255.0 * spec * 0.40,
                )
            };

            let ex = dx_n / 0.42;
            let ey = dy_n / 0.42;
            let in_emblem = if icon_name == "crown" || icon_name.is_empty() {
                let base_bar = ey >= 0.28 && ey <= 0.56 && ex.abs() <= 0.76;
                let top_curve = if ex.abs() <= 0.78 && ey >= -0.58 && ey <= 0.32 {
                    let peak_y = if ex.abs() < 0.28 {
                        -0.56 + (ex.abs() / 0.28) * 0.56
                    } else if ex.abs() < 0.52 {
                        0.0 - ((ex.abs() - 0.28) / 0.24) * 0.44
                    } else {
                        -0.44 + ((ex.abs() - 0.52) / 0.26) * 0.76
                    };
                    ey >= peak_y && ex.abs() <= 0.68 + (0.32 - ey) * 0.16
                } else {
                    false
                };
                base_bar || top_curve
            } else {
                let er = ex.hypot(ey);
                let ea = ey.atan2(ex);
                let star_r = 0.46 + 0.32 * ((ea * 5.0 - std::f32::consts::FRAC_PI_2).cos());
                er <= star_r
            };
            if in_emblem {
                let esh = (0.94 - ex * 0.18 - ey * 0.24).clamp(0.55, 1.30);
                r = (212.0 * esh + accent.0 * 0.26 + 255.0 * spec * 0.5).min(255.0);
                g = (234.0 * esh + accent.1 * 0.26 + 255.0 * spec * 0.5).min(255.0);
                b = (250.0 * esh + accent.2 * 0.28 + 255.0 * spec * 0.5).min(255.0);
            }

            alpha_over(&mut px, ((y * w + x) * 4) as usize, r, g, b, aa);
        }
    }

    // 4. Floating spotlight shimmer motes (`singularity` gold/cyan dust)
    for k in 0..7u32 {
        let kf = k as f32;
        let phase = (t * 0.32 + kf * 0.143).fract();
        let mx = stage_cx + ((kf * 2.1 + t * 0.9).sin()) * 48.0 * s;
        let my = hf * (0.90 - phase * 0.78);
        let mr = (1.6 + (kf % 2.0) * 0.9) * s;
        let ma = (phase * std::f32::consts::PI).sin() * 0.68;
        let (cr, cg, cb) = if k % 2 == 0 {
            (254.0, 240.0, 138.0)
        } else {
            (accent.0, accent.1, accent.2)
        };
        let rb = mr.ceil() as i32 + 1;
        let x0m = (mx as i32 - rb).max(0) as u32;
        let x1m = (mx as i32 + rb).min(w as i32 - 1) as u32;
        let y0m = (my as i32 - rb).max(0) as u32;
        let y1m = (my as i32 + rb).min(h as i32 - 1) as u32;
        for py in y0m..=y1m {
            for px_x in x0m..=x1m {
                let d = (px_x as f32 + 0.5 - mx).hypot(py as f32 + 0.5 - my);
                if d < mr {
                    alpha_over(&mut px, ((py * w + px_x) * 4) as usize, cr, cg, cb, ((mr - d) / mr) * ma);
                }
            }
        }
    }

    px
}

pub struct ShowcaseMedalView;

pub struct ShowcaseMedalViewProps {
    pub user_id: Prop<String>,
    pub accent: Prop<String>,
    pub trophy: Prop<String>,
    pub icon: Prop<String>,
    pub name: Prop<String>,
    pub rarity: Prop<String>,
}

impl ShowcaseMedalView {
    #[allow(dead_code)]
    pub fn mount(props: ShowcaseMedalViewProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: ShowcaseMedalViewProps) -> NodeId {
        if !with_ui(|ui| ui.has_rule("shw::stack")) {
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![
                        StyleRule {
                            class: "shw::stack",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                h: Some(Size::Px(148.0)),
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
                            class: "shw::canvas",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                h: Some(Size::Px(148.0)),
                                radius: Some(Corners::all(12.0)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::overlay",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                h: Some(Size::Px(148.0)),
                                pad: Some(Edges::trbl(10.0, 14.0, 14.0, 186.0)),
                                justify: Some(Justify::Between),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::tag_row",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                justify: Some(Justify::End),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::tag",
                            base: StylePatch {
                                font_family: Some(FontFamily::Mono),
                                font_size: Some(10.0),
                                tracking: Some(1.1),
                                color: Some(Color::rgba(255, 255, 255, 102)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::meta",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                gap: Some(3.0),
                                pad: Some(Edges::trbl(0.0, 0.0, 22.0, 0.0)),
                                align: Some(Align::Start),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::eyebrow",
                            base: StylePatch {
                                font_family: Some(FontFamily::Mono),
                                font_size: Some(10.0),
                                tracking: Some(1.1),
                                color: Some(Color::rgba(255, 255, 255, 115)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::name",
                            base: StylePatch {
                                font_size: Some(15.0),
                                font_weight: Some(600),
                                color: Some(Color::rgb(255, 255, 255)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "shw::rarity",
                            base: StylePatch {
                                font_family: Some(FontFamily::Mono),
                                font_size: Some(10.5),
                                font_weight: Some(600),
                                tracking: Some(1.1),
                                color: Some(Color::rgb(251, 191, 36)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                    ],
                });
            });
        }

        let uid = props.user_id.get();
        let accent = props.accent.get();
        let trophy = props.trophy.get();
        let icon = props.icon.get();
        let name = props.name.get();
        let rarity = props.rarity.get();

        let key = format!("showcase-strip-{uid}-{icon}-{trophy}");
        let base_px = Arc::new(build_showcase_strip_base(&accent, 464, 148));
        let rgba = render_showcase_strip_rgba_at_with_base(
            &base_px, &accent, &trophy, &icon, &rarity, 464, 148, 0.0,
        );
        update_canvas_rgba(key.clone(), 464, 148, rgba);

        // Live 15fps 3D spinning medal + spotlight shimmer over cached static base (cleaned up on dismiss!)
        if !cfg!(test) && std::env::var_os("FORMA_SCREENSHOT").is_none() {
            let gen = claim_canvas_anim_gen(&key);
            let alive = Arc::new(AtomicBool::new(true));
            let alive_stop = alive.clone();
            let key_rel = key.clone();
            on_cleanup(move || {
                alive_stop.store(false, Ordering::SeqCst);
                release_canvas_anim_gen(&key_rel, gen);
            });
            let key_a = key.clone();
            let acc_a = accent.clone();
            let tr_a = trophy.clone();
            let ico_a = icon.clone();
            let rar_a = rarity.clone();
            let base_a = base_px.clone();
            spawn_bg(move || {
                let start = Instant::now();
                let frame_budget = Duration::from_millis(66);
                while alive.load(Ordering::SeqCst) && is_canvas_anim_gen(&key_a, gen) {
                    if !forma_core::is_window_focused()
                        || forma_core::is_reduced_motion()
                        || (start.elapsed() > Duration::from_millis(500)
                            && !forma_core::is_canvas_recently_visible(&key_a))
                    {
                        std::thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                    let tick = Instant::now();
                    let t = start.elapsed().as_secs_f32();
                    let frame = render_showcase_strip_rgba_at_with_base(
                        &base_a, &acc_a, &tr_a, &ico_a, &rar_a, 464, 148, t,
                    );
                    if !alive.load(Ordering::SeqCst) || !is_canvas_anim_gen(&key_a, gen) {
                        break;
                    }
                    update_canvas_rgba(key_a.clone(), 464, 148, frame);
                    let rem = frame_budget.saturating_sub(tick.elapsed());
                    if !rem.is_zero() {
                        std::thread::sleep(rem);
                    }
                }
            });
        }

        let stack = el_stack();
        let canvas = el_canvas(key, 464, 148);
        let overlay = el_col();
        let tag_row = forma_core::el_row();
        let tag_txt = el_text("SHOWCASE");
        let meta = el_col();
        let eye_txt = el_text("FEATURED");
        let name_txt = el_text(name);
        let rar_txt = el_text(rarity);

        with_ui(|ui| {
            ui.add_class(stack, "shw::stack");
            ui.add_class(canvas, "shw::canvas");
            ui.add_class(overlay, "shw::overlay");
            ui.add_class(tag_row, "shw::tag_row");
            ui.add_class(tag_txt, "shw::tag");
            ui.add_class(meta, "shw::meta");
            ui.add_class(eye_txt, "shw::eyebrow");
            ui.add_class(name_txt, "shw::name");
            ui.add_class(rar_txt, "shw::rarity");
            ui.append_child(tag_row, tag_txt);
            ui.append_child(meta, eye_txt);
            ui.append_child(meta, name_txt);
            ui.append_child(meta, rar_txt);
            ui.append_child(overlay, tag_row);
            ui.append_child(overlay, meta);
            ui.append_child(stack, canvas);
            ui.append_child(stack, overlay);
            ui.append_child(parent, stack);
        });
        stack
    }
}

// ── Animated 3D Toon Character + Full Costume Parity + CardStand ──

/// Mounts the live-animated `ProfileCharView` canvas (cleaned up via `on_cleanup`!).
pub fn mount_animated_character(
    parent: NodeId,
    uid: String,
    dname: String,
    is_bot: bool,
    look: CardLookSpec,
    character: CharacterLookSpec,
) -> NodeId {
    mount_animated_character_opts(parent, uid, dname, is_bot, look, character, 128, 176, 192, 264, false, true)
}

/// Mounts the full-size 3D Character Customize stage with Web's round platform & glow (`character-preview.svelte`).
pub fn mount_animated_character_stage(
    parent: NodeId,
    uid: String,
    dname: String,
    is_bot: bool,
    look: CardLookSpec,
    character: CharacterLookSpec,
) -> NodeId {
    // Full 2x Retina physical pixels (748x520 for the 374x260 stage) for razor-sharp HiDPI rendering!
    mount_animated_character_opts(parent, uid, dname, is_bot, look, character, 374, 260, 748, 520, true, false)
}

#[allow(clippy::too_many_arguments)]
fn mount_animated_character_opts(
    parent: NodeId,
    uid: String,
    dname: String,
    is_bot: bool,
    look: CardLookSpec,
    character: CharacterLookSpec,
    display_w: u32,
    display_h: u32,
    render_w: u32,
    render_h: u32,
    show_platform: bool,
    transparent_bg: bool,
) -> NodeId {
    let mode_tag = if show_platform { "stage" } else { "card" };
    let key = format!(
        "profile-char-3d-{mode_tag}-{uid}-{}-{}-{}-{}",
        character.color_id, character.model_id, character.head, character.hat
    );
    let rgba = crate::mesh3d::render_character_scene_rgba(
        &uid,
        &dname,
        is_bot,
        &look,
        &character,
        render_w,
        render_h,
        0.0,
        show_platform,
        transparent_bg,
    );
    update_canvas_rgba(key.clone(), render_w, render_h, rgba);

    if !cfg!(test) && std::env::var_os("FORMA_SCREENSHOT").is_none() {
        let gen = claim_canvas_anim_gen(&key);
        let alive = Arc::new(AtomicBool::new(true));
        let alive_stop = alive.clone();
        let key_rel = key.clone();
        on_cleanup(move || {
            alive_stop.store(false, Ordering::SeqCst);
            release_canvas_anim_gen(&key_rel, gen);
        });
        let key_a = key.clone();
        spawn_bg(move || {
            let start = Instant::now();
            let frame_budget = if show_platform {
                Duration::from_millis(66)
            } else {
                Duration::from_millis(90)
            };
            while alive.load(Ordering::SeqCst) && is_canvas_anim_gen(&key_a, gen) {
                if !forma_core::is_window_focused()
                    || forma_core::is_reduced_motion()
                    || (start.elapsed() > Duration::from_millis(500)
                        && !forma_core::is_canvas_recently_visible(&key_a))
                {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                let tick = Instant::now();
                let t = start.elapsed().as_secs_f32();
                let frame = crate::mesh3d::render_character_scene_rgba(
                    &uid,
                    &dname,
                    is_bot,
                    &look,
                    &character,
                    render_w,
                    render_h,
                    t,
                    show_platform,
                    transparent_bg,
                );
                if !alive.load(Ordering::SeqCst) || !is_canvas_anim_gen(&key_a, gen) {
                    break;
                }
                update_canvas_rgba(key_a.clone(), render_w, render_h, frame);
                let rem = frame_budget.saturating_sub(tick.elapsed());
                if !rem.is_zero() {
                    std::thread::sleep(rem);
                }
            }
        });
    }

    let canvas = el_canvas(key, display_w, display_h);
    with_ui(|ui| {
        if show_platform {
            ui.add_class(canvas, "stv::preview_char_canvas");
        }
        ui.append_child(parent, canvas);
    });
    canvas
}
