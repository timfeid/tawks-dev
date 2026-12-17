//! Native Lucide SVG vector icon rasterizer (all 1,665 icons, rendered once into the GPU R8 glyph atlas).

use crate::lucide_data::LUCIDE_ICONS;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tiny_skia::{
    Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform,
};

fn to_kebab_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut prev_lower_or_digit = false;
    for ch in name.chars() {
        if ch == '_' || ch == ' ' {
            if !out.ends_with('-') && !out.is_empty() {
                out.push('-');
            }
            prev_lower_or_digit = false;
        } else if ch.is_ascii_uppercase() {
            if prev_lower_or_digit && !out.ends_with('-') {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = false;
        } else {
            out.push(ch);
            prev_lower_or_digit = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        }
    }
    out
}

fn icon_alias(name: &str) -> &str {
    match name {
        "game" => "gamepad-2",
        "home" => "house",
        "filter" => "funnel",
        "edit" | "edit-2" | "edit-3" => "pencil",
        "alert-circle" => "circle-alert",
        "check-circle" | "check-circle-2" => "circle-check",
        "x-circle" => "circle-x",
        "help-circle" => "circle-help",
        "info-circle" => "info",
        other => other,
    }
}

pub fn lookup_lucide(name: &str) -> Option<&'static str> {
    let resolved = icon_alias(name);
    if let Ok(idx) = LUCIDE_ICONS.binary_search_by_key(&resolved, |&(k, _)| k) {
        return Some(LUCIDE_ICONS[idx].1);
    }
    let kebab = to_kebab_case(resolved);
    let aliased = icon_alias(&kebab);
    if let Ok(idx) = LUCIDE_ICONS.binary_search_by_key(&aliased, |&(k, _)| k) {
        return Some(LUCIDE_ICONS[idx].1);
    }
    None
}

/// Rasterize a Lucide icon by name at `px x px` into an R8 alpha coverage buffer (2x supersampled).
pub fn rasterize_lucide(name: &str, px: u32) -> Option<(u32, u32, Vec<u8>)> {
    let spec = lookup_lucide(name)?;
    let size = px.clamp(8, 256);
    let ss = if size <= 64 { 2u32 } else { 1u32 };
    let rsize = size * ss;
    let mut pixmap = Pixmap::new(rsize, rsize)?;

    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;

    let stroke = Stroke {
        width: 2.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let scale = rsize as f32 / 24.0;
    let xform = Transform::from_scale(scale, scale);

    for part in spec.split('|') {
        let Some((kind, body)) = part.split_once(':') else {
            continue;
        };
        let mut pb = PathBuilder::new();
        match kind {
            "p" => parse_svg_path(body, &mut pb),
            "c" => {
                let nums = parse_csv_f32(body);
                if nums.len() >= 3 {
                    pb.push_circle(nums[0], nums[1], nums[2]);
                }
            }
            "r" => {
                let nums = parse_csv_f32(body);
                if nums.len() >= 4 {
                    let (x, y, w, h) = (nums[0], nums[1], nums[2], nums[3]);
                    let rx = nums.get(4).copied().unwrap_or(0.0).min(w * 0.5).min(h * 0.5);
                    push_rounded_rect(&mut pb, x, y, w, h, rx);
                }
            }
            "l" => {
                let nums = parse_csv_f32(body);
                if nums.len() >= 4 {
                    pb.move_to(nums[0], nums[1]);
                    pb.line_to(nums[2], nums[3]);
                }
            }
            "y" | "g" => {
                let nums = parse_num_list(body);
                if nums.len() >= 4 {
                    pb.move_to(nums[0], nums[1]);
                    for pair in nums[2..].chunks_exact(2) {
                        pb.line_to(pair[0], pair[1]);
                    }
                    if kind == "g" {
                        pb.close();
                    }
                }
            }
            "e" => {
                let nums = parse_csv_f32(body);
                if nums.len() >= 4 {
                    push_ellipse(&mut pb, nums[0], nums[1], nums[2], nums[3]);
                }
            }
            _ => {}
        }
        if let Some(path) = pb.finish() {
            pixmap.stroke_path(&path, &paint, &stroke, xform, None);
        }
    }

    let data = pixmap.data();
    let mut alpha = Vec::with_capacity((size * size) as usize);
    if ss == 2 {
        for y in 0..size {
            for x in 0..size {
                let mut sum = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let idx = (((y * 2 + dy) * rsize + (x * 2 + dx)) * 4 + 3) as usize;
                        sum += data[idx] as u32;
                    }
                }
                alpha.push(((sum + 2) / 4) as u8);
            }
        }
    } else {
        for px_rgba in data.chunks_exact(4) {
            alpha.push(px_rgba[3]);
        }
    }
    Some((size, size, alpha))
}

fn parse_csv_f32(s: &str) -> Vec<f32> {
    s.split(',')
        .filter_map(|p| p.trim().parse::<f32>().ok())
        .collect()
}

fn parse_num_list(s: &str) -> Vec<f32> {
    let mut tok = PathScanner::new(s);
    let mut out = Vec::new();
    while let Some(v) = tok.next_number() {
        out.push(v);
    }
    out
}

fn push_rounded_rect(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    if r <= 0.001 {
        pb.move_to(x, y);
        pb.line_to(x + w, y);
        pb.line_to(x + w, y + h);
        pb.line_to(x, y + h);
        pb.close();
        return;
    }
    const K: f32 = 0.5522848;
    let c = r * K;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + c, y, x + w, y + r - c, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + c, x + w - r + c, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - c, y + h, x, y + h - r + c, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - c, x + r - c, y, x + r, y);
    pb.close();
}

fn push_ellipse(pb: &mut PathBuilder, cx: f32, cy: f32, rx: f32, ry: f32) {
    const K: f32 = 0.5522848;
    let kx = rx * K;
    let ky = ry * K;
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    pb.close();
}

struct PathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathScanner<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek_cmd(&mut self) -> Option<u8> {
        self.skip_sep();
        let b = *self.bytes.get(self.pos)?;
        if b.is_ascii_alphabetic() {
            Some(b)
        } else {
            None
        }
    }

    fn next_cmd(&mut self) -> Option<u8> {
        let c = self.peek_cmd()?;
        self.pos += 1;
        Some(c)
    }

    fn has_number(&mut self) -> bool {
        self.skip_sep();
        matches!(
            self.bytes.get(self.pos),
            Some(b'0'..=b'9' | b'-' | b'+' | b'.')
        )
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_sep();
        match self.bytes.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Some(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn next_number(&mut self) -> Option<f32> {
        self.skip_sep();
        let start = self.pos;
        if self.pos >= self.bytes.len() {
            return None;
        }
        if matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            saw_digit = true;
            self.pos += 1;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let save = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == exp_start {
                self.pos = save;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()?
            .parse::<f32>()
            .ok()
    }
}

fn parse_svg_path(d: &str, pb: &mut PathBuilder) {
    let mut sc = PathScanner::new(d);
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut last_cmd: u8 = 0;

    while let Some(cmd) = sc.next_cmd() {
        let mut cur_cmd = cmd;
        loop {
            match cur_cmd {
                b'M' | b'm' => {
                    let (Some(x), Some(y)) = (sc.next_number(), sc.next_number()) else {
                        break;
                    };
                    let (nx, ny) = if cur_cmd == b'm' { (cx + x, cy + y) } else { (x, y) };
                    pb.move_to(nx, ny);
                    cx = nx;
                    cy = ny;
                    sx = nx;
                    sy = ny;
                    last_ctrl = None;
                    last_cmd = cur_cmd;
                    cur_cmd = if cur_cmd == b'm' { b'l' } else { b'L' };
                }
                b'L' | b'l' => {
                    let (Some(x), Some(y)) = (sc.next_number(), sc.next_number()) else {
                        break;
                    };
                    let (nx, ny) = if cur_cmd == b'l' { (cx + x, cy + y) } else { (x, y) };
                    pb.line_to(nx, ny);
                    cx = nx;
                    cy = ny;
                    last_ctrl = None;
                    last_cmd = cur_cmd;
                }
                b'H' | b'h' => {
                    let Some(x) = sc.next_number() else { break };
                    let nx = if cur_cmd == b'h' { cx + x } else { x };
                    pb.line_to(nx, cy);
                    cx = nx;
                    last_ctrl = None;
                    last_cmd = cur_cmd;
                }
                b'V' | b'v' => {
                    let Some(y) = sc.next_number() else { break };
                    let ny = if cur_cmd == b'v' { cy + y } else { y };
                    pb.line_to(cx, ny);
                    cy = ny;
                    last_ctrl = None;
                    last_cmd = cur_cmd;
                }
                b'C' | b'c' => {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                    ) else {
                        break;
                    };
                    let (ax1, ay1, ax2, ay2, ax, ay) = if cur_cmd == b'c' {
                        (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x1, y1, x2, y2, x, y)
                    };
                    pb.cubic_to(ax1, ay1, ax2, ay2, ax, ay);
                    last_ctrl = Some((ax2, ay2));
                    cx = ax;
                    cy = ay;
                    last_cmd = cur_cmd;
                }
                b'S' | b's' => {
                    let (Some(x2), Some(y2), Some(x), Some(y)) = (
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                    ) else {
                        break;
                    };
                    let (ax1, ay1) = if matches!(last_cmd, b'C' | b'c' | b'S' | b's') {
                        if let Some((lx, ly)) = last_ctrl {
                            (2.0 * cx - lx, 2.0 * cy - ly)
                        } else {
                            (cx, cy)
                        }
                    } else {
                        (cx, cy)
                    };
                    let (ax2, ay2, ax, ay) = if cur_cmd == b's' {
                        (cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x2, y2, x, y)
                    };
                    pb.cubic_to(ax1, ay1, ax2, ay2, ax, ay);
                    last_ctrl = Some((ax2, ay2));
                    cx = ax;
                    cy = ay;
                    last_cmd = cur_cmd;
                }
                b'Q' | b'q' => {
                    let (Some(x1), Some(y1), Some(x), Some(y)) = (
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                    ) else {
                        break;
                    };
                    let (ax1, ay1, ax, ay) = if cur_cmd == b'q' {
                        (cx + x1, cy + y1, cx + x, cy + y)
                    } else {
                        (x1, y1, x, y)
                    };
                    pb.quad_to(ax1, ay1, ax, ay);
                    last_ctrl = Some((ax1, ay1));
                    cx = ax;
                    cy = ay;
                    last_cmd = cur_cmd;
                }
                b'T' | b't' => {
                    let (Some(x), Some(y)) = (sc.next_number(), sc.next_number()) else {
                        break;
                    };
                    let (ax1, ay1) = if matches!(last_cmd, b'Q' | b'q' | b'T' | b't') {
                        if let Some((lx, ly)) = last_ctrl {
                            (2.0 * cx - lx, 2.0 * cy - ly)
                        } else {
                            (cx, cy)
                        }
                    } else {
                        (cx, cy)
                    };
                    let (ax, ay) = if cur_cmd == b't' { (cx + x, cy + y) } else { (x, y) };
                    pb.quad_to(ax1, ay1, ax, ay);
                    last_ctrl = Some((ax1, ay1));
                    cx = ax;
                    cy = ay;
                    last_cmd = cur_cmd;
                }
                b'A' | b'a' => {
                    let (
                        Some(rx),
                        Some(ry),
                        Some(rot_deg),
                        Some(large_arc),
                        Some(sweep),
                        Some(x),
                        Some(y),
                    ) = (
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_number(),
                        sc.next_flag(),
                        sc.next_flag(),
                        sc.next_number(),
                        sc.next_number(),
                    )
                    else {
                        break;
                    };
                    let (nx, ny) = if cur_cmd == b'a' { (cx + x, cy + y) } else { (x, y) };
                    arc_to_cubics(pb, cx, cy, rx, ry, rot_deg, large_arc, sweep, nx, ny);
                    cx = nx;
                    cy = ny;
                    last_ctrl = None;
                    last_cmd = cur_cmd;
                }
                b'Z' | b'z' => {
                    pb.close();
                    cx = sx;
                    cy = sy;
                    last_ctrl = None;
                    last_cmd = cur_cmd;
                    break;
                }
                _ => break,
            }
            if !sc.has_number() {
                break;
            }
        }
    }
}

/// W3C SVG 1.1 F.6.5/F.6.6 endpoint-to-center elliptical arc converted to cubic Beziers.
#[allow(clippy::too_many_arguments)]
fn arc_to_cubics(
    pb: &mut PathBuilder,
    x1: f32,
    y1: f32,
    rx_in: f32,
    ry_in: f32,
    x_rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    x2: f32,
    y2: f32,
) {
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if (x1 - x2).abs() < 1e-5 && (y1 - y2).abs() < 1e-5 {
        return;
    }
    if rx < 1e-5 || ry < 1e-5 {
        pb.line_to(x2, y2);
        return;
    }
    let phi = x_rot_deg.to_radians();
    let (sin_p, cos_p) = phi.sin_cos();

    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;

    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }

    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-8);
    let coef = (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 };
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;

    let vec_angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-8);
        let a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            -a
        } else {
            a
        }
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let segs = (dtheta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let delta = dtheta / segs as f32;
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let map_pt = |px: f32, py: f32| -> (f32, f32) {
        (
            cx + cos_p * (rx * px) - sin_p * (ry * py),
            cy + sin_p * (rx * px) + cos_p * (ry * py),
        )
    };

    for i in 0..segs {
        let t1 = theta1 + i as f32 * delta;
        let t2 = t1 + delta;
        let (s1, c1) = t1.sin_cos();
        let (s2, c2) = t2.sin_cos();

        let (cp1x, cp1y) = map_pt(c1 - alpha * s1, s1 + alpha * c1);
        let (cp2x, cp2y) = map_pt(c2 + alpha * s2, s2 - alpha * c2);
        let (ex, ey) = map_pt(c2, s2);
        pb.cubic_to(cp1x, cp1y, cp2x, cp2y, ex, ey);
    }
    let _ = PI;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterizes_common_tawks_lucide_icons() {
        for name in ["ticket", "Ticket", "trophy", "package", "shopping-bag", "ShoppingBag", "bell", "settings"] {
            let (w, h, alpha) = rasterize_lucide(name, 32).expect("icon should exist");
            assert_eq!((w, h), (32, 32));
            let lit = alpha.iter().filter(|&&a| a > 20).count();
            assert!(lit > 30, "expected visible pixels for Lucide icon `{name}`, got {lit}");
        }
    }
}
