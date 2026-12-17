#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    Fit,
    Fill,
    Px(f32),
    /// Percentage of parent's inner size (`0.0..=100.0`).
    Pct(f32),
}

impl Default for Size {
    fn default() -> Self {
        Size::Fit
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overflow {
    #[default]
    Visible,
    Clip,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub const fn xy(y: f32, x: f32) -> Self {
        Self {
            top: y,
            right: x,
            bottom: y,
            left: x,
        }
    }

    pub const fn trbl(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl Corners {
    pub const fn all(r: f32) -> Self {
        Self {
            tl: r,
            tr: r,
            br: r,
            bl: r,
        }
    }

    pub const fn new(tl: f32, tr: f32, br: f32, bl: f32) -> Self {
        Self { tl, tr, br, bl }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };
    pub const WHITE: Color = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FontFamily {
    #[default]
    Sans,
    Mono,
    Brand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FxKind {
    #[default]
    None,
    Holo,
    Flames,
    Frost,
    Shimmer,
    Glitch,
}

impl FxKind {
    pub fn as_id(self) -> f32 {
        match self {
            FxKind::None => 0.0,
            FxKind::Holo => 1.0,
            FxKind::Flames => 2.0,
            FxKind::Frost => 3.0,
            FxKind::Shimmer => 4.0,
            FxKind::Glitch => 5.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LoopAnim {
    #[default]
    None,
    /// Smooth opacity breathing (`0.42..=1.0`, matching CSS `animate-pulse`).
    Pulse,
    /// Continuous 360° clockwise rotation (`1s/rev`, matching CSS `animate-spin`).
    Spin,
    /// Subtle live beacon scale+opacity pulse (matching CSS `animate-ping`).
    Ping,
    /// Staggered vertical bounce with phase delay in milliseconds (matching CSS `animate-bounce`).
    Bounce(u16),
    /// Gentle alternating ±0.8° wiggle (matching Tawks sidebar rearrange mode).
    Wiggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EnterAnim {
    #[default]
    None,
    /// Fade in + zoom from `0.95 -> 1.0`.
    Pop,
    /// Fade in + slide up from `+8px -> 0` + subtle zoom.
    SlideUp,
    /// Fade in + slide down from `-8px -> 0` + subtle zoom.
    SlideDown,
    /// Fade in + slide left from `+12px -> 0` (right-anchored popouts/threads).
    SlideLeft,
    /// Fade in + slide right from `-10px -> 0`.
    SlideRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    Between,
}

/// Built-in design tokens (validated at compile time by `forma-compiler` too).
pub fn resolve_token(name: &str) -> Option<Color> {
    match name {
        "surface.0" => Some(Color::rgb(0x0d, 0x0f, 0x14)),
        "surface.1" => Some(Color::rgb(0x16, 0x19, 0x22)),
        "surface.2" => Some(Color::rgb(0x22, 0x27, 0x36)),
        "surface.3" => Some(Color::rgb(0x2c, 0x32, 0x45)),
        "backdrop" => Some(Color::rgba(0x00, 0x00, 0x00, 0xb8)),
        "border.subtle" => Some(Color::rgb(0x27, 0x2d, 0x3d)),
        "border.default" => Some(Color::rgb(0x3a, 0x42, 0x58)),
        "border.focus" => Some(Color::rgb(0x60, 0xa5, 0xfa)),
        "text.primary" => Some(Color::rgb(0xf4, 0xf6, 0xfa)),
        "text.secondary" => Some(Color::rgb(0xc8, 0xd0, 0xe0)),
        "text.muted" => Some(Color::rgb(0x8b, 0x95, 0xaa)),
        "accent.blue" => Some(Color::rgb(0x3b, 0x82, 0xf6)),
        "accent.blue_hover" => Some(Color::rgb(0x25, 0x63, 0xeb)),
        "accent.green" => Some(Color::rgb(0x10, 0xb9, 0x81)),
        "accent.green_hover" => Some(Color::rgb(0x05, 0x96, 0x69)),
        "accent.red" => Some(Color::rgb(0xef, 0x44, 0x44)),
        "accent.red_hover" => Some(Color::rgb(0xdc, 0x26, 0x26)),
        "amber.400" => Some(Color::rgb(0xfb, 0xbf, 0x24)),
        // Exact Tawks dark theme tokens (from open/web/ui/src/theme.css .dark)
        "tawks.black" => Some(Color::rgb(0x00, 0x00, 0x00)),
        "tawks.bg" => Some(Color::rgb(0x0d, 0x0d, 0x0d)),
        "tawks.sidebar" => Some(Color::rgb(0x18, 0x18, 0x18)),
        "tawks.sidebar_bg" => Some(Color::rgb(0x13, 0x13, 0x13)),
        "tawks.card" => Some(Color::rgb(0x1a, 0x1a, 0x1a)),
        "tawks.tile" => Some(Color::rgb(0x18, 0x18, 0x1b)),
        "tawks.hover" => Some(Color::rgb(0x22, 0x22, 0x24)),
        "tawks.active" => Some(Color::rgb(0x2a, 0x2a, 0x2d)),
        "tawks.border" => Some(Color::rgb(0x1d, 0x1b, 0x1b)),
        "tawks.input" => Some(Color::rgb(0x26, 0x26, 0x26)),
        "tawks.secondary" => Some(Color::rgb(0x26, 0x26, 0x26)),
        "tawks.muted_bg" => Some(Color::rgb(0x3f, 0x3f, 0x3f)),
        "tawks.accent" => Some(Color::rgb(0x16, 0x18, 0x17)),
        "tawks.ring" => Some(Color::rgb(0x21, 0x21, 0x21)),
        "tawks.destructive" => Some(Color::rgb(0xd2, 0x30, 0x30)),
        "tawks.border_strong" => Some(Color::rgb(0x2e, 0x2e, 0x33)),
        "tawks.primary" => Some(Color::rgb(0x39, 0xff, 0x14)),
        "tawks.primary_fg" => Some(Color::rgb(0x14, 0x14, 0x14)),
        "tawks.fg" => Some(Color::rgb(0xfa, 0xfa, 0xfa)),
        "tawks.muted" => Some(Color::rgb(0xa3, 0xa3, 0xa3)),
        "tawks.dim" => Some(Color::rgb(0x71, 0x71, 0x7a)),
        _ => None,
    }
}

/// Parse `#rgb` or `#rrggbb` into `(r, g, b)` matching `open/web/ui/src/lib/accent.ts`.
pub fn parse_accent_hex(value: &str) -> Option<(u8, u8, u8)> {
    let s = value.trim();
    let hex = s.strip_prefix('#')?;
    match hex.len() {
        3 => {
            let mut it = hex.chars().map(|c| c.to_digit(16));
            let r = it.next()?? as u8;
            let g = it.next()?? as u8;
            let b = it.next()?? as u8;
            Some((r * 17, g * 17, b * 17))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some((r, g, b))
        }
        _ => None,
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    let v = c / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f64) -> f64 {
    let clamped = v.clamp(0.0, 1.0);
    255.0
        * if clamped <= 0.0031308 {
            12.92 * clamped
        } else {
            1.055 * clamped.powf(1.0 / 2.4) - 0.055
        }
}

fn rgb_to_oklch(rgb: [f64; 3]) -> (f64, f64, f64) {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    let out_l = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    (out_l, a.hypot(bb), bb.atan2(a))
}

fn oklch_to_linear(l: f64, c: f64, h: f64) -> [f64; 3] {
    let a = c * h.cos();
    let b = c * h.sin();
    let l3 = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m3 = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s3 = (l - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
    ]
}

fn in_srgb_gamut(rgb: [f64; 3]) -> bool {
    rgb.iter().all(|&v| (-0.0005..=1.0005).contains(&v))
}

fn chroma_limit(l: f64, h: f64) -> f64 {
    let mut low = 0.0;
    let mut high = 0.4;
    for _ in 0..20 {
        let mid = (low + high) * 0.5;
        if in_srgb_gamut(oklch_to_linear(l, mid, h)) {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

fn shade_oklch(h: f64, saturation: f64, l: f64) -> [f64; 3] {
    const MAX_CHROMA: f64 = 0.3;
    let c = (saturation * chroma_limit(l, h)).min(MAX_CHROMA);
    let lin = oklch_to_linear(l, c, h);
    [
        linear_to_srgb(lin[0]).round(),
        linear_to_srgb(lin[1]).round(),
        linear_to_srgb(lin[2]).round(),
    ]
}

fn rel_luminance(rgb: [f64; 3]) -> f64 {
    0.2126 * srgb_to_linear(rgb[0])
        + 0.7152 * srgb_to_linear(rgb[1])
        + 0.0722 * srgb_to_linear(rgb[2])
}

pub fn wcag_contrast(a: Color, b: Color) -> f64 {
    let la = rel_luminance([a.r as f64, a.g as f64, a.b as f64]);
    let lb = rel_luminance([b.r as f64, b.g as f64, b.b as f64]);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn contrast_rgb(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn over_rgb(top: [f64; 3], share: f64, under: [f64; 3]) -> [f64; 3] {
    [
        (top[0] * share + under[0] * (1.0 - share)).round(),
        (top[1] * share + under[1] * (1.0 - share)).round(),
        (top[2] * share + under[2] * (1.0 - share)).round(),
    ]
}

/// Exact 1:1 port of `accentTokens(color, 'dark')` from `open/web/ui/src/lib/accent.ts`.
/// Adjusts the chosen hue in OKLCH until it meets WCAG 4.5:1 on dark surfaces (plain and
/// 15% soft-tinted) and selects a 4.5:1 foreground ink (`#141414` or `#fafafa`).
pub fn accent_tokens_dark(color: &str) -> Option<(Color, Color)> {
    const MIN_CONTRAST: f64 = 4.5;
    const SOFT_FILL: f64 = 0.15;
    const MAX_CHROMA: f64 = 0.3;
    const GREY_BELOW: f64 = 0.004;
    const STEP: f64 = 0.004;
    const WEAKEST_FILL: f64 = 0.8;
    const SURFACE: [f64; 3] = [26.0, 26.0, 26.0];
    const UNDER: [f64; 3] = [13.0, 13.0, 13.0];
    const FROM: f64 = 0.3;
    const TO: f64 = 0.88;
    const INKS: [[f64; 3]; 2] = [[20.0, 20.0, 20.0], [250.0, 250.0, 250.0]];

    let (r, g, b) = parse_accent_hex(color)?;
    let chosen_rgb = [r as f64, g as f64, b as f64];
    let (chosen_l, chosen_c, chosen_h) = rgb_to_oklch(chosen_rgb);
    let saturation = if chosen_c < GREY_BELOW {
        0.0
    } else {
        (chosen_c / chroma_limit(chosen_l, chosen_h).max(GREY_BELOW)).min(1.0)
    };

    let ink_on = |fill: [f64; 3]| -> Option<[f64; 3]> {
        INKS.into_iter().find(|&ink| {
            contrast_rgb(ink, fill) >= MIN_CONTRAST
                && contrast_rgb(ink, over_rgb(fill, WEAKEST_FILL, UNDER)) >= MIN_CONTRAST
        })
    };
    let reads = |rgb: [f64; 3]| -> bool {
        contrast_rgb(rgb, SURFACE) >= MIN_CONTRAST
            && contrast_rgb(rgb, over_rgb(rgb, SOFT_FILL, SURFACE)) >= MIN_CONTRAST
            && ink_on(rgb).is_some()
    };

    let mut l = chosen_l.clamp(FROM, TO);
    let mut primary = if (l - chosen_l).abs() < f64::EPSILON && chosen_c <= MAX_CHROMA {
        chosen_rgb
    } else {
        shade_oklch(chosen_h, saturation, l)
    };
    while !reads(primary) && (TO - l) > 0.0 {
        l += STEP;
        primary = shade_oklch(chosen_h, saturation, l);
    }
    if !reads(primary) {
        primary = shade_oklch(chosen_h, 0.0, TO);
    }
    let fg = ink_on(primary).unwrap_or(INKS[0]);
    Some((
        Color::rgb(primary[0] as u8, primary[1] as u8, primary[2] as u8),
        Color::rgb(fg[0] as u8, fg[1] as u8, fg[2] as u8),
    ))
}

#[inline]
pub fn is_default_primary_rgb(c: Color) -> bool {
    c.a > 0 && c.r == 0x39 && c.g == 0xff && c.b == 0x14
}

#[inline]
pub fn is_default_primary_fg_rgb(c: Color) -> bool {
    c.a > 0
        && ((c.r == 0x14 && c.g == 0x14 && c.b == 0x14)
            || (c.r == 0x05 && c.g == 0x2e && c.b == 0x16))
}

#[inline]
pub fn remap_primary_color(c: Color, accent: Color) -> Color {
    if is_default_primary_rgb(c) {
        Color::rgba(accent.r, accent.g, accent.b, c.a)
    } else {
        c
    }
}

/// Partial style override applied in deterministic left-to-right order.
#[derive(Debug, Clone, Copy, Default)]
pub struct StylePatch {
    pub w: Option<Size>,
    pub h: Option<Size>,
    pub min_w: Option<f32>,
    pub max_w: Option<f32>,
    pub min_h: Option<f32>,
    pub max_h: Option<f32>,
    pub pad: Option<Edges>,
    pub gap: Option<f32>,
    pub bg: Option<Color>,
    pub color: Option<Color>,
    pub radius: Option<Corners>,
    pub border_width: Option<f32>,
    pub border_widths: Option<Edges>,
    pub border_color: Option<Color>,
    pub border_dashed: Option<bool>,
    pub font_size: Option<f32>,
    pub line_height: Option<f32>,
    pub font_weight: Option<u16>,
    pub font_family: Option<FontFamily>,
    pub tracking: Option<f32>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
    pub italic: Option<bool>,
    pub max_lines: Option<u8>,
    pub align: Option<Align>,
    pub justify: Option<Justify>,
    pub wrap: Option<bool>,
    pub overflow: Option<Overflow>,
    pub opacity: Option<f32>,
    pub scale: Option<f32>,
    pub rotation: Option<f32>,
    pub glow_radius: Option<f32>,
    pub glow_color: Option<Color>,
    pub effect: Option<FxKind>,
    pub loop_anim: Option<LoopAnim>,
    pub enter_anim: Option<EnterAnim>,
    pub animate_ms: Option<f32>,
}

/// Fully resolved style for a node.
#[derive(Debug, Clone, Copy)]
pub struct ComputedStyle {
    pub w: Size,
    pub h: Size,
    pub min_w: Option<f32>,
    pub max_w: Option<f32>,
    pub min_h: Option<f32>,
    pub max_h: Option<f32>,
    pub pad: Edges,
    pub gap: f32,
    pub bg: Color,
    pub color: Color,
    pub radius: Corners,
    pub border_width: f32,
    pub border_widths: Edges,
    pub border_color: Color,
    pub border_dashed: bool,
    pub font_size: f32,
    pub line_height: Option<f32>,
    pub font_weight: u16,
    pub font_family: FontFamily,
    pub tracking: f32,
    pub underline: bool,
    pub strikethrough: bool,
    pub italic: bool,
    pub max_lines: Option<u8>,
    pub align: Align,
    pub justify: Justify,
    pub wrap: bool,
    pub overflow: Overflow,
    pub opacity: f32,
    pub scale: f32,
    pub rotation: f32,
    pub glow_radius: f32,
    pub glow_color: Color,
    pub effect: FxKind,
    pub loop_anim: LoopAnim,
    pub enter_anim: EnterAnim,
    pub animate_ms: f32,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            w: Size::Fit,
            h: Size::Fit,
            min_w: None,
            max_w: None,
            min_h: None,
            max_h: None,
            pad: Edges::all(0.0),
            gap: 0.0,
            bg: Color::TRANSPARENT,
            color: Color::rgb(0xf4, 0xf6, 0xfa),
            radius: Corners::all(0.0),
            border_width: 0.0,
            border_widths: Edges::all(0.0),
            border_color: Color::TRANSPARENT,
            border_dashed: false,
            font_size: 15.0,
            line_height: None,
            font_weight: 400,
            font_family: FontFamily::Sans,
            tracking: 0.0,
            underline: false,
            strikethrough: false,
            italic: false,
            max_lines: None,
            align: Align::Start,
            justify: Justify::Start,
            wrap: false,
            overflow: Overflow::Visible,
            opacity: 1.0,
            scale: 1.0,
            rotation: 0.0,
            glow_radius: 0.0,
            glow_color: Color::TRANSPARENT,
            effect: FxKind::None,
            loop_anim: LoopAnim::None,
            enter_anim: EnterAnim::None,
            animate_ms: 0.0,
        }
    }
}

impl ComputedStyle {
    pub fn apply(&mut self, patch: &StylePatch) {
        if let Some(v) = patch.w {
            self.w = v;
        }
        if let Some(v) = patch.h {
            self.h = v;
        }
        if let Some(v) = patch.min_w {
            self.min_w = Some(v);
        }
        if let Some(v) = patch.max_w {
            self.max_w = Some(v);
        }
        if let Some(v) = patch.min_h {
            self.min_h = Some(v);
        }
        if let Some(v) = patch.max_h {
            self.max_h = Some(v);
        }
        if let Some(v) = patch.pad {
            self.pad = v;
        }
        if let Some(v) = patch.gap {
            self.gap = v;
        }
        if let Some(v) = patch.bg {
            self.bg = v;
        }
        if let Some(v) = patch.color {
            self.color = v;
        }
        if let Some(v) = patch.radius {
            self.radius = v;
        }
        if let Some(v) = patch.border_width {
            self.border_width = v;
            self.border_widths = Edges::all(v);
        }
        if let Some(e) = patch.border_widths {
            self.border_widths = e;
            self.border_width = e.top.max(e.right).max(e.bottom).max(e.left);
        }
        if let Some(v) = patch.border_color {
            self.border_color = v;
        }
        if let Some(v) = patch.border_dashed {
            self.border_dashed = v;
        }
        if let Some(v) = patch.font_size {
            self.font_size = v;
        }
        if let Some(v) = patch.line_height {
            self.line_height = Some(v);
        }
        if let Some(v) = patch.font_weight {
            self.font_weight = v;
        }
        if let Some(v) = patch.font_family {
            self.font_family = v;
        }
        if let Some(v) = patch.tracking {
            self.tracking = v;
        }
        if let Some(v) = patch.underline {
            self.underline = v;
        }
        if let Some(v) = patch.strikethrough {
            self.strikethrough = v;
        }
        if let Some(v) = patch.italic {
            self.italic = v;
        }
        if let Some(v) = patch.max_lines {
            self.max_lines = if v == 0 { None } else { Some(v) };
        }
        if let Some(v) = patch.align {
            self.align = v;
        }
        if let Some(v) = patch.justify {
            self.justify = v;
        }
        if let Some(v) = patch.wrap {
            self.wrap = v;
        }
        if let Some(v) = patch.overflow {
            self.overflow = v;
        }
        if let Some(v) = patch.opacity {
            self.opacity = v;
        }
        if let Some(v) = patch.scale {
            self.scale = v;
        }
        if let Some(v) = patch.rotation {
            self.rotation = v;
        }
        if let Some(v) = patch.glow_radius {
            self.glow_radius = v;
        }
        if let Some(v) = patch.glow_color {
            self.glow_color = v;
        }
        if let Some(v) = patch.effect {
            self.effect = v;
        }
        if let Some(v) = patch.loop_anim {
            self.loop_anim = v;
        }
        if let Some(v) = patch.enter_anim {
            self.enter_anim = v;
        }
        if let Some(v) = patch.animate_ms {
            self.animate_ms = v;
        }
    }

    pub fn clamp_w(&self, w: f32) -> f32 {
        let mut out = w;
        if let Some(min) = self.min_w {
            out = out.max(min);
        }
        if let Some(max) = self.max_w {
            out = out.min(max);
        }
        out
    }

    pub fn clamp_h(&self, h: f32) -> f32 {
        let mut out = h;
        if let Some(min) = self.min_h {
            out = out.max(min);
        }
        if let Some(max) = self.max_h {
            out = out.min(max);
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct VariantBlock {
    pub name: &'static str,
    pub patch: StylePatch,
}

#[derive(Debug, Clone)]
pub struct StyleRule {
    pub class: &'static str,
    pub base: StylePatch,
    pub hover: Option<StylePatch>,
    pub pressed: Option<StylePatch>,
    pub focus: Option<StylePatch>,
    pub variants: Vec<VariantBlock>,
}

#[derive(Debug, Clone, Default)]
pub struct StyleSheet {
    pub rules: Vec<StyleRule>,
}

impl StyleSheet {
    pub fn resolve(
        &self,
        classes: &[&'static str],
        variants: &[&'static str],
        hovered: bool,
        pressed: bool,
        focused: bool,
    ) -> ComputedStyle {
        self.resolve_with_parent(classes, variants, hovered, pressed, focused, None)
    }

    pub fn resolve_with_parent(
        &self,
        classes: &[&'static str],
        variants: &[&'static str],
        hovered: bool,
        pressed: bool,
        focused: bool,
        parent: Option<&ComputedStyle>,
    ) -> ComputedStyle {
        self.resolve_indexed(classes, variants, hovered, pressed, focused, parent, None)
    }

    pub fn resolve_indexed(
        &self,
        classes: &[&'static str],
        variants: &[&'static str],
        hovered: bool,
        pressed: bool,
        focused: bool,
        parent: Option<&ComputedStyle>,
        index: Option<&std::collections::HashMap<&'static str, usize>>,
    ) -> ComputedStyle {
        let mut out = ComputedStyle::default();
        if let Some(p) = parent {
            out.color = p.color;
            out.font_size = p.font_size;
            out.font_weight = p.font_weight;
            out.font_family = p.font_family;
            out.tracking = p.tracking;
            out.underline = p.underline;
            out.strikethrough = p.strikethrough;
            out.italic = p.italic;
        }
        for &cls in classes {
            let rule_opt = if let Some(idx_map) = index {
                idx_map.get(cls).and_then(|&i| self.rules.get(i))
            } else {
                self.rules.iter().find(|r| r.class == cls)
            };
            if let Some(rule) = rule_opt {
                out.apply(&rule.base);
                if hovered {
                    if let Some(h) = &rule.hover {
                        out.apply(h);
                    }
                }
                for vb in &rule.variants {
                    if variants.contains(&vb.name) {
                        out.apply(&vb.patch);
                    }
                }
                if focused {
                    if let Some(f) = &rule.focus {
                        out.apply(f);
                    }
                }
                if pressed {
                    if let Some(p) = &rule.pressed {
                        out.apply(p);
                    }
                }
            }
        }
        out
    }
}

impl ComputedStyle {
    /// True if two styles produce identical layout geometry (only visual paint properties differ).
    pub fn layout_eq(&self, other: &Self) -> bool {
        self.w == other.w
            && self.h == other.h
            && self.min_w == other.min_w
            && self.max_w == other.max_w
            && self.min_h == other.min_h
            && self.max_h == other.max_h
            && self.pad.top == other.pad.top
            && self.pad.right == other.pad.right
            && self.pad.bottom == other.pad.bottom
            && self.pad.left == other.pad.left
            && self.gap == other.gap
            && self.font_size == other.font_size
            && self.font_weight == other.font_weight
            && self.font_family == other.font_family
            && self.tracking == other.tracking
            && self.align == other.align
            && self.justify == other.justify
            && self.wrap == other.wrap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_variant_beats_idle_hover_while_pressed_still_applies() {
        let sheet = StyleSheet {
            rules: vec![StyleRule {
                class: "switch_track",
                base: StylePatch {
                    bg: Some(Color::rgba(255, 255, 255, 28)),
                    ..Default::default()
                },
                hover: Some(StylePatch {
                    bg: Some(Color::rgba(255, 255, 255, 42)),
                    ..Default::default()
                }),
                pressed: Some(StylePatch {
                    scale: Some(0.95),
                    ..Default::default()
                }),
                focus: None,
                variants: vec![VariantBlock {
                    name: "on",
                    patch: StylePatch {
                        bg: Some(Color::rgb(57, 255, 20)),
                        ..Default::default()
                    },
                }],
            }],
        };

        // Hovering an OFF switch brightens its gray track
        let off_hover = sheet.resolve(&["switch_track"], &[], true, false, false);
        assert_eq!(off_hover.bg, Color::rgba(255, 255, 255, 42));

        // Hovering an ON switch keeps its green #39ff14 background instead of turning gray
        let on_hover = sheet.resolve(&["switch_track"], &["on"], true, false, false);
        assert_eq!(on_hover.bg, Color::rgb(57, 255, 20));

        // Pressing an ON switch still applies press scale
        let on_press = sheet.resolve(&["switch_track"], &["on"], true, true, false);
        assert_eq!(on_press.bg, Color::rgb(57, 255, 20));
        assert!((on_press.scale - 0.95).abs() < 0.001);
    }

    #[test]
    fn oklch_team_accents_meet_wcag_contrast_and_pick_readable_foreground() {
        let surface = Color::rgb(26, 26, 26);
        for (name, hex) in [
            ("Devils red", "#ce1126"),
            ("Sabres navy", "#003087"),
            ("Bruins gold", "#ffb81c"),
            ("Ducks orange", "#f47a38"),
            ("Avalanche burgundy", "#6f263d"),
        ] {
            let (primary, fg) = accent_tokens_dark(hex)
                .unwrap_or_else(|| panic!("{name} ({hex}) should resolve to dark accent tokens"));
            assert!(
                wcag_contrast(primary, surface) >= 4.5,
                "{name} primary {:?} must meet 4.5:1 on dark surface",
                primary
            );
            assert!(
                wcag_contrast(fg, primary) >= 4.5,
                "{name} foreground {:?} must meet 4.5:1 on primary {:?}",
                fg,
                primary
            );
            assert_ne!(primary, Color::rgb(0x39, 0xff, 0x14), "{name} must not stay default green");
        }
        // Bright gold uses dark ink, deep navy lifts to bright readable blue
        let (_, bruins_fg) = accent_tokens_dark("#ffb81c").unwrap();
        assert_eq!(bruins_fg, Color::rgb(20, 20, 20));
        let (sabres_p, _) = accent_tokens_dark("#003087").unwrap();
        assert!(sabres_p.b > sabres_p.r && sabres_p.b > 150);
        assert!(accent_tokens_dark("not-a-color").is_none());
    }
}
