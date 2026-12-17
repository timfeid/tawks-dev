//! Runtime Tailwind CSS v4 -> Forma `StyleRule` compiler for server-sent `WorkflowDisplay::class`.

use forma_core::{
    resolve_token, Align, Color, Corners, Edges, FontFamily, Justify, LoopAnim, Overflow, Size,
    StylePatch, StyleRule,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct LayoutHint {
    pub is_flex: bool,
    pub is_col: bool,
    pub is_scroll: bool,
    pub is_stack: bool,
    pub is_hidden: bool,
    pub is_grid: bool,
    pub grid_cols: Option<u8>,
    pub uppercase: bool,
    pub capitalize: bool,
    pub text_align: Option<Justify>,
    pub self_center: bool,
    pub sticky_bottom: bool,
    pub mx_auto: bool,
    pub no_wrap: bool,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    pub border_top_color: Option<Color>,
    pub border_bottom_color: Option<Color>,
    pub clip_top_radius: f32,
}

#[derive(Debug, Clone)]
pub struct CompiledTailwind {
    pub base: StylePatch,
    pub hover: Option<StylePatch>,
    pub pressed: Option<StylePatch>,
    pub focus: Option<StylePatch>,
    pub layout: LayoutHint,
}

impl CompiledTailwind {
    pub fn into_rule(self, class: &'static str) -> StyleRule {
        StyleRule {
            class,
            base: self.base,
            hover: self.hover,
            pressed: self.pressed,
            focus: self.focus,
            variants: Vec::new(),
        }
    }
}

#[derive(Default)]
struct PatchAcc {
    patch: StylePatch,
    pad: Option<[f32; 4]>,
    radii: Option<[f32; 4]>,
    border_widths: Option<[f32; 4]>,
    border_col: Option<Color>,
    border_dashed: Option<bool>,
    ring_w: Option<f32>,
    ring_col: Option<Color>,
    grad_from: Option<Color>,
    grad_to: Option<Color>,
    has_sticky: bool,
    has_bottom_0: bool,
    layout: LayoutHint,
    any_set: bool,
}

impl PatchAcc {
    fn finish(mut self) -> (Option<StylePatch>, LayoutHint) {
        if let Some([t, r, b, l]) = self.pad {
            self.patch.pad = Some(Edges::trbl(t, r, b, l));
            self.any_set = true;
        }
        if let Some([tl, tr, br, bl]) = self.radii {
            self.patch.radius = Some(Corners::new(tl, tr, br, bl));
            if self.patch.overflow == Some(Overflow::Clip) && tl > 0.0 && tr > 0.0 {
                self.layout.clip_top_radius = tl.min(tr);
            }
            self.any_set = true;
        }
        if let Some([t, r, b, l]) = self.border_widths {
            let max_w = t.max(r).max(b).max(l);
            let col = self.border_col.or_else(|| resolve_token("tawks.border"));
            if max_w > 0.0 {
                // In CSS, padding sits inside the border (`border-top: 1px` + `pt-6` offsets content by 1+24=25px).
                // For asymmetric top/bottom divider borders on auto-height blocks, add the border thickness into
                // vertical padding so section cadence matches CSS border-box to the exact pixel.
                let is_uniform = (t - r).abs() < 0.01 && (r - b).abs() < 0.01 && (b - l).abs() < 0.01;
                if !is_uniform && (t > 0.0 || b > 0.0) && self.patch.h.is_none() {
                    let mut p = self.patch.pad.unwrap_or_default();
                    p.top += t;
                    p.bottom += b;
                    self.patch.pad = Some(p);
                }
                self.patch.border_widths = Some(Edges::trbl(t, r, b, l));
                self.patch.border_width = Some(max_w);
                if let Some(c) = col {
                    self.patch.border_color = Some(c);
                }
                if let Some(d) = self.border_dashed {
                    self.patch.border_dashed = Some(d);
                }
                self.any_set = true;
            } else {
                self.patch.border_widths = Some(Edges::all(0.0));
                self.patch.border_width = Some(0.0);
                self.any_set = true;
            }
        } else if let Some(c) = self.border_col {
            // Color-only override (e.g. hover:border-white/20)
            self.patch.border_color = Some(c);
            if let Some(d) = self.border_dashed {
                self.patch.border_dashed = Some(d);
            }
            self.any_set = true;
        } else if let Some(d) = self.border_dashed {
            self.patch.border_dashed = Some(d);
            self.any_set = true;
        }
        // Fallback ring -> border when no explicit border is set
        if self.patch.border_widths.is_none() && self.patch.border_color.is_none() {
            if let Some(rw) = self.ring_w {
                if rw > 0.0 {
                    let rc = self
                        .ring_col
                        .or_else(|| resolve_token("tawks.ring"))
                        .unwrap_or(Color::rgba(0xff, 0xff, 0xff, 0x26));
                    self.patch.border_widths = Some(Edges::all(rw));
                    self.patch.border_width = Some(rw);
                    self.patch.border_color = Some(rc);
                    self.any_set = true;
                }
            }
        }
        // Gradient fallback tint when bg is not explicitly set
        if self.patch.bg.is_none() {
            match (self.grad_from, self.grad_to) {
                (Some(a), Some(b)) => {
                    let mix = |x: u8, y: u8| ((x as u16 + y as u16) / 2) as u8;
                    self.patch.bg = Some(Color::rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a)));
                    self.any_set = true;
                }
                (Some(a), None) | (None, Some(a)) if a.a > 0 => {
                    self.patch.bg = Some(a);
                    self.any_set = true;
                }
                _ => {}
            }
        }
        let patch = if self.any_set { Some(self.patch) } else { None };
        (patch, self.layout)
    }
}

pub fn compile_tailwind(class_str: &str) -> CompiledTailwind {
    let mut base = PatchAcc::default();
    let mut hover = PatchAcc::default();
    let mut pressed = PatchAcc::default();
    let mut focus = PatchAcc::default();

    let is_mobile = forma_core::is_mobile_viewport();

    for raw in class_str.split_whitespace() {
        let mut parts = raw.rsplitn(2, ':');
        let util = parts.next().unwrap_or("");
        let prefix = parts.next();

        match prefix {
            None => apply_util(util, &mut base),
            Some("hover") => apply_util(util, &mut hover),
            Some("active") => apply_util(util, &mut pressed),
            Some("focus" | "focus-visible") => apply_util(util, &mut focus),
            Some("dark" | "motion-safe") => apply_util(util, &mut base),
            // Responsive desktop breakpoints: only apply when viewport >= 768px so mobile stays single-column!
            Some(p)
                if !is_mobile
                    && (matches!(
                        p,
                        "sm" | "md" | "lg" | "xl" | "2xl" | "@sm" | "@md" | "@lg" | "@xl" | "@2xl"
                            | "@3xl"
                    ) || p.starts_with("@min-[")) =>
            {
                apply_util(util, &mut base)
            }
            _ => {}
        }
    }

    if base.has_sticky && base.has_bottom_0 {
        base.layout.sticky_bottom = true;
    }
    let (base_patch, layout) = base.finish();
    let (hover_patch, _) = hover.finish();
    let (pressed_patch, _) = pressed.finish();
    let (focus_patch, _) = focus.finish();
    CompiledTailwind {
        base: base_patch.unwrap_or_default(),
        hover: hover_patch,
        pressed: pressed_patch,
        focus: focus_patch,
        layout,
    }
}

fn apply_util(raw: &str, acc: &mut PatchAcc) {
    let tok = raw.strip_prefix('!').unwrap_or(raw);
    let p = &mut acc.patch;

    match tok {
        "hidden" => {
            acc.layout.is_hidden = true;
            return;
        }
        "block" | "inline-block" | "inline" => {
            acc.layout.is_hidden = false;
            return;
        }
        "flex" | "inline-flex" => {
            acc.layout.is_hidden = false;
            acc.layout.is_flex = true;
            return;
        }
        "flex-col" => {
            acc.layout.is_hidden = false;
            acc.layout.is_flex = true;
            acc.layout.is_col = true;
            return;
        }
        "flex-row" | "flex-row-reverse" => {
            acc.layout.is_hidden = false;
            acc.layout.is_flex = true;
            acc.layout.is_col = false;
            return;
        }
        "grid" => {
            acc.layout.is_hidden = false;
            acc.layout.is_grid = true;
            return;
        }
        "grid-cols-1" => {
            acc.layout.is_grid = true;
            acc.layout.grid_cols = Some(1);
            return;
        }
        "grid-cols-2" => {
            acc.layout.is_grid = true;
            acc.layout.grid_cols = Some(2);
            return;
        }
        "grid-cols-3" => {
            acc.layout.is_grid = true;
            acc.layout.grid_cols = Some(3);
            return;
        }
        "grid-cols-4" => {
            acc.layout.is_grid = true;
            acc.layout.grid_cols = Some(4);
            return;
        }
        "flex-wrap" => {
            p.wrap = Some(true);
            acc.any_set = true;
            return;
        }
        "flex-1" | "flex-grow" | "grow" => {
            p.w = Some(Size::Fill);
            acc.any_set = true;
            return;
        }
        "overflow-y-auto" | "overflow-auto" | "overflow-y-scroll" => {
            acc.layout.is_scroll = true;
            return;
        }
        "overflow-hidden" | "overflow-clip" | "overflow-x-hidden" | "truncate" | "object-cover" => {
            p.overflow = Some(Overflow::Clip);
            acc.any_set = true;
            return;
        }
        "aspect-video" | "aspect-[16/9]" => {
            if p.h.is_none() {
                p.h = Some(Size::Px(168.0));
                acc.any_set = true;
            }
            return;
        }
        "aspect-square" => {
            if p.h.is_none() {
                p.h = Some(Size::Px(180.0));
                acc.any_set = true;
            }
            return;
        }
        "overflow-visible" => {
            p.overflow = Some(Overflow::Visible);
            acc.any_set = true;
            return;
        }
        "place-items-center" => {
            p.align = Some(Align::Center);
            p.justify = Some(Justify::Center);
            acc.any_set = true;
            return;
        }
        "items-start" => {
            p.align = Some(Align::Start);
            acc.any_set = true;
            return;
        }
        "items-center" => {
            p.align = Some(Align::Center);
            acc.any_set = true;
            return;
        }
        "items-end" | "items-baseline" => {
            p.align = Some(Align::End);
            acc.any_set = true;
            return;
        }
        "items-stretch" => {
            p.align = Some(Align::Stretch);
            acc.any_set = true;
            return;
        }
        "justify-start" => {
            p.justify = Some(Justify::Start);
            acc.any_set = true;
            return;
        }
        "justify-center" => {
            p.justify = Some(Justify::Center);
            acc.any_set = true;
            return;
        }
        "justify-end" => {
            p.justify = Some(Justify::End);
            acc.any_set = true;
            return;
        }
        "justify-between" => {
            p.justify = Some(Justify::Between);
            acc.any_set = true;
            return;
        }
        "font-sans" => {
            p.font_family = Some(FontFamily::Sans);
            acc.any_set = true;
            return;
        }
        "font-mono" => {
            p.font_family = Some(FontFamily::Mono);
            acc.any_set = true;
            return;
        }
        "font-brand" | "font-themed" => {
            p.font_family = Some(FontFamily::Brand);
            acc.any_set = true;
            return;
        }
        "underline" => {
            p.underline = Some(true);
            acc.any_set = true;
            return;
        }
        "no-underline" => {
            p.underline = Some(false);
            acc.any_set = true;
            return;
        }
        "line-through" => {
            p.strikethrough = Some(true);
            acc.any_set = true;
            return;
        }
        "italic" => {
            p.italic = Some(true);
            acc.any_set = true;
            return;
        }
        "not-italic" => {
            p.italic = Some(false);
            acc.any_set = true;
            return;
        }
        "line-clamp-none" => {
            p.max_lines = Some(0);
            acc.any_set = true;
            return;
        }
        "shadow-xs" | "shadow-sm" => {
            p.glow_radius = Some(4.0);
            p.glow_color = Some(Color::rgba(0, 0, 0, 56));
            acc.any_set = true;
            return;
        }
        "shadow" | "shadow-md" | "drop-shadow" | "drop-shadow-sm" => {
            p.glow_radius = Some(8.0);
            p.glow_color = Some(Color::rgba(0, 0, 0, 88));
            acc.any_set = true;
            return;
        }
        "shadow-lg" | "drop-shadow-lg" => {
            p.glow_radius = Some(14.0);
            p.glow_color = Some(Color::rgba(0, 0, 0, 115));
            acc.any_set = true;
            return;
        }
        "shadow-xl" | "shadow-2xl" => {
            p.glow_radius = Some(22.0);
            p.glow_color = Some(Color::rgba(0, 0, 0, 145));
            acc.any_set = true;
            return;
        }
        "shadow-none" => {
            p.glow_radius = Some(0.0);
            p.glow_color = Some(Color::TRANSPARENT);
            acc.any_set = true;
            return;
        }
        "ring" | "ring-1" => {
            acc.ring_w = Some(1.0);
            return;
        }
        "ring-2" => {
            acc.ring_w = Some(2.0);
            return;
        }
        "ring-0" => {
            acc.ring_w = Some(0.0);
            return;
        }
        "transition" | "transition-all" | "transition-colors" | "transition-opacity"
        | "transition-transform" | "transition-shadow" => {
            p.animate_ms = p.animate_ms.or(Some(150.0));
            acc.any_set = true;
            return;
        }
        "animate-pulse" => {
            p.loop_anim = Some(LoopAnim::Pulse);
            acc.any_set = true;
            return;
        }
        "animate-spin" => {
            p.loop_anim = Some(LoopAnim::Spin);
            acc.any_set = true;
            return;
        }
        "animate-ping" => {
            p.loop_anim = Some(LoopAnim::Ping);
            acc.any_set = true;
            return;
        }
        "animate-bounce" => {
            p.loop_anim = Some(LoopAnim::Bounce(0));
            acc.any_set = true;
            return;
        }
        "animate-bounce-1" => {
            p.loop_anim = Some(LoopAnim::Bounce(135));
            acc.any_set = true;
            return;
        }
        "animate-bounce-2" => {
            p.loop_anim = Some(LoopAnim::Bounce(270));
            acc.any_set = true;
            return;
        }
        "animate-wiggle" => {
            p.loop_anim = Some(LoopAnim::Wiggle);
            acc.any_set = true;
            return;
        }
        "rotate-0" => {
            p.rotation = Some(0.0);
            acc.any_set = true;
            return;
        }
        "rotate-45" => {
            p.rotation = Some(45.0f32.to_radians());
            acc.any_set = true;
            return;
        }
        "rotate-90" => {
            p.rotation = Some(90.0f32.to_radians());
            acc.any_set = true;
            return;
        }
        "rotate-180" => {
            p.rotation = Some(180.0f32.to_radians());
            acc.any_set = true;
            return;
        }
        "-rotate-90" => {
            p.rotation = Some((-90.0f32).to_radians());
            acc.any_set = true;
            return;
        }
        "divide-y" | "divide-x" => {
            p.gap = p.gap.or(Some(4.0));
            acc.any_set = true;
            return;
        }
        "border-dashed" | "border-dotted" => {
            acc.border_dashed = Some(true);
            return;
        }
        "border-solid" => {
            acc.border_dashed = Some(false);
            return;
        }
        "border-none" => {
            acc.border_widths = Some([0.0; 4]);
            return;
        }
        "border-t" => {
            acc.border_widths.get_or_insert([0.0; 4])[0] = 1.0;
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "border-r" => {
            acc.border_widths.get_or_insert([0.0; 4])[1] = 1.0;
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "border-b" => {
            acc.border_widths.get_or_insert([0.0; 4])[2] = 1.0;
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "border-l" => {
            acc.border_widths.get_or_insert([0.0; 4])[3] = 1.0;
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "border-x" => {
            let bw = acc.border_widths.get_or_insert([0.0; 4]);
            bw[1] = 1.0;
            bw[3] = 1.0;
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "border-y" => {
            let bw = acc.border_widths.get_or_insert([0.0; 4]);
            bw[0] = 1.0;
            bw[2] = 1.0;
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "border" => {
            acc.border_widths = Some([1.0; 4]);
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        "rounded" => {
            acc.radii = Some([4.0; 4]);
            return;
        }
        "uppercase" => {
            acc.layout.uppercase = true;
            return;
        }
        "capitalize" => {
            acc.layout.capitalize = true;
            return;
        }
        "text-center" => {
            acc.layout.text_align = Some(Justify::Center);
            return;
        }
        "text-right" => {
            acc.layout.text_align = Some(Justify::End);
            return;
        }
        "text-left" => {
            acc.layout.text_align = Some(Justify::Start);
            return;
        }
        "self-center" => {
            acc.layout.self_center = true;
            return;
        }
        "sticky" => {
            acc.has_sticky = true;
            return;
        }
        "bottom-0" => {
            acc.has_bottom_0 = true;
            return;
        }
        "mx-auto" => {
            acc.layout.mx_auto = true;
            return;
        }
        "whitespace-nowrap" => {
            acc.layout.no_wrap = true;
            return;
        }
        _ => {}
    }

    if let Some(rest) = tok.strip_prefix("grid-cols-") {
        if let Ok(n) = rest.parse::<u8>() {
            acc.layout.is_grid = true;
            acc.layout.grid_cols = Some(n);
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("w-") {
        if let Some(sz) = parse_size(rest) {
            p.w = Some(sz);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("h-") {
        if let Some(sz) = parse_size(rest) {
            p.h = Some(sz);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("size-") {
        if let Some(sz) = parse_size(rest) {
            p.w = Some(sz);
            p.h = Some(sz);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("max-w-") {
        if let Some(px) = parse_max_w(rest) {
            p.max_w = Some(px);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("min-w-") {
        if let Some(px) = parse_spacing(rest) {
            p.min_w = Some(px);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("min-h-") {
        if let Some(px) = parse_spacing(rest) {
            p.min_h = Some(px);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("max-h-") {
        if let Some(px) = parse_spacing(rest) {
            p.max_h = Some(px);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("line-clamp-") {
        if let Ok(n) = rest.parse::<u8>() {
            p.max_lines = Some(n);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("gap-") {
        let r = rest
            .strip_prefix("x-")
            .or_else(|| rest.strip_prefix("y-"))
            .unwrap_or(rest);
        if let Some(px) = parse_spacing(r) {
            p.gap = Some(px);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("space-y-").or_else(|| tok.strip_prefix("space-x-")) {
        if let Some(px) = parse_spacing(rest) {
            p.gap = Some(px);
            acc.any_set = true;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("mt-") {
        if let Some(px) = parse_spacing(rest) {
            acc.layout.margin_top = px;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("mb-") {
        if let Some(px) = parse_spacing(rest) {
            acc.layout.margin_bottom = px;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("my-") {
        if let Some(px) = parse_spacing(rest) {
            acc.layout.margin_top = px;
            acc.layout.margin_bottom = px;
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("m-") {
        if let Some(px) = parse_spacing(rest) {
            acc.layout.margin_top = px;
            acc.layout.margin_bottom = px;
            if px > 0.0 {
                acc.layout.margin_left = px;
                acc.layout.margin_right = px;
            }
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("mx-") {
        if let Some(px) = parse_spacing(rest) {
            if px > 0.0 {
                acc.layout.margin_left = px;
                acc.layout.margin_right = px;
            }
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("ml-") {
        if let Some(px) = parse_spacing(rest) {
            if px > 0.0 {
                acc.layout.margin_left = px;
            }
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("mr-") {
        if let Some(px) = parse_spacing(rest) {
            if px > 0.0 {
                acc.layout.margin_right = px;
            }
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("p-") {
        if let Some(px) = parse_spacing(rest) {
            acc.pad = Some([px, px, px, px]);
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("px-") {
        if let Some(px) = parse_spacing(rest) {
            let e = acc.pad.get_or_insert([0.0; 4]);
            e[1] = px;
            e[3] = px;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("py-") {
        if let Some(px) = parse_spacing(rest) {
            let e = acc.pad.get_or_insert([0.0; 4]);
            e[0] = px;
            e[2] = px;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("pt-") {
        if let Some(px) = parse_spacing(rest) {
            acc.pad.get_or_insert([0.0; 4])[0] = px;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("pr-") {
        if let Some(px) = parse_spacing(rest) {
            acc.pad.get_or_insert([0.0; 4])[1] = px;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("pb-") {
        if let Some(px) = parse_spacing(rest) {
            acc.pad.get_or_insert([0.0; 4])[2] = px;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("pl-") {
        if let Some(px) = parse_spacing(rest) {
            acc.pad.get_or_insert([0.0; 4])[3] = px;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("rounded-t-") {
        if let Some(r) = parse_radius(rest) {
            let arr = acc.radii.get_or_insert([0.0; 4]);
            arr[0] = r;
            arr[1] = r;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("rounded-b-") {
        if let Some(r) = parse_radius(rest) {
            let arr = acc.radii.get_or_insert([0.0; 4]);
            arr[2] = r;
            arr[3] = r;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("rounded-l-") {
        if let Some(r) = parse_radius(rest) {
            let arr = acc.radii.get_or_insert([0.0; 4]);
            arr[0] = r;
            arr[3] = r;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("rounded-r-") {
        if let Some(r) = parse_radius(rest) {
            let arr = acc.radii.get_or_insert([0.0; 4]);
            arr[1] = r;
            arr[2] = r;
            return;
        }
    } else if let Some(rest) = tok.strip_prefix("rounded-") {
        if let Some(r) = parse_radius(rest) {
            acc.radii = Some([r; 4]);
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("border-") {
        // Per-side widths: border-t-2, border-l-5, border-b-0, border-x-2, border-y-2, etc.
        let side_parsed: Option<([bool; 4], &str)> = if let Some(v) = rest.strip_prefix("t-") {
            Some(([true, false, false, false], v))
        } else if let Some(v) = rest.strip_prefix("r-") {
            Some(([false, true, false, false], v))
        } else if let Some(v) = rest.strip_prefix("b-") {
            Some(([false, false, true, false], v))
        } else if let Some(v) = rest.strip_prefix("l-") {
            Some(([false, false, false, true], v))
        } else if let Some(v) = rest.strip_prefix("x-") {
            Some(([false, true, false, true], v))
        } else if let Some(v) = rest.strip_prefix("y-") {
            Some(([true, false, true, false], v))
        } else {
            None
        };
        if let Some((mask, val)) = side_parsed {
            if let Ok(w) = val.parse::<f32>() {
                let bw = acc.border_widths.get_or_insert([0.0; 4]);
                for i in 0..4 {
                    if mask[i] {
                        bw[i] = w;
                    }
                }
                acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
                return;
            }
            if let Some(c) = resolve_color(val) {
                let bw = acc.border_widths.get_or_insert([0.0; 4]);
                for i in 0..4 {
                    if mask[i] && bw[i] == 0.0 {
                        bw[i] = 1.0;
                    }
                }
                acc.border_col = Some(c);
                return;
            }
        }
        if let Ok(w) = rest.parse::<f32>() {
            acc.border_widths = Some([w; 4]);
            acc.border_col = acc.border_col.or_else(|| resolve_token("tawks.border"));
            return;
        }
        if let Some(c) = resolve_color(rest) {
            acc.border_col = Some(c);
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("ring-") {
        if let Ok(w) = rest.parse::<f32>() {
            acc.ring_w = Some(w);
            return;
        }
        if let Some(c) = resolve_color(rest) {
            acc.ring_w = acc.ring_w.or(Some(1.0));
            acc.ring_col = Some(c);
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("from-") {
        if let Some(c) = resolve_color(rest) {
            acc.grad_from = Some(c);
            return;
        }
    }
    if let Some(rest) = tok.strip_prefix("to-") {
        if let Some(c) = resolve_color(rest) {
            acc.grad_to = Some(c);
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("bg-") {
        if let Some(c) = resolve_color(rest) {
            p.bg = Some(c);
            acc.any_set = true;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("text-") {
        if let Some(sz) = parse_font_size(rest) {
            p.font_size = Some(sz);
            acc.any_set = true;
            return;
        }
        if let Some(c) = resolve_color(rest) {
            p.color = Some(c);
            acc.any_set = true;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("font-") {
        if let Some(w) = parse_font_weight(rest) {
            p.font_weight = Some(w);
            acc.any_set = true;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("leading-") {
        let lh = match rest {
            "none" => p.font_size.map(|s| s * 1.0),
            "tight" => p.font_size.map(|s| s * 1.25),
            "snug" => p.font_size.map(|s| s * 1.375),
            "normal" => p.font_size.map(|s| s * 1.5),
            "relaxed" => p.font_size.map(|s| s * 1.625),
            "loose" => p.font_size.map(|s| s * 2.0),
            _ => parse_spacing(rest),
        };
        if let Some(v) = lh {
            p.line_height = Some(v);
            acc.any_set = true;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("tracking-") {
        let tr = match rest {
            "tighter" => Some(-0.8),
            "tight" => Some(-0.4),
            "normal" => Some(0.0),
            "wide" => Some(0.4),
            "wider" => Some(0.6),
            "widest" => Some(1.4),
            _ => None,
        };
        if let Some(v) = tr {
            p.tracking = Some(v);
            acc.any_set = true;
            return;
        }
    }

    if tok.starts_with("transition-[") {
        p.animate_ms = p.animate_ms.or(Some(150.0));
        acc.any_set = true;
        return;
    }

    if let Some(rest) = tok.strip_prefix("scale-") {
        if let Ok(n) = rest.parse::<f32>() {
            p.scale = Some((n / 100.0).clamp(0.01, 3.0));
            acc.any_set = true;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("opacity-") {
        if let Ok(n) = rest.parse::<f32>() {
            p.opacity = Some((n / 100.0).clamp(0.0, 1.0));
            acc.any_set = true;
            return;
        }
    }

    if let Some(rest) = tok.strip_prefix("duration-") {
        if let Ok(ms) = rest.parse::<f32>() {
            p.animate_ms = Some(ms);
            acc.any_set = true;
        }
    }
}

fn parse_spacing(val: &str) -> Option<f32> {
    if val == "px" {
        return Some(1.0);
    }
    if let Some(inner) = val.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        if let Some(px) = inner.strip_suffix("px") {
            return px.parse::<f32>().ok();
        }
        if let Some(rem) = inner.strip_suffix("rem") {
            return rem.parse::<f32>().ok().map(|v| v * 16.0);
        }
        return inner.parse::<f32>().ok();
    }
    val.parse::<f32>().ok().map(|n| n * 4.0)
}

fn parse_size(val: &str) -> Option<Size> {
    match val {
        "full" | "screen" => Some(Size::Fill),
        "fit" | "auto" | "max" | "min" => Some(Size::Fit),
        _ => {
            if let Some(inner) = val.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                if let Some(pct) = inner.strip_suffix('%') {
                    return pct.parse::<f32>().ok().map(Size::Pct);
                }
            }
            parse_spacing(val).map(Size::Px)
        }
    }
}

fn parse_max_w(val: &str) -> Option<f32> {
    match val {
        "xs" => Some(320.0),
        "sm" => Some(384.0),
        "md" => Some(448.0),
        "lg" => Some(512.0),
        "xl" => Some(576.0),
        "2xl" => Some(672.0),
        "3xl" => Some(768.0),
        "4xl" => Some(896.0),
        "5xl" => Some(1024.0),
        "6xl" => Some(1152.0),
        _ => parse_spacing(val),
    }
}

fn parse_radius(val: &str) -> Option<f32> {
    match val {
        "none" => Some(0.0),
        "xs" => Some(2.0),
        "sm" => Some(4.0),
        "md" => Some(6.0),
        "lg" => Some(8.0),
        "xl" => Some(12.0),
        "2xl" => Some(16.0),
        "3xl" => Some(24.0),
        "full" => Some(999.0),
        _ => parse_spacing(val),
    }
}

fn parse_font_size(val: &str) -> Option<f32> {
    match val {
        "xs" => Some(12.0),
        "sm" => Some(14.0),
        "base" => Some(16.0),
        "lg" => Some(18.0),
        "xl" => Some(20.0),
        "2xl" => Some(24.0),
        "3xl" => Some(30.0),
        "4xl" => Some(36.0),
        "5xl" => Some(48.0),
        "6xl" => Some(60.0),
        _ => {
            if val.starts_with('[') && val.ends_with(']') {
                parse_spacing(val)
            } else {
                None
            }
        }
    }
}

fn parse_font_weight(val: &str) -> Option<u16> {
    match val {
        "thin" => Some(100),
        "light" => Some(300),
        "normal" => Some(400),
        "medium" => Some(500),
        "semibold" => Some(600),
        "bold" => Some(700),
        "extrabold" => Some(800),
        "black" => Some(900),
        _ => None,
    }
}

fn parse_alpha(s: &str) -> Option<u8> {
    let f = if let Some(inner) = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        if let Some(pct) = inner.strip_suffix('%') {
            pct.parse::<f32>().ok()? / 100.0
        } else {
            inner.parse::<f32>().ok()?
        }
    } else {
        s.parse::<f32>().ok()? / 100.0
    };
    Some((f.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub fn resolve_color(spec: &str) -> Option<Color> {
    let (base, alpha) = match spec.split_once('/') {
        Some((b, a)) => (b, parse_alpha(a)),
        None => (spec, None),
    };

    let mut col = if let Some(inner) = base.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        parse_hex_color(inner)?
    } else {
        match base {
            "transparent" => Color::TRANSPARENT,
            "white" => Color::rgb(0xff, 0xff, 0xff),
            "black" => Color::rgb(0x00, 0x00, 0x00),
            "background" | "popover" => resolve_token("tawks.bg")?,
            "sidebar" => resolve_token("tawks.sidebar")?,
            "sidebar-background" => resolve_token("tawks.sidebar_bg")?,
            "sidebar-accent" => resolve_token("tawks.input")?,
            "sidebar-border" => resolve_token("tawks.border")?,
            "sidebar-foreground" | "sidebar-accent-foreground" => Color::rgb(0xf4, 0xf4, 0xf5),
            "card" => resolve_token("tawks.card")?,
            "card-foreground" | "popover-foreground" | "secondary-foreground"
            | "accent-foreground" | "destructive-foreground" => resolve_token("tawks.fg")?,
            "primary" => resolve_token("tawks.primary")?,
            "primary-foreground" => resolve_token("tawks.primary_fg")?,
            "foreground" => resolve_token("tawks.fg")?,
            "muted" => resolve_token("tawks.muted_bg")?,
            "secondary" | "input" => resolve_token("tawks.input")?,
            "accent" => resolve_token("tawks.accent")?,
            "ring" => resolve_token("tawks.ring")?,
            "muted-foreground" => resolve_token("tawks.muted")?,
            "border" => resolve_token("tawks.border")?,
            "destructive" => resolve_token("tawks.destructive")?,
            // Tailwind v4 neutral palette (exact sRGB equivalents of oklch)
            "neutral-50" => Color::rgb(0xfa, 0xfa, 0xfa),
            "neutral-100" => Color::rgb(0xf5, 0xf5, 0xf5),
            "neutral-200" => Color::rgb(0xe5, 0xe5, 0xe5),
            "neutral-300" => Color::rgb(0xd4, 0xd4, 0xd4),
            "neutral-400" => Color::rgb(0xa1, 0xa1, 0xa1),
            "neutral-500" => Color::rgb(0x73, 0x73, 0x73),
            "neutral-600" => Color::rgb(0x52, 0x52, 0x52),
            "neutral-700" => Color::rgb(0x40, 0x40, 0x40),
            "neutral-800" => Color::rgb(0x26, 0x26, 0x26),
            "neutral-900" => Color::rgb(0x17, 0x17, 0x17),
            "neutral-950" => Color::rgb(0x0a, 0x0a, 0x0a),
            // Tailwind v4 zinc / slate / gray / stone palettes
            "zinc-50" | "slate-50" | "gray-50" | "stone-50" => Color::rgb(0xfa, 0xfa, 0xfa),
            "zinc-100" | "slate-100" | "gray-100" | "stone-100" => Color::rgb(0xf4, 0xf4, 0xf5),
            "zinc-200" | "slate-200" | "gray-200" | "stone-200" => Color::rgb(0xe4, 0xe4, 0xe7),
            "zinc-300" | "slate-300" | "gray-300" | "stone-300" => Color::rgb(0xd4, 0xd4, 0xd8),
            "zinc-400" | "slate-400" | "gray-400" | "stone-400" => Color::rgb(0x9f, 0x9f, 0xa9),
            "zinc-500" | "slate-500" | "gray-500" | "stone-500" => Color::rgb(0x71, 0x71, 0x7b),
            "zinc-600" | "slate-600" | "gray-600" | "stone-600" => Color::rgb(0x52, 0x52, 0x5c),
            "zinc-700" | "slate-700" | "gray-700" | "stone-700" => Color::rgb(0x3f, 0x3f, 0x46),
            "zinc-800" | "slate-800" | "gray-800" | "stone-800" => Color::rgb(0x27, 0x27, 0x2a),
            "zinc-900" | "slate-900" | "gray-900" | "stone-900" => Color::rgb(0x18, 0x18, 0x1b),
            "zinc-950" | "slate-950" | "gray-950" | "stone-950" => Color::rgb(0x09, 0x09, 0x0b),
            "rose-100" => Color::rgb(0xff, 0xe4, 0xe6),
            "rose-200" => Color::rgb(0xfe, 0xcd, 0xd3),
            "rose-300" => Color::rgb(0xfd, 0xa4, 0xaf),
            "rose-400" => Color::rgb(0xfb, 0x71, 0x85),
            "rose-500" => Color::rgb(0xf4, 0x3f, 0x5e),
            "rose-600" => Color::rgb(0xe1, 0x1d, 0x48),
            "rose-900" | "rose-950" => Color::rgb(0x4c, 0x05, 0x19),
            "red-200" => Color::rgb(0xfe, 0xca, 0xca),
            "red-300" => Color::rgb(0xfc, 0xa5, 0xa5),
            "red-400" => Color::rgb(0xf8, 0x71, 0x71),
            "red-500" => Color::rgb(0xfb, 0x2c, 0x36),
            "red-600" => Color::rgb(0xdc, 0x26, 0x26),
            "red-900" | "red-950" => Color::rgb(0x45, 0x0a, 0x0a),
            "amber-200" | "yellow-200" => Color::rgb(0xfd, 0xe6, 0x8a),
            "amber-300" | "yellow-300" => Color::rgb(0xfc, 0xd3, 0x4d),
            "amber-400" | "yellow-400" => Color::rgb(0xfb, 0xbf, 0x24),
            "amber-500" | "yellow-500" => Color::rgb(0xf5, 0x9e, 0x0b),
            "amber-600" | "yellow-600" => Color::rgb(0xd9, 0x77, 0x06),
            "amber-900" | "amber-950" | "yellow-900" | "yellow-950" => Color::rgb(0x45, 0x1a, 0x03),
            "emerald-200" | "green-200" => Color::rgb(0xa7, 0xf3, 0xd0),
            "emerald-300" | "green-300" => Color::rgb(0x6e, 0xe7, 0xb7),
            "emerald-400" | "green-400" => Color::rgb(0x34, 0xd3, 0x99),
            "emerald-500" | "green-500" => Color::rgb(0x10, 0xb9, 0x81),
            "emerald-600" | "green-600" => Color::rgb(0x05, 0x96, 0x69),
            "emerald-900" | "emerald-950" | "green-900" | "green-950" => Color::rgb(0x02, 0x2c, 0x22),
            "cyan-300" | "sky-300" | "teal-300" => Color::rgb(0x7d, 0xd3, 0xfc),
            "cyan-400" | "sky-400" | "teal-400" => Color::rgb(0x38, 0xbd, 0xf8),
            "cyan-500" | "sky-500" | "teal-500" => Color::rgb(0x06, 0xb6, 0xd4),
            "blue-300" => Color::rgb(0x93, 0xc5, 0xfd),
            "blue-400" => Color::rgb(0x60, 0xa5, 0xfa),
            "blue-500" => Color::rgb(0x3b, 0x82, 0xf6),
            "blue-600" => Color::rgb(0x25, 0x63, 0xeb),
            "indigo-300" => Color::rgb(0xa5, 0xb4, 0xfc),
            "indigo-400" => Color::rgb(0x81, 0x8c, 0xf8),
            "indigo-500" => Color::rgb(0x63, 0x66, 0xf1),
            "purple-300" | "violet-300" => Color::rgb(0xd8, 0xb4, 0xfe),
            "purple-400" | "violet-400" => Color::rgb(0xc0, 0x84, 0xfc),
            "purple-500" | "violet-500" => Color::rgb(0xa8, 0x55, 0xf7),
            "fuchsia-300" => Color::rgb(0xf0, 0xab, 0xfc),
            "fuchsia-400" => Color::rgb(0xe8, 0x79, 0xf9),
            "fuchsia-500" => Color::rgb(0xd9, 0x46, 0xef),
            "pink-300" => Color::rgb(0xf9, 0xa8, 0xd4),
            "pink-400" => Color::rgb(0xf4, 0x72, 0xb6),
            "pink-500" => Color::rgb(0xec, 0x48, 0x99),
            "lime-300" => Color::rgb(0xbe, 0xf2, 0x64),
            "lime-400" => Color::rgb(0xa3, 0xe6, 0x35),
            "lime-500" => Color::rgb(0x84, 0xcc, 0x16),
            "orange-300" => Color::rgb(0xfd, 0xba, 0x74),
            "orange-400" => Color::rgb(0xfb, 0x92, 0x3c),
            "orange-500" => Color::rgb(0xf9, 0x73, 0x16),
            _ => return None,
        }
    };

    if let Some(a) = alpha {
        col.a = a;
    }
    Some(col)
}

fn parse_hex_color(s: &str) -> Option<Color> {
    let hex = s.trim().strip_prefix('#')?;
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(Color::rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color::rgba(r, g, b, a))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailwind_animation_and_transition_utilities() {
        let sw = compile_tailwind("transition-all duration-150 active:scale-95");
        assert_eq!(sw.base.animate_ms, Some(150.0));
        assert_eq!(sw.pressed.and_then(|p| p.scale), Some(0.95));

        let bar = compile_tailwind("transition-[width] duration-300");
        assert_eq!(bar.base.animate_ms, Some(300.0));

        let spin = compile_tailwind("animate-spin");
        assert_eq!(spin.base.loop_anim, Some(LoopAnim::Spin));

        let pulse = compile_tailwind("animate-pulse");
        assert_eq!(pulse.base.loop_anim, Some(LoopAnim::Pulse));

        let ping = compile_tailwind("animate-ping");
        assert_eq!(ping.base.loop_anim, Some(LoopAnim::Ping));

        let bounce = compile_tailwind("animate-bounce");
        assert_eq!(bounce.base.loop_anim, Some(LoopAnim::Bounce(0)));

        let chev = compile_tailwind("transition-transform duration-150 rotate-90");
        assert_eq!(chev.base.animate_ms, Some(150.0));
        assert!((chev.base.rotation.unwrap() - 90.0f32.to_radians()).abs() < 0.001);
    }

    #[test]
    fn tailwind_per_side_borders_dashed_typography_shadows_and_tokens() {
        let embed = compile_tailwind("rounded-lg border border-l-5 border-border bg-background");
        assert_eq!(embed.base.border_widths, Some(Edges::trbl(1.0, 1.0, 1.0, 5.0)));
        assert_eq!(embed.base.border_color, Some(Color::rgb(0x1d, 0x1b, 0x1b)));

        let dashed = compile_tailwind("border border-dashed border-foreground/15");
        assert_eq!(dashed.base.border_dashed, Some(true));
        assert_eq!(dashed.base.border_widths, Some(Edges::all(1.0)));

        let typo = compile_tailwind("underline line-through italic line-clamp-2 min-h-11 max-h-64");
        assert_eq!(typo.base.underline, Some(true));
        assert_eq!(typo.base.strikethrough, Some(true));
        assert_eq!(typo.base.italic, Some(true));
        assert_eq!(typo.base.max_lines, Some(2));
        assert_eq!(typo.base.min_h, Some(44.0));
        assert_eq!(typo.base.max_h, Some(256.0));

        let sh = compile_tailwind("shadow-lg focus-visible:ring-2 focus-visible:ring-ring motion-safe:animate-spin");
        assert_eq!(sh.base.glow_radius, Some(14.0));
        assert_eq!(sh.base.loop_anim, Some(LoopAnim::Spin));
        assert_eq!(sh.focus.and_then(|f| f.border_widths), Some(Edges::all(2.0)));

        assert_eq!(resolve_color("input"), Some(Color::rgb(0x26, 0x26, 0x26)));
        assert_eq!(resolve_color("secondary"), Some(Color::rgb(0x26, 0x26, 0x26)));
        assert_eq!(resolve_color("muted"), Some(Color::rgb(0x3f, 0x3f, 0x3f)));
    }
}
