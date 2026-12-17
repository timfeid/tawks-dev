mod freetype_raster;
mod icons;
mod images;
mod lucide_data;
pub mod parity;

use bytemuck::{Pod, Zeroable};
use forma_core::{
    compute_layout, with_ui, Color, CursorIcon, EnterAnim, FontFamily, FxKind, KeyAction,
    LoopAnim, NodeId, NodeKind, Overflow, TextMeasurer, UiTree,
};
use images::{ImageAtlas, IMAGE_ATLAS_SIZE};
use std::cell::RefCell;
use std::collections::HashMap;
use swash::scale::{Render, ScaleContext, Source};
use swash::shape::ShapeContext;
use swash::zeno::Format;
use swash::{CacheKey, FontRef};
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
#[cfg(not(target_os = "macos"))]
use winit::window::ResizeDirection;
use winit::window::{CursorIcon as WinitCursor, Window, WindowId};

const ATLAS_SIZE: u32 = 4096;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Uniforms {
    viewport: [f32; 2],
    time: f32,
    reduced_motion: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct QuadInstance {
    rect: [f32; 4],         // x, y, w, h in physical px
    uv: [f32; 4],           // glyph UV (kind=1) OR [glow_r, glow_g, glow_b, glow_radius] (kind=0)
    bg: [f32; 4],           // fill / text / particle color
    border_color: [f32; 4], // border color
    params: [f32; 4],       // border_width, kind (0=rect,1=glyph,2=particle), effect_id, rotation_rad
    clip: [f32; 4],         // x0, y0, x1, y1
    radii: [f32; 4],        // tl, tr, br, bl
}

/// Per-node smoothly interpolated visual & transform properties for `animate: <ms>` and mount entrances.
#[derive(Clone, Copy)]
struct AnimState {
    bg: [f32; 4],
    border: [f32; 4],
    fg: [f32; 4],
    scale: f32,
    opacity: f32,
    glow_r: f32,
    rel_x: f32,
    rel_y: f32,
    w: f32,
    h: f32,
    rotation: f32,
    translate_y: f32,
    enter_age: f32,
}

fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_v4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    // Premultiplied-alpha color interpolation so lerping between translucent white/transparent
    // and opaque colors (e.g. switch tracks & buttons) NEVER flashes bright white mid-transition!
    let out_a = lerp_f32(a[3], b[3], t);
    if out_a <= 1e-4 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let inv_a = 1.0 / out_a;
    [
        (lerp_f32(a[0] * a[3], b[0] * b[3], t) * inv_a).clamp(0.0, 1.0),
        (lerp_f32(a[1] * a[3], b[1] * b[3], t) * inv_a).clamp(0.0, 1.0),
        (lerp_f32(a[2] * a[3], b[2] * b[3], t) * inv_a).clamp(0.0, 1.0),
        out_a.clamp(0.0, 1.0),
    ]
}

fn approx_eq_v4(a: [f32; 4], b: [f32; 4]) -> bool {
    (a[0] - b[0]).abs() < 0.002
        && (a[1] - b[1]).abs() < 0.002
        && (a[2] - b[2]).abs() < 0.002
        && (a[3] - b[3]).abs() < 0.002
}

#[derive(Hash, Eq, PartialEq, Clone, Copy)]
struct GlyphKey {
    glyph: u16,
    family: FontFamily,
    weight: u16,
    fallback_idx: u8,
    size_tenths: u32,
    subpx_q: u8,
}

#[derive(Clone, Copy)]
struct CachedGlyph {
    uv: [f32; 4],
    offset_x: f32,
    offset_y: f32,
    w: f32,
    h: f32,
}

struct PendingGlyphBlit {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    data: Vec<u8>,
}

struct GlyphAtlas {
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    cache: HashMap<GlyphKey, Option<CachedGlyph>>,
    icon_cache: HashMap<u64, Option<CachedGlyph>>,
    scale_cx: ScaleContext,
    ft: Option<freetype_raster::FreeTypeRasterizer>,
    dirty: bool,
    needs_clear: bool,
    pending_blits: Vec<PendingGlyphBlit>,
}

#[inline]
fn icon_cache_key(name: &str, size: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in name.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h ^= (size as u64) << 32;
    h.wrapping_mul(0x1000_0000_01b3)
}

#[inline]
fn is_screenshot_mode() -> bool {
    static VAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VAL.get_or_init(|| std::env::var_os("FORMA_SCREENSHOT").is_some())
}

#[inline]
fn is_parity_screenshot_mode() -> bool {
    static VAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VAL.get_or_init(|| std::env::var("FORMA_SCREENSHOT").as_deref() == Ok("parity"))
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum InputMdStyle {
    Plain,
    Delimiter,
    CodeBlock,
    InlineCode,
    Bold,
    Italic,
    Underline,
    Strike,
}

/// Live inline Markdown classifier matching Tauri's `formatInputMarkdown` (`apps/tawks/src/lib/format.ts`)
/// plus live unclosed fenced code blocks (typing ``` highlights the code block immediately while typing
/// until you close ``` and press Enter!).
fn classify_input_markdown(text: &str) -> Vec<InputMdStyle> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut styles = vec![InputMdStyle::Plain; n];
    let mut i = 0usize;

    let starts_at = |pos: usize, pat: &[char]| -> bool {
        pos + pat.len() <= n && chars[pos..pos + pat.len()] == *pat
    };

    while i < n {
        // 1. Fenced code block: ```...``` (or unclosed ```... to end of input!)
        if starts_at(i, &['`', '`', '`']) {
            for s in &mut styles[i..i + 3] {
                *s = InputMdStyle::Delimiter;
            }
            let body_start = i + 3;
            let mut close = None;
            let mut j = body_start;
            while j + 2 < n {
                if starts_at(j, &['`', '`', '`']) {
                    close = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(end_idx) = close {
                for s in &mut styles[body_start..end_idx] {
                    *s = InputMdStyle::CodeBlock;
                }
                for s in &mut styles[end_idx..end_idx + 3] {
                    *s = InputMdStyle::Delimiter;
                }
                i = end_idx + 3;
                continue;
            } else {
                // Live unclosed code block: highlight all typed lines inline until closed!
                for s in &mut styles[body_start..n] {
                    *s = InputMdStyle::CodeBlock;
                }
                break;
            }
        }

        // 2. Inline code: `...` (single line)
        if chars[i] == '`' {
            let mut close = None;
            let mut j = i + 1;
            while j < n && chars[j] != '\n' {
                if chars[j] == '`' {
                    if j > i + 1 {
                        close = Some(j);
                    }
                    break;
                }
                j += 1;
            }
            if let Some(end_idx) = close {
                styles[i] = InputMdStyle::Delimiter;
                for s in &mut styles[i + 1..end_idx] {
                    *s = InputMdStyle::InlineCode;
                }
                styles[end_idx] = InputMdStyle::Delimiter;
                i = end_idx + 1;
                continue;
            }
        }

        // 3. Bold + Italic (***), Bold (**), Underline (__), Strikethrough (~~)
        let mut matched_pair = false;
        for (pat, kind) in [
            (&['*', '*', '*'][..], InputMdStyle::Bold),
            (&['*', '*'][..], InputMdStyle::Bold),
            (&['_', '_'][..], InputMdStyle::Underline),
            (&['~', '~'][..], InputMdStyle::Strike),
        ] {
            let m = pat.len();
            if starts_at(i, pat) {
                let mut j = i + m;
                let mut close = None;
                while j + m <= n && chars[j] != '\n' {
                    if starts_at(j, pat) && j > i + m {
                        close = Some(j);
                        break;
                    }
                    j += 1;
                }
                if let Some(end_idx) = close {
                    for s in &mut styles[i..i + m] {
                        *s = InputMdStyle::Delimiter;
                    }
                    for s in &mut styles[i + m..end_idx] {
                        *s = kind;
                    }
                    for s in &mut styles[end_idx..end_idx + m] {
                        *s = InputMdStyle::Delimiter;
                    }
                    i = end_idx + m;
                    matched_pair = true;
                    break;
                }
            }
        }
        if matched_pair {
            continue;
        }

        // 4. Italic: *text* (not preceded by word char)
        if chars[i] == '*' && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let mut j = i + 1;
            let mut close = None;
            while j < n && chars[j] != '\n' {
                if chars[j] == '*' && j > i + 1 && (j + 1 >= n || !chars[j + 1].is_alphanumeric()) {
                    close = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(end_idx) = close {
                styles[i] = InputMdStyle::Delimiter;
                for s in &mut styles[i + 1..end_idx] {
                    *s = InputMdStyle::Italic;
                }
                styles[end_idx] = InputMdStyle::Delimiter;
                i = end_idx + 1;
                continue;
            }
        }

        i += 1;
    }

    styles
}

fn quantize_weight(w: u16) -> u16 {
    (((w + 50) / 100) * 100).clamp(300, 900)
}

impl GlyphAtlas {
    fn new(fonts: &FontSet) -> Self {
        let fb_slices: Vec<&[u8]> = fonts.fallbacks.iter().map(|f| f.data.as_slice()).collect();
        let ft = freetype_raster::FreeTypeRasterizer::new(
            fonts.sans_var.as_ref().map(|f| f.data.as_slice()),
            fonts.brand_var.as_ref().map(|f| f.data.as_slice()),
            fonts.mono_400.as_ref().map(|f| f.data.as_slice()),
            fonts.mono_500.as_ref().map(|f| f.data.as_slice()),
            fonts.mono_600.as_ref().map(|f| f.data.as_slice()),
            fonts.mono_700.as_ref().map(|f| f.data.as_slice()),
            &fb_slices,
        );
        Self {
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            cache: HashMap::new(),
            icon_cache: HashMap::new(),
            scale_cx: ScaleContext::new(),
            ft,
            dirty: false,
            needs_clear: false,
            pending_blits: Vec::new(),
        }
    }

    fn take_pending_blits(&mut self) -> (bool, Vec<PendingGlyphBlit>) {
        if !self.dirty && !self.needs_clear {
            return (false, Vec::new());
        }
        self.dirty = false;
        let clear = std::mem::take(&mut self.needs_clear);
        let blits = std::mem::take(&mut self.pending_blits);
        (clear, blits)
    }

    fn alloc_rect(&mut self, gw: u32, gh: u32) -> (u32, u32) {
        if self.cursor_x + gw + 1 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 1;
            self.shelf_h = 0;
        }
        if self.cursor_y + gh + 1 >= ATLAS_SIZE {
            self.pending_blits.clear();
            self.needs_clear = true;
            self.dirty = true;
            self.cache.clear();
            self.icon_cache.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.shelf_h = 0;
        }
        let ax = self.cursor_x;
        let ay = self.cursor_y;
        self.cursor_x += gw + 1;
        self.shelf_h = self.shelf_h.max(gh);
        (ax, ay)
    }

    fn get_or_rasterize_icon(&mut self, name: &str, px: u32) -> Option<CachedGlyph> {
        let size = px.clamp(8, 256);
        let key = icon_cache_key(name, size);
        if let Some(&entry) = self.icon_cache.get(&key) {
            return entry;
        }
        let Some((gw, gh, alpha)) = icons::rasterize_lucide(name, size) else {
            self.icon_cache.insert(key, None);
            return None;
        };
        let (ax, ay) = self.alloc_rect(gw, gh);
        if ax + gw <= ATLAS_SIZE && ay + gh <= ATLAS_SIZE && alpha.len() >= (gw * gh) as usize {
            self.pending_blits.push(PendingGlyphBlit {
                x: ax,
                y: ay,
                w: gw,
                h: gh,
                data: alpha,
            });
            self.dirty = true;
        }
        let inv = 1.0 / ATLAS_SIZE as f32;
        let cached = CachedGlyph {
            uv: [
                ax as f32 * inv,
                ay as f32 * inv,
                (ax + gw) as f32 * inv,
                (ay + gh) as f32 * inv,
            ],
            offset_x: 0.0,
            offset_y: 0.0,
            w: gw as f32,
            h: gh as f32,
        };
        self.icon_cache.insert(key, Some(cached));
        Some(cached)
    }

    fn get_or_rasterize(
        &mut self,
        font: FontRef<'_>,
        glyph: u16,
        family: FontFamily,
        weight: u16,
        fallback_idx: u8,
        font_size_px: f32,
        subpx_q: u8,
    ) -> Option<CachedGlyph> {
        let qweight = quantize_weight(weight);
        let size_tenths = (font_size_px * 10.0).round().max(10.0) as u32;
        let subpx_q = subpx_q & 3;
        let key = GlyphKey {
            glyph,
            family,
            weight: qweight,
            fallback_idx,
            size_tenths,
            subpx_q,
        };
        if let Some(&entry) = self.cache.get(&key) {
            return entry;
        }

        let size_px = size_tenths as f32 / 10.0;
        let (gw, gh, left, top, bitmap_data) = if let Some(ft) = self.ft.as_mut() {
            if let Some(rg) = ft.rasterize(glyph, family, qweight, fallback_idx, size_px, subpx_q) {
                (rg.width, rg.height, rg.left, rg.top, rg.data)
            } else {
                // Fallback to swash if FreeType returned empty (e.g. space)
                self.cache.insert(key, None);
                return None;
            }
        } else {
            let mut builder = self.scale_cx.builder(font).size(size_px).hint(true);
            if fallback_idx == 0 {
                if matches!(family, FontFamily::Brand) {
                    builder = builder.variations(&[
                        ("wght", qweight as f32),
                        ("opsz", size_px.clamp(14.0, 32.0)),
                    ]);
                } else if matches!(family, FontFamily::Sans) {
                    builder = builder.variations(&[("wght", qweight as f32), ("wdth", 100.0)]);
                }
            }
            let mut scaler = builder.build();
            let Some(image) = Render::new(&[Source::Outline])
                .format(Format::Alpha)
                .offset(swash::zeno::Vector::new(subpx_q as f32 * 0.25, 0.0))
                .render(&mut scaler, glyph)
            else {
                self.cache.insert(key, None);
                return None;
            };
            (
                image.placement.width,
                image.placement.height,
                image.placement.left,
                image.placement.top,
                image.data,
            )
        };

        if gw == 0 || gh == 0 {
            self.cache.insert(key, None);
            return None;
        }

        let (ax, ay) = self.alloc_rect(gw, gh);
        if ax + gw <= ATLAS_SIZE && ay + gh <= ATLAS_SIZE && bitmap_data.len() >= (gw * gh) as usize {
            self.pending_blits.push(PendingGlyphBlit {
                x: ax,
                y: ay,
                w: gw,
                h: gh,
                data: bitmap_data,
            });
            self.dirty = true;
        }

        let inv = 1.0 / ATLAS_SIZE as f32;
        let cached = CachedGlyph {
            uv: [
                ax as f32 * inv,
                ay as f32 * inv,
                (ax + gw) as f32 * inv,
                (ay + gh) as f32 * inv,
            ],
            offset_x: left as f32,
            offset_y: -(top as f32),
            w: gw as f32,
            h: gh as f32,
        };
        self.cache.insert(key, Some(cached));
        Some(cached)
    }
}

fn upload_glyph_atlas_blits(queue: &wgpu::Queue, tex: &wgpu::Texture, atlas: &mut GlyphAtlas) {
    let (needs_clear, blits) = atlas.take_pending_blits();
    if needs_clear {
        const STRIP_H: u32 = 256;
        let zeros = vec![0u8; (ATLAS_SIZE * STRIP_H) as usize];
        let mut y = 0;
        while y < ATLAS_SIZE {
            let h = STRIP_H.min(ATLAS_SIZE - y);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &zeros[..(ATLAS_SIZE * h) as usize],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ATLAS_SIZE),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            y += h;
        }
    }
    for b in blits {
        if b.w == 0 || b.h == 0 || (b.w * b.h) as usize > b.data.len() {
            continue;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x: b.x, y: b.y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &b.data[..(b.w * b.h) as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(b.w),
                rows_per_image: Some(b.h),
            },
            wgpu::Extent3d {
                width: b.w,
                height: b.h,
                depth_or_array_layers: 1,
            },
        );
    }
}

fn upload_image_atlas_blits(
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    images: &mut images::ImageAtlas,
) {
    let (needs_clear, blits) = images.take_pending_blits();
    if needs_clear {
        const STRIP_H: u32 = 64;
        let zeros = vec![0u8; (IMAGE_ATLAS_SIZE * STRIP_H * 4) as usize];
        let mut y = 0;
        while y < IMAGE_ATLAS_SIZE {
            let h = STRIP_H.min(IMAGE_ATLAS_SIZE - y);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &zeros[..(IMAGE_ATLAS_SIZE * h * 4) as usize],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(IMAGE_ATLAS_SIZE * 4),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: IMAGE_ATLAS_SIZE,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            y += h;
        }
    }
    for b in blits {
        if b.w == 0 || b.h == 0 || b.stride_w == 0 {
            continue;
        }
        let req_len = (((b.h - 1) * b.stride_w + b.w) * 4) as usize;
        if req_len > b.data.len() {
            continue;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x: b.x, y: b.y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &b.data[..req_len],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(b.stride_w * 4),
                rows_per_image: Some(b.h),
            },
            wgpu::Extent3d {
                width: b.w,
                height: b.h,
                depth_or_array_layers: 1,
            },
        );
    }
}

struct OwnedFont {
    data: Vec<u8>,
    offset: u32,
    key: CacheKey,
}

impl OwnedFont {
    fn from_bytes(data: Vec<u8>) -> Option<Self> {
        let f = FontRef::from_index(&data, 0)?;
        let offset = f.offset;
        let key = f.key;
        Some(Self { data, offset, key })
    }

    fn as_ref(&self) -> FontRef<'_> {
        FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct ShapeCacheKey {
    text: String,
    size_tenths: u32,
    weight: u16,
    family: u8,
    tracking_centi: i32,
}

struct ShapedRun {
    glyphs: Vec<(u8, u16, f32, f32, f32)>,
    width: f32,
    height: f32,
}

fn shape_cache_hash(
    text: &str,
    size_tenths: u32,
    weight: u16,
    family: u8,
    tracking_centi: i32,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    size_tenths.hash(&mut h);
    weight.hash(&mut h);
    family.hash(&mut h);
    tracking_centi.hash(&mut h);
    h.finish()
}

struct FontSet {
    sans_var: Option<OwnedFont>,
    brand_var: Option<OwnedFont>,
    mono_400: Option<OwnedFont>,
    mono_500: Option<OwnedFont>,
    mono_600: Option<OwnedFont>,
    mono_700: Option<OwnedFont>,
    fallbacks: Vec<OwnedFont>,
    shape_cx: RefCell<ShapeContext>,
    shape_cache: RefCell<HashMap<u64, Vec<(ShapeCacheKey, std::rc::Rc<ShapedRun>)>>>,
    truncate_cache: RefCell<HashMap<(u64, u32), (String, f32)>>,
}

impl FontSet {
    fn load_system() -> Self {
        let sans_var = OwnedFont::from_bytes(
            include_bytes!("../assets/fonts/NotoSans-Variable.ttf").to_vec(),
        );
        let brand_var = OwnedFont::from_bytes(
            include_bytes!("../assets/fonts/Inter-Variable.ttf").to_vec(),
        );
        let mono_400 = OwnedFont::from_bytes(
            include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf").to_vec(),
        );
        let mono_500 = OwnedFont::from_bytes(
            include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf").to_vec(),
        );
        let mono_600 = OwnedFont::from_bytes(
            include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf").to_vec(),
        );
        let mono_700 = OwnedFont::from_bytes(
            include_bytes!("../assets/fonts/IBMPlexMono-Bold.ttf").to_vec(),
        );
        let mut fallbacks = Vec::new();
        for p in [
            "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ] {
            if let Ok(bytes) = std::fs::read(p) {
                if let Some(f) = OwnedFont::from_bytes(bytes) {
                    fallbacks.push(f);
                }
            }
        }
        Self {
            sans_var,
            brand_var,
            mono_400,
            mono_500,
            mono_600,
            mono_700,
            fallbacks,
            shape_cx: RefCell::new(ShapeContext::new()),
            shape_cache: RefCell::new(HashMap::with_capacity(2048)),
            truncate_cache: RefCell::new(HashMap::with_capacity(256)),
        }
    }

    fn font_for(&self, family: FontFamily, weight: u16) -> Option<FontRef<'_>> {
        let q = quantize_weight(weight);
        match family {
            FontFamily::Mono => {
                let pick = match q {
                    0..=450 => self.mono_400.as_ref(),
                    451..=550 => self.mono_500.as_ref().or(self.mono_400.as_ref()),
                    551..=650 => self.mono_600.as_ref().or(self.mono_700.as_ref()),
                    _ => self.mono_700.as_ref().or(self.mono_600.as_ref()),
                };
                pick.or(self.sans_var.as_ref()).map(OwnedFont::as_ref)
            }
            FontFamily::Brand => self
                .brand_var
                .as_ref()
                .or(self.sans_var.as_ref())
                .map(OwnedFont::as_ref),
            FontFamily::Sans => self.sans_var.as_ref().map(OwnedFont::as_ref),
        }
    }

    fn resolve_font_for_char<'a>(
        &'a self,
        primary: FontRef<'a>,
        ch: char,
    ) -> (FontRef<'a>, u16, u8) {
        let gid = primary.charmap().map(ch);
        if gid != 0 {
            return (primary, gid, 0);
        }
        for (idx, fb) in self.fallbacks.iter().enumerate() {
            let fref = fb.as_ref();
            let fgid = fref.charmap().map(ch);
            if fgid != 0 {
                return (fref, fgid, (idx + 1) as u8);
            }
        }
        (primary, 0, 0)
    }

    fn shape_runs(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        family: FontFamily,
        tracking: f32,
    ) -> std::rc::Rc<ShapedRun> {
        let qweight = quantize_weight(font_weight);
        let size_tenths = (font_size * 10.0).round().max(10.0) as u32;
        let fam_u8 = match family {
            FontFamily::Sans => 0,
            FontFamily::Brand => 1,
            FontFamily::Mono => 2,
        };
        let tracking_centi = (tracking * 100.0).round() as i32;
        let h = shape_cache_hash(text, size_tenths, qweight, fam_u8, tracking_centi);
        if let Some(bucket) = self.shape_cache.borrow().get(&h) {
            for (k, v) in bucket {
                if k.size_tenths == size_tenths
                    && k.weight == qweight
                    && k.family == fam_u8
                    && k.tracking_centi == tracking_centi
                    && k.text == text
                {
                    return v.clone();
                }
            }
        }
        let key = ShapeCacheKey {
            text: text.to_string(),
            size_tenths,
            weight: qweight,
            family: fam_u8,
            tracking_centi,
        };

        let Some(primary) = self.font_for(family, font_weight) else {
            return std::rc::Rc::new(ShapedRun {
                glyphs: Vec::new(),
                width: text.chars().count() as f32 * font_size * 0.58,
                height: font_size * 1.3,
            });
        };
        let primary_metrics = primary.metrics(&[]).scale(font_size);
        let ascent = primary_metrics.ascent;
        let line_h = (primary_metrics.ascent + primary_metrics.descent).ceil().max(font_size);

        let mut glyphs_out: Vec<(u8, u16, f32, f32, f32)> = Vec::new();
        let mut pen_x = 0.0f32;
        let mut cx = self.shape_cx.borrow_mut();

        // Partition into contiguous runs by font index (almost always 1 run = fast OpenType shaping!)
        let mut run_buf = String::with_capacity(text.len());
        let mut run_fidx: Option<u8> = None;

        let flush_run = |cx: &mut ShapeContext,
                         fidx: u8,
                         buf: &str,
                         pen_x: &mut f32,
                         out: &mut Vec<(u8, u16, f32, f32, f32)>| {
            if buf.is_empty() {
                return;
            }
            let fref = if fidx == 0 {
                primary
            } else {
                self.fallbacks[(fidx - 1) as usize].as_ref()
            };
            let mut sb = cx.builder(fref).size(font_size);
            if fidx == 0 {
                if matches!(family, FontFamily::Brand) {
                    sb = sb.variations(&[
                        ("wght", qweight as f32),
                        ("opsz", font_size.clamp(14.0, 32.0)),
                    ]);
                } else if matches!(family, FontFamily::Sans) {
                    sb = sb.variations(&[("wght", qweight as f32), ("wdth", 100.0)]);
                }
            }
            let mut shaper = sb.build();
            shaper.add_str(buf);
            shaper.shape_with(|cluster| {
                for g in cluster.glyphs {
                    out.push((fidx, g.id, *pen_x + g.x, g.y, g.advance));
                    *pen_x += g.advance + tracking;
                }
            });
        };

        for ch in text.chars() {
            if ch == '\u{00AD}' {
                continue;
            }
            let (_, _, fidx) = self.resolve_font_for_char(primary, ch);
            if run_fidx != Some(fidx) {
                if let Some(prev_fidx) = run_fidx {
                    flush_run(&mut cx, prev_fidx, &run_buf, &mut pen_x, &mut glyphs_out);
                    run_buf.clear();
                }
                run_fidx = Some(fidx);
            }
            run_buf.push(ch);
        }
        if let Some(prev_fidx) = run_fidx {
            flush_run(&mut cx, prev_fidx, &run_buf, &mut pen_x, &mut glyphs_out);
        }
        if !glyphs_out.is_empty() {
            pen_x -= tracking;
        }
        let result = std::rc::Rc::new(ShapedRun {
            glyphs: glyphs_out,
            width: pen_x.max(0.0),
            height: ascent.max(0.0) + (line_h - ascent.max(0.0)).max(0.0),
        });
        let mut cache = self.shape_cache.borrow_mut();
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.entry(h).or_default().push((key, result.clone()));
        result
    }
}

impl TextMeasurer for FontSet {
    fn measure(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        family: FontFamily,
        tracking: f32,
    ) -> (f32, f32) {
        let run = self.shape_runs(text, font_size, font_weight, family, tracking);
        (run.width, run.height)
    }
}

fn block_on<F: Future>(fut: F) -> F::Output {
    let mut fut = pin!(fut);
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

struct GpuState {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    is_srgb: bool,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    uniform_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    instance_cap: usize,
    atlas_tex: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    atlas_samp: wgpu::Sampler,
    image_tex: wgpu::Texture,
    image_view: wgpu::TextureView,
    image_samp: wgpu::Sampler,
    video_y_tex: wgpu::Texture,
    video_u_tex: wgpu::Texture,
    video_v_tex: wgpu::Texture,
    video_dim: (u32, u32),
    video_uploaded_ver: u64,
    bind_group: wgpu::BindGroup,
}

fn create_video_plane_tex(device: &wgpu::Device, label: &str, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(2),
            height: h.max(2),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

#[allow(clippy::too_many_arguments)]
fn build_main_bind_group(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    atlas_view: &wgpu::TextureView,
    atlas_samp: &wgpu::Sampler,
    image_view: &wgpu::TextureView,
    image_samp: &wgpu::Sampler,
    video_y_tex: &wgpu::Texture,
    video_u_tex: &wgpu::Texture,
    video_v_tex: &wgpu::Texture,
) -> wgpu::BindGroup {
    let vy_view = video_y_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let vu_view = video_u_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let vv_view = video_v_tex.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("forma_bg"),
        layout: bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(atlas_samp),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(image_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(image_samp),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&vy_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&vu_view),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&vv_view),
            },
        ],
    })
}

impl GpuState {
    fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        // On Windows, prefer native DirectX 12 exclusively so we don't load both Vulkan (`amdvlk64.dll` /
        // `nvoglv64.dll`) AND D3D12 into process memory (~100-150 MB extra RAM) or pay Vulkan-over-DXGI
        // swapchain interop overhead alongside fullscreen/borderless games.
        #[cfg(target_os = "windows")]
        let (instance, surface, adapter) = {
            let dx12_inst = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::DX12,
                ..Default::default()
            });
            let dx12_surf = dx12_inst.create_surface(window.clone());
            let dx12_adp = dx12_surf.as_ref().ok().and_then(|s| {
                block_on(dx12_inst.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(s),
                    force_fallback_adapter: false,
                }))
                .ok()
            });
            if let (Ok(s), Some(a)) = (dx12_surf, dx12_adp) {
                (dx12_inst, s, a)
            } else {
                let inst = wgpu::Instance::default();
                let surf = inst.create_surface(window).expect("create wgpu surface");
                let adp = block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(&surf),
                    force_fallback_adapter: false,
                }))
                .expect("find compatible GPU adapter");
                (inst, surf, adp)
            }
        };
        #[cfg(not(target_os = "windows"))]
        let (instance, surface, adapter) = {
            let instance = wgpu::Instance::default();
            let surface = instance
                .create_surface(window)
                .expect("create wgpu surface");
            let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            }))
            .expect("find compatible GPU adapter");
            (instance, surface, adapter)
        };

        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("request wgpu device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let is_srgb = format.is_srgb();

        // On Windows, always use DWM-paced Fifo (`DXGI_SWAP_EFFECT_FLIP_DISCARD`) instead of Mailbox
        // so high-polling gaming mice and UI updates never flood the GPU queue alongside games.
        #[cfg(target_os = "windows")]
        let present_mode = wgpu::PresentMode::Fifo;
        #[cfg(not(target_os = "windows"))]
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            // On Windows DX12 Fifo, frame latency 1 locks every scroll/animation frame 1:1 with
            // DWM VSync (zero 2-frame burst-then-stall jitter on 144/165Hz displays).
            #[cfg(target_os = "windows")]
            desired_maximum_frame_latency: 1,
            #[cfg(not(target_os = "windows"))]
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forma_uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let instance_cap = 4096;
        let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forma_instances"),
            size: (instance_cap * std::mem::size_of::<QuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("forma_glyph_atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let image_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("forma_image_atlas"),
            size: wgpu::Extent3d {
                width: IMAGE_ATLAS_SIZE,
                height: IMAGE_ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: if is_srgb {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let image_view = image_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let image_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("forma_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let video_y_tex = create_video_plane_tex(&device, "forma_video_y", 2, 2);
        let video_u_tex = create_video_plane_tex(&device, "forma_video_u", 2, 2);
        let video_v_tex = create_video_plane_tex(&device, "forma_video_v", 2, 2);
        let bind_group = build_main_bind_group(
            &device,
            &bgl,
            &uniform_buf,
            &atlas_view,
            &atlas_samp,
            &image_view,
            &image_samp,
            &video_y_tex,
            &video_u_tex,
            &video_v_tex,
        );

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("forma_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forma_pl"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<QuadInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 16, shader_location: 1, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 32, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 48, shader_location: 3, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 64, shader_location: 4, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 80, shader_location: 5, format: wgpu::VertexFormat::Float32x4 },
                wgpu::VertexAttribute { offset: 96, shader_location: 6, format: wgpu::VertexFormat::Float32x4 },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forma_pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[instance_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            instance,
            surface,
            device,
            queue,
            config,
            is_srgb,
            pipeline,
            bgl,
            uniform_buf,
            instance_buf,
            instance_cap,
            atlas_tex,
            atlas_view,
            atlas_samp,
            image_tex,
            image_view,
            image_samp,
            video_y_tex,
            video_u_tex,
            video_v_tex,
            video_dim: (2, 2),
            video_uploaded_ver: 0,
            bind_group,
        }
    }

    fn ensure_video_textures(&mut self, w: u32, h: u32) {
        let w = w.max(2);
        let h = h.max(2);
        if self.video_dim == (w, h) {
            return;
        }
        let cw = w.div_ceil(2).max(2);
        let ch = h.div_ceil(2).max(2);
        self.video_y_tex = create_video_plane_tex(&self.device, "forma_video_y", w, h);
        self.video_u_tex = create_video_plane_tex(&self.device, "forma_video_u", cw, ch);
        self.video_v_tex = create_video_plane_tex(&self.device, "forma_video_v", cw, ch);
        self.bind_group = build_main_bind_group(
            &self.device,
            &self.bgl,
            &self.uniform_buf,
            &self.atlas_view,
            &self.atlas_samp,
            &self.image_view,
            &self.image_samp,
            &self.video_y_tex,
            &self.video_u_tex,
            &self.video_v_tex,
        );
        self.video_dim = (w, h);
        self.video_uploaded_ver = 0;
    }

    fn upload_yuv_frame(&mut self, frame: &forma_core::YuvFrame) {
        if frame.version == self.video_uploaded_ver && self.video_dim == (frame.w, frame.h) {
            return;
        }
        self.ensure_video_textures(frame.w, frame.h);
        let cw = frame.w.div_ceil(2);
        let ch = frame.h.div_ceil(2);
        let y_req = ((frame.h - 1) * frame.y_stride + frame.w) as usize;
        let u_req = ((ch - 1) * frame.u_stride + cw) as usize;
        let v_req = ((ch - 1) * frame.v_stride + cw) as usize;
        if y_req <= frame.y.len() && u_req <= frame.u.len() && v_req <= frame.v.len() {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.video_y_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &frame.y[..y_req],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.y_stride),
                    rows_per_image: Some(frame.h),
                },
                wgpu::Extent3d {
                    width: frame.w,
                    height: frame.h,
                    depth_or_array_layers: 1,
                },
            );
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.video_u_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &frame.u[..u_req],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.u_stride),
                    rows_per_image: Some(ch),
                },
                wgpu::Extent3d {
                    width: cw,
                    height: ch,
                    depth_or_array_layers: 1,
                },
            );
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.video_v_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &frame.v[..v_req],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.v_stride),
                    rows_per_image: Some(ch),
                },
                wgpu::Extent3d {
                    width: cw,
                    height: ch,
                    depth_or_array_layers: 1,
                },
            );
            self.video_uploaded_ver = frame.version;
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        if self.config.width == width && self.config.height == height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    fn ensure_instance_cap(&mut self, needed: usize) {
        if needed <= self.instance_cap {
            return;
        }
        self.instance_cap = needed.next_power_of_two();
        self.instance_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forma_instances"),
            size: (self.instance_cap * std::mem::size_of::<QuadInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    }
}

struct TouchTrack {
    id: u64,
    start: (f32, f32),
    last: (f32, f32),
    last_t: Instant,
    vel_y: f32,
    scrolling: bool,
    on_canvas: bool,
    swiped: bool,
}

struct PipWindowState {
    // IMPORTANT: `surface` MUST be declared before `window` so `wgpu::Surface` drops before `Window`.
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    uniform_buf: wgpu::Buffer,
    instance_buf: wgpu::Buffer,
    instance_cap: usize,
    bind_group: wgpu::BindGroup,
    bound_video_dim: (u32, u32),
    canvas_key: String,
    cursor_phys: (f32, f32),
    cursor_inside: bool,
    vol_dragging: bool,
    seek_dragging: bool,
    show_stats: bool,
    last_interact: Instant,
    last_video_click: Option<Instant>,
    bar_rect: Option<[f32; 4]>,
    hit_boxes: Vec<([f32; 4], forma_core::PipControlAction)>,
    vol_track_rect: Option<[f32; 4]>,
    seek_track_rect: Option<[f32; 4]>,
    redraw_pending: bool,
    window: Arc<Window>,
}

impl PipWindowState {
    fn request_redraw_coalesced(&mut self) {
        if !self.redraw_pending {
            self.redraw_pending = true;
            self.window.request_redraw();
        }
    }
}

fn load_winit_window_icon() -> Option<winit::window::Icon> {
    let (rgba, w, h) = forma_core::window_icon_rgba()?;
    winit::window::Icon::from_rgba(rgba, w, h).ok()
}

struct App {
    title: String,
    width: f64,
    height: f64,
    mount_fn: Option<Box<dyn FnOnce()>>,
    // IMPORTANT: `pip` and `gpu` MUST be declared before `window` so surfaces drop BEFORE windows/device!
    pip: Option<PipWindowState>,
    gpu: Option<GpuState>,
    window: Option<Arc<Window>>,
    fonts: FontSet,
    atlas: GlyphAtlas,
    images: ImageAtlas,
    instances: Vec<QuadInstance>,
    anims: HashMap<NodeId, AnimState>,
    start_time: Instant,
    last_frame: Instant,
    cursor_logical: (f32, f32),
    last_cursor: CursorIcon,
    modifiers: ModifiersState,
    scroll_pending_dy: f32,
    scroll_pos: (f32, f32),
    last_pixel_scroll: Option<Instant>,
    frame_interval: std::time::Duration,
    was_animating: bool,
    needs_next_frame: bool,
    next_anim_tick: Instant,
    redraw_pending: bool,
    ui_instances_valid: bool,
    last_viewport: (u32, u32),
    cached_size: (u32, u32),
    last_hover_tick: Instant,
    last_cursor_blink: Instant,
    active_touch: Option<TouchTrack>,
    titlebar_press_origin: Option<(f32, f32)>,
    last_titlebar_click: Option<Instant>,
    perf_win: Instant,
    perf_presents: u32,
    perf_fast: u32,
    perf_full: u32,
    perf_cpu_us: u64,
}

#[cfg(not(target_os = "macos"))]
fn resize_direction_at(lx: f32, ly: f32, lw: f32, lh: f32) -> Option<ResizeDirection> {
    const M: f32 = 6.0;
    let left = lx < M;
    let right = lx > lw - M;
    let top = ly < M;
    let bottom = ly > lh - M;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    }
}

#[cfg(not(target_os = "macos"))]
fn cursor_for_resize(dir: ResizeDirection) -> WinitCursor {
    match dir {
        ResizeDirection::East | ResizeDirection::West => WinitCursor::EwResize,
        ResizeDirection::North | ResizeDirection::South => WinitCursor::NsResize,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => WinitCursor::NwseResize,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => WinitCursor::NeswResize,
    }
}

#[cfg(target_os = "macos")]
fn activate_macos_app() {
    use std::ffi::{c_char, c_void};
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    unsafe {
        let cls = objc_getClass(c"NSApplication".as_ptr());
        if cls.is_null() {
            return;
        }
        let shared_sel = sel_registerName(c"sharedApplication".as_ptr());
        let get_app: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let app = get_app(cls, shared_sel);
        if app.is_null() {
            return;
        }
        let act_sel = sel_registerName(c"activateIgnoringOtherApps:".as_ptr());
        let activate: extern "C" fn(*mut c_void, *mut c_void, i8) =
            std::mem::transmute(objc_msgSend as *const ());
        activate(app, act_sel, 1);
    }
}

fn should_persist_window_state() -> bool {
    std::env::var_os("FORMA_PARITY_PORT").is_none()
        && std::env::var_os("FORMA_SCREENSHOT").is_none()
        && std::env::var_os("TAWKS_SMOKE").is_none()
}

fn window_state_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        std::path::PathBuf::from(home)
            .join(".config")
            .join("tawks")
            .join("forma-window-state.txt"),
    )
}

fn load_saved_window_state() -> Option<(Option<(i32, i32)>, (f64, f64))> {
    if !should_persist_window_state() {
        return None;
    }
    let text = std::fs::read_to_string(window_state_path()?).ok()?;
    let parts: Vec<&str> = text.trim().split(',').collect();
    if parts.len() < 4 {
        return None;
    }
    let w = parts[2].parse::<f64>().ok()?.clamp(640.0, 3840.0);
    let h = parts[3].parse::<f64>().ok()?.clamp(480.0, 2400.0);
    let pos = match (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
        (Ok(x), Ok(y)) if (-4000..=8000).contains(&x) && (-2000..=5000).contains(&y) => {
            Some((x, y))
        }
        _ => None,
    };
    Some((pos, (w, h)))
}

fn save_window_state(window: &Window) {
    if !should_persist_window_state() || window.is_minimized().unwrap_or(false) {
        return;
    }
    let Some(path) = window_state_path() else {
        return;
    };
    let scale = window.scale_factor().max(1.0);
    let sz = window.inner_size();
    let w = (sz.width as f64 / scale).round();
    let h = (sz.height as f64 / scale).round();
    if !(640.0..=3840.0).contains(&w) || !(480.0..=2400.0).contains(&h) {
        return;
    }
    let (x, y) = window
        .outer_position()
        .map(|p| ((p.x as f64 / scale).round() as i32, (p.y as f64 / scale).round() as i32))
        .unwrap_or((120, 80));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, format!("{x},{y},{w},{h}\n"));
}

impl App {
    fn drain_window_commands(&mut self, event_loop: &ActiveEventLoop) {
        let cmds = forma_core::take_window_commands();
        for cmd in cmds {
            match cmd {
                forma_core::WindowCommand::Minimize => {
                    if let Some(w) = self.window.as_ref() {
                        w.set_minimized(true);
                    }
                }
                forma_core::WindowCommand::ToggleMaximize => {
                    if let Some(w) = self.window.as_ref() {
                        w.set_maximized(!w.is_maximized());
                    }
                }
                forma_core::WindowCommand::SetFullscreen(on) => {
                    if let Some(w) = self.window.as_ref() {
                        w.set_fullscreen(if on {
                            Some(winit::window::Fullscreen::Borderless(None))
                        } else {
                            None
                        });
                        self.ui_instances_valid = false;
                        self.request_redraw_coalesced(true);
                    }
                }
                forma_core::WindowCommand::SetPipWindow(open) => {
                    if open {
                        self.open_pip_window(event_loop);
                    } else {
                        self.pip = None;
                        forma_core::set_pip_window_open_state(false);
                        with_ui(|ui| ui.dirty = true);
                        self.request_redraw_coalesced(true);
                    }
                }
                forma_core::WindowCommand::StartDrag => {
                    if let Some(w) = self.window.as_ref() {
                        let _ = w.drag_window();
                    }
                }
                forma_core::WindowCommand::ShowAndFocus => {
                    if let Some(w) = self.window.as_ref() {
                        w.set_minimized(false);
                        w.set_visible(true);
                        w.focus_window();
                        #[cfg(target_os = "macos")]
                        activate_macos_app();
                        self.ui_instances_valid = false;
                        self.request_redraw_coalesced(true);
                    }
                }
                forma_core::WindowCommand::Hide => {
                    if let Some(w) = self.window.as_ref() {
                        save_window_state(w);
                        w.set_visible(false);
                    }
                }
                forma_core::WindowCommand::RequestAttention => {
                    if let Some(w) = self.window.as_ref() {
                        w.request_user_attention(Some(
                            winit::window::UserAttentionType::Informational,
                        ));
                    }
                }
                forma_core::WindowCommand::Close => {
                    if forma_core::close_to_tray_enabled() {
                        if let Some(w) = self.window.as_ref() {
                            save_window_state(w);
                            w.set_visible(false);
                        }
                    } else {
                        if let Some(w) = self.window.as_ref() {
                            save_window_state(w);
                        }
                        self.pip = None;
                        self.gpu = None;
                        self.window = None;
                        event_loop.exit();
                        return;
                    }
                }
                forma_core::WindowCommand::ForceQuit => {
                    if let Some(w) = self.window.as_ref() {
                        save_window_state(w);
                    }
                    self.pip = None;
                    self.gpu = None;
                    self.window = None;
                    event_loop.exit();
                    return;
                }
            }
        }
    }

    fn open_pip_window(&mut self, event_loop: &ActiveEventLoop) {
        let (canvas_key, title) = forma_core::pip_window_config();
        if let Some(pip) = self.pip.as_mut() {
            pip.canvas_key = canvas_key;
            pip.window.set_title(&title);
            pip.window.set_visible(true);
            pip.window.focus_window();
            pip.window.request_redraw();
            forma_core::set_pip_window_open_state(true);
            return;
        }
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        let mut attrs = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(640.0, 360.0))
            .with_min_inner_size(LogicalSize::new(320.0, 180.0))
            .with_window_level(winit::window::WindowLevel::AlwaysOnTop)
            .with_decorations(true);
        if let Some(icon) = load_winit_window_icon() {
            attrs = attrs.with_window_icon(Some(icon));
        }
        let Ok(raw_win) = event_loop.create_window(attrs) else {
            forma_core::set_pip_window_open_state(false);
            return;
        };
        let pip_win = Arc::new(raw_win);
        let Ok(surface) = gpu.instance.create_surface(pip_win.clone()) else {
            forma_core::set_pip_window_open_state(false);
            return;
        };
        let sz = pip_win.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: gpu.config.format,
            width: sz.width.max(1),
            height: sz.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: gpu.config.alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&gpu.device, &config);
        let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forma_pip_uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instance_cap = 256usize;
        let instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forma_pip_instance"),
            size: (std::mem::size_of::<QuadInstance>() * instance_cap) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = build_main_bind_group(
            &gpu.device,
            &gpu.bgl,
            &uniform_buf,
            &gpu.atlas_view,
            &gpu.atlas_samp,
            &gpu.image_view,
            &gpu.image_samp,
            &gpu.video_y_tex,
            &gpu.video_u_tex,
            &gpu.video_v_tex,
        );
        pip_win.request_redraw();
        self.pip = Some(PipWindowState {
            surface,
            config,
            uniform_buf,
            instance_buf,
            instance_cap,
            bind_group,
            bound_video_dim: gpu.video_dim,
            canvas_key,
            cursor_phys: (-1.0, -1.0),
            cursor_inside: false,
            vol_dragging: false,
            seek_dragging: false,
            show_stats: false,
            last_interact: Instant::now(),
            last_video_click: None,
            bar_rect: None,
            hit_boxes: Vec::new(),
            vol_track_rect: None,
            seek_track_rect: None,
            redraw_pending: true,
            window: pip_win,
        });
        forma_core::set_pip_window_open_state(true);
        with_ui(|ui| ui.dirty = true);
        self.request_redraw_coalesced(true);
    }

    fn set_pip_fullscreen(&mut self, fullscreen: bool) {
        if let Some(pip) = self.pip.as_mut() {
            if fullscreen {
                pip.window
                    .set_window_level(winit::window::WindowLevel::Normal);
                pip.window
                    .set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            } else {
                pip.window.set_fullscreen(None);
                pip.window
                    .set_window_level(winit::window::WindowLevel::AlwaysOnTop);
            }
            pip.last_interact = Instant::now();
            pip.window.request_redraw();
        }
    }

    fn redraw_pip(&mut self) {
        let (Some(pip), Some(gpu)) = (self.pip.as_mut(), self.gpu.as_mut()) else {
            return;
        };
        pip.redraw_pending = false;
        let sz = pip.window.inner_size();
        if sz.width == 0 || sz.height == 0 {
            return;
        }
        if pip.config.width != sz.width || pip.config.height != sz.height {
            pip.config.width = sz.width;
            pip.config.height = sz.height;
            pip.surface.configure(&gpu.device, &pip.config);
        }

        forma_core::mark_canvas_visible(&pip.canvas_key);
        let scale = pip.window.scale_factor() as f32;
        let sw = sz.width as f32;
        let sh = sz.height as f32;
        let full_clip = [0.0, 0.0, sw, sh];
        let is_srgb = gpu.is_srgb;
        let mut quads: Vec<QuadInstance> = Vec::with_capacity(96);

        if let Some(yuv) = forma_core::read_canvas_yuv(&pip.canvas_key) {
            let cw = yuv.w;
            let ch = yuv.h;
            gpu.upload_yuv_frame(&yuv);
            if pip.bound_video_dim != gpu.video_dim {
                pip.bind_group = build_main_bind_group(
                    &gpu.device,
                    &gpu.bgl,
                    &pip.uniform_buf,
                    &gpu.atlas_view,
                    &gpu.atlas_samp,
                    &gpu.image_view,
                    &gpu.image_samp,
                    &gpu.video_y_tex,
                    &gpu.video_u_tex,
                    &gpu.video_v_tex,
                );
                pip.bound_video_dim = gpu.video_dim;
            }
            let (qx, qy, qw, qh) = if cw > 0 && ch > 0 {
                let tex_aspect = forma_core::read_canvas_display_aspect(&pip.canvas_key)
                    .filter(|&a| a.is_finite() && a > 0.1)
                    .unwrap_or_else(|| cw as f32 / ch as f32);
                let box_aspect = sw / sh;
                if box_aspect > tex_aspect {
                    let w_fit = sh * tex_aspect;
                    ((sw - w_fit) * 0.5, 0.0, w_fit, sh)
                } else {
                    let h_fit = sw / tex_aspect;
                    (0.0, (sh - h_fit) * 0.5, sw, h_fit)
                }
            } else {
                (0.0, 0.0, sw, sh)
            };
            quads.push(QuadInstance {
                rect: [qx, qy, qw, qh],
                uv: [0.0, 0.0, 1.0, 1.0],
                bg: [1.0, 1.0, 1.0, 1.0],
                border_color: [0.0; 4],
                params: [0.0, 4.0, if is_srgb { 1.0 } else { 0.0 }, 0.0],
                clip: full_clip,
                radii: [0.0; 4],
            });
        } else if let Some((ver, cw, ch, rgba)) = forma_core::read_canvas_rgba_arc(&pip.canvas_key) {
            if let Some(ci) = self.images.update_canvas(&pip.canvas_key, ver, cw, ch, rgba) {
                for up in self.images.take_direct_uploads() {
                    if up.w == 0 || up.h == 0 || up.stride_w == 0 {
                        continue;
                    }
                    let bpr = up.stride_w * 4;
                    let req_len = (((up.h - 1) * up.stride_w + up.w) * 4) as usize;
                    if req_len <= up.data.len() {
                        gpu.queue.write_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: &gpu.image_tex,
                                mip_level: 0,
                                origin: wgpu::Origin3d { x: up.x, y: up.y, z: 0 },
                                aspect: wgpu::TextureAspect::All,
                            },
                            &up.data[..req_len],
                            wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(bpr),
                                rows_per_image: Some(up.h),
                            },
                            wgpu::Extent3d {
                                width: up.w,
                                height: up.h,
                                depth_or_array_layers: 1,
                            },
                        );
                    }
                    forma_core::recycle_canvas_buffer(up.data);
                }
                let (qx, qy, qw, qh) = if cw > 0 && ch > 0 {
                    let tex_aspect = forma_core::read_canvas_display_aspect(&pip.canvas_key)
                        .filter(|&a| a.is_finite() && a > 0.1)
                        .unwrap_or_else(|| cw as f32 / ch as f32);
                    let box_aspect = sw / sh;
                    if box_aspect > tex_aspect {
                        let w_fit = sh * tex_aspect;
                        ((sw - w_fit) * 0.5, 0.0, w_fit, sh)
                    } else {
                        let h_fit = sw / tex_aspect;
                        (0.0, (sh - h_fit) * 0.5, sw, h_fit)
                    }
                } else {
                    (0.0, 0.0, sw, sh)
                };
                quads.push(QuadInstance {
                    rect: [qx, qy, qw, qh],
                    uv: ci.uv,
                    bg: [1.0, 1.0, 1.0, 1.0],
                    border_color: [0.0; 4],
                    params: [0.0, 2.0, 0.0, 0.0],
                    clip: full_clip,
                    radii: [0.0; 4],
                });
            }
        }

        // ── Native GPU Media Control Bar Overlay inside Popout/PiP Window (1:1 TvBar / LobbyPane / Inline Video parity) ──
        let ctrl = forma_core::pip_controls_state();
        let is_fullscreen = pip.window.fullscreen().is_some();
        let show_controls = pip.cursor_inside
            || pip.vol_dragging
            || pip.seek_dragging
            || !ctrl.is_playing
            || pip.last_interact.elapsed() < std::time::Duration::from_secs(3);
        pip.hit_boxes.clear();
        pip.vol_track_rect = None;
        pip.seek_track_rect = None;
        pip.bar_rect = None;

        let fonts = &self.fonts;
        let atlas = &mut self.atlas;
        let push_icon = |quads: &mut Vec<QuadInstance>,
                         atlas: &mut GlyphAtlas,
                         name: &str,
                         cx: f32,
                         cy: f32,
                         logical_px: f32,
                         color: [f32; 4],
                         clip: [f32; 4]| {
            let icon_px = (logical_px * scale).round().max(8.0) as u32;
            if let Some(cg) = atlas.get_or_rasterize_icon(name, icon_px) {
                let ix = (cx - cg.w * 0.5).round();
                let iy = (cy - cg.h * 0.5).round();
                quads.push(QuadInstance {
                    rect: [ix, iy, cg.w, cg.h],
                    uv: cg.uv,
                    bg: color,
                    border_color: [0.0; 4],
                    params: [0.0, 1.0, 0.0, 0.0],
                    clip,
                    radii: [0.0; 4],
                });
            }
        };
        let push_text_aligned = |quads: &mut Vec<QuadInstance>,
                                 atlas: &mut GlyphAtlas,
                                 text: &str,
                                 anchor_x: f32,
                                 cy: f32,
                                 align: u8, // 0 = left, 1 = center, 2 = right
                                 font_size: f32,
                                 weight: u16,
                                 color: [f32; 4],
                                 clip: [f32; 4]|
         -> f32 {
            let run = fonts.shape_runs(text, font_size, weight, FontFamily::Sans, 0.0);
            let run_w = run.width * scale;
            let run_h = run.height * scale;
            let base_x = match align {
                1 => anchor_x - run_w * 0.5,
                2 => anchor_x - run_w,
                _ => anchor_x,
            };
            let base_y = cy - run_h * 0.5;
            let Some(primary) = fonts.font_for(FontFamily::Sans, weight) else {
                return run_w;
            };
            let asc = primary.metrics(&[]).scale(font_size).ascent;
            let baseline_y = base_y + asc * scale;
            let font_size_px = (font_size * scale).max(1.0);
            let qw = quantize_weight(weight);
            for &(fidx, gid, gx, gy, _adv) in &run.glyphs {
                let fref = if fidx == 0 {
                    primary
                } else if let Some(fb) = fonts.fallbacks.get((fidx - 1) as usize) {
                    fb.as_ref()
                } else {
                    primary
                };
                let raw_x = base_x + gx * scale;
                let mut floor_x = raw_x.floor();
                let q = ((raw_x - floor_x) * 4.0).round() as u8;
                let subpx_q = if q >= 4 {
                    floor_x += 1.0;
                    0
                } else {
                    q
                };
                if let Some(cg) = atlas.get_or_rasterize(
                    fref,
                    gid,
                    FontFamily::Sans,
                    qw,
                    fidx,
                    font_size_px,
                    subpx_q,
                ) {
                    if cg.w > 0.0 && cg.h > 0.0 {
                        quads.push(QuadInstance {
                            rect: [
                                floor_x + cg.offset_x,
                                (baseline_y - gy * scale + cg.offset_y).round(),
                                cg.w,
                                cg.h,
                            ],
                            uv: cg.uv,
                            bg: color,
                            border_color: [0.0; 4],
                            params: [0.0, 1.0, 1.0, 0.0],
                            clip,
                            radii: [0.0; 4],
                        });
                    }
                }
            }
            run_w
        };

        // Optional Video Stats Overlay Card (matches LobbyPane.forma `.stats_overlay_card`)
        if pip.show_stats && !ctrl.stats_rows.is_empty() {
            let card_x = 12.0 * scale;
            let card_y = 12.0 * scale;
            let card_w = (232.0 * scale).min((sw - 24.0 * scale).max(160.0 * scale));
            let row_h = 19.0 * scale;
            let pad_v = 10.0 * scale;
            let pad_h = 12.0 * scale;
            let card_h = pad_v * 2.0 + ctrl.stats_rows.len() as f32 * row_h;
            let card_clip = [card_x, card_y, card_x + card_w, card_y + card_h];
            quads.push(QuadInstance {
                rect: [card_x, card_y, card_w, card_h],
                uv: [0.0; 4],
                bg: color_to_f32(Color::rgba(10, 10, 14, 224), is_srgb),
                border_color: color_to_f32(Color::rgba(255, 255, 255, 28), is_srgb),
                params: [1.0 * scale, 0.0, 0.0, 0.0],
                clip: full_clip,
                radii: [8.0 * scale; 4],
            });
            for (i, (k, v)) in ctrl.stats_rows.iter().enumerate() {
                let ry = card_y + pad_v + (i as f32 + 0.5) * row_h;
                push_text_aligned(
                    &mut quads,
                    atlas,
                    k,
                    card_x + pad_h,
                    ry,
                    0,
                    11.0,
                    500,
                    color_to_f32(Color::rgb(161, 161, 170), is_srgb),
                    card_clip,
                );
                push_text_aligned(
                    &mut quads,
                    atlas,
                    v,
                    card_x + card_w - pad_h,
                    ry,
                    2,
                    11.0,
                    600,
                    color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                    card_clip,
                );
            }
        }

        if !ctrl.is_playing {
            // Subtle dim scrim + crisp play icon badge when paused
            quads.push(QuadInstance {
                rect: [0.0, 0.0, sw, sh],
                uv: [0.0; 4],
                bg: color_to_f32(Color::rgba(0, 0, 0, 105), is_srgb),
                border_color: [0.0; 4],
                params: [0.0, 0.0, 0.0, 0.0],
                clip: full_clip,
                radii: [0.0; 4],
            });
            let badge_sz = 48.0 * scale;
            let bx = (sw - badge_sz) * 0.5;
            let by = (sh - badge_sz) * 0.5 - 12.0 * scale;
            quads.push(QuadInstance {
                rect: [bx, by, badge_sz, badge_sz],
                uv: [0.0; 4],
                bg: color_to_f32(Color::rgba(12, 12, 15, 224), is_srgb),
                border_color: color_to_f32(Color::rgba(255, 255, 255, 42), is_srgb),
                params: [1.0 * scale, 0.0, 0.0, 0.0],
                clip: full_clip,
                radii: [badge_sz * 0.5; 4],
            });
            push_icon(
                &mut quads,
                atlas,
                "play",
                bx + badge_sz * 0.5 + 1.5 * scale,
                by + badge_sz * 0.5,
                20.0,
                color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                full_clip,
            );
        }

        if show_controls {
            let bar_h = 44.0 * scale;
            let bar_x = 0.0;
            let bar_w = sw;
            let bar_y = (sh - bar_h).max(0.0);
            let bar_clip = [bar_x, bar_y, bar_x + bar_w, bar_y + bar_h];
            pip.bar_rect = Some([bar_x, bar_y, bar_w, bar_h]);

            let (mx, my) = pip.cursor_phys;
            let is_hov = |r: [f32; 4]| -> bool {
                pip.cursor_inside
                    && mx >= r[0]
                    && mx <= r[0] + r[2]
                    && my >= r[1]
                    && my <= r[1] + r[3]
            };

            // Full-width docked `#0c0c0f` control bar matching `TvBar.forma` & `video_player.rs`
            quads.push(QuadInstance {
                rect: [bar_x, bar_y, bar_w, bar_h],
                uv: [0.0; 4],
                bg: color_to_f32(Color::rgba(12, 12, 15, 240), is_srgb),
                border_color: [0.0; 4],
                params: [0.0, 0.0, 0.0, 0.0],
                clip: full_clip,
                radii: [0.0; 4],
            });
            // Subtle 1px top border (`#ffffff14`)
            quads.push(QuadInstance {
                rect: [bar_x, bar_y, bar_w, (1.0 * scale).max(1.0)],
                uv: [0.0; 4],
                bg: color_to_f32(Color::rgba(255, 255, 255, 20), is_srgb),
                border_color: [0.0; 4],
                params: [0.0, 0.0, 0.0, 0.0],
                clip: full_clip,
                radii: [0.0; 4],
            });

            let btn_sz = 30.0 * scale;
            let btn_y = bar_y + (bar_h - btn_sz) * 0.5;
            let btn_cy = bar_y + bar_h * 0.5;
            let btn_r = 6.0 * scale;
            let gap_r = 2.0 * scale;
            let gap_l = 4.0 * scale;
            let pad_x = 10.0 * scale;

            let primary_green = Color::rgb(57, 255, 20);
            let active_bg = Color::rgba(34, 197, 94, 36);
            let active_bg_hov = Color::rgba(34, 197, 94, 58);
            let ghost_hov = Color::rgba(255, 255, 255, 24);
            let ico_default = Color::rgb(228, 228, 231);
            let ico_muted = Color::rgb(248, 113, 113);
            let ico_power = Color::rgb(239, 68, 68);
            let ico_dim = Color::rgb(161, 161, 170);

            let mut local_hits: Vec<([f32; 4], forma_core::PipControlAction)> = Vec::new();
            let mut local_vol_rect: Option<[f32; 4]> = None;
            let mut local_seek_rect: Option<[f32; 4]> = None;

            let draw_icon_btn = |quads: &mut Vec<QuadInstance>,
                                 atlas: &mut GlyphAtlas,
                                 hits: &mut Vec<([f32; 4], forma_core::PipControlAction)>,
                                 x: f32,
                                 icon: &str,
                                 icon_px: f32,
                                 active: bool,
                                 tint_override: Option<Color>,
                                 action: forma_core::PipControlAction| {
                let rect = [x, btn_y, btn_sz, btn_sz];
                let hov = is_hov(rect);
                let bg_opt = if active {
                    Some(if hov { active_bg_hov } else { active_bg })
                } else if hov {
                    Some(ghost_hov)
                } else {
                    None
                };
                if let Some(bg) = bg_opt {
                    quads.push(QuadInstance {
                        rect,
                        uv: [0.0; 4],
                        bg: color_to_f32(bg, is_srgb),
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 0.0, 0.0],
                        clip: bar_clip,
                        radii: [btn_r; 4],
                    });
                }
                let col = tint_override.unwrap_or(if active { primary_green } else { ico_default });
                push_icon(
                    quads,
                    atlas,
                    icon,
                    rect[0] + rect[2] * 0.5,
                    rect[1] + rect[3] * 0.5,
                    icon_px,
                    color_to_f32(col, is_srgb),
                    bar_clip,
                );
                hits.push((rect, action));
            };

            let draw_ghost_btn = |quads: &mut Vec<QuadInstance>,
                                  atlas: &mut GlyphAtlas,
                                  hits: &mut Vec<([f32; 4], forma_core::PipControlAction)>,
                                  x: f32,
                                  icon: Option<&str>,
                                  text: &str,
                                  trailing_icon: Option<&str>,
                                  max_w: f32,
                                  pill_style: bool,
                                  text_col: Color,
                                  action: forma_core::PipControlAction|
             -> f32 {
                let h = if pill_style { 28.0 * scale } else { btn_sz };
                let y = bar_y + (bar_h - h) * 0.5;
                let pad_h = if pill_style { 9.0 * scale } else { 8.0 * scale };
                let inner_gap = 5.0 * scale;
                let fsz = if pill_style { 11.5 } else { 12.5 };
                let fw = if pill_style { 600 } else { 500 };
                let text_w = fonts
                    .shape_runs(text, fsz, fw, FontFamily::Sans, 0.0)
                    .width
                    * scale;
                let lead_w = if icon.is_some() { 14.0 * scale + inner_gap } else { 0.0 };
                let trail_w = if trailing_icon.is_some() { 13.0 * scale + inner_gap } else { 0.0 };
                let w = (pad_h * 2.0 + lead_w + text_w + trail_w).min(max_w).max(28.0 * scale);
                let rect = [x, y, w, h];
                let hov = is_hov(rect);
                if pill_style {
                    quads.push(QuadInstance {
                        rect,
                        uv: [0.0; 4],
                        bg: color_to_f32(
                            if hov {
                                Color::rgba(255, 255, 255, 31)
                            } else {
                                Color::rgba(255, 255, 255, 16)
                            },
                            is_srgb,
                        ),
                        border_color: color_to_f32(Color::rgba(255, 255, 255, 24), is_srgb),
                        params: [1.0 * scale, 0.0, 0.0, 0.0],
                        clip: bar_clip,
                        radii: [btn_r; 4],
                    });
                } else if hov {
                    quads.push(QuadInstance {
                        rect,
                        uv: [0.0; 4],
                        bg: color_to_f32(ghost_hov, is_srgb),
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 0.0, 0.0],
                        clip: bar_clip,
                        radii: [btn_r; 4],
                    });
                }
                let mut ix = x + pad_h;
                if let Some(ic) = icon {
                    push_icon(
                        quads,
                        atlas,
                        ic,
                        ix + 7.0 * scale,
                        btn_cy,
                        if pill_style { 13.0 } else { 14.0 },
                        color_to_f32(if pill_style { ico_dim } else { ico_default }, is_srgb),
                        bar_clip,
                    );
                    ix += 14.0 * scale + inner_gap;
                }
                let text_right_lim = x + w - pad_h - trail_w;
                let text_clip = [ix, bar_y, text_right_lim.max(ix), bar_y + bar_h];
                push_text_aligned(
                    quads,
                    atlas,
                    text,
                    ix,
                    btn_cy,
                    0,
                    fsz,
                    fw,
                    color_to_f32(text_col, is_srgb),
                    text_clip,
                );
                if let Some(tic) = trailing_icon {
                    push_icon(
                        quads,
                        atlas,
                        tic,
                        x + w - pad_h - 6.5 * scale,
                        btn_cy,
                        13.0,
                        color_to_f32(ico_dim, is_srgb),
                        bar_clip,
                    );
                }
                hits.push((rect, action));
                w
            };

            if ctrl.source_kind == "inline" {
                // ── Inline Chat/Reddit Video Bar (exact `video_player.rs` parity + Fullscreen) ──
                let mut lx = pad_x;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    lx,
                    if ctrl.is_playing { "square" } else { "play" },
                    14.0,
                    false,
                    None,
                    forma_core::PipControlAction::PlayPause,
                );
                lx += btn_sz + gap_l;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    lx,
                    if ctrl.is_muted || ctrl.volume <= 0.005 {
                        "volume-x"
                    } else {
                        "volume-2"
                    },
                    14.0,
                    false,
                    if ctrl.is_muted || ctrl.volume <= 0.005 {
                        Some(ico_muted)
                    } else {
                        None
                    },
                    forma_core::PipControlAction::MuteToggle,
                );
                lx += btn_sz + 8.0 * scale;

                // Right buttons: [external-link] [maximize/minimize] [picture-in-picture-2]
                let mut rx = bar_w - pad_x;
                rx -= btn_sz;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    rx,
                    "external-link",
                    14.0,
                    false,
                    None,
                    forma_core::PipControlAction::OpenSource,
                );
                rx -= gap_r + btn_sz;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    rx,
                    if is_fullscreen { "minimize" } else { "maximize" },
                    14.0,
                    is_fullscreen,
                    None,
                    forma_core::PipControlAction::ToggleFullscreen,
                );
                rx -= gap_r + btn_sz;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    rx,
                    "picture-in-picture-2",
                    14.0,
                    true,
                    None,
                    forma_core::PipControlAction::ReturnToMain,
                );

                // Middle interactive seek track
                let seek_x = lx;
                let seek_w = (rx - 8.0 * scale - seek_x).max(0.0);
                if seek_w >= 28.0 * scale {
                    let th = 5.0 * scale;
                    let ty = btn_cy - th * 0.5;
                    let hit_r = [seek_x, btn_y, seek_w, btn_sz];
                    local_seek_rect = Some(hit_r);
                    let hov_seek = is_hov(hit_r) || pip.seek_dragging;
                    quads.push(QuadInstance {
                        rect: [seek_x, ty, seek_w, th],
                        uv: [0.0; 4],
                        bg: color_to_f32(
                            if hov_seek {
                                Color::rgba(255, 255, 255, 58)
                            } else {
                                Color::rgba(255, 255, 255, 38)
                            },
                            is_srgb,
                        ),
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 0.0, 0.0],
                        clip: bar_clip,
                        radii: [th * 0.5; 4],
                    });
                    let frac = ctrl.seek_frac.unwrap_or(0.0).clamp(0.0, 1.0);
                    let fill_w = (seek_w * frac).max(if frac > 0.005 { th } else { 0.0 });
                    if fill_w > 0.0 {
                        quads.push(QuadInstance {
                            rect: [seek_x, ty, fill_w, th],
                            uv: [0.0; 4],
                            bg: color_to_f32(primary_green, is_srgb),
                            border_color: [0.0; 4],
                            params: [0.0, 0.0, 0.0, 0.0],
                            clip: bar_clip,
                            radii: [th * 0.5; 4],
                        });
                    }
                    if hov_seek {
                        let knob = 11.0 * scale;
                        let kx = (seek_x + seek_w * frac - knob * 0.5)
                            .clamp(seek_x, seek_x + seek_w - knob);
                        quads.push(QuadInstance {
                            rect: [kx, btn_cy - knob * 0.5, knob, knob],
                            uv: [0.0; 4],
                            bg: color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                            border_color: [0.0; 4],
                            params: [0.0, 0.0, 0.0, 0.0],
                            clip: bar_clip,
                            radii: [knob * 0.5; 4],
                        });
                    }
                }
            } else {
                // ── Lobby TV / Watch Party / Stage Stream Bar (exact `TvBar.forma` & `LobbyPane.forma` parity) ──
                // 1. Lay out RIGHT controls right-to-left first so left controls never collide.
                let mut rx = bar_w - pad_x;

                // [maximize / minimize] Fullscreen toggle
                rx -= btn_sz;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    rx,
                    if is_fullscreen { "minimize" } else { "maximize" },
                    15.0,
                    is_fullscreen,
                    None,
                    forma_core::PipControlAction::ToggleFullscreen,
                );

                // [picture-in-picture-2] Return to main window (active green while popped out)
                rx -= gap_r + btn_sz;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    rx,
                    "picture-in-picture-2",
                    15.0,
                    true,
                    None,
                    forma_core::PipControlAction::ReturnToMain,
                );

                // [activity] Video stats overlay toggle
                if !ctrl.stats_rows.is_empty() {
                    rx -= gap_r + btn_sz;
                    draw_icon_btn(
                        &mut quads,
                        atlas,
                        &mut local_hits,
                        rx,
                        "activity",
                        15.0,
                        pip.show_stats,
                        None,
                        forma_core::PipControlAction::ToggleStats,
                    );
                }

                // `PlayerVolumeSlider` (track + white knob + mute button)
                let eff_muted = ctrl.is_muted || ctrl.volume <= 0.005;
                let eff_vol = if eff_muted {
                    0.0
                } else {
                    ctrl.volume.clamp(0.0, 1.0)
                };
                if bar_w >= 360.0 * scale {
                    let track_w = if bar_w >= 560.0 * scale {
                        84.0 * scale
                    } else {
                        64.0 * scale
                    };
                    rx -= 6.0 * scale + track_w;
                    let th = 4.5 * scale;
                    let ty = btn_cy - th * 0.5;
                    let hit_r = [rx, btn_y, track_w, btn_sz];
                    local_vol_rect = Some(hit_r);
                    quads.push(QuadInstance {
                        rect: [rx, ty, track_w, th],
                        uv: [0.0; 4],
                        bg: color_to_f32(Color::rgba(255, 255, 255, 42), is_srgb),
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 0.0, 0.0],
                        clip: bar_clip,
                        radii: [th * 0.5; 4],
                    });
                    if eff_vol > 0.01 {
                        quads.push(QuadInstance {
                            rect: [rx, ty, (track_w * eff_vol).max(th), th],
                            uv: [0.0; 4],
                            bg: color_to_f32(primary_green, is_srgb),
                            border_color: [0.0; 4],
                            params: [0.0, 0.0, 0.0, 0.0],
                            clip: bar_clip,
                            radii: [th * 0.5; 4],
                        });
                    }
                    let knob = 11.0 * scale;
                    let kx = (rx + (track_w - knob) * eff_vol).clamp(rx, rx + track_w - knob);
                    quads.push(QuadInstance {
                        rect: [kx, btn_cy - knob * 0.5, knob, knob],
                        uv: [0.0; 4],
                        bg: color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 0.0, 0.0],
                        clip: bar_clip,
                        radii: [knob * 0.5; 4],
                    });
                }
                rx -= 4.0 * scale + btn_sz;
                draw_icon_btn(
                    &mut quads,
                    atlas,
                    &mut local_hits,
                    rx,
                    if eff_muted { "volume-x" } else { "volume-2" },
                    15.0,
                    false,
                    if eff_muted { Some(ico_muted) } else { None },
                    forma_core::PipControlAction::MuteToggle,
                );

                let left_limit = rx - 8.0 * scale;
                let mut lx = pad_x;
                let wide = bar_w >= 680.0 * scale;

                // 2. Lay out LEFT controls matching `TvBar.forma` lines 20-118
                if ctrl.has_remote && ctrl.source_kind == "live" {
                    // Reserve space for right-side live buttons ([ch up], optional [side], [source], [power])
                    let mut tail_w = btn_sz + gap_l; // chevron-up
                    let source_w = if wide { 82.0 * scale } else { btn_sz };
                    tail_w += source_w + gap_l + btn_sz; // source + power
                    let side_pill_w = if let Some(ref side) = ctrl.opposite_side_label {
                        let tw = fonts
                            .shape_runs(side, 11.5, 600, FontFamily::Sans, 0.0)
                            .width
                            * scale;
                        let pw = (tw + 38.0 * scale).min(150.0 * scale);
                        if lx + btn_sz + gap_l + 96.0 * scale + tail_w + pw + gap_l <= left_limit {
                            tail_w += pw + gap_l;
                            Some(pw)
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    // [chevron-down] Prev channel
                    if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "chevron-down",
                            15.0,
                            false,
                            None,
                            forma_core::PipControlAction::Prev,
                        );
                        lx += btn_sz + gap_l;
                    }
                    // Channel title button [Label + chevron-down]
                    let title_max = (left_limit - tail_w - lx).max(0.0);
                    if title_max >= 48.0 * scale {
                        let ch_lbl = if ctrl.label.is_empty() {
                            "Channels"
                        } else {
                            ctrl.label.as_str()
                        };
                        let used = draw_ghost_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            None,
                            ch_lbl,
                            Some("chevron-down"),
                            title_max,
                            false,
                            Color::rgb(250, 250, 250),
                            forma_core::PipControlAction::OpenSource,
                        );
                        lx += used + gap_l;
                    }
                    // [chevron-up] Next channel
                    if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "chevron-up",
                            15.0,
                            false,
                            None,
                            forma_core::PipControlAction::Next,
                        );
                        lx += btn_sz + gap_l;
                    }
                    // Optional NHL Home/Away opposite-side switch pill
                    if let (Some(ref side), Some(pw)) = (&ctrl.opposite_side_label, side_pill_w) {
                        if lx + pw <= left_limit {
                            let used = draw_ghost_btn(
                                &mut quads,
                                atlas,
                                &mut local_hits,
                                lx,
                                Some("repeat"),
                                side,
                                None,
                                pw,
                                true,
                                primary_green,
                                forma_core::PipControlAction::SwitchSide,
                            );
                            lx += used + gap_l;
                        }
                    }
                    // [shuffle] Source picker
                    if wide && lx + source_w <= left_limit {
                        let used = draw_ghost_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            Some("shuffle"),
                            "Source",
                            None,
                            source_w,
                            false,
                            ico_default,
                            forma_core::PipControlAction::OpenSource,
                        );
                        lx += used + gap_l;
                    } else if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "shuffle",
                            15.0,
                            false,
                            None,
                            forma_core::PipControlAction::OpenSource,
                        );
                        lx += btn_sz + gap_l;
                    }
                    // [power] Stop TV (red)
                    if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "power",
                            15.0,
                            false,
                            Some(ico_power),
                            forma_core::PipControlAction::PowerOff,
                        );
                    }
                } else if ctrl.source_kind == "music" {
                    // Music Videos bar (`TvBar.forma:45-70`)
                    let btns_w = if ctrl.has_remote {
                        // list-plus + rotate-ccw + play/pause + rotate-cw + skip + shuffle + power
                        btn_sz * 6.0 + gap_l * 6.0
                    } else {
                        btn_sz + gap_l
                    };
                    let title_avail = (left_limit - btns_w - lx).max(0.0);
                    if title_avail >= 44.0 * scale {
                        push_icon(
                            &mut quads,
                            atlas,
                            "clapperboard",
                            lx + 7.0 * scale,
                            btn_cy,
                            14.0,
                            color_to_f32(ico_dim, is_srgb),
                            bar_clip,
                        );
                        lx += 20.0 * scale;
                        let lbl = if ctrl.label.is_empty() {
                            "Music Videos"
                        } else {
                            ctrl.label.as_str()
                        };
                        let tw = (title_avail - 24.0 * scale).max(20.0 * scale);
                        let tclip = [lx, bar_y, lx + tw, bar_y + bar_h];
                        let drawn_w = push_text_aligned(
                            &mut quads,
                            atlas,
                            lbl,
                            lx,
                            btn_cy,
                            0,
                            13.0,
                            500,
                            color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                            tclip,
                        );
                        lx += drawn_w.min(tw) + 6.0 * scale;
                    }
                    if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "list-plus",
                            15.0,
                            false,
                            None,
                            forma_core::PipControlAction::AddSong,
                        );
                        lx += btn_sz + gap_l;
                    }
                    if ctrl.has_remote {
                        for (icon, act, tint) in [
                            ("rotate-ccw", forma_core::PipControlAction::SeekBack15, None),
                            (
                                if ctrl.is_playing { "pause" } else { "play" },
                                forma_core::PipControlAction::PlayPause,
                                None,
                            ),
                            ("rotate-cw", forma_core::PipControlAction::SeekFwd15, None),
                            ("skip-forward", forma_core::PipControlAction::Skip, None),
                            ("shuffle", forma_core::PipControlAction::OpenSource, None),
                            ("power", forma_core::PipControlAction::PowerOff, Some(ico_power)),
                        ] {
                            if lx + btn_sz <= left_limit {
                                draw_icon_btn(
                                    &mut quads,
                                    atlas,
                                    &mut local_hits,
                                    lx,
                                    icon,
                                    15.0,
                                    false,
                                    tint,
                                    act,
                                );
                                lx += btn_sz + gap_l;
                            }
                        }
                    }
                } else if ctrl.has_remote && ctrl.source_kind != "stream" {
                    // Server-driven lobby media (`TvBar.forma`)
                    let show_play = ctrl.source_kind != "live";
                    let btns_w = (if show_play { 3.0 } else { 2.0 }) * (btn_sz + gap_l);
                    let title_avail = (left_limit - btns_w - lx).max(0.0);
                    if title_avail >= 44.0 * scale {
                        push_icon(
                            &mut quads,
                            atlas,
                            "tv",
                            lx + 7.0 * scale,
                            btn_cy,
                            14.0,
                            color_to_f32(ico_dim, is_srgb),
                            bar_clip,
                        );
                        lx += 20.0 * scale;
                        let lbl = if ctrl.label.is_empty() {
                            "Lobby TV"
                        } else {
                            ctrl.label.as_str()
                        };
                        let tw = (title_avail - 24.0 * scale).max(20.0 * scale);
                        let tclip = [lx, bar_y, lx + tw, bar_y + bar_h];
                        let drawn_w = push_text_aligned(
                            &mut quads,
                            atlas,
                            lbl,
                            lx,
                            btn_cy,
                            0,
                            13.0,
                            500,
                            color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                            tclip,
                        );
                        lx += drawn_w.min(tw) + 6.0 * scale;
                    }
                    if show_play && lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            if ctrl.is_playing { "pause" } else { "play" },
                            15.0,
                            false,
                            None,
                            forma_core::PipControlAction::PlayPause,
                        );
                        lx += btn_sz + gap_l;
                    }
                    if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "shuffle",
                            15.0,
                            false,
                            None,
                            forma_core::PipControlAction::OpenSource,
                        );
                        lx += btn_sz + gap_l;
                    }
                    if lx + btn_sz <= left_limit {
                        draw_icon_btn(
                            &mut quads,
                            atlas,
                            &mut local_hits,
                            lx,
                            "power",
                            15.0,
                            false,
                            Some(ico_power),
                            forma_core::PipControlAction::PowerOff,
                        );
                    }
                } else {
                    // Non-remote TV or Stage Live Stream / Screen Share (`LobbyPane.forma:814-833`)
                    let ico_name = if ctrl.source_kind == "stream" {
                        "monitor-play"
                    } else {
                        "tv"
                    };
                    if lx + 24.0 * scale < left_limit {
                        push_icon(
                            &mut quads,
                            atlas,
                            ico_name,
                            lx + 7.0 * scale,
                            btn_cy,
                            14.0,
                            color_to_f32(ico_dim, is_srgb),
                            bar_clip,
                        );
                        lx += 20.0 * scale;
                        let lbl = if ctrl.label.is_empty() {
                            "Live Stream"
                        } else {
                            ctrl.label.as_str()
                        };
                        let avail = (left_limit - lx).max(0.0);
                        let tclip = [lx, bar_y, lx + avail, bar_y + bar_h];
                        let drawn = push_text_aligned(
                            &mut quads,
                            atlas,
                            lbl,
                            lx,
                            btn_cy,
                            0,
                            13.0,
                            500,
                            color_to_f32(Color::rgb(250, 250, 250), is_srgb),
                            tclip,
                        );
                        if !ctrl.sub_label.is_empty() && lx + drawn + 16.0 * scale < left_limit {
                            let sx = lx + drawn + 6.0 * scale;
                            let sclip = [sx, bar_y, left_limit, bar_y + bar_h];
                            push_text_aligned(
                                &mut quads,
                                atlas,
                                &ctrl.sub_label,
                                sx,
                                btn_cy,
                                0,
                                12.0,
                                400,
                                color_to_f32(ico_dim, is_srgb),
                                sclip,
                            );
                        }
                    }
                }
            }

            pip.hit_boxes = local_hits;
            pip.vol_track_rect = local_vol_rect;
            pip.seek_track_rect = local_seek_rect;
        }

        upload_glyph_atlas_blits(&gpu.queue, &gpu.atlas_tex, &mut self.atlas);

        let uniforms = Uniforms {
            viewport: [sw, sh],
            time: self.start_time.elapsed().as_secs_f32(),
            reduced_motion: 0.0,
        };
        gpu.queue
            .write_buffer(&pip.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        if quads.len() > pip.instance_cap {
            pip.instance_cap = quads.len().next_power_of_two().max(256);
            pip.instance_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("forma_pip_instance"),
                size: (std::mem::size_of::<QuadInstance>() * pip.instance_cap) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !quads.is_empty() {
            gpu.queue
                .write_buffer(&pip.instance_buf, 0, bytemuck::cast_slice(&quads));
        }

        let frame = match pip.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                pip.surface.configure(&gpu.device, &pip.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("forma_pip_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forma_pip_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !quads.is_empty() {
                pass.set_pipeline(&gpu.pipeline);
                pass.set_bind_group(0, &pip.bind_group, &[]);
                pass.set_vertex_buffer(0, pip.instance_buf.slice(..));
                pass.draw(0..6, 0..quads.len() as u32);
            }
        }
        gpu.queue.submit(std::iter::once(encoder.finish()));
        pip.window.pre_present_notify();
        frame.present();
    }
    fn request_redraw_coalesced(&mut self, invalidate_ui: bool) {
        if invalidate_ui {
            self.ui_instances_valid = false;
        }
        if !self.redraw_pending {
            self.redraw_pending = true;
            if let Some(w) = self.window.as_ref() {
                w.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<()> for App {
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Explicit safe drop order: PiP surface, GPU surface/device, then native window handle.
        self.pip = None;
        self.gpu = None;
        self.window = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.needs_next_frame {
            let now = Instant::now();
            if now >= self.next_anim_tick {
                self.needs_next_frame = false;
                event_loop.set_control_flow(ControlFlow::Wait);
                if !self.redraw_pending {
                    self.redraw_pending = true;
                    if let Some(w) = self.window.as_ref() {
                        w.request_redraw();
                    }
                }
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_anim_tick));
            }
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _event: ()) {
        self.drain_window_commands(event_loop);
        let ran_tasks = forma_core::drain_ui_tasks();
        let loaded_imgs = self.images.poll_loaded();
        let canvas_dirty = forma_core::take_canvas_dirty();
        let ui_dirty = if ran_tasks {
            with_ui(|ui| ui.dirty || ui.paint_dirty || !ui.particles.is_empty())
        } else {
            false
        };
        let main_visible = self
            .window
            .as_ref()
            .is_some_and(|w| w.is_visible().unwrap_or(true) && !w.is_minimized().unwrap_or(false));
        if ui_dirty || loaded_imgs {
            if main_visible {
                self.request_redraw_coalesced(true);
            } else {
                self.ui_instances_valid = false;
            }
            if canvas_dirty {
                if let Some(pip) = self.pip.as_mut() {
                    pip.request_redraw_coalesced();
                }
            }
        } else if canvas_dirty {
            let mut pip_owns_all = false;
            if let Some(pip) = self.pip.as_mut() {
                pip.request_redraw_coalesced();
                let other_active = self
                    .images
                    .active_canvases()
                    .iter()
                    .any(|(k, _, _, _, _)| k != &pip.canvas_key);
                if !other_active {
                    pip_owns_all = true;
                }
            }
            if !pip_owns_all && main_visible {
                if forma_core::is_window_focused() {
                    self.request_redraw_coalesced(false);
                } else if self.pip.is_none() {
                    let min_gap = self.frame_interval.max(std::time::Duration::from_millis(120));
                    if self.last_frame.elapsed() >= min_gap {
                        self.request_redraw_coalesced(false);
                    } else if !self.redraw_pending {
                        self.needs_next_frame = true;
                        self.next_anim_tick = self.last_frame + min_gap;
                    }
                }
            }
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(w) = self.window.as_ref() {
            if !w.is_visible().unwrap_or(true) {
                w.set_minimized(false);
                w.set_visible(true);
                w.focus_window();
                #[cfg(target_os = "macos")]
                activate_macos_app();
            }
            return;
        }
        let saved = load_saved_window_state();
        let (init_w, init_h) = saved.map(|(_, s)| s).unwrap_or((self.width, self.height));
        let start_visible = !forma_core::start_hidden_enabled();
        #[cfg(target_os = "macos")]
        let mut attrs = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            Window::default_attributes()
                .with_title(&self.title)
                .with_decorations(true)
                .with_titlebar_transparent(true)
                .with_fullsize_content_view(true)
                .with_title_hidden(true)
                .with_visible(start_visible)
                .with_inner_size(LogicalSize::new(init_w, init_h))
        };
        #[cfg(not(target_os = "macos"))]
        let mut attrs = {
            #[cfg(target_os = "windows")]
            {
                use winit::platform::windows::WindowAttributesExtWindows;
                let mut a = Window::default_attributes()
                    .with_title(&self.title)
                    .with_decorations(false)
                    .with_visible(start_visible)
                    .with_inner_size(LogicalSize::new(init_w, init_h));
                if let Some(icon) = load_winit_window_icon() {
                    a = a.with_window_icon(Some(icon.clone())).with_taskbar_icon(Some(icon));
                }
                a
            }
            #[cfg(not(target_os = "windows"))]
            {
                let mut a = Window::default_attributes()
                    .with_title(&self.title)
                    .with_decorations(false)
                    .with_visible(start_visible)
                    .with_inner_size(LogicalSize::new(init_w, init_h));
                if let Some(icon) = load_winit_window_icon() {
                    a = a.with_window_icon(Some(icon));
                }
                a
            }
        };
        if let Some((Some((x, y)), _)) = saved {
            attrs = attrs.with_position(winit::dpi::LogicalPosition::new(x, y));
        }
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let gpu = GpuState::new(window.clone());
        let scale = window.scale_factor() as f32;
        let sz = window.inner_size();
        self.cached_size = (sz.width, sz.height);
        forma_core::set_viewport_size(sz.width as f32 / scale, sz.height as f32 / scale);
        self.frame_interval = monitor_frame_interval(&window);

        if let Some(mount) = self.mount_fn.take() {
            mount();
        }

        if start_visible {
            window.request_redraw();
        }
        self.window = Some(window);
        self.gpu = Some(gpu);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.pip.as_ref().is_some_and(|p| p.window.id() == id) {
            match event {
                WindowEvent::CloseRequested => {
                    self.pip = None;
                    forma_core::set_pip_window_open_state(false);
                    with_ui(|ui| ui.dirty = true);
                    self.request_redraw_coalesced(true);
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if let Some(pip) = self.pip.as_ref() {
                        pip.window.request_redraw();
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    let mut vol_update: Option<f32> = None;
                    let mut seek_update: Option<f32> = None;
                    if let Some(pip) = self.pip.as_mut() {
                        let mx = position.x as f32;
                        let my = position.y as f32;
                        pip.cursor_phys = (mx, my);
                        pip.cursor_inside = true;
                        pip.last_interact = Instant::now();
                        if pip.vol_dragging {
                            if let Some(tr) = pip.vol_track_rect {
                                vol_update = Some(((mx - tr[0]) / tr[2].max(1.0)).clamp(0.0, 1.0));
                            }
                        }
                        if pip.seek_dragging {
                            if let Some(sr) = pip.seek_track_rect {
                                seek_update =
                                    Some(((mx - sr[0]) / sr[2].max(1.0)).clamp(0.0, 1.0));
                            }
                        }
                        let over_ctrl = pip.hit_boxes.iter().any(|(r, _)| {
                            mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3]
                        }) || pip.vol_track_rect.is_some_and(|r| {
                            mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3]
                        }) || pip.seek_track_rect.is_some_and(|r| {
                            mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3]
                        });
                        pip.window.set_cursor(if over_ctrl {
                            WinitCursor::Pointer
                        } else {
                            WinitCursor::Default
                        });
                        pip.request_redraw_coalesced();
                    }
                    if let Some(v) = vol_update {
                        forma_core::dispatch_pip_action(forma_core::PipControlAction::SetVolume(v));
                    }
                    if let Some(f) = seek_update {
                        let mut st = forma_core::pip_controls_state();
                        st.seek_frac = Some(f);
                        forma_core::set_pip_controls_state(st);
                    }
                }
                WindowEvent::CursorLeft { .. } => {
                    if let Some(pip) = self.pip.as_mut() {
                        pip.cursor_inside = false;
                        pip.vol_dragging = false;
                        pip.seek_dragging = false;
                        pip.cursor_phys = (-1.0, -1.0);
                        pip.window.request_redraw();
                    }
                }
                WindowEvent::MouseInput {
                    state,
                    button: MouseButton::Left,
                    ..
                } => {
                    let mut action: Option<forma_core::PipControlAction> = None;
                    if let Some(pip) = self.pip.as_mut() {
                        pip.last_interact = Instant::now();
                        let (mx, my) = pip.cursor_phys;
                        if state == ElementState::Pressed {
                            if let Some(tr) = pip.vol_track_rect {
                                if mx >= tr[0]
                                    && mx <= tr[0] + tr[2]
                                    && my >= tr[1]
                                    && my <= tr[1] + tr[3]
                                {
                                    pip.vol_dragging = true;
                                    let v = ((mx - tr[0]) / tr[2].max(1.0)).clamp(0.0, 1.0);
                                    action = Some(forma_core::PipControlAction::SetVolume(v));
                                }
                            }
                            if action.is_none() {
                                if let Some(sr) = pip.seek_track_rect {
                                    if mx >= sr[0]
                                        && mx <= sr[0] + sr[2]
                                        && my >= sr[1]
                                        && my <= sr[1] + sr[3]
                                    {
                                        pip.seek_dragging = true;
                                        let f = ((mx - sr[0]) / sr[2].max(1.0)).clamp(0.0, 1.0);
                                        let mut st = forma_core::pip_controls_state();
                                        st.seek_frac = Some(f);
                                        forma_core::set_pip_controls_state(st);
                                    }
                                }
                            }
                            if action.is_none() && !pip.seek_dragging {
                                for &(r, act) in &pip.hit_boxes {
                                    if mx >= r[0]
                                        && mx <= r[0] + r[2]
                                        && my >= r[1]
                                        && my <= r[1] + r[3]
                                    {
                                        action = Some(act);
                                        break;
                                    }
                                }
                            }
                            let in_bar = pip.bar_rect.is_some_and(|r| {
                                mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3]
                            });
                            if action.is_none() && !pip.seek_dragging && !in_bar {
                                // Double-click on the video toggles fullscreen (just like main player / web);
                                // single click toggles play/pause for inline videos.
                                let now = Instant::now();
                                let is_double = pip
                                    .last_video_click
                                    .is_some_and(|t| now.duration_since(t) <= std::time::Duration::from_millis(320));
                                if is_double {
                                    pip.last_video_click = None;
                                    action = Some(forma_core::PipControlAction::ToggleFullscreen);
                                } else {
                                    pip.last_video_click = Some(now);
                                    if forma_core::pip_controls_state().source_kind == "inline" {
                                        action = Some(forma_core::PipControlAction::PlayPause);
                                    }
                                }
                            }
                        } else {
                            if pip.seek_dragging {
                                if let Some(sr) = pip.seek_track_rect {
                                    let f = ((mx - sr[0]) / sr[2].max(1.0)).clamp(0.0, 1.0);
                                    action = Some(forma_core::PipControlAction::Seek(f));
                                }
                            }
                            pip.vol_dragging = false;
                            pip.seek_dragging = false;
                        }
                        pip.window.request_redraw();
                    }
                    if let Some(act) = action {
                        match act {
                            forma_core::PipControlAction::ReturnToMain => {
                                self.pip = None;
                                forma_core::set_pip_window_open_state(false);
                                forma_core::dispatch_pip_action(act);
                                if let Some(w) = self.window.as_ref() {
                                    w.set_visible(true);
                                    w.focus_window();
                                }
                                with_ui(|ui| ui.dirty = true);
                                self.request_redraw_coalesced(true);
                            }
                            forma_core::PipControlAction::ToggleFullscreen => {
                                let next = self
                                    .pip
                                    .as_ref()
                                    .is_some_and(|p| p.window.fullscreen().is_none());
                                self.set_pip_fullscreen(next);
                            }
                            forma_core::PipControlAction::ToggleStats => {
                                if let Some(pip) = self.pip.as_mut() {
                                    pip.show_stats = !pip.show_stats;
                                    pip.window.request_redraw();
                                }
                            }
                            forma_core::PipControlAction::OpenSource
                            | forma_core::PipControlAction::AddSong => {
                                let was_fs = self
                                    .pip
                                    .as_ref()
                                    .is_some_and(|p| p.window.fullscreen().is_some());
                                if was_fs {
                                    self.set_pip_fullscreen(false);
                                }
                                forma_core::dispatch_pip_action(act);
                                if forma_core::pip_controls_state().source_kind != "inline" {
                                    if let Some(w) = self.window.as_ref() {
                                        w.set_visible(true);
                                        w.focus_window();
                                    }
                                }
                                if let Some(pip) = self.pip.as_ref() {
                                    pip.window.request_redraw();
                                }
                            }
                            _ => {
                                forma_core::dispatch_pip_action(act);
                                if let Some(pip) = self.pip.as_ref() {
                                    pip.window.request_redraw();
                                }
                            }
                        }
                    }
                }
                WindowEvent::KeyboardInput { event: kev, .. }
                    if kev.state == ElementState::Pressed =>
                {
                    let mut act = None;
                    match kev.logical_key {
                        Key::Named(NamedKey::Space) => {
                            act = Some(forma_core::PipControlAction::PlayPause);
                        }
                        Key::Named(NamedKey::Escape) => {
                            if self
                                .pip
                                .as_ref()
                                .is_some_and(|p| p.window.fullscreen().is_some())
                            {
                                self.set_pip_fullscreen(false);
                            } else {
                                act = Some(forma_core::PipControlAction::ReturnToMain);
                            }
                        }
                        Key::Named(NamedKey::ArrowLeft) => {
                            act = Some(if forma_core::pip_controls_state().source_kind == "music" {
                                forma_core::PipControlAction::SeekBack15
                            } else {
                                forma_core::PipControlAction::Prev
                            });
                        }
                        Key::Named(NamedKey::ArrowRight) => {
                            act = Some(if forma_core::pip_controls_state().source_kind == "music" {
                                forma_core::PipControlAction::SeekFwd15
                            } else {
                                forma_core::PipControlAction::Next
                            });
                        }
                        Key::Character(ref s) if s.eq_ignore_ascii_case("m") => {
                            act = Some(forma_core::PipControlAction::MuteToggle);
                        }
                        Key::Character(ref s) if s.eq_ignore_ascii_case("f") => {
                            act = Some(forma_core::PipControlAction::ToggleFullscreen);
                        }
                        _ => {}
                    }
                    if let Some(a) = act {
                        match a {
                            forma_core::PipControlAction::ReturnToMain => {
                                self.pip = None;
                                forma_core::set_pip_window_open_state(false);
                                forma_core::dispatch_pip_action(a);
                                if let Some(w) = self.window.as_ref() {
                                    w.set_visible(true);
                                    w.focus_window();
                                }
                                with_ui(|ui| ui.dirty = true);
                                self.request_redraw_coalesced(true);
                            }
                            forma_core::PipControlAction::ToggleFullscreen => {
                                let next = self
                                    .pip
                                    .as_ref()
                                    .is_some_and(|p| p.window.fullscreen().is_none());
                                self.set_pip_fullscreen(next);
                            }
                            _ => {
                                forma_core::dispatch_pip_action(a);
                                if let Some(pip) = self.pip.as_ref() {
                                    pip.window.request_redraw();
                                }
                            }
                        }
                    }
                }
                WindowEvent::RedrawRequested => {
                    self.redraw_pip();
                }
                _ => {}
            }
            return;
        }
        if !matches!(
            event,
            WindowEvent::RedrawRequested
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::ModifiersChanged(_)
        ) {
            self.ui_instances_valid = false;
        }
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let scale = window.scale_factor() as f32;

        match event {
            WindowEvent::CloseRequested => {
                save_window_state(window);
                if forma_core::close_to_tray_enabled() {
                    window.set_visible(false);
                } else {
                    self.pip = None;
                    self.gpu = None;
                    self.window = None;
                    event_loop.exit();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.frame_interval = monitor_frame_interval(window);
                let sz = window.inner_size();
                self.cached_size = (sz.width, sz.height);
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(sz.width, sz.height);
                }
                let s = scale_factor as f32;
                if sz.width > 0 && sz.height > 0 && s > 0.0 {
                    forma_core::set_viewport_size(sz.width as f32 / s, sz.height as f32 / s);
                }
                with_ui(|ui| ui.dirty = true);
                self.request_redraw_coalesced(true);
            }
            WindowEvent::Moved(_) => {
                self.frame_interval = monitor_frame_interval(window);
            }
            WindowEvent::Resized(new_size) => {
                self.cached_size = (new_size.width, new_size.height);
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(new_size.width, new_size.height);
                }
                if new_size.width > 0 && new_size.height > 0 {
                    forma_core::set_viewport_size(
                        new_size.width as f32 / scale,
                        new_size.height as f32 / scale,
                    );
                }
                with_ui(|ui| ui.dirty = true);
                self.request_redraw_coalesced(true);
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor_logical = (-1.0, -1.0);
                let (changed, hover_cbs) = with_ui(|ui| {
                    let c = ui.handle_pointer_move(-1.0, -1.0);
                    (c, ui.take_hover_callbacks())
                });
                for (cb, entered) in hover_cbs {
                    cb(entered);
                }
                if changed {
                    self.request_redraw_coalesced(true);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let lx = position.x as f32 / scale;
                let ly = position.y as f32 / scale;
                let prev = self.cursor_logical;
                #[cfg(not(target_os = "macos"))]
                let (lw, lh) = {
                    let (cw, ch) = if self.cached_size.0 > 0 && self.cached_size.1 > 0 {
                        self.cached_size
                    } else {
                        let sz = window.inner_size();
                        self.cached_size = (sz.width, sz.height);
                        (sz.width, sz.height)
                    };
                    (cw as f32 / scale, ch as f32 / scale)
                };
                self.cursor_logical = (lx, ly);
                forma_core::record_pointer_pos(lx, ly);

                // Dragging >= 4px from a press on the 32px ticker titlebar initiates native OS window move!
                if let Some((ox, oy)) = self.titlebar_press_origin {
                    if (lx - ox).hypot(ly - oy) >= 4.0 {
                        self.titlebar_press_origin = None;
                        with_ui(|ui| ui.cancel_active_press());
                        let _ = window.drag_window();
                        return;
                    }
                }

                // Coalesce high-polling-rate Windows gaming mice (500-1000Hz): when not actively
                // dragging, throttle micro-move hover walks to ~250Hz (4ms) so sweeping the mouse
                // across dense chat/NHL trees doesn't burn main-thread CPU between display frames.
                let now_mv = Instant::now();
                let dist_sq = (lx - prev.0) * (lx - prev.0) + (ly - prev.1) * (ly - prev.1);
                let skip_hover = now_mv.duration_since(self.last_hover_tick)
                    < std::time::Duration::from_millis(4)
                    && dist_sq < 9.0
                    && with_ui(|ui| !ui.has_active_drag());
                if skip_hover {
                    return;
                }
                self.last_hover_tick = now_mv;

                let (changed, drag_cb, cursor) = with_ui(|ui| {
                    let (c, cb) = ui.handle_pointer_move_drag(lx, ly);
                    (c, cb, ui.cursor_for_hover())
                });
                if let Some(cb) = drag_cb {
                    cb();
                }
                #[cfg(not(target_os = "macos"))]
                if !window.is_maximized() {
                    if let Some(rdir) = resize_direction_at(lx, ly, lw, lh) {
                        window.set_cursor(cursor_for_resize(rdir));
                        self.last_cursor = CursorIcon::Default;
                        if changed {
                            self.request_redraw_coalesced(true);
                        }
                        return;
                    }
                }
                if cursor != self.last_cursor {
                    self.last_cursor = cursor;
                    let wcursor = match cursor {
                        CursorIcon::Default => WinitCursor::Default,
                        CursorIcon::Pointer => WinitCursor::Pointer,
                        CursorIcon::Text => WinitCursor::Text,
                    };
                    window.set_cursor(wcursor);
                }
                if changed {
                    self.request_redraw_coalesced(true);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (lx, ly) = self.cursor_logical;
                match delta {
                    MouseScrollDelta::LineDelta(_, y) => {
                        // On Windows, winit already multiplies LineDelta by SPI_GETWHEELSCROLLLINES
                        // (typically 3.0 per notch), whereas X11/macOS report ~1.0 per notch.
                        #[cfg(target_os = "windows")]
                        let px_per_line = 44.0;
                        #[cfg(not(target_os = "windows"))]
                        let px_per_line = 108.0;
                        let impulse = y * px_per_line;
                        if self.scroll_pending_dy.signum() != impulse.signum() {
                            self.scroll_pending_dy = impulse;
                        } else {
                            self.scroll_pending_dy =
                                (self.scroll_pending_dy + impulse).clamp(-1800.0, 1800.0);
                        }
                        self.scroll_pos = (lx, ly);
                        self.request_redraw_coalesced(true);
                    }
                    MouseScrollDelta::PixelDelta(pos) => {
                        let dy = pos.y as f32 / scale;
                        let now = Instant::now();
                        #[cfg(target_os = "macos")]
                        let continuous_touchpad = true;
                        #[cfg(not(target_os = "macos"))]
                        let continuous_touchpad = self
                            .last_pixel_scroll
                            .is_some_and(|prev| now.duration_since(prev).as_millis() < 26)
                            && dy.abs() < 14.0;
                        self.last_pixel_scroll = Some(now);
                        if continuous_touchpad {
                            // High-rate precision touchpad stream: direct 1:1 with zero latency
                            self.scroll_pending_dy = 0.0;
                            if with_ui(|ui| ui.handle_scroll(lx, ly, dy)) {
                                self.request_redraw_coalesced(true);
                            }
                        } else {
                            // Discrete mouse wheel notch delivered as PixelDelta on Wayland:
                            // interpolate smoothly across native refresh frames instead of teleporting!
                            if self.scroll_pending_dy.signum() != dy.signum() {
                                self.scroll_pending_dy = dy;
                            } else {
                                self.scroll_pending_dy =
                                    (self.scroll_pending_dy + dy).clamp(-1800.0, 1800.0);
                            }
                            self.scroll_pos = (lx, ly);
                            self.request_redraw_coalesced(true);
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => {
                forma_core::record_mouse_button(true, state == ElementState::Pressed);
                if state == ElementState::Pressed {
                    let (lx, ly) = self.cursor_logical;
                    let cb = with_ui(|ui| ui.handle_context_menu(lx, ly));
                    if let Some(cb) = cb {
                        cb();
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                forma_core::record_mouse_button(false, state == ElementState::Pressed);
                let (lx, ly) = self.cursor_logical;
                let sz = window.inner_size();
                let lw = sz.width as f32 / scale;
                #[cfg(not(target_os = "macos"))]
                let lh = sz.height as f32 / scale;
                match state {
                    ElementState::Pressed => {
                        // Borderless native resize edges (6px margin when not maximized; macOS uses native overlay edges)
                        #[cfg(not(target_os = "macos"))]
                        if !window.is_maximized() {
                            if let Some(rdir) = resize_direction_at(lx, ly, lw, lh) {
                                let _ = window.drag_resize_window(rdir);
                                return;
                            }
                        }
                        // Top 32px Titlebar:
                        // - Empty titlebar space initiates native OS window drag IMMEDIATELY on mouseDown
                        //   (critical for macOS `performWindowDragWithEvent:`), and double-click toggles zoom/maximize.
                        // - Interactive ticker items still navigate on single click, and drag the window once moved >= 4px.
                        let (mac_traffic_end, left_btns_end, right_btns_w) = if cfg!(target_os = "macos") {
                            (76.0_f32, 148.0_f32, 36.0_f32)
                        } else {
                            (0.0_f32, 72.0_f32, 168.0_f32)
                        };
                        if ly < 32.0 && lx >= mac_traffic_end {
                            let (overlays_empty, hit_button) = with_ui(|ui| {
                                let hit = ui.hit_test(lx, ly).is_some_and(|id| {
                                    ui.nodes.get(id).is_some_and(|n| {
                                        n.on_press.is_some()
                                            || n.on_pointer.is_some()
                                            || matches!(n.kind, NodeKind::Button(_) | NodeKind::Input(_))
                                    })
                                });
                                (ui.overlays.is_empty(), hit)
                            });
                            if !hit_button {
                                let now = Instant::now();
                                if let Some(prev) = self.last_titlebar_click.take() {
                                    if now.duration_since(prev).as_millis() <= 350 {
                                        window.set_maximized(!window.is_maximized());
                                        self.titlebar_press_origin = None;
                                        return;
                                    }
                                }
                                self.last_titlebar_click = Some(now);
                                self.titlebar_press_origin = None;
                                let _ = window.drag_window();
                                return;
                            } else if overlays_empty
                                && lx > left_btns_end
                                && lx < (lw - right_btns_w).max(left_btns_end)
                            {
                                self.titlebar_press_origin = Some((lx, ly));
                            } else {
                                self.titlebar_press_origin = None;
                            }
                        } else {
                            self.titlebar_press_origin = None;
                        }
                        let (changed, dismiss_cb) = with_ui(|ui| ui.handle_pointer_down(lx, ly));
                        if let Some(cb) = dismiss_cb {
                            cb();
                        }
                        self.drain_window_commands(event_loop);
                        if changed {
                            if let Some(w) = self.window.as_ref() {
                                w.request_redraw();
                            }
                        }
                    }
                    ElementState::Released => {
                        self.titlebar_press_origin = None;
                        let cb = with_ui(|ui| ui.handle_pointer_up(lx, ly));
                        if let Some(cb) = cb {
                            cb();
                        }
                        self.drain_window_commands(event_loop);
                        if let Some(w) = self.window.as_ref() {
                            w.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::Touch(touch) => {
                let lx = touch.location.x as f32 / scale;
                let ly = touch.location.y as f32 / scale;
                let now = Instant::now();
                let logical_w = window.inner_size().width as f32 / scale;
                match touch.phase {
                    TouchPhase::Started => {
                        if self.active_touch.is_some() {
                            return;
                        }
                        self.scroll_pending_dy = 0.0;
                        self.cursor_logical = (lx, ly);
                forma_core::record_pointer_pos(lx, ly);
                        let (changed, cb, captured) = with_ui(|ui| {
                            let (c, cb) = ui.handle_pointer_down(lx, ly);
                            (c, cb, ui.has_pointer_capture())
                        });
                        if let Some(cb) = cb {
                            cb();
                        }
                        self.active_touch = Some(TouchTrack {
                            id: touch.id,
                            start: (lx, ly),
                            last: (lx, ly),
                            last_t: now,
                            vel_y: 0.0,
                            scrolling: false,
                            on_canvas: captured,
                            swiped: false,
                        });
                        if changed {
                            window.request_redraw();
                        }
                    }
                    TouchPhase::Moved => {
                        let Some(tr) = self.active_touch.as_mut() else {
                            return;
                        };
                        if tr.id != touch.id {
                            return;
                        }
                        let dx = lx - tr.last.0;
                        let dy = ly - tr.last.1;
                        let total_dx = lx - tr.start.0;
                        let total_dy = ly - tr.start.1;
                        let dt = (now - tr.last_t).as_secs_f32().clamp(0.001, 0.1);
                        tr.last = (lx, ly);
                        tr.last_t = now;
                        self.cursor_logical = (lx, ly);
                forma_core::record_pointer_pos(lx, ly);

                        if tr.on_canvas {
                            // Drag games (`data-no-swipe` / Canvas) consume all touch strokes directly!
                            let (changed, drag_cb) = with_ui(|ui| ui.handle_pointer_move_drag(lx, ly));
                            if let Some(cb) = drag_cb {
                                cb();
                            }
                            if changed {
                                window.request_redraw();
                            }
                            return;
                        }

                        // Horizontal edge swipe to open/close mobile drawers (matches tawks swipeReveal)
                        if !tr.scrolling
                            && !tr.swiped
                            && total_dx.abs() > 44.0
                            && total_dx.abs() > total_dy.abs() * 1.35
                        {
                            let act = if total_dx > 0.0 && tr.start.0 < 48.0 {
                                Some("swipe-right")
                            } else if total_dx < 0.0 && tr.start.0 > logical_w - 48.0 {
                                Some("swipe-left")
                            } else {
                                None
                            };
                            if let Some(dir) = act {
                                tr.swiped = true;
                                let (changed, cb) = with_ui(|ui| {
                                    ui.cancel_active_press();
                                    ui.handle_key(KeyAction::GlobalKey(dir.into()))
                                });
                                if let Some(cb) = cb {
                                    cb();
                                }
                                if changed {
                                    window.request_redraw();
                                }
                                return;
                            }
                        }

                        if !tr.scrolling && (total_dy.abs() > 8.0 || (dx.abs() > 12.0 && total_dy.abs() > 4.0)) {
                            tr.scrolling = true;
                            with_ui(|ui| ui.cancel_active_press());
                        }
                        if tr.scrolling {
                            tr.vel_y = tr.vel_y * 0.65 + (dy / dt) * 0.35;
                            self.scroll_pos = (lx, ly);
                            if with_ui(|ui| ui.handle_scroll(lx, ly, dy)) {
                                window.request_redraw();
                            }
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        let Some(tr) = self.active_touch.take() else {
                            return;
                        };
                        if tr.id != touch.id {
                            self.active_touch = Some(tr);
                            return;
                        }
                        if tr.scrolling {
                            // Inject smooth inertial glide on finger release!
                            self.scroll_pos = (lx, ly);
                            self.scroll_pending_dy = (tr.vel_y * 0.22).clamp(-1400.0, 1400.0);
                            window.request_redraw();
                        } else if !tr.swiped {
                            let cb = with_ui(|ui| ui.handle_pointer_up(lx, ly));
                            if let Some(cb) = cb {
                                cb();
                            }
                            window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                forma_core::set_window_focused(focused);
                with_ui(|ui| ui.dirty = true);
                if !focused {
                    forma_core::clear_held_physical_keys();
                    forma_core::set_shift_held(false);
                    self.needs_next_frame = false;
                    window.request_redraw();
                } else {
                    window.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
                forma_core::set_shift_held(self.modifiers.shift_key());
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let phys_code = physical_code_name(&event.physical_key);
                if let Some(code) = phys_code {
                    forma_core::record_physical_key(code, event.state == ElementState::Pressed);
                }
                if event.state != ElementState::Pressed {
                    return;
                }
                let has_focus = with_ui(|ui| ui.focused_node.is_some());
                forma_core::set_text_input_focused(has_focus);

                // Game controls physical-key capture (e.g. "KeyW", "Space", "ShiftLeft", "ArrowUp"):
                if forma_core::has_physical_key_capture() {
                    if let Some(code) = phys_code {
                        if forma_core::dispatch_physical_key_capture(code) {
                            window.request_redraw();
                            return;
                        }
                    }
                }

                let ctrl = self.modifiers.control_key() || self.modifiers.super_key();
                let alt = self.modifiers.alt_key();
                let shift = self.modifiers.shift_key();
                let combo = combo_from_winit(ctrl, alt, shift, &event.logical_key);

                // Shortcut recorder capture mode: intercept ANY complete key combo before overlays/inputs!
                if forma_core::has_key_capture_handler() {
                    if let Some(c) = combo {
                        let (changed, cb) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey(c)));
                        if let Some(cb) = cb {
                            cb();
                        }
                        if changed {
                            window.request_redraw();
                        }
                    }
                    return;
                }

                // Clipboard image/file paste (Cmd+V / Ctrl+V) -> attach image or file directly when clipboard has one!
                if ctrl && !alt && !shift {
                    if let Key::Character(c) = &event.logical_key {
                        if c.eq_ignore_ascii_case("v") {
                            if let Some(path) = forma_core::try_read_clipboard_file() {
                                if forma_core::emit_dropped_file(path) {
                                    window.request_redraw();
                                    return;
                                }
                            }
                        }
                    }
                }

                let action = if ctrl && !alt && !shift && has_focus {
                    match &event.logical_key {
                        Key::Character(c) if c.eq_ignore_ascii_case("a") => Some(KeyAction::SelectAll),
                        Key::Character(c) if c.eq_ignore_ascii_case("c") => Some(KeyAction::Copy),
                        Key::Character(c) if c.eq_ignore_ascii_case("x") => Some(KeyAction::Cut),
                        Key::Character(c) if c.eq_ignore_ascii_case("v") => {
                            Some(KeyAction::Paste(forma_core::read_clipboard()))
                        }
                        Key::Named(NamedKey::Backspace) => Some(KeyAction::WordBackspace),
                        #[cfg(target_os = "macos")]
                        Key::Named(NamedKey::ArrowLeft) => Some(KeyAction::Home),
                        #[cfg(target_os = "macos")]
                        Key::Named(NamedKey::ArrowRight) => Some(KeyAction::End),
                        #[cfg(not(target_os = "macos"))]
                        Key::Named(NamedKey::ArrowLeft) => Some(KeyAction::WordLeft),
                        #[cfg(not(target_os = "macos"))]
                        Key::Named(NamedKey::ArrowRight) => Some(KeyAction::WordRight),
                        _ => combo.map(KeyAction::GlobalKey),
                    }
                } else if alt && !ctrl && !shift && has_focus {
                    match &event.logical_key {
                        Key::Named(NamedKey::ArrowLeft) => Some(KeyAction::WordLeft),
                        Key::Named(NamedKey::ArrowRight) => Some(KeyAction::WordRight),
                        Key::Named(NamedKey::Backspace) => Some(KeyAction::WordBackspace),
                        _ => combo.map(KeyAction::GlobalKey),
                    }
                } else if ctrl || alt {
                    combo.map(KeyAction::GlobalKey)
                } else {
                    match &event.logical_key {
                        Key::Named(NamedKey::Backspace) if has_focus => Some(KeyAction::Backspace),
                        Key::Named(NamedKey::Backspace) => {
                            Some(KeyAction::GlobalKey("backspace".into()))
                        }
                        Key::Named(NamedKey::Delete) => Some(KeyAction::Delete),
                        Key::Named(NamedKey::PageUp) => {
                            Some(KeyAction::GlobalKey(if shift { "Shift+PageUp" } else { "pageup" }.into()))
                        }
                        Key::Named(NamedKey::PageDown) => {
                            Some(KeyAction::GlobalKey(if shift { "Shift+PageDown" } else { "pagedown" }.into()))
                        }
                        Key::Named(NamedKey::ArrowLeft) if has_focus => Some(if shift {
                            KeyAction::SelectLeft
                        } else {
                            KeyAction::Left
                        }),
                        Key::Named(NamedKey::ArrowRight) if has_focus => Some(if shift {
                            KeyAction::SelectRight
                        } else {
                            KeyAction::Right
                        }),
                        Key::Named(NamedKey::ArrowUp) if has_focus => Some(KeyAction::Up),
                        Key::Named(NamedKey::ArrowDown) if has_focus => Some(KeyAction::Down),
                        Key::Named(NamedKey::ArrowLeft) => Some(KeyAction::GlobalKey("left".into())),
                        Key::Named(NamedKey::ArrowRight) => Some(KeyAction::GlobalKey("right".into())),
                        Key::Named(NamedKey::ArrowUp) => Some(KeyAction::GlobalKey("up".into())),
                        Key::Named(NamedKey::ArrowDown) => Some(KeyAction::GlobalKey("down".into())),
                        Key::Named(NamedKey::Home) => Some(KeyAction::Home),
                        Key::Named(NamedKey::End) => Some(KeyAction::End),
                        Key::Named(NamedKey::Enter) if has_focus => Some(if shift {
                            KeyAction::ShiftEnter
                        } else {
                            KeyAction::Enter
                        }),
                        Key::Named(NamedKey::Enter) => Some(KeyAction::GlobalKey("enter".into())),
                        Key::Named(NamedKey::Escape) => Some(KeyAction::Escape),
                        Key::Named(NamedKey::Tab) => Some(KeyAction::Tab),
                        Key::Named(NamedKey::Space) if has_focus => Some(KeyAction::Text(" ".to_string())),
                        Key::Named(NamedKey::Space) => Some(KeyAction::GlobalKey("space".into())),
                        Key::Character(c) if !has_focus => {
                            Some(KeyAction::GlobalKey(c.to_lowercase()))
                        }
                        _ => event
                            .text
                            .as_ref()
                            .filter(|s| !s.is_empty())
                            .map(|s| KeyAction::Text(s.to_string())),
                    }
                };
                if let Some(act) = action {
                    let (changed, cb) = with_ui(|ui| ui.handle_key(act));
                    if let Some(cb) = cb {
                        cb();
                    }
                    if changed {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::HoveredFile(_) => {
                if forma_core::emit_file_hover(true) {
                    window.request_redraw();
                }
            }
            WindowEvent::HoveredFileCancelled => {
                if forma_core::emit_file_hover(false) {
                    window.request_redraw();
                }
            }
            WindowEvent::DroppedFile(path) => {
                let h = forma_core::emit_file_hover(false);
                let d = forma_core::emit_dropped_file(path);
                if h || d {
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }
}

impl App {
    fn render_frame(&mut self) {
        let (Some(window), Some(gpu)) = (self.window.as_ref(), self.gpu.as_mut()) else {
            return;
        };
        self.redraw_pending = false;
        if window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(true) {
            self.needs_next_frame = false;
            return;
        }
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.needs_next_frame = false;
            return;
        }
        self.cached_size = (size.width, size.height);
        gpu.resize(size.width, size.height);

        let now = Instant::now();
        let frame_interval = self.frame_interval;
        // Avoid first-frame dt spike when waking up from idle (prevents animation/scroll lurch!)
        let dt = if self.was_animating {
            (now - self.last_frame).as_secs_f32().clamp(0.001, 0.033)
        } else {
            frame_interval.as_secs_f32().clamp(0.002, 0.017)
        };
        self.last_frame = now;
        let elapsed = (now - self.start_time).as_secs_f32();

        let scale = window.scale_factor() as f32;
        let logical_w = size.width as f32 / scale;
        let logical_h = size.height as f32 / scale;
        let is_srgb = gpu.is_srgb;
        let is_fifo = gpu.config.present_mode == wgpu::PresentMode::Fifo;

        // ── Zero-UI-Rebuild Video & Emulator Fast Path (< 0.3ms CPU per 1080p60 / 60fps emu frame!) ──
        // When nothing in the UI changed (no layout, hover, scroll, animation, or caret blink tick)
        // and only active GPU Canvas / YUV video textures updated, skip `compute_layout`, `emit_node`,
        // and `instance_buf` upload completely — upload ONLY the video/emu pixels and reuse the
        // cached GPU instance buffer!
        let (ui_dirty, ui_paint_dirty, reduced_motion_now, has_focused_input, has_particles) =
            with_ui(|ui| {
                (
                    ui.dirty,
                    ui.paint_dirty,
                    ui.reduced_motion,
                    ui.focused_node.is_some(),
                    !ui.particles.is_empty(),
                )
            });
        let caret_due = has_focused_input
            && forma_core::is_window_focused()
            && self.last_cursor_blink.elapsed() >= std::time::Duration::from_millis(480);
        let mut gif_wait: Option<std::time::Duration> = None;
        let mut used_fast_path = false;
        let has_fast_media =
            !self.images.active_canvases().is_empty() || self.images.has_touched_animated_gifs();
        if self.ui_instances_valid
            && !ui_dirty
            && !ui_paint_dirty
            && !self.was_animating
            && !has_particles
            && !caret_due
            && self.scroll_pending_dy.abs() <= 0.15
            && has_fast_media
            && !self.instances.is_empty()
            && self.last_viewport == (size.width, size.height)
            && !self.images.poll_loaded()
        {
            let mut all_ok = true;
            let mut yuv_to_upload: Option<forma_core::YuvFrame> = None;
            let active_list: Vec<(String, bool, u32, u32, u32)> =
                self.images.active_canvases().to_vec();
            for (key, was_yuv, prev_w, prev_h, prev_aspect_bits) in &active_list {
                forma_core::mark_canvas_visible(key);
                let cur_aspect_bits = forma_core::read_canvas_display_aspect(key)
                    .unwrap_or(0.0)
                    .to_bits();
                if cur_aspect_bits != *prev_aspect_bits {
                    all_ok = false;
                    break;
                }
                if *was_yuv {
                    if let Some(frame) = forma_core::read_canvas_yuv(key) {
                        if frame.w == *prev_w && frame.h == *prev_h {
                            yuv_to_upload = Some(frame);
                        } else {
                            all_ok = false;
                            break;
                        }
                    } else {
                        all_ok = false;
                        break;
                    }
                } else {
                    if forma_core::read_canvas_yuv(key).is_some() {
                        all_ok = false;
                        break;
                    }
                    if let Some((ver, cw, ch, rgba)) = forma_core::read_canvas_rgba_arc(key) {
                        if cw == *prev_w && ch == *prev_h {
                            let _ = self.images.update_canvas(key, ver, cw, ch, rgba);
                        } else {
                            all_ok = false;
                            break;
                        }
                    } else {
                        all_ok = false;
                        break;
                    }
                }
            }
            if all_ok {
                if self.images.has_touched_animated_gifs() {
                    gif_wait = self.images.advance_animated_gifs(now);
                }
                if let Some(ref yuv) = yuv_to_upload {
                    gpu.upload_yuv_frame(yuv);
                }
                for up in self.images.take_direct_uploads() {
                    if up.w == 0 || up.h == 0 || up.stride_w == 0 {
                        continue;
                    }
                    let bpr = up.stride_w * 4;
                    let req_len = (((up.h - 1) * up.stride_w + up.w) * 4) as usize;
                    if req_len <= up.data.len() {
                        gpu.queue.write_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: &gpu.image_tex,
                                mip_level: 0,
                                origin: wgpu::Origin3d {
                                    x: up.x,
                                    y: up.y,
                                    z: 0,
                                },
                                aspect: wgpu::TextureAspect::All,
                            },
                            &up.data[..req_len],
                            wgpu::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(bpr),
                                rows_per_image: Some(up.h),
                            },
                            wgpu::Extent3d {
                                width: up.w,
                                height: up.h,
                                depth_or_array_layers: 1,
                            },
                        );
                    }
                    forma_core::recycle_canvas_buffer(up.data);
                }
                used_fast_path = true;
            }
        }

        let mut reduced_motion = reduced_motion_now;
        let mut needs_next_frame = false;
        let mut scrolling_alive = false;

        if !used_fast_path {
        // Smooth exponential scroll interpolation (locked to full 60/120/165Hz monitor refresh!)
        if self.scroll_pending_dy.abs() > 0.15 {
            let step = if self.scroll_pending_dy.abs() < 0.5 {
                let s = self.scroll_pending_dy;
                self.scroll_pending_dy = 0.0;
                s
            } else {
                let factor = 1.0 - (-dt * 18.0).exp();
                let s = self.scroll_pending_dy * factor;
                self.scroll_pending_dy -= s;
                s
            };
            let (sx, sy) = self.scroll_pos;
            let moved = with_ui(|ui| ui.handle_scroll(sx, sy, step));
            if moved && self.scroll_pending_dy.abs() > 0.15 {
                scrolling_alive = true;
            } else if !moved {
                self.scroll_pending_dy = 0.0;
            }
        } else {
            self.scroll_pending_dy = 0.0;
        }

        let (rm, particles_alive) = with_ui(|ui| {
            if ui.dirty {
                compute_layout(ui, logical_w, logical_h, &self.fonts);
            }
            ui.paint_dirty = false;
            forma_core::run_frame_sync(ui, logical_w, logical_h);
            let alive = ui.step_particles(dt);
            (ui.reduced_motion, alive)
        });
        // Auto-engage reduced motion whenever the window is unfocused (e.g. running behind a game)
        // so decorative pulses/shimmers freeze completely and burn 0 GPU/CPU frames in the background.
        reduced_motion = rm || !forma_core::is_window_focused();
        self.last_cursor_blink = now;

        self.images.poll_loaded();
        self.images.begin_frame_canvases();
        self.instances.clear();
        let full_clip = [0.0, 0.0, size.width as f32, size.height as f32];
        needs_next_frame = particles_alive || scrolling_alive;

        with_ui(|ui| {
            // Prune animation states for removed nodes
            self.anims.retain(|id, _| ui.nodes.contains_key(*id));

            if let Some(root) = ui.root {
                emit_node(
                    ui,
                    root,
                    scale,
                    dt,
                    elapsed,
                    reduced_motion,
                    is_srgb,
                    &self.fonts,
                    &mut self.atlas,
                    &mut self.images,
                    &mut self.anims,
                    &mut self.instances,
                    &mut needs_next_frame,
                    full_clip,
                    false,
                    1.0,
                    (0.0, 0.0),
                    (0.0, 0.0),
                );
            }
            for &ov in &ui.overlays {
                emit_node(
                    ui,
                    ov,
                    scale,
                    dt,
                    elapsed,
                    reduced_motion,
                    is_srgb,
                    &self.fonts,
                    &mut self.atlas,
                    &mut self.images,
                    &mut self.anims,
                    &mut self.instances,
                    &mut needs_next_frame,
                    full_clip,
                    true,
                    1.0,
                    (0.0, 0.0),
                    (0.0, 0.0),
                );
            }

            // Emit live GPU particles (confetti & fireworks) on top in the same 1 draw call!
            for p in &ui.particles {
                if p.age < 0.0 {
                    continue;
                }
                let t = (p.age / p.life).clamp(0.0, 1.0);
                let fade = 1.0 - t * t;
                let mut col = color_to_f32(p.color, is_srgb);
                col[3] *= fade;
                // Confetti flutters in pseudo-3D width as it spins
                let w = if p.round {
                    p.size_w
                } else {
                    (p.size_w * (0.35 + 0.65 * (p.rot * 1.7).cos().abs())).max(2.0)
                };
                let pw = w * scale;
                let ph = p.size_h * scale;
                let r = if p.round { pw * 0.5 } else { 1.5 * scale };
                self.instances.push(QuadInstance {
                    rect: [p.x * scale - pw * 0.5, p.y * scale - ph * 0.5, pw, ph],
                    uv: [0.0; 4],
                    bg: col,
                    border_color: [0.0; 4],
                    params: [0.0, 2.0, 0.0, p.rot],
                    clip: full_clip,
                    radii: [r; 4],
                });
            }
        });

        upload_glyph_atlas_blits(&gpu.queue, &gpu.atlas_tex, &mut self.atlas);
        upload_image_atlas_blits(&gpu.queue, &gpu.image_tex, &mut self.images);

        gif_wait = self.images.advance_animated_gifs(now);
        if let Some(yuv) = self.images.take_pending_yuv() {
            gpu.upload_yuv_frame(&yuv);
        }
        let direct_uploads = self.images.take_direct_uploads();
        for up in direct_uploads {
            if up.w == 0 || up.h == 0 || up.stride_w == 0 {
                continue;
            }
            let bpr = up.stride_w * 4;
            let req_len = (((up.h - 1) * up.stride_w + up.w) * 4) as usize;
            if req_len <= up.data.len() {
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &gpu.image_tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d {
                            x: up.x,
                            y: up.y,
                            z: 0,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &up.data[..req_len],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bpr),
                        rows_per_image: Some(up.h),
                    },
                    wgpu::Extent3d {
                        width: up.w,
                        height: up.h,
                        depth_or_array_layers: 1,
                    },
                );
            }
            forma_core::recycle_canvas_buffer(up.data);
        }

        gpu.ensure_instance_cap(self.instances.len());
        if !self.instances.is_empty() {
            gpu.queue
                .write_buffer(&gpu.instance_buf, 0, bytemuck::cast_slice(&self.instances));
        }
        self.last_viewport = (size.width, size.height);
        self.ui_instances_valid = !needs_next_frame;
        } // end !used_fast_path

        let uniforms = Uniforms {
            viewport: [size.width as f32, size.height as f32],
            time: elapsed,
            reduced_motion: if reduced_motion { 1.0 } else { 0.0 },
        };
        gpu.queue
            .write_buffer(&gpu.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let frame = match gpu.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("forma_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forma_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !self.instances.is_empty() {
                pass.set_pipeline(&gpu.pipeline);
                pass.set_bind_group(0, &gpu.bind_group, &[]);
                pass.set_vertex_buffer(0, gpu.instance_buf.slice(..));
                pass.draw(0..6, 0..self.instances.len() as u32);
            }
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
        let cpu_us = now.elapsed().as_micros() as u64;
        window.pre_present_notify();
        frame.present();

        // Live video/emulator cadence telemetry (prints once every 5s only while video/canvas is active)
        if !self.images.active_canvases().is_empty() {
            self.perf_presents += 1;
            if used_fast_path {
                self.perf_fast += 1;
            } else {
                self.perf_full += 1;
            }
            self.perf_cpu_us += cpu_us;
            let el = self.perf_win.elapsed();
            if el >= std::time::Duration::from_secs(5) {
                let secs = el.as_secs_f64();
                let fps = (self.perf_presents as f64) / secs;
                let avg_ms = (self.perf_cpu_us as f64) / (self.perf_presents.max(1) as f64) / 1000.0;
                eprintln!(
                    "[video-perf] present_fps={fps:.1} fast_path={}/{} full_ui={}/{} avg_cpu={avg_ms:.2}ms",
                    self.perf_fast, self.perf_presents, self.perf_full, self.perf_presents
                );
                self.perf_win = Instant::now();
                self.perf_presents = 0;
                self.perf_fast = 0;
                self.perf_full = 0;
                self.perf_cpu_us = 0;
            }
        }

        // If a newer video/emulator frame arrived while we were presenting this frame, schedule
        // the next VSync immediately so zero 60fps frames are delayed or dropped!
        if forma_core::take_canvas_dirty() {
            if let Some(pip) = self.pip.as_ref() {
                pip.window.request_redraw();
            }
            if forma_core::is_window_focused() {
                self.request_redraw_coalesced(false);
            }
        }

        // Pace ongoing animations/scroll glide cleanly via `about_to_wait` instead of tight-looping
        // `request_redraw()` inside `RedrawRequested`.
        // Compute from frame START (`now`) so vsync-paced frames hit full 60/120Hz cleanly without
        // missing every second vsync, while occluded windows (where `present()` returns in < 2ms)
        // still pace to `frame_interval` instead of spinning at 100% CPU.
        let has_focused_input = with_ui(|ui| ui.focused_node.is_some());
        self.was_animating = needs_next_frame;
        if needs_next_frame {
            let focused = forma_core::is_window_focused();
            let finished = Instant::now();
            // When actively scrolling in a focused Fifo window (Windows DX12 / macOS Metal),
            // let native DWM/Metal VSync pace `RedrawRequested` directly at true monitor refresh
            // (60/120/165/240Hz) instead of routing through Windows' 15.6ms-quantized WaitUntil!
            if scrolling_alive && focused && is_fifo {
                self.needs_next_frame = false;
                self.request_redraw_coalesced(true);
            } else {
                self.needs_next_frame = true;
                let target_interval = if !focused {
                    std::time::Duration::from_millis(120)
                } else if scrolling_alive {
                    frame_interval
                } else {
                    frame_interval.max(std::time::Duration::from_millis(16))
                };
                let min_gap = if scrolling_alive && focused {
                    std::time::Duration::from_millis(2)
                } else {
                    std::time::Duration::from_millis(8)
                };
                self.next_anim_tick = (now + target_interval).max(finished + min_gap);
            }
        } else if let Some(gw) = gif_wait {
            if forma_core::is_window_focused() {
                self.needs_next_frame = true;
                let pace = gw.max(std::time::Duration::from_millis(33));
                self.next_anim_tick =
                    (now + pace).max(Instant::now() + std::time::Duration::from_millis(16));
            } else {
                self.needs_next_frame = false;
            }
        } else if has_focused_input && forma_core::is_window_focused() {
            self.needs_next_frame = true;
            self.next_anim_tick = Instant::now() + std::time::Duration::from_millis(250);
        } else {
            self.needs_next_frame = false;
        }
    }
}

fn monitor_frame_interval(window: &Window) -> std::time::Duration {
    let mhz = window
        .current_monitor()
        .and_then(|m| m.refresh_rate_millihertz())
        .unwrap_or(60_000)
        .clamp(30_000, 360_000);
    std::time::Duration::from_nanos(1_000_000_000_000u64 / (mhz as u64))
}

#[allow(dead_code)]
fn capture_offscreen_png(
    gpu: &GpuState,
    instances: &[QuadInstance],
    width: u32,
    height: u32,
    path: &str,
) -> Result<(), String> {
    let format = gpu.config.format;
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_screenshot_tex"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

    let unpadded_bpr = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let buf_size = (padded_bpr as u64) * (height as u64);

    let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_screenshot_staging"),
        size: buf_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("forma_screenshot_encoder"),
        });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forma_screenshot_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        if !instances.is_empty() {
            pass.set_pipeline(&gpu.pipeline);
            pass.set_bind_group(0, &gpu.bind_group, &[]);
            pass.set_vertex_buffer(0, gpu.instance_buf.slice(..));
            pass.draw(0..6, 0..instances.len() as u32);
        }
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:?}"))?;

    let mapped = slice.get_mapped_range();
    let is_bgra = matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        let src_row = &mapped[(y * padded_bpr) as usize..(y * padded_bpr + unpadded_bpr) as usize];
        let dst_row = &mut rgba[(y * unpadded_bpr) as usize..((y + 1) * unpadded_bpr) as usize];
        if is_bgra {
            for x in 0..width as usize {
                let i = x * 4;
                dst_row[i] = src_row[i + 2];
                dst_row[i + 1] = src_row[i + 1];
                dst_row[i + 2] = src_row[i];
                dst_row[i + 3] = 255;
            }
        } else {
            dst_row.copy_from_slice(src_row);
            for x in 0..width as usize {
                dst_row[x * 4 + 3] = 255;
            }
        }
    }
    drop(mapped);
    staging.unmap();

    image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8)
        .map_err(|e| e.to_string())
}

fn color_to_f32(c: Color, is_srgb: bool) -> [f32; 4] {
    let mut r = c.r as f32 / 255.0;
    let mut g = c.g as f32 / 255.0;
    let mut b = c.b as f32 / 255.0;
    if is_srgb {
        r = srgb_to_linear(r);
        g = srgb_to_linear(g);
        b = srgb_to_linear(b);
    }
    [r, g, b, c.a as f32 / 255.0]
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn intersect_clip(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

#[allow(clippy::too_many_arguments)]
fn emit_node(
    tree: &UiTree,
    id: NodeId,
    scale: f32,
    dt: f32,
    elapsed: f32,
    reduced_motion: bool,
    is_srgb: bool,
    fonts: &FontSet,
    atlas: &mut GlyphAtlas,
    images: &mut ImageAtlas,
    anims: &mut HashMap<NodeId, AnimState>,
    out: &mut Vec<QuadInstance>,
    needs_next_frame: &mut bool,
    clip: [f32; 4],
    is_overlay_root: bool,
    parent_opacity: f32,
    parent_layout_origin: (f32, f32),
    parent_visual_delta: (f32, f32),
) {
    let Some(node) = tree.nodes.get(id) else {
        return;
    };
    if !is_overlay_root
        && matches!(node.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. })
    {
        return;
    }

    let r = node.rect;
    let s = node.style;

    // Fast frustum/clip culling for scrolled off-screen subtrees (e.g. 200-row NHL play-by-play / boxscore):
    // skips text shaping, image downloads, and GPU quad emission for nodes well outside the clip rect.
    if !is_overlay_root
        && !matches!(node.kind, NodeKind::Slot)
        && clip[2] > clip[0]
        && clip[3] > clip[1]
        && r.w > 0.0
        && r.h > 0.0
        && s.loop_anim == LoopAnim::None
    {
        let cull_margin = 200.0 * scale;
        let est_x = (r.x + parent_visual_delta.0 + node.translate_x) * scale;
        let est_y = (r.y + parent_visual_delta.1 + node.translate_y) * scale;
        let est_w = r.w * scale;
        let est_h = r.h * scale;
        if est_y + est_h < clip[1] - cull_margin
            || est_y > clip[3] + cull_margin
            || est_x + est_w < clip[0] - cull_margin
            || est_x > clip[2] + cull_margin
        {
            return;
        }
    }

    // Parent-relative coordinates stay invariant during parent scroll, so toggle thumbs & sliders
    // slide smoothly inside their track with ZERO scroll lag or rubber-banding!
    let target_rel_x = r.x - parent_layout_origin.0;
    let target_rel_y = r.y - parent_layout_origin.1;
    let target_w = r.w;
    let target_h = r.h;

    let target_bg = color_to_f32(s.bg, is_srgb);
    let target_border = color_to_f32(s.border_color, is_srgb);
    let target_fg = color_to_f32(s.color, is_srgb);
    let target_glow_r = if s.glow_color.a > 0 { s.glow_radius } else { 0.0 };

    // Determine effective entrance animation (explicit `enter:`, or automatic for Popovers/Overlays).
    let effective_enter = if s.enter_anim != EnterAnim::None {
        s.enter_anim
    } else if is_overlay_root {
        match &node.kind {
            NodeKind::Popover { side, .. } => match side {
                forma_core::tree::PopoverSide::Top => EnterAnim::SlideUp,
                forma_core::tree::PopoverSide::Bottom => EnterAnim::SlideDown,
                forma_core::tree::PopoverSide::Left => EnterAnim::SlideLeft,
                forma_core::tree::PopoverSide::Right => EnterAnim::SlideRight,
                forma_core::tree::PopoverSide::Cursor => EnterAnim::Pop,
            },
            NodeKind::Overlay { .. } => EnterAnim::Pop,
            _ => EnterAnim::None,
        }
    } else {
        EnterAnim::None
    };

    let want_anim = !reduced_motion && (s.animate_ms > 0.0 || effective_enter != EnterAnim::None);
    let is_scroll = matches!(node.kind, NodeKind::Scroll { .. });

    let (
        eff_bg,
        eff_border,
        eff_fg,
        mut eff_scale,
        mut eff_opacity,
        eff_glow_r,
        eff_rel_x,
        eff_rel_y,
        eff_w,
        eff_h,
        mut eff_rot,
        eff_translate_y,
        enter_dx,
        mut enter_dy,
    ) = if want_anim {
        let entry = anims.entry(id).or_insert(AnimState {
            bg: target_bg,
            border: target_border,
            fg: target_fg,
            scale: s.scale,
            opacity: s.opacity,
            glow_r: target_glow_r,
            rel_x: target_rel_x,
            rel_y: target_rel_y,
            w: target_w,
            h: target_h,
            rotation: s.rotation,
            translate_y: node.translate_y,
            enter_age: 0.0,
        });

        let mut still_moving = false;
        let smooth_sibling_shift =
            tree.drag_translate_node.is_some() && tree.drag_translate_node != Some(id);
        if s.animate_ms > 0.0 {
            let k = 1.0 - (-dt * (6000.0 / s.animate_ms.max(16.0))).exp();
            entry.bg = lerp_v4(entry.bg, target_bg, k);
            entry.border = lerp_v4(entry.border, target_border, k);
            entry.fg = lerp_v4(entry.fg, target_fg, k);
            entry.scale = lerp_f32(entry.scale, s.scale, k);
            entry.opacity = lerp_f32(entry.opacity, s.opacity, k);
            entry.glow_r = lerp_f32(entry.glow_r, target_glow_r, k);
            entry.rotation = lerp_f32(entry.rotation, s.rotation, k);
            if smooth_sibling_shift {
                entry.translate_y = lerp_f32(entry.translate_y, node.translate_y, k);
            } else {
                entry.translate_y = node.translate_y;
            }

            // Snap large layout jumps (e.g. window resize or initial mount) instead of flying across screen
            if is_scroll
                || (entry.rel_x - target_rel_x).abs() > 360.0
                || (entry.rel_y - target_rel_y).abs() > 360.0
            {
                entry.rel_x = target_rel_x;
                entry.rel_y = target_rel_y;
            } else {
                entry.rel_x = lerp_f32(entry.rel_x, target_rel_x, k);
                entry.rel_y = lerp_f32(entry.rel_y, target_rel_y, k);
            }
            if is_scroll
                || (entry.w - target_w).abs() > 480.0
                || (entry.h - target_h).abs() > 480.0
            {
                entry.w = target_w;
                entry.h = target_h;
            } else {
                entry.w = lerp_f32(entry.w, target_w, k);
                entry.h = lerp_f32(entry.h, target_h, k);
            }

            let prop_moving = !approx_eq_v4(entry.bg, target_bg)
                || !approx_eq_v4(entry.border, target_border)
                || !approx_eq_v4(entry.fg, target_fg)
                || (entry.scale - s.scale).abs() > 0.001
                || (entry.opacity - s.opacity).abs() > 0.002
                || (entry.glow_r - target_glow_r).abs() > 0.05
                || (entry.rotation - s.rotation).abs() > 0.003
                || (smooth_sibling_shift && (entry.translate_y - node.translate_y).abs() > 0.25)
                || (entry.rel_x - target_rel_x).abs() > 0.25
                || (entry.rel_y - target_rel_y).abs() > 0.25
                || (entry.w - target_w).abs() > 0.25
                || (entry.h - target_h).abs() > 0.25;
            if prop_moving {
                still_moving = true;
            } else {
                entry.bg = target_bg;
                entry.border = target_border;
                entry.fg = target_fg;
                entry.scale = s.scale;
                entry.opacity = s.opacity;
                entry.glow_r = target_glow_r;
                entry.rotation = s.rotation;
                entry.translate_y = node.translate_y;
                entry.rel_x = target_rel_x;
                entry.rel_y = target_rel_y;
                entry.w = target_w;
                entry.h = target_h;
            }
        } else {
            entry.bg = target_bg;
            entry.border = target_border;
            entry.fg = target_fg;
            entry.scale = s.scale;
            entry.opacity = s.opacity;
            entry.glow_r = target_glow_r;
            entry.rotation = s.rotation;
            entry.translate_y = node.translate_y;
            entry.rel_x = target_rel_x;
            entry.rel_y = target_rel_y;
            entry.w = target_w;
            entry.h = target_h;
        }

        let mut e_dx = 0.0f32;
        let mut e_dy = 0.0f32;
        let mut e_scale = 1.0f32;
        let mut e_op = 1.0f32;
        if effective_enter != EnterAnim::None && !is_screenshot_mode() {
            let dur_s = (if s.animate_ms > 0.0 { s.animate_ms } else { 155.0 } / 1000.0).max(0.08);
            if entry.enter_age < dur_s {
                entry.enter_age = (entry.enter_age + dt.min(0.05)).min(dur_s);
                let raw_t = (entry.enter_age / dur_s).clamp(0.0, 1.0);
                // Smooth cubic ease-out (`1 - (1 - t)^3`) matching shadcn/Svelte popovers & toasts
                let inv = 1.0 - raw_t;
                let eased = 1.0 - inv * inv * inv;
                e_op = eased;
                match effective_enter {
                    EnterAnim::Pop => {
                        e_scale = 0.96 + 0.04 * eased;
                    }
                    EnterAnim::SlideUp => {
                        e_dy = (1.0 - eased) * 8.0;
                        e_scale = 0.96 + 0.04 * eased;
                    }
                    EnterAnim::SlideDown => {
                        e_dy = -(1.0 - eased) * 8.0;
                        e_scale = 0.96 + 0.04 * eased;
                    }
                    EnterAnim::SlideLeft => {
                        e_dx = (1.0 - eased) * 12.0;
                        e_scale = 0.97 + 0.03 * eased;
                    }
                    EnterAnim::SlideRight => {
                        e_dx = -(1.0 - eased) * 10.0;
                        e_scale = 0.97 + 0.03 * eased;
                    }
                    EnterAnim::None => {}
                }
                if entry.enter_age < dur_s {
                    still_moving = true;
                }
            }
        }

        if still_moving {
            *needs_next_frame = true;
        }
        (
            entry.bg,
            entry.border,
            entry.fg,
            entry.scale * e_scale,
            entry.opacity * e_op,
            entry.glow_r,
            entry.rel_x,
            entry.rel_y,
            entry.w,
            entry.h,
            entry.rotation,
            entry.translate_y,
            e_dx,
            e_dy,
        )
    } else {
        (
            target_bg,
            target_border,
            target_fg,
            s.scale,
            s.opacity,
            target_glow_r,
            target_rel_x,
            target_rel_y,
            target_w,
            target_h,
            s.rotation,
            node.translate_y,
            0.0,
            0.0,
        )
    };

    // Continuous GPU loop animations (`animate-pulse`, `animate-spin`, `animate-ping`, `animate-bounce`)
    let gpu_pulse_leaf = !reduced_motion
        && s.loop_anim == LoopAnim::Pulse
        && s.effect == FxKind::None
        && node.children.is_empty();
    if !reduced_motion && s.loop_anim != LoopAnim::None && !gpu_pulse_leaf {
        match s.loop_anim {
            LoopAnim::None => {}
            LoopAnim::Pulse => {
                let wave = 0.5 + 0.5 * (elapsed * 3.5).sin();
                eff_opacity *= 0.42 + 0.58 * wave;
            }
            LoopAnim::Spin => {
                eff_rot += elapsed * std::f32::consts::TAU;
            }
            LoopAnim::Ping => {
                let wave = (elapsed * 4.0).sin().max(0.0);
                eff_scale *= 1.0 + 0.16 * wave;
                eff_opacity *= 0.55 + 0.45 * (1.0 - wave * 0.5);
            }
            LoopAnim::Bounce(delay_ms) => {
                let period = 0.9f32;
                let phase = ((elapsed - (delay_ms as f32) * 0.001).rem_euclid(period)) / period;
                if phase < 0.55 {
                    let s_val = (phase / 0.55 * std::f32::consts::PI).sin();
                    enter_dy -= 4.5 * s_val * s_val;
                }
            }
            LoopAnim::Wiggle => {
                let phase = r.y * 0.045 + r.x * 0.017;
                let deg = if r.w < 96.0 { 1.35f32 } else { 0.8f32 };
                eff_rot += (elapsed * 11.2 + phase).sin() * deg.to_radians();
            }
        }
    }

    let eff_opacity = eff_opacity * parent_opacity * node.opacity_override.unwrap_or(1.0);

    let draw_x =
        parent_layout_origin.0 + eff_rel_x + parent_visual_delta.0 + enter_dx + node.translate_x;
    let draw_y =
        parent_layout_origin.1 + eff_rel_y + parent_visual_delta.1 + enter_dy + eff_translate_y;
    let node_visual_delta = (draw_x - r.x, draw_y - r.y);

    // Apply transform scale around node center (plus per-node `scale_y` for Solari split-flap folding!)
    let node_sy = node.scale_y.clamp(0.02, 2.0);
    let cx = (draw_x + eff_w * 0.5) * scale;
    let cy = (draw_y + eff_h * 0.5) * scale;
    let sw = eff_w * scale * eff_scale;
    let sh = eff_h * scale * eff_scale * node_sy;
    let sx = cx - sw * 0.5;
    let sy = cy - sh * 0.5;
    let node_clip = [sx, sy, sx + sw, sy + sh];
    let quad_start = out.len();

    if !matches!(node.kind, NodeKind::Slot) {
        let glow_px = eff_glow_r * scale;
        let glow_pad = glow_px * 1.5;
        let expanded_clip = [
            sx - glow_pad,
            sy - glow_pad,
            sx + sw + glow_pad,
            sy + sh + glow_pad,
        ];
        let vis = intersect_clip(expanded_clip, clip);
        if vis[2] <= vis[0] || vis[3] <= vis[1] {
            return;
        }

        // Keep ticking vsync only while a CPU-side loop anim or WGSL effect is visible.
        // Leaf `LoopAnim::Pulse` runs purely on the GPU via `u.time` (`fx_id = 6.0`) so it
        // NEVER disables the zero-UI-rebuild 60fps video/emulator fast path!
        if !reduced_motion
            && (s.effect != FxKind::None || (s.loop_anim != LoopAnim::None && !gpu_pulse_leaf))
        {
            *needs_next_frame = true;
        }
        let quad_fx_id = if gpu_pulse_leaf { 6.0 } else { s.effect.as_id() };

        let mut bg = eff_bg;
        bg[3] *= eff_opacity;
        let mut border = eff_border;
        border[3] *= eff_opacity;
        let glow_col = color_to_f32(s.glow_color, is_srgb);

        let bw_t = s.border_widths.top * scale;
        let bw_r = s.border_widths.right * scale;
        let bw_b = s.border_widths.bottom * scale;
        let bw_l = s.border_widths.left * scale;
        let has_any_border = (bw_t > 0.0 || bw_r > 0.0 || bw_b > 0.0 || bw_l > 0.0) && border[3] > 0.0;
        let uniform_border =
            (bw_t - bw_r).abs() < 0.01 && (bw_r - bw_b).abs() < 0.01 && (bw_b - bw_l).abs() < 0.01;
        let radii_px = [
            s.radius.tl * scale * eff_scale,
            s.radius.tr * scale * eff_scale,
            s.radius.br * scale * eff_scale,
            s.radius.bl * scale * eff_scale,
        ];
        let has_radius = radii_px[0] > 0.5 || radii_px[1] > 0.5 || radii_px[2] > 0.5 || radii_px[3] > 0.5;

        if (bg[3] > 0.0 || has_any_border || glow_px > 0.5 || s.effect != FxKind::None)
            && sw > 0.0
            && sh > 0.0
        {
            if !has_any_border || uniform_border {
                let bw_eff = if has_any_border { bw_t } else { 0.0 };
                out.push(QuadInstance {
                    rect: [
                        sx - glow_pad,
                        sy - glow_pad,
                        sw + glow_pad * 2.0,
                        sh + glow_pad * 2.0,
                    ],
                    uv: [glow_col[0], glow_col[1], glow_col[2], glow_px],
                    bg,
                    border_color: border,
                    params: [
                        if s.border_dashed { -bw_eff } else { bw_eff },
                        0.0,
                        quad_fx_id,
                        0.0,
                    ],
                    clip,
                    radii: radii_px,
                });
            } else if has_radius && bg[3] > 0.0 && (bw_t > 0.0 && bw_r > 0.0 && bw_b > 0.0 && bw_l > 0.0) {
                // Curved asymmetric border (e.g. `rounded-lg border border-l-5`): outer SDF border + inset inner fill
                out.push(QuadInstance {
                    rect: [
                        sx - glow_pad,
                        sy - glow_pad,
                        sw + glow_pad * 2.0,
                        sh + glow_pad * 2.0,
                    ],
                    uv: [glow_col[0], glow_col[1], glow_col[2], glow_px],
                    bg: border,
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 0.0, 0.0],
                    clip,
                    radii: radii_px,
                });
                let iw = (sw - bw_l - bw_r).max(0.0);
                let ih = (sh - bw_t - bw_b).max(0.0);
                if iw > 0.5 && ih > 0.5 {
                    out.push(QuadInstance {
                        rect: [sx + bw_l, sy + bw_t, iw, ih],
                        uv: [0.0; 4],
                        bg,
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, s.effect.as_id(), 0.0],
                        clip,
                        radii: [
                            (radii_px[0] - bw_l.max(bw_t)).max(0.0),
                            (radii_px[1] - bw_r.max(bw_t)).max(0.0),
                            (radii_px[2] - bw_r.max(bw_b)).max(0.0),
                            (radii_px[3] - bw_l.max(bw_b)).max(0.0),
                        ],
                    });
                }
            } else {
                // Fill quad first (no uniform border), then crisp per-side border strips
                if bg[3] > 0.0 || glow_px > 0.5 || s.effect != FxKind::None {
                    out.push(QuadInstance {
                        rect: [
                            sx - glow_pad,
                            sy - glow_pad,
                            sw + glow_pad * 2.0,
                            sh + glow_pad * 2.0,
                        ],
                        uv: [glow_col[0], glow_col[1], glow_col[2], glow_px],
                        bg,
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, s.effect.as_id(), 0.0],
                        clip,
                        radii: radii_px,
                    });
                }
                let mut push_edge = |ex: f32, ey: f32, ew: f32, eh: f32| {
                    if ew > 0.0 && eh > 0.0 {
                        out.push(QuadInstance {
                            rect: [ex, ey, ew, eh],
                            uv: [0.0; 4],
                            bg: border,
                            border_color: [0.0; 4],
                            params: [0.0; 4],
                            clip,
                            radii: [0.0; 4],
                        });
                    }
                };
                if bw_t > 0.0 {
                    push_edge(sx, sy, sw, bw_t.max(1.0));
                }
                if bw_b > 0.0 {
                    let h = bw_b.max(1.0);
                    push_edge(sx, sy + sh - h, sw, h);
                }
                if bw_l > 0.0 {
                    push_edge(sx, sy, bw_l.max(1.0), sh);
                }
                if bw_r > 0.0 {
                    let w = bw_r.max(1.0);
                    push_edge(sx + sw - w, sy, w, sh);
                }
            }
        }

        let mut text_col = eff_fg;
        text_col[3] *= eff_opacity;

        match &node.kind {
            NodeKind::Image(src) => {
                if sw > 0.0 && sh > 0.0 {
                    // Full-bleed `object-cover` for avatars (rounded-square or circular) AND clipped news/media banners,
                    // while preserving `object-contain` for small logos/icons (`<= 44px`, zero radius).
                    let is_avatar_src = src.contains("/avatars/") || src.starts_with("avatar://");
                    let is_cover = is_avatar_src
                        || (s.radius.tl >= 4.0 && (sw - sh).abs() <= 2.0)
                        || s.radius.tl >= sw.min(sh) * 0.35
                        || (s.overflow == Overflow::Clip && sw > 44.0 && sh > 44.0);
                    let target_w = sw.round().max(1.0) as u32;
                    let target_h = sh.round().max(1.0) as u32;
                    if let Some(ci) = images.get_or_load_fitted(src, target_w, target_h, is_cover) {
                        let (dx, dy, dw, dh, uv) = if is_cover && ci.w == target_w && ci.h == target_h
                        {
                            // Exact 1:1 physical pixel cover — zero UV crop smear, zero GPU resampling!
                            (sx.round(), sy.round(), ci.w as f32, ci.h as f32, ci.uv)
                        } else if is_cover {
                            let img_aspect = (ci.w.max(1) as f32) / (ci.h.max(1) as f32);
                            let box_aspect = sw / sh;
                            let [mut u0, mut v0, mut u1, mut v1] = ci.uv;
                            if img_aspect > box_aspect {
                                let keep = box_aspect / img_aspect;
                                let span = u1 - u0;
                                let trim = span * (1.0 - keep) * 0.5;
                                u0 += trim;
                                u1 -= trim;
                            } else if img_aspect < box_aspect {
                                let keep = img_aspect / box_aspect;
                                let span = v1 - v0;
                                let trim = span * (1.0 - keep) * 0.5;
                                v0 += trim;
                                v1 -= trim;
                            }
                            (sx.round(), sy.round(), sw.round().max(1.0), sh.round().max(1.0), [u0, v0, u1, v1])
                        } else if ci.w <= target_w && ci.h <= target_h && (ci.w == target_w || ci.h == target_h) {
                            // Exact 1:1 physical pixel contain — draw at exact rasterized `(ci.w, ci.h)` centered!
                            let dw = ci.w as f32;
                            let dh = ci.h as f32;
                            (
                                (sx + (sw - dw) * 0.5).round(),
                                (sy + (sh - dh) * 0.5).round(),
                                dw,
                                dh,
                                ci.uv,
                            )
                        } else {
                            let img_aspect = (ci.w.max(1) as f32) / (ci.h.max(1) as f32);
                            let box_aspect = sw / sh;
                            let (dw, dh) = if img_aspect > box_aspect {
                                (sw, sw / img_aspect)
                            } else {
                                (sh * img_aspect, sh)
                            };
                            (
                                (sx + (sw - dw) * 0.5).round(),
                                (sy + (sh - dh) * 0.5).round(),
                                dw.round().max(1.0),
                                dh.round().max(1.0),
                                ci.uv,
                            )
                        };

                        out.push(QuadInstance {
                            rect: [dx, dy, dw, dh],
                            uv,
                            bg: [1.0, 1.0, 1.0, eff_opacity],
                            border_color: border,
                            params: [s.border_width * scale, 3.0, 0.0, 0.0],
                            clip,
                            radii: [
                                s.radius.tl * scale * eff_scale,
                                s.radius.tr * scale * eff_scale,
                                s.radius.br * scale * eff_scale,
                                s.radius.bl * scale * eff_scale,
                            ],
                        });
                    } else if sw > 40.0 && sh > 40.0 {
                        let mut ph = color_to_f32(Color::rgba(255, 255, 255, 12), is_srgb);
                        ph[3] *= eff_opacity;
                        out.push(QuadInstance {
                            rect: [sx, sy, sw, sh],
                            uv: [0.0; 4],
                            bg: ph,
                            border_color: color_to_f32(Color::rgba(255, 255, 255, 22), is_srgb),
                            params: [1.0 * scale, 0.0, 0.0, 0.0],
                            clip,
                            radii: [
                                s.radius.tl * scale * eff_scale,
                                s.radius.tr * scale * eff_scale,
                                s.radius.br * scale * eff_scale,
                                s.radius.bl * scale * eff_scale,
                            ],
                        });
                    }
                }
            }
            NodeKind::Canvas { key, .. } => {
                if sw > 0.0 && sh > 0.0 {
                    forma_core::mark_canvas_visible(key);
                    if let Some(yuv) = forma_core::read_canvas_yuv(key) {
                        let cw = yuv.w;
                        let ch = yuv.h;
                        let (qx, qy, qw, qh) = if matches!(s.w, forma_core::Size::Fill)
                            && matches!(s.h, forma_core::Size::Fill)
                            && cw > 0
                            && ch > 0
                        {
                            let tex_aspect = forma_core::read_canvas_display_aspect(key)
                                .filter(|&a| a.is_finite() && a > 0.1)
                                .unwrap_or_else(|| cw as f32 / ch as f32);
                            let box_aspect = sw / sh;
                            if box_aspect > tex_aspect {
                                let w_fit = sh * tex_aspect;
                                (sx + (sw - w_fit) * 0.5, sy, w_fit, sh)
                            } else {
                                let h_fit = sw / tex_aspect;
                                (sx, sy + (sh - h_fit) * 0.5, sw, h_fit)
                            }
                        } else {
                            (sx, sy, sw, sh)
                        };
                        images.record_yuv_canvas(key, yuv);
                        out.push(QuadInstance {
                            rect: [qx, qy, qw, qh],
                            uv: [0.0, 0.0, 1.0, 1.0],
                            bg: [1.0, 1.0, 1.0, eff_opacity],
                            border_color: border,
                            params: [s.border_width * scale, 4.0, if is_srgb { 1.0 } else { 0.0 }, 0.0],
                            clip,
                            radii: [
                                s.radius.tl * scale * eff_scale,
                                s.radius.tr * scale * eff_scale,
                                s.radius.br * scale * eff_scale,
                                s.radius.bl * scale * eff_scale,
                            ],
                        });
                    } else if let Some((ver, cw, ch, rgba)) = forma_core::read_canvas_rgba_arc(key) {
                        images.record_rgba_canvas(key, cw, ch);
                        if let Some(ci) = images.update_canvas(key, ver, cw, ch, rgba) {
                            let (qx, qy, qw, qh) = if matches!(s.w, forma_core::Size::Fill)
                                && matches!(s.h, forma_core::Size::Fill)
                                && cw > 0
                                && ch > 0
                            {
                                let tex_aspect = forma_core::read_canvas_display_aspect(key)
                                    .filter(|&a| a.is_finite() && a > 0.1)
                                    .unwrap_or_else(|| cw as f32 / ch as f32);
                                let box_aspect = sw / sh;
                                if box_aspect > tex_aspect {
                                    let w_fit = sh * tex_aspect;
                                    (sx + (sw - w_fit) * 0.5, sy, w_fit, sh)
                                } else {
                                    let h_fit = sw / tex_aspect;
                                    (sx, sy + (sh - h_fit) * 0.5, sw, h_fit)
                                }
                            } else {
                                (sx, sy, sw, sh)
                            };
                            out.push(QuadInstance {
                                rect: [qx, qy, qw, qh],
                                uv: ci.uv,
                                bg: [1.0, 1.0, 1.0, eff_opacity],
                                border_color: border,
                                params: [s.border_width * scale, 3.0, 0.0, 0.0],
                                clip,
                                radii: [
                                    s.radius.tl * scale * eff_scale,
                                    s.radius.tr * scale * eff_scale,
                                    s.radius.br * scale * eff_scale,
                                    s.radius.bl * scale * eff_scale,
                                ],
                            });
                        }
                    }
                }
            }
            NodeKind::Icon(icon_name) => {
                let pad_l = s.pad.left * scale * eff_scale;
                let pad_t = s.pad.top * scale * eff_scale;
                let inner_w = (sw - s.pad.horizontal() * scale * eff_scale).max(8.0);
                let inner_h = (sh - s.pad.vertical() * scale * eff_scale).max(8.0);
                let icon_px = inner_w.min(inner_h).round().max(8.0) as u32;
                if let Some(cg) = atlas.get_or_rasterize_icon(icon_name, icon_px) {
                    let ix = (sx + pad_l + (inner_w - cg.w) * 0.5).round();
                    let iy = (sy + pad_t + (inner_h - cg.h) * 0.5).round();
                    out.push(QuadInstance {
                        rect: [ix, iy, cg.w, cg.h],
                        uv: cg.uv,
                        bg: text_col,
                        border_color: [0.0; 4],
                        params: [0.0, 1.0, 0.0, 0.0],
                        clip,
                        radii: [0.0; 4],
                    });
                }
            }
            NodeKind::Text(txt) => {
                let pad_l = s.pad.left * scale * eff_scale;
                let pad_r = s.pad.right * scale * eff_scale;
                let pad_t = s.pad.top * scale * eff_scale;
                let pad_b = s.pad.bottom * scale * eff_scale;
                let inner_w = (sw - pad_l - pad_r).max(0.0);
                let inner_h = (sh - pad_t - pad_b).max(0.0);
                let fpx = s.font_size * scale * eff_scale;
                let tpx = s.tracking * scale * eff_scale;
                if node.wrapped_lines.len() > 1 {
                    let (_, line_h) = fonts.measure(
                        "Mg",
                        s.font_size,
                        s.font_weight,
                        s.font_family,
                        s.tracking,
                    );
                    let step = s
                        .line_height
                        .unwrap_or(line_h + 0.9)
                        * scale
                        * eff_scale;
                    let line_y_off = if let Some(lh) = s.line_height {
                        ((lh - line_h) * 0.5 * scale * eff_scale).max(0.0)
                    } else {
                        0.0
                    };
                    let mut ty = sy + pad_t + line_y_off;
                    for line in &node.wrapped_lines {
                        if ty + step >= clip[1] && ty <= clip[3] {
                            let tx = match s.justify {
                                forma_core::Justify::Center => {
                                    let (lw, _) = fonts.measure(line, fpx, s.font_weight, s.font_family, tpx);
                                    sx + pad_l + (inner_w - lw).max(0.0) * 0.5
                                }
                                forma_core::Justify::End => {
                                    let (lw, _) = fonts.measure(line, fpx, s.font_weight, s.font_family, tpx);
                                    sx + sw - pad_r - lw
                                }
                                _ => sx + pad_l,
                            };
                            emit_text(
                                out,
                                fonts,
                                atlas,
                                images,
                                line,
                                tx,
                                ty,
                                fpx,
                                s.font_weight,
                                s.font_family,
                                tpx,
                                text_col,
                                clip,
                            );
                            if (s.underline || s.strikethrough) && !line.is_empty() {
                                let (lw, lh) = fonts.measure(line, fpx, s.font_weight, s.font_family, tpx);
                                let line_h = (1.0 * scale * eff_scale).max(1.0);
                                if s.underline {
                                    let uy = (ty + lh - 1.5 * scale * eff_scale).round();
                                    out.push(QuadInstance {
                                        rect: [tx, uy, lw, line_h],
                                        uv: [0.0; 4],
                                        bg: text_col,
                                        border_color: [0.0; 4],
                                        params: [0.0; 4],
                                        clip,
                                        radii: [0.0; 4],
                                    });
                                }
                                if s.strikethrough {
                                    let sy_line = (ty + lh * 0.52).round();
                                    out.push(QuadInstance {
                                        rect: [tx, sy_line, lw, line_h],
                                        uv: [0.0; 4],
                                        bg: text_col,
                                        border_color: [0.0; 4],
                                        params: [0.0; 4],
                                        clip,
                                        radii: [0.0; 4],
                                    });
                                }
                            }
                        }
                        ty += step;
                    }
                } else {
                    let (mut tw, th) = fonts.measure(txt, fpx, s.font_weight, s.font_family, tpx);
                    let mut display_txt = std::borrow::Cow::Borrowed(txt.as_str());
                    if s.overflow == forma_core::Overflow::Clip
                        && inner_w > 4.0
                        && tw > inner_w + 0.5
                    {
                        let ell = "…";
                        let (ew, _) =
                            fonts.measure(ell, fpx, s.font_weight, s.font_family, tpx);
                        if inner_w <= ew {
                            display_txt = std::borrow::Cow::Borrowed(ell);
                            tw = ew;
                        } else {
                            let fam_u8 = match s.font_family {
                                FontFamily::Sans => 0,
                                FontFamily::Brand => 1,
                                FontFamily::Mono => 2,
                            };
                            let thash = shape_cache_hash(
                                txt,
                                (fpx * 10.0).round().max(10.0) as u32,
                                quantize_weight(s.font_weight),
                                fam_u8,
                                (tpx * 100.0).round() as i32,
                            );
                            let wkey = (inner_w * 2.0).round() as u32;
                            let cached_trunc = fonts
                                .truncate_cache
                                .borrow()
                                .get(&(thash, wkey))
                                .cloned();
                            if let Some((trunc_s, cw)) = cached_trunc {
                                tw = cw;
                                display_txt = std::borrow::Cow::Owned(trunc_s);
                            } else {
                                let chars: Vec<(usize, char)> = txt.char_indices().collect();
                                let mut lo = 0usize;
                                let mut hi = chars.len();
                                while lo < hi {
                                    let mid = (lo + hi + 1) / 2;
                                    let byte_end = if mid == chars.len() {
                                        txt.len()
                                    } else {
                                        chars[mid].0
                                    };
                                    let cand = format!("{}{ell}", txt[..byte_end].trim_end());
                                    let (cw, _) = fonts.measure(
                                        &cand,
                                        fpx,
                                        s.font_weight,
                                        s.font_family,
                                        tpx,
                                    );
                                    if cw <= inner_w {
                                        lo = mid;
                                    } else {
                                        hi = mid - 1;
                                    }
                                }
                                let byte_end = if lo == chars.len() {
                                    txt.len()
                                } else {
                                    chars[lo].0
                                };
                                let truncated = format!("{}{ell}", txt[..byte_end].trim_end());
                                let (cw, _) = fonts.measure(
                                    &truncated,
                                    fpx,
                                    s.font_weight,
                                    s.font_family,
                                    tpx,
                                );
                                let mut tc = fonts.truncate_cache.borrow_mut();
                                if tc.len() > 2048 {
                                    tc.clear();
                                }
                                tc.insert((thash, wkey), (truncated.clone(), cw));
                                tw = cw;
                                display_txt = std::borrow::Cow::Owned(truncated);
                            }
                        }
                    }
                    let tx = match s.justify {
                        forma_core::Justify::Center => sx + pad_l + (inner_w - tw).max(0.0) * 0.5,
                        forma_core::Justify::End => sx + sw - pad_r - tw,
                        _ => sx + pad_l,
                    };
                    let ty = match s.align {
                        forma_core::Align::Center => sy + pad_t + (inner_h - th).max(0.0) * 0.5,
                        forma_core::Align::End => sy + sh - pad_b - th,
                        _ => {
                            if s.line_height.is_some() {
                                sy + pad_t + (inner_h - th) * 0.5
                            } else {
                                sy + pad_t
                            }
                        }
                    };
                    emit_text(
                        out,
                        fonts,
                        atlas,
                        images,
                        display_txt.as_ref(),
                        tx,
                        ty,
                        fpx,
                        s.font_weight,
                        s.font_family,
                        tpx,
                        text_col,
                        clip,
                    );
                    if (s.underline || s.strikethrough) && !display_txt.is_empty() {
                        let line_h = (1.0 * scale * eff_scale).max(1.0);
                        if s.underline {
                            let uy = (ty + th - 1.5 * scale * eff_scale).round();
                            out.push(QuadInstance {
                                rect: [tx, uy, tw, line_h],
                                uv: [0.0; 4],
                                bg: text_col,
                                border_color: [0.0; 4],
                                params: [0.0; 4],
                                clip,
                                radii: [0.0; 4],
                            });
                        }
                        if s.strikethrough {
                            let sy_line = (ty + th * 0.52).round();
                            out.push(QuadInstance {
                                rect: [tx, sy_line, tw, line_h],
                                uv: [0.0; 4],
                                bg: text_col,
                                border_color: [0.0; 4],
                                params: [0.0; 4],
                                clip,
                                radii: [0.0; 4],
                            });
                        }
                    }
                }
            }
            NodeKind::Button(txt) => {
                let pad_l = s.pad.left * scale * eff_scale;
                let pad_r = s.pad.right * scale * eff_scale;
                let pad_t = s.pad.top * scale * eff_scale;
                let pad_b = s.pad.bottom * scale * eff_scale;
                let inner_w = (sw - pad_l - pad_r).max(0.0);
                let inner_h = (sh - pad_t - pad_b).max(0.0);
                let fpx = s.font_size * scale * eff_scale;
                let tpx = s.tracking * scale * eff_scale;
                let (tw, th) = fonts.measure(txt, fpx, s.font_weight, s.font_family, tpx);
                let tx = match s.justify {
                    forma_core::Justify::Center => sx + pad_l + (inner_w - tw).max(0.0) * 0.5,
                    forma_core::Justify::End => sx + sw - pad_r - tw,
                    _ => sx + pad_l,
                };
                let ty = sy + pad_t + (inner_h - th).max(0.0) * 0.5;
                emit_text(
                    out,
                    fonts,
                    atlas,
                    images,
                    txt,
                    tx,
                    ty,
                    fpx,
                    s.font_weight,
                    s.font_family,
                    tpx,
                    text_col,
                    clip,
                );
            }
            NodeKind::Input(st) => {
                let inner_w = (eff_w - s.pad.horizontal()).max(20.0);
                let inner_h = (eff_h - s.pad.vertical()).max(16.0);
                let inner_clip = intersect_clip(
                    [
                        (draw_x + s.pad.left) * scale,
                        (draw_y + s.pad.top) * scale,
                        (draw_x + eff_w - s.pad.right) * scale,
                        (draw_y + eff_h - s.pad.bottom) * scale,
                    ],
                    clip,
                );
                let (_, line_h) = fonts.measure(
                    "Mg",
                    s.font_size,
                    s.font_weight,
                    s.font_family,
                    s.tracking,
                );
                let is_multiline = matches!(s.h, forma_core::Size::Fit) || st.value.contains('\n');
                let blink_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                let is_parity = is_parity_screenshot_mode();
                let caret_visible = !is_parity
                    && (cfg!(test)
                        || is_screenshot_mode()
                        || ((blink_ms / 500) % 2 == 0));

                if is_multiline {
                    let vlines = forma_core::wrap_input_lines(
                        &st.value,
                        inner_w,
                        s.font_size,
                        s.font_weight,
                        s.font_family,
                        s.tracking,
                        fonts,
                    );
                    let step = s.line_height.unwrap_or(line_h + 3.0);
                    let total_h = (vlines.len().max(1) as f32) * step;

                    // Locate visual line & X offset of the caret
                    let mut caret_row = vlines.len().saturating_sub(1);
                    for (ri, vl) in vlines.iter().enumerate() {
                        if st.caret >= vl.start_char && st.caret <= vl.end_char {
                            caret_row = ri;
                            // If caret is at soft-wrap boundary where next line starts at the same char,
                            // keep it on the line we are typing on unless caret > end_char.
                            if st.caret < vl.end_char || ri + 1 >= vlines.len() || vlines[ri + 1].start_char != st.caret {
                                break;
                            }
                        }
                    }

                    // Vertically center single-line placeholder/text cleanly; top-align & auto-scroll multi-line text!
                    let (base_y, scroll_y) = if vlines.len() <= 1 && eff_h <= 56.0 {
                        (draw_y + ((eff_h - line_h) * 0.5).max(s.pad.top), 0.0)
                    } else {
                        let caret_bottom = (caret_row as f32 + 1.0) * step;
                        let sy = if total_h > inner_h {
                            (caret_bottom - inner_h).max(0.0).min((total_h - inner_h).max(0.0))
                        } else {
                            0.0
                        };
                        (draw_y + s.pad.top, sy)
                    };

                    if st.value.is_empty() {
                        let mut ph_col = color_to_f32(Color::rgb(0x71, 0x71, 0x7a), is_srgb);
                        ph_col[3] *= eff_opacity;
                        emit_text(
                            out,
                            fonts,
                            atlas,
                            images,
                            &st.placeholder,
                            (draw_x + s.pad.left) * scale,
                            base_y * scale,
                            s.font_size * scale,
                            s.font_weight,
                            s.font_family,
                            s.tracking * scale,
                            ph_col,
                            inner_clip,
                        );
                    } else {
                        // Draw selection highlights across every spanned visual line first (behind glyphs)
                        if node.focused {
                            if let Some(anchor) = st.selection_anchor {
                                let lo = anchor.min(st.caret);
                                let hi = anchor.max(st.caret);
                                if hi > lo {
                                    for (ri, vl) in vlines.iter().enumerate() {
                                        let seg_lo = lo.max(vl.start_char);
                                        let seg_hi = hi.min(vl.end_char);
                                        let ly = base_y + ri as f32 * step - scroll_y;
                                        if ly + step < draw_y || ly > draw_y + eff_h {
                                            continue;
                                        }
                                        if seg_hi > seg_lo {
                                            let pre_lo: String = vl.text.chars().take(seg_lo - vl.start_char).collect();
                                            let pre_hi: String = vl.text.chars().take(seg_hi - vl.start_char).collect();
                                            let (x0, _) = fonts.measure(&pre_lo, s.font_size, s.font_weight, s.font_family, s.tracking);
                                            let (x1, _) = fonts.measure(&pre_hi, s.font_size, s.font_weight, s.font_family, s.tracking);
                                            out.push(QuadInstance {
                                                rect: [
                                                    (draw_x + s.pad.left + x0) * scale,
                                                    ly * scale,
                                                    (x1 - x0).max(4.0) * scale,
                                                    line_h * scale,
                                                ],
                                                uv: [0.0; 4],
                                                bg: color_to_f32(Color::rgba(0x39, 0xff, 0x14, 0x45), is_srgb),
                                                border_color: [0.0; 4],
                                                params: [0.0; 4],
                                                clip: inner_clip,
                                                radii: [2.0 * scale; 4],
                                            });
                                        } else if lo <= vl.start_char && hi > vl.end_char && vl.start_char == vl.end_char {
                                            // Highlight empty blank lines inside a multi-line selection
                                            out.push(QuadInstance {
                                                rect: [
                                                    (draw_x + s.pad.left) * scale,
                                                    ly * scale,
                                                    6.0 * scale,
                                                    line_h * scale,
                                                ],
                                                uv: [0.0; 4],
                                                bg: color_to_f32(Color::rgba(0x39, 0xff, 0x14, 0x45), is_srgb),
                                                border_color: [0.0; 4],
                                                params: [0.0; 4],
                                                clip: inner_clip,
                                                radii: [2.0 * scale; 4],
                                            });
                                        }
                                    }
                                }
                            }
                        }

                        let has_md = st.value.contains(['`', '*', '_', '~']);
                        let md_styles = if has_md {
                            Some(classify_input_markdown(&st.value))
                        } else {
                            None
                        };

                        for (ri, vl) in vlines.iter().enumerate() {
                            let ly = base_y + ri as f32 * step - scroll_y;
                            if ly + step < draw_y || ly > draw_y + eff_h {
                                continue;
                            }
                            if vl.text.is_empty() {
                                if let Some(ref styles) = md_styles {
                                    let in_cb = vl.start_char > 0
                                        && vl
                                            .start_char
                                            .checked_sub(1)
                                            .and_then(|idx| styles.get(idx))
                                            .is_some_and(|&m| m == InputMdStyle::CodeBlock)
                                        && styles
                                            .get(vl.start_char)
                                            .is_some_and(|&m| m == InputMdStyle::CodeBlock);
                                    if in_cb {
                                        out.push(QuadInstance {
                                            rect: [
                                                (draw_x + s.pad.left - 3.0) * scale,
                                                (ly - 1.0) * scale,
                                                (inner_w + 6.0) * scale,
                                                step * scale,
                                            ],
                                            uv: [0.0; 4],
                                            bg: color_to_f32(Color::rgba(0x3f, 0x3f, 0x46, 0x70), is_srgb),
                                            border_color: [0.0; 4],
                                            params: [0.0; 4],
                                            clip: inner_clip,
                                            radii: [3.0 * scale; 4],
                                        });
                                    }
                                }
                                continue;
                            }

                            if let Some(ref styles) = md_styles {
                                let line_chars: Vec<char> = vl.text.chars().collect();
                                let mut ci = 0usize;
                                let mut run_x = 0.0f32;
                                let line_has_cb = (0..line_chars.len()).any(|k| {
                                    styles.get(vl.start_char + k) == Some(&InputMdStyle::CodeBlock)
                                });
                                if line_has_cb {
                                    out.push(QuadInstance {
                                        rect: [
                                            (draw_x + s.pad.left - 3.0) * scale,
                                            (ly - 1.0) * scale,
                                            (inner_w + 6.0) * scale,
                                            step * scale,
                                        ],
                                        uv: [0.0; 4],
                                        bg: color_to_f32(Color::rgba(0x3f, 0x3f, 0x46, 0x70), is_srgb),
                                        border_color: [0.0; 4],
                                        params: [0.0; 4],
                                        clip: inner_clip,
                                        radii: [3.0 * scale; 4],
                                    });
                                }
                                while ci < line_chars.len() {
                                    let st_kind = styles
                                        .get(vl.start_char + ci)
                                        .copied()
                                        .unwrap_or(InputMdStyle::Plain);
                                    let mut end = ci + 1;
                                    while end < line_chars.len()
                                        && styles
                                            .get(vl.start_char + end)
                                            .copied()
                                            .unwrap_or(InputMdStyle::Plain)
                                            == st_kind
                                    {
                                        end += 1;
                                    }
                                    let seg: String = line_chars[ci..end].iter().collect();
                                    let weight = match st_kind {
                                        InputMdStyle::Bold => 700,
                                        _ => s.font_weight,
                                    };
                                    let (seg_w, _) = fonts.measure(
                                        &seg,
                                        s.font_size,
                                        weight,
                                        s.font_family,
                                        s.tracking,
                                    );
                                    if st_kind == InputMdStyle::InlineCode {
                                        out.push(QuadInstance {
                                            rect: [
                                                (draw_x + s.pad.left + run_x - 2.0) * scale,
                                                (ly - 1.0) * scale,
                                                (seg_w + 4.0) * scale,
                                                (line_h + 2.0) * scale,
                                            ],
                                            uv: [0.0; 4],
                                            bg: color_to_f32(Color::rgba(0x3f, 0x3f, 0x46, 0x80), is_srgb),
                                            border_color: [0.0; 4],
                                            params: [0.0; 4],
                                            clip: inner_clip,
                                            radii: [3.0 * scale; 4],
                                        });
                                    }
                                    let mut seg_col = match st_kind {
                                        InputMdStyle::Delimiter => {
                                            color_to_f32(Color::rgb(0x63, 0x63, 0x6e), is_srgb)
                                        }
                                        InputMdStyle::CodeBlock | InputMdStyle::InlineCode => {
                                            color_to_f32(Color::rgb(0xd4, 0xd4, 0xd8), is_srgb)
                                        }
                                        InputMdStyle::Italic => {
                                            color_to_f32(Color::rgb(0xe4, 0xe4, 0xe7), is_srgb)
                                        }
                                        _ => text_col,
                                    };
                                    if st_kind != InputMdStyle::Plain {
                                        seg_col[3] *= eff_opacity;
                                    }
                                    emit_text(
                                        out,
                                        fonts,
                                        atlas,
                                        images,
                                        &seg,
                                        (draw_x + s.pad.left + run_x) * scale,
                                        ly * scale,
                                        s.font_size * scale,
                                        weight,
                                        s.font_family,
                                        s.tracking * scale,
                                        seg_col,
                                        inner_clip,
                                    );
                                    if st_kind == InputMdStyle::Underline {
                                        out.push(QuadInstance {
                                            rect: [
                                                (draw_x + s.pad.left + run_x) * scale,
                                                (ly + line_h - 1.5) * scale,
                                                seg_w * scale,
                                                (1.0 * scale).max(1.0),
                                            ],
                                            uv: [0.0; 4],
                                            bg: seg_col,
                                            border_color: [0.0; 4],
                                            params: [0.0; 4],
                                            clip: inner_clip,
                                            radii: [0.0; 4],
                                        });
                                    } else if st_kind == InputMdStyle::Strike {
                                        out.push(QuadInstance {
                                            rect: [
                                                (draw_x + s.pad.left + run_x) * scale,
                                                (ly + line_h * 0.52) * scale,
                                                seg_w * scale,
                                                (1.2 * scale).max(1.0),
                                            ],
                                            uv: [0.0; 4],
                                            bg: seg_col,
                                            border_color: [0.0; 4],
                                            params: [0.0; 4],
                                            clip: inner_clip,
                                            radii: [0.0; 4],
                                        });
                                    }
                                    run_x += seg_w;
                                    ci = end;
                                }
                            } else {
                                emit_text(
                                    out,
                                    fonts,
                                    atlas,
                                    images,
                                    &vl.text,
                                    (draw_x + s.pad.left) * scale,
                                    ly * scale,
                                    s.font_size * scale,
                                    s.font_weight,
                                    s.font_family,
                                    s.tracking * scale,
                                    text_col,
                                    inner_clip,
                                );
                            }
                        }
                    }

                    if node.focused && caret_visible {
                        let vl = &vlines[caret_row];
                        let col = st.caret.saturating_sub(vl.start_char).min(vl.text.chars().count());
                        let prefix: String = vl.text.chars().take(col).collect();
                        let (pw, _) = fonts.measure(
                            &prefix,
                            s.font_size,
                            s.font_weight,
                            s.font_family,
                            s.tracking,
                        );
                        let cy = base_y + caret_row as f32 * step - scroll_y;
                        out.push(QuadInstance {
                            rect: [
                                (draw_x + s.pad.left + pw.min((inner_w - 2.0).max(0.0))) * scale,
                                cy * scale,
                                1.8 * scale,
                                line_h * scale,
                            ],
                            uv: [0.0; 4],
                            bg: color_to_f32(Color::rgb(0x39, 0xff, 0x14), is_srgb),
                            border_color: [0.0; 4],
                            params: [0.0, 0.0, 0.0, 0.0],
                            clip: inner_clip,
                            radii: [0.0; 4],
                        });
                    }
                } else {
                    let y_off = if eff_h <= 56.0 {
                        ((eff_h - line_h) * 0.5).max(s.pad.top)
                    } else {
                        s.pad.top
                    };
                    let prefix_caret: String = st.value.chars().take(st.caret).collect();
                    let (caret_w, lh) = fonts.measure(
                        &prefix_caret,
                        s.font_size,
                        s.font_weight,
                        s.font_family,
                        s.tracking,
                    );
                    let scroll_x = if node.focused && caret_w > inner_w - 6.0 {
                        (caret_w - (inner_w - 6.0)).max(0.0)
                    } else {
                        0.0
                    };
                    let tx = (draw_x + s.pad.left - scroll_x) * scale;
                    let ty = (draw_y + y_off) * scale;
                    if st.value.is_empty() {
                        let mut ph_col = color_to_f32(Color::rgb(0x71, 0x71, 0x7a), is_srgb);
                        ph_col[3] *= eff_opacity;
                        emit_text(
                            out,
                            fonts,
                            atlas,
                            images,
                            &st.placeholder,
                            (draw_x + s.pad.left) * scale,
                            ty,
                            s.font_size * scale,
                            s.font_weight,
                            s.font_family,
                            s.tracking * scale,
                            ph_col,
                            inner_clip,
                        );
                    } else {
                        if node.focused {
                            if let Some(anchor) = st.selection_anchor {
                                let lo = anchor.min(st.caret);
                                let hi = anchor.max(st.caret);
                                if hi > lo {
                                    let pre_lo: String = st.value.chars().take(lo).collect();
                                    let pre_hi: String = st.value.chars().take(hi).collect();
                                    let (x0, _) = fonts.measure(
                                        &pre_lo,
                                        s.font_size,
                                        s.font_weight,
                                        s.font_family,
                                        s.tracking,
                                    );
                                    let (x1, _) = fonts.measure(
                                        &pre_hi,
                                        s.font_size,
                                        s.font_weight,
                                        s.font_family,
                                        s.tracking,
                                    );
                                    out.push(QuadInstance {
                                        rect: [
                                            (draw_x + s.pad.left + x0 - scroll_x) * scale,
                                            ty,
                                            (x1 - x0).max(2.0) * scale,
                                            lh * scale,
                                        ],
                                        uv: [0.0; 4],
                                        bg: color_to_f32(Color::rgba(0x39, 0xff, 0x14, 0x45), is_srgb),
                                        border_color: [0.0; 4],
                                        params: [0.0; 4],
                                        clip: inner_clip,
                                        radii: [2.0 * scale; 4],
                                    });
                                }
                            }
                        }
                        emit_text(
                            out,
                            fonts,
                            atlas,
                            images,
                            &st.value,
                            tx,
                            ty,
                            s.font_size * scale,
                            s.font_weight,
                            s.font_family,
                            s.tracking * scale,
                            text_col,
                            inner_clip,
                        );
                    }
                    if node.focused && caret_visible {
                        out.push(QuadInstance {
                            rect: [
                                (draw_x + s.pad.left + caret_w - scroll_x) * scale,
                                ty,
                                1.8 * scale,
                                lh * scale,
                            ],
                            uv: [0.0; 4],
                            bg: color_to_f32(Color::rgb(0x39, 0xff, 0x14), is_srgb),
                            border_color: [0.0; 4],
                            params: [0.0, 0.0, 0.0, 0.0],
                            clip: inner_clip,
                            radii: [0.0; 4],
                        });
                    }
                }
            }
            _ => {}
        }
    }

    let child_clip = if matches!(node.kind, NodeKind::Scroll { .. }) || s.overflow == Overflow::Clip
    {
        intersect_clip(node_clip, clip)
    } else {
        clip
    };

    let child_layout_origin = match node.kind {
        NodeKind::Slot => parent_layout_origin,
        NodeKind::Scroll { scroll_y, .. } => (r.x, r.y - scroll_y),
        _ => (r.x, r.y),
    };
    let elevated_child = tree.drag_translate_node.and_then(|drag_id| {
        node.children.iter().copied().find(|&c| {
            let mut cur = Some(drag_id);
            while let Some(cid) = cur {
                if cid == c {
                    return true;
                }
                cur = tree.nodes.get(cid).and_then(|n| n.parent);
            }
            false
        })
    });
    for &child in &node.children {
        if Some(child) == elevated_child {
            continue;
        }
        emit_node(
            tree,
            child,
            scale,
            dt,
            elapsed,
            reduced_motion,
            is_srgb,
            fonts,
            atlas,
            images,
            anims,
            out,
            needs_next_frame,
            child_clip,
            false,
            eff_opacity,
            child_layout_origin,
            node_visual_delta,
        );
    }
    if let Some(child) = elevated_child {
        emit_node(
            tree,
            child,
            scale,
            dt,
            elapsed,
            reduced_motion,
            is_srgb,
            fonts,
            atlas,
            images,
            anims,
            out,
            needs_next_frame,
            child_clip,
            false,
            eff_opacity,
            child_layout_origin,
            node_visual_delta,
        );
    }

    // Apply node rotation rigidly across this node AND all descendant quads (icons, text, avatars)
    // so transparent rows wiggle as a single crisp unit instead of only rotating filled backgrounds!
    if eff_rot.abs() > 0.0001 && out.len() > quad_start {
        let cs = eff_rot.cos();
        let sn = eff_rot.sin();
        for q in &mut out[quad_start..] {
            let qcx = q.rect[0] + q.rect[2] * 0.5;
            let qcy = q.rect[1] + q.rect[3] * 0.5;
            let dx = qcx - cx;
            let dy = qcy - cy;
            let ncx = cx + dx * cs - dy * sn;
            let ncy = cy + dx * sn + dy * cs;
            q.rect[0] = ncx - q.rect[2] * 0.5;
            q.rect[1] = ncy - q.rect[3] * 0.5;
            q.params[3] += eff_rot;
        }
    }

    if let NodeKind::Scroll {
        scroll_y,
        content_h,
        ..
    } = node.kind
    {
        let sb_alpha = if tree.dragging_scroll.is_some_and(|(sid, _, _)| sid == id) {
            1.0f32
        } else if let Some(last) = tree.scroll_activity.get(&id) {
            let age = last.elapsed().as_secs_f32();
            if age < 0.70 {
                *needs_next_frame = true;
                1.0
            } else if age < 1.00 {
                *needs_next_frame = true;
                (1.0 - (age - 0.70) / 0.30).clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        if sb_alpha > 0.01 && content_h > r.h + 4.0 && r.h > 10.0 && r.w > 80.0 {
            let ratio = (r.h / content_h).clamp(0.08, 1.0);
            let thumb_h = (r.h * ratio).max(24.0);
            let max_scroll = (content_h - r.h).max(1.0);
            let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
            let track_h = (r.h - 8.0 - thumb_h).max(0.0);
            let mut sb_col = color_to_f32(Color::rgba(0x71, 0x71, 0x7a, 0x99), is_srgb);
            sb_col[3] *= sb_alpha;
            out.push(QuadInstance {
                rect: [
                    (r.x + r.w - 7.5) * scale,
                    (r.y + 4.0 + frac * track_h) * scale,
                    4.0 * scale,
                    thumb_h * scale,
                ],
                uv: [0.0; 4],
                bg: sb_col,
                border_color: [0.0; 4],
                params: [0.0, 0.0, 0.0, 0.0],
                clip,
                radii: [2.0 * scale; 4],
            });
        }
    }

    // Per-node Solari split-flap vertical foreshortening & center hinge seam (zero baseline jump!)
    if (node_sy - 1.0).abs() > 0.005 {
        for q in &mut out[quad_start..] {
            let q_top = q.rect[1];
            let q_h = q.rect[3];
            q.rect[1] = cy + (q_top - cy) * node_sy;
            q.rect[3] = (q_h * node_sy).max(1.0);
        }
    }
    if node.flap_hinge && sw > 2.0 && sh > 2.0 {
        let seam_h = (1.5 * scale).max(1.0);
        let mid_y = (cy - seam_h * 0.5).round();
        out.push(QuadInstance {
            rect: [sx, mid_y, sw, seam_h],
            uv: [0.0; 4],
            bg: [0.0, 0.0, 0.0, 0.82 * eff_opacity],
            border_color: [0.0; 4],
            params: [0.0; 4],
            clip,
            radii: [0.0; 4],
        });
    }
}

fn is_color_emoji_char(c: char) -> bool {
    let cp = c as u32;
    (0x1F300..=0x1FAFF).contains(&cp)
        || (0x2600..=0x27BF).contains(&cp)
        || (0x1F1E6..=0x1F1FF).contains(&cp)
}

#[allow(clippy::too_many_arguments)]
fn emit_text(
    out: &mut Vec<QuadInstance>,
    fonts: &FontSet,
    atlas: &mut GlyphAtlas,
    images: &mut ImageAtlas,
    text: &str,
    x: f32,
    y: f32,
    font_size_px: f32,
    font_weight: u16,
    family: FontFamily,
    tracking_px: f32,
    color: [f32; 4],
    clip: [f32; 4],
) {
    let Some(primary) = fonts.font_for(family, font_weight) else {
        return;
    };
    let primary_metrics = primary.metrics(&[]).scale(font_size_px);
    let line_h = (primary_metrics.ascent + primary_metrics.descent)
        .ceil()
        .max(font_size_px);
    let cap_h = if primary_metrics.cap_height > 0.5 {
        primary_metrics.cap_height
    } else {
        font_size_px * 0.72
    };
    // Optically center cap-height midpoint inside the line box so text aligns dead-center
    // with adjacent Lucide icons, pills, badges, keycaps, and buttons!
    let optical_baseline = y + (line_h + cap_h) * 0.5;
    let min_base = y + cap_h + 0.5;
    let max_base = y + (line_h - primary_metrics.descent.max(0.5)).max(cap_h);
    let baseline = optical_baseline.clamp(min_base, max_base.max(min_base)).round();

    // Fast path: if text contains color emoji, split into normal runs and full-color RGBA emoji quads!
    if text.chars().any(is_color_emoji_char) {
        let mut pen_x = x;
        let mut buf = String::new();
        let em_sz = (font_size_px * 1.12).round().max(12.0);
        let flush = |buf: &mut String,
                     pen_x: &mut f32,
                     out: &mut Vec<QuadInstance>,
                     atlas: &mut GlyphAtlas| {
            if buf.is_empty() {
                return;
            }
            let shaped =
                fonts.shape_runs(buf, font_size_px, font_weight, family, tracking_px);
            let adv_w = shaped.width;
            for &(fidx, gid, gx, gy, _adv) in &shaped.glyphs {
                let fref = if fidx == 0 {
                    primary
                } else {
                    fonts.fallbacks[(fidx - 1) as usize].as_ref()
                };
                let raw_x = *pen_x + gx;
                let mut floor_x = raw_x.floor();
                let frac = raw_x - floor_x;
                let q = (frac * 4.0).round() as u8;
                let subpx_q = if q >= 4 {
                    floor_x += 1.0;
                    0
                } else {
                    q
                };
                if let Some(g) = atlas.get_or_rasterize(
                    fref,
                    gid,
                    family,
                    font_weight,
                    fidx,
                    font_size_px,
                    subpx_q,
                ) {
                    out.push(QuadInstance {
                        rect: [
                            floor_x + g.offset_x,
                            (baseline - gy + g.offset_y).round(),
                            g.w,
                            g.h,
                        ],
                        uv: g.uv,
                        bg: color,
                        border_color: [0.0; 4],
                        params: [0.0, 1.0, 1.0, 0.0],
                        clip,
                        radii: [0.0; 4],
                    });
                }
            }
            *pen_x += adv_w;
            buf.clear();
        };
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if is_color_emoji_char(c) {
                flush(&mut buf, &mut pen_x, out, atlas);
                let mut em = String::new();
                em.push(c);
                // Consume variation selectors, ZWJ sequences, or regional indicator pairs
                while i + 1 < chars.len() {
                    let nxt = chars[i + 1];
                    if nxt == '\u{FE0F}' || nxt == '\u{200D}' || (0x1F1E6..=0x1F1FF).contains(&(nxt as u32)) {
                        em.push(nxt);
                        i += 1;
                        if nxt == '\u{200D}' && i + 1 < chars.len() {
                            em.push(chars[i + 1]);
                            i += 1;
                        }
                    } else {
                        break;
                    }
                }
                let key = format!("emoji://{em}");
                if let Some(ci) = images.get_or_load_sized(&key, em_sz as u32) {
                    let ey = (y + (line_h - em_sz) * 0.5).round();
                    out.push(QuadInstance {
                        rect: [pen_x.round(), ey, em_sz, em_sz],
                        uv: ci.uv,
                        bg: [1.0, 1.0, 1.0, color[3]],
                        border_color: [0.0; 4],
                        params: [0.0, 3.0, 0.0, 0.0],
                        clip,
                        radii: [0.0; 4],
                    });
                }
                pen_x += em_sz + 1.0;
            } else {
                buf.push(c);
            }
            i += 1;
        }
        flush(&mut buf, &mut pen_x, out, atlas);
        return;
    }

    let shaped = fonts.shape_runs(text, font_size_px, font_weight, family, tracking_px);
    for &(fidx, gid, gx, gy, _adv) in &shaped.glyphs {
        let fref = if fidx == 0 {
            primary
        } else {
            fonts.fallbacks[(fidx - 1) as usize].as_ref()
        };
        let raw_x = x + gx;
        let mut floor_x = raw_x.floor();
        let frac = raw_x - floor_x;
        let q = (frac * 4.0).round() as u8;
        let subpx_q = if q >= 4 {
            floor_x += 1.0;
            0
        } else {
            q
        };
        if let Some(g) = atlas.get_or_rasterize(
            fref,
            gid,
            family,
            font_weight,
            fidx,
            font_size_px,
            subpx_q,
        ) {
            out.push(QuadInstance {
                rect: [
                    floor_x + g.offset_x,
                    (baseline - gy + g.offset_y).round(),
                    g.w,
                    g.h,
                ],
                uv: g.uv,
                bg: color,
                border_color: [0.0; 4],
                params: [0.0, 1.0, 1.0, 0.0],
                clip,
                radii: [0.0; 4],
            });
        }
    }
}

fn physical_code_name(key: &winit::keyboard::PhysicalKey) -> Option<&'static str> {
    use winit::keyboard::{KeyCode, PhysicalKey};
    let PhysicalKey::Code(code) = key else {
        return None;
    };
    Some(match code {
        KeyCode::KeyA => "KeyA",
        KeyCode::KeyB => "KeyB",
        KeyCode::KeyC => "KeyC",
        KeyCode::KeyD => "KeyD",
        KeyCode::KeyE => "KeyE",
        KeyCode::KeyF => "KeyF",
        KeyCode::KeyG => "KeyG",
        KeyCode::KeyH => "KeyH",
        KeyCode::KeyI => "KeyI",
        KeyCode::KeyJ => "KeyJ",
        KeyCode::KeyK => "KeyK",
        KeyCode::KeyL => "KeyL",
        KeyCode::KeyM => "KeyM",
        KeyCode::KeyN => "KeyN",
        KeyCode::KeyO => "KeyO",
        KeyCode::KeyP => "KeyP",
        KeyCode::KeyQ => "KeyQ",
        KeyCode::KeyR => "KeyR",
        KeyCode::KeyS => "KeyS",
        KeyCode::KeyT => "KeyT",
        KeyCode::KeyU => "KeyU",
        KeyCode::KeyV => "KeyV",
        KeyCode::KeyW => "KeyW",
        KeyCode::KeyX => "KeyX",
        KeyCode::KeyY => "KeyY",
        KeyCode::KeyZ => "KeyZ",
        KeyCode::Digit0 => "Digit0",
        KeyCode::Digit1 => "Digit1",
        KeyCode::Digit2 => "Digit2",
        KeyCode::Digit3 => "Digit3",
        KeyCode::Digit4 => "Digit4",
        KeyCode::Digit5 => "Digit5",
        KeyCode::Digit6 => "Digit6",
        KeyCode::Digit7 => "Digit7",
        KeyCode::Digit8 => "Digit8",
        KeyCode::Digit9 => "Digit9",
        KeyCode::Numpad0 => "Numpad0",
        KeyCode::Numpad1 => "Numpad1",
        KeyCode::Numpad2 => "Numpad2",
        KeyCode::Numpad3 => "Numpad3",
        KeyCode::Numpad4 => "Numpad4",
        KeyCode::Numpad5 => "Numpad5",
        KeyCode::Numpad6 => "Numpad6",
        KeyCode::Numpad7 => "Numpad7",
        KeyCode::Numpad8 => "Numpad8",
        KeyCode::Numpad9 => "Numpad9",
        KeyCode::ArrowUp => "ArrowUp",
        KeyCode::ArrowDown => "ArrowDown",
        KeyCode::ArrowLeft => "ArrowLeft",
        KeyCode::ArrowRight => "ArrowRight",
        KeyCode::Space => "Space",
        KeyCode::Enter => "Enter",
        KeyCode::NumpadEnter => "NumpadEnter",
        KeyCode::Escape => "Escape",
        KeyCode::Tab => "Tab",
        KeyCode::Backspace => "Backspace",
        KeyCode::Delete => "Delete",
        KeyCode::ShiftLeft => "ShiftLeft",
        KeyCode::ShiftRight => "ShiftRight",
        KeyCode::ControlLeft => "ControlLeft",
        KeyCode::ControlRight => "ControlRight",
        KeyCode::AltLeft => "AltLeft",
        KeyCode::AltRight => "AltRight",
        KeyCode::BracketLeft => "BracketLeft",
        KeyCode::BracketRight => "BracketRight",
        KeyCode::Semicolon => "Semicolon",
        KeyCode::Quote => "Quote",
        KeyCode::Comma => "Comma",
        KeyCode::Period => "Period",
        KeyCode::Slash => "Slash",
        KeyCode::Backslash => "Backslash",
        KeyCode::Minus => "Minus",
        KeyCode::Equal => "Equal",
        KeyCode::Backquote => "Backquote",
        _ => return None,
    })
}

fn combo_from_winit(ctrl: bool, alt: bool, shift: bool, key: &Key) -> Option<String> {
    let key_name: String = match key {
        Key::Named(NamedKey::Control)
        | Key::Named(NamedKey::Shift)
        | Key::Named(NamedKey::Alt)
        | Key::Named(NamedKey::AltGraph)
        | Key::Named(NamedKey::Super)
        | Key::Named(NamedKey::Meta)
        | Key::Named(NamedKey::CapsLock) => return None,
        Key::Named(NamedKey::ArrowUp) => "Up".into(),
        Key::Named(NamedKey::ArrowDown) => "Down".into(),
        Key::Named(NamedKey::ArrowLeft) => "Left".into(),
        Key::Named(NamedKey::ArrowRight) => "Right".into(),
        Key::Named(NamedKey::Escape) => "Esc".into(),
        Key::Named(NamedKey::Space) => "Space".into(),
        Key::Named(NamedKey::Enter) => "Enter".into(),
        Key::Named(NamedKey::Tab) => "Tab".into(),
        Key::Named(NamedKey::Backspace) => "Backspace".into(),
        Key::Named(NamedKey::Delete) => "Delete".into(),
        Key::Named(NamedKey::Home) => "Home".into(),
        Key::Named(NamedKey::End) => "End".into(),
        Key::Named(NamedKey::PageUp) => "PageUp".into(),
        Key::Named(NamedKey::PageDown) => "PageDown".into(),
        Key::Named(NamedKey::Insert) => "Insert".into(),
        Key::Named(NamedKey::F1) => "F1".into(),
        Key::Named(NamedKey::F2) => "F2".into(),
        Key::Named(NamedKey::F3) => "F3".into(),
        Key::Named(NamedKey::F4) => "F4".into(),
        Key::Named(NamedKey::F5) => "F5".into(),
        Key::Named(NamedKey::F6) => "F6".into(),
        Key::Named(NamedKey::F7) => "F7".into(),
        Key::Named(NamedKey::F8) => "F8".into(),
        Key::Named(NamedKey::F9) => "F9".into(),
        Key::Named(NamedKey::F10) => "F10".into(),
        Key::Named(NamedKey::F11) => "F11".into(),
        Key::Named(NamedKey::F12) => "F12".into(),
        Key::Character(s) => {
            let trimmed = s.as_str();
            if trimmed == " " {
                "Space".into()
            } else if trimmed.chars().count() == 1 {
                trimmed.to_uppercase()
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let mut parts: Vec<&str> = Vec::with_capacity(4);
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    parts.push(&key_name);
    Some(parts.join("+"))
}

pub fn run_app(title: impl Into<String>, width: f64, height: f64, mount: impl FnOnce() + 'static) {
    // Allow `FORMA_VIEWPORT=390x844` override in both headless screenshot AND windowed desktop/mobile testing!
    let (width, height) = std::env::var("FORMA_VIEWPORT")
        .ok()
        .and_then(|v| {
            let (ws, hs) = v.split_once('x').or_else(|| v.split_once('X'))?;
            let w: f64 = ws.trim().parse().ok()?;
            let h: f64 = hs.trim().parse().ok()?;
            if w >= 240.0 && h >= 320.0 {
                Some((w, h))
            } else {
                None
            }
        })
        .unwrap_or((width, height));

    // Single-process headless parity control server (`FORMA_PARITY_PORT=<port>`).
    if let Ok(port_str) = std::env::var("FORMA_PARITY_PORT") {
        if let Ok(port) = port_str.trim().parse::<u16>() {
            if let Err(e) = parity::run_parity_server(port, width as u32, height as u32, mount) {
                eprintln!("forma parity server error: {e}");
                std::process::exit(1);
            }
            return;
        }
    }

    // True headless offscreen GPU screenshot mode (`FORMA_SCREENSHOT=/path.png`) — ZERO desktop window!
    if let Ok(shot_path) = std::env::var("FORMA_SCREENSHOT") {
        let wait_ms: u64 = std::env::var("FORMA_SCREENSHOT_DELAY_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1500);
        if let Err(e) = render_headless_png(width as u32, height as u32, mount, wait_ms, &shot_path)
        {
            eprintln!("forma headless screenshot error: {e}");
            std::process::exit(1);
        }
        return;
    }

    let event_loop = EventLoop::<()>::with_user_event()
        .build()
        .expect("create event loop");
    let proxy = event_loop.create_proxy();
    let wake_proxy = proxy.clone();
    forma_core::set_ui_waker(Arc::new(move || {
        let _ = wake_proxy.send_event(());
    }));
    event_loop.set_control_flow(ControlFlow::Wait);
    let now = Instant::now();
    let fonts = FontSet::load_system();
    let atlas = GlyphAtlas::new(&fonts);
    let mut app = App {
        title: title.into(),
        width,
        height,
        mount_fn: Some(Box::new(mount)),
        pip: None,
        window: None,
        gpu: None,
        fonts,
        atlas,
        images: ImageAtlas::new(Some(proxy)),
        instances: Vec::with_capacity(2048),
        anims: HashMap::new(),
        start_time: now,
        last_frame: now,
        cursor_logical: (0.0, 0.0),
        last_cursor: CursorIcon::Default,
        modifiers: ModifiersState::empty(),
        scroll_pending_dy: 0.0,
        scroll_pos: (0.0, 0.0),
        last_pixel_scroll: None,
        frame_interval: std::time::Duration::from_micros(16_667),
        was_animating: false,
        needs_next_frame: false,
        next_anim_tick: now,
        redraw_pending: false,
        ui_instances_valid: false,
        last_viewport: (0, 0),
        cached_size: (0, 0),
        last_hover_tick: now,
        last_cursor_blink: now,
        active_touch: None,
        titlebar_press_origin: None,
        last_titlebar_click: None,
        perf_win: now,
        perf_presents: 0,
        perf_fast: 0,
        perf_full: 0,
        perf_cpu_us: 0,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        if app.window.is_some() {
            eprintln!("forma-render event_loop error: {e}");
        }
    }
}

/// Completely headless offscreen wgpu PNG render (never creates a winit window or touches X11/Wayland).
pub fn render_headless_png(
    width: u32,
    height: u32,
    mount: impl FnOnce(),
    wait_ms: u64,
    path: &str,
) -> Result<(), String> {
    let w = width.max(1);
    let h = height.max(1);
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .map_err(|e| format!("headless adapter error: {e:?}"))?;

    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .map_err(|e| format!("headless device error: {e:?}"))?;

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let is_srgb = false;

    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_headless_uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_headless_atlas"),
        size: wgpu::Extent3d {
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let image_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_headless_images"),
        size: wgpu::Extent3d {
            width: IMAGE_ATLAS_SIZE,
            height: IMAGE_ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let image_view = image_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let image_samp = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let vy_tex = create_video_plane_tex(&device, "forma_headless_vy", 2, 2);
    let vu_tex = create_video_plane_tex(&device, "forma_headless_vu", 2, 2);
    let vv_tex = create_video_plane_tex(&device, "forma_headless_vv", 2, 2);
    let vy_view = vy_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let vu_view = vu_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let vv_view = vv_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("forma_headless_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("forma_headless_bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&atlas_samp),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&image_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&image_samp),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&vy_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&vu_view),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&vv_view),
            },
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forma_headless_shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forma_headless_pl"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let instance_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<QuadInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &[
            wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 16, shader_location: 1, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 32, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 48, shader_location: 3, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 64, shader_location: 4, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 80, shader_location: 5, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 96, shader_location: 6, format: wgpu::VertexFormat::Float32x4 },
        ],
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forma_headless_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[instance_layout],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    forma_core::set_viewport_size(w as f32, h as f32);
    mount();

    let fonts = FontSet::load_system();
    let mut atlas = GlyphAtlas::new(&fonts);
    let mut images = ImageAtlas::new(None);
    let mut anims: HashMap<NodeId, AnimState> = HashMap::new();
    let mut instances: Vec<QuadInstance> = Vec::with_capacity(4096);
    let full_clip = [0.0, 0.0, w as f32, h as f32];

    let emit_pass = |atlas: &mut GlyphAtlas,
                     images: &mut ImageAtlas,
                     anims: &mut HashMap<NodeId, AnimState>,
                     instances: &mut Vec<QuadInstance>| {
        instances.clear();
        let mut dummy = false;
        with_ui(|ui| {
            compute_layout(ui, w as f32, h as f32, &fonts);
            if let Some(root) = ui.root {
                emit_node(
                    ui, root, 1.0, 0.016, 0.0, true, is_srgb, &fonts, atlas, images, anims, instances,
                    &mut dummy, full_clip, false, 1.0, (0.0, 0.0), (0.0, 0.0),
                );
            }
            for &ov in &ui.overlays {
                emit_node(
                    ui, ov, 1.0, 0.016, 0.0, true, is_srgb, &fonts, atlas, images, anims, instances,
                    &mut dummy, full_clip, true, 1.0, (0.0, 0.0), (0.0, 0.0),
                );
            }
        });
    };

    // First pass triggers async HTTP/SVG logo fetches; wait quietly in background for them to decode
    forma_core::drain_ui_tasks();
    emit_pass(&mut atlas, &mut images, &mut anims, &mut instances);
    let deadline = Instant::now() + std::time::Duration::from_millis(wait_ms);
    while Instant::now() < deadline {
        let ran = forma_core::drain_ui_tasks();
        if images.poll_loaded() && !images.has_pending() && !ran {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    forma_core::drain_ui_tasks();
    images.poll_loaded();
    emit_pass(&mut atlas, &mut images, &mut anims, &mut instances);

    upload_glyph_atlas_blits(&queue, &atlas_tex, &mut atlas);
    upload_image_atlas_blits(&queue, &image_tex, &mut images);
    for up in images.take_direct_uploads() {
        if up.w == 0 || up.h == 0 || up.stride_w == 0 {
            continue;
        }
        let req_len = (((up.h - 1) * up.stride_w + up.w) * 4) as usize;
        if req_len <= up.data.len() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &image_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: up.x,
                        y: up.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &up.data[..req_len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(up.stride_w * 4),
                    rows_per_image: Some(up.h),
                },
                wgpu::Extent3d {
                    width: up.w,
                    height: up.h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
    let uniforms = Uniforms {
        viewport: [w as f32, h as f32],
        time: 0.5,
        reduced_motion: 1.0,
    };
    queue.write_buffer(&uniform_buf, 0, bytemuck::bytes_of(&uniforms));

    let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_headless_instances"),
        size: (instances.len().max(1) * std::mem::size_of::<QuadInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !instances.is_empty() {
        queue.write_buffer(&instance_buf, 0, bytemuck::cast_slice(&instances));
    }

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_headless_target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

    let unpadded_bpr = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_headless_staging"),
        size: (padded_bpr as u64) * (h as u64),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("forma_headless_encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forma_headless_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        if !instances.is_empty() {
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, instance_buf.slice(..));
            pass.draw(0..6, 0..instances.len() as u32);
        }
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:?}"))?;

    let mapped = slice.get_mapped_range();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let src_row = &mapped[(y * padded_bpr) as usize..(y * padded_bpr + unpadded_bpr) as usize];
        let dst_row = &mut rgba[(y * unpadded_bpr) as usize..((y + 1) * unpadded_bpr) as usize];
        dst_row.copy_from_slice(src_row);
        for x in 0..w as usize {
            dst_row[x * 4 + 3] = 255;
        }
    }
    drop(mapped);
    staging.unmap();

    image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())
}

#[cfg(test)]
mod animation_tests {
    use super::*;
    use forma_core::{
        el_col, el_icon, el_popover, el_row, reset_ui, Align, Corners, Edges, Justify, Size,
        StylePatch, StyleRule, StyleSheet, VariantBlock,
    };

    #[test]
    fn gpu_engine_interpolates_switch_thumb_rotation_loops_and_respects_reduced_motion() {
        reset_ui();
        let fonts = FontSet::load_system();
        let mut atlas = GlyphAtlas::new(&fonts);
        let mut images = ImageAtlas::new(None);
        let mut anims: HashMap<NodeId, AnimState> = HashMap::new();
        let mut out: Vec<QuadInstance> = Vec::new();
        let clip = [0.0, 0.0, 400.0, 400.0];

        let root = el_col();
        let track = el_row();
        let thumb = el_col();
        let chev = el_icon("chevron-right");
        let spinner = el_icon("loader-circle");
        let pop = el_popover();
        let wiggle_row = el_row();
        let wiggle_ico = el_icon("hash");

        with_ui(|ui| {
            ui.register_sheet(StyleSheet {
                rules: vec![
                    StyleRule {
                        class: "t::track",
                        base: StylePatch {
                            w: Some(Size::Px(40.0)),
                            h: Some(Size::Px(22.0)),
                            pad: Some(Edges::all(2.0)),
                            bg: Some(Color::rgb(40, 40, 46)),
                            align: Some(Align::Center),
                            justify: Some(Justify::Start),
                            animate_ms: Some(160.0),
                            ..Default::default()
                        },
                        hover: None,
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
                        class: "t::thumb",
                        base: StylePatch {
                            w: Some(Size::Px(18.0)),
                            h: Some(Size::Px(18.0)),
                            radius: Some(Corners::all(9.0)),
                            bg: Some(Color::WHITE),
                            animate_ms: Some(160.0),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::chev",
                        base: StylePatch {
                            w: Some(Size::Px(14.0)),
                            h: Some(Size::Px(14.0)),
                            color: Some(Color::WHITE),
                            rotation: Some(0.0),
                            animate_ms: Some(160.0),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![VariantBlock {
                            name: "open",
                            patch: StylePatch {
                                rotation: Some(90.0f32.to_radians()),
                                ..Default::default()
                            },
                        }],
                    },
                    StyleRule {
                        class: "t::spin",
                        base: StylePatch {
                            w: Some(Size::Px(16.0)),
                            h: Some(Size::Px(16.0)),
                            color: Some(Color::WHITE),
                            loop_anim: Some(LoopAnim::Spin),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::pop",
                        base: StylePatch {
                            w: Some(Size::Px(120.0)),
                            h: Some(Size::Px(60.0)),
                            bg: Some(Color::rgb(20, 20, 24)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::wiggle_row",
                        base: StylePatch {
                            w: Some(Size::Px(180.0)),
                            h: Some(Size::Px(28.0)),
                            bg: Some(Color::TRANSPARENT),
                            loop_anim: Some(LoopAnim::Wiggle),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::wiggle_ico",
                        base: StylePatch {
                            w: Some(Size::Px(14.0)),
                            h: Some(Size::Px(14.0)),
                            color: Some(Color::WHITE),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                ],
            });
            ui.add_class(track, "t::track");
            ui.add_class(thumb, "t::thumb");
            ui.add_class(chev, "t::chev");
            ui.add_class(spinner, "t::spin");
            ui.add_class(pop, "t::pop");
            ui.add_class(wiggle_row, "t::wiggle_row");
            ui.add_class(wiggle_ico, "t::wiggle_ico");
            ui.append_child(wiggle_row, wiggle_ico);
            ui.append_child(track, thumb);
            ui.append_child(root, track);
            ui.append_child(root, chev);
            ui.append_child(root, spinner);
            ui.append_child(root, pop);
            ui.append_child(root, wiggle_row);
            ui.root = Some(root);
            compute_layout(ui, 400.0, 400.0, &fonts);
        });

        // Frame 1 (off state): seed AnimState
        let mut needs_next = false;
        with_ui(|ui| {
            emit_node(
                ui, root, 1.0, 0.016, 0.0, false, false, &fonts, &mut atlas, &mut images,
                &mut anims, &mut out, &mut needs_next, clip, false, 1.0, (0.0, 0.0), (0.0, 0.0),
            );
        });
        assert!(needs_next, "Visible LoopAnim::Spin must request next frame");
        let thumb_x_off = anims.get(&thumb).expect("thumb anim").rel_x;
        assert!((thumb_x_off - 2.0).abs() < 0.1);

        // Toggle switch ON and chevron OPEN -> relayout -> step 1 frame (16ms)
        with_ui(|ui| {
            ui.set_variant(track, "on", true);
            ui.set_variant(chev, "open", true);
            compute_layout(ui, 400.0, 400.0, &fonts);
            out.clear();
            needs_next = false;
            emit_node(
                ui, root, 1.0, 0.016, 0.25, false, false, &fonts, &mut atlas, &mut images,
                &mut anims, &mut out, &mut needs_next, clip, false, 1.0, (0.0, 0.0), (0.0, 0.0),
            );
        });
        let thumb_x_mid = anims.get(&thumb).unwrap().rel_x;
        assert!(
            thumb_x_mid > 2.5 && thumb_x_mid < 19.5,
            "Switch thumb must smoothly glide between 2px and 20px (got {thumb_x_mid})"
        );
        let chev_rot_mid = anims.get(&chev).unwrap().rotation;
        assert!(
            chev_rot_mid > 0.05 && chev_rot_mid < 1.5,
            "Chevron must smoothly rotate between 0 and PI/2 (got {chev_rot_mid})"
        );
        // Transparent row with LoopAnim::Wiggle must still rigidly rotate its descendant icon quads!
        let mut wiggle_out = Vec::new();
        with_ui(|ui| {
            emit_node(
                ui, wiggle_row, 1.0, 0.016, 0.25, false, false, &fonts, &mut atlas, &mut images,
                &mut anims, &mut wiggle_out, &mut needs_next, clip, false, 1.0, (0.0, 0.0), (0.0, 0.0),
            );
        });
        assert!(
            wiggle_out
                .iter()
                .any(|q| q.params[3].abs() > 0.0001 && q.params[3].abs() <= 0.85f32.to_radians()),
            "Transparent wiggle row must subtly rotate child quads (<= 0.85deg)"
        );

        // Verify Popover automatic entrance animates opacity < 1.0 on first 16ms frame
        out.clear();
        with_ui(|ui| {
            emit_node(
                ui, pop, 1.0, 0.016, 0.0, false, false, &fonts, &mut atlas, &mut images,
                &mut anims, &mut out, &mut needs_next, clip, true, 1.0, (0.0, 0.0), (0.0, 0.0),
            );
        });
        let pop_quad = out.first().expect("popover quad");
        assert!(
            pop_quad.bg[3] > 0.05 && pop_quad.bg[3] < 0.95,
            "Popover entrance must fade in smoothly on mount (alpha={})",
            pop_quad.bg[3]
        );

        // Verify reduced_motion snaps immediately to target geometry and stops continuous spin
        out.clear();
        needs_next = false;
        with_ui(|ui| {
            emit_node(
                ui, root, 1.0, 0.016, 1.5, true, false, &fonts, &mut atlas, &mut images,
                &mut anims, &mut out, &mut needs_next, clip, false, 1.0, (0.0, 0.0), (0.0, 0.0),
            );
        });
        assert!(
            !needs_next,
            "reduced_motion must disable continuous loop ticks and transition frames"
        );
        let thumb_quad_rm = out
            .iter()
            .find(|q| (q.rect[2] - 18.0).abs() < 0.1 && (q.rect[3] - 18.0).abs() < 0.1)
            .expect("thumb quad under reduced_motion");
        assert!(
            (thumb_quad_rm.rect[0] - 20.0).abs() < 0.2,
            "Under reduced_motion switch thumb must snap immediately to target x=20 (got {})",
            thumb_quad_rm.rect[0]
        );
    }
}
