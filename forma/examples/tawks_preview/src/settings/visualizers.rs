//! Clean 2x HiDPI GPU Canvas renderers for Settings tabs (strictly visual waveforms,
//! timelines, sparklines, and atmospheric backdrops — all text & UI previews use real
//! native Forma UI nodes and fonts so everything matches the actual Tawks app).

// ---------------------------------------------------------------------------
// Shared HiDPI RGBA drawing primitives (100% bounds-safe, zero libm hypotf)
// ---------------------------------------------------------------------------

struct CanvasBuf {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl CanvasBuf {
    fn new(w: u32, h: u32) -> Self {
        let wi = w.max(4) as usize;
        let hi = h.max(4) as usize;
        Self {
            w: wi,
            h: hi,
            px: vec![0u8; wi * hi * 4],
        }
    }

    fn fill_vgrad(&mut self, top: (f32, f32, f32), bot: (f32, f32, f32)) {
        let hf = self.h.max(1) as f32;
        for y in 0..self.h {
            let t = y as f32 / hf;
            let r = (top.0 + (bot.0 - top.0) * t).clamp(0.0, 255.0) as u8;
            let g = (top.1 + (bot.1 - top.1) * t).clamp(0.0, 255.0) as u8;
            let b = (top.2 + (bot.2 - top.2) * t).clamp(0.0, 255.0) as u8;
            let row = y * self.w * 4;
            for x in 0..self.w {
                let o = row + x * 4;
                self.px[o] = r;
                self.px[o + 1] = g;
                self.px[o + 2] = b;
                self.px[o + 3] = 255;
            }
        }
    }

    #[inline]
    fn blend(&mut self, x: usize, y: usize, r: f32, g: f32, b: f32, a: f32) {
        if x >= self.w || y >= self.h || a <= 0.001 {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let o = (y * self.w + x) * 4;
        self.px[o] = (self.px[o] as f32 * (1.0 - a) + r * a).clamp(0.0, 255.0) as u8;
        self.px[o + 1] = (self.px[o + 1] as f32 * (1.0 - a) + g * a).clamp(0.0, 255.0) as u8;
        self.px[o + 2] = (self.px[o + 2] as f32 * (1.0 - a) + b * a).clamp(0.0, 255.0) as u8;
        self.px[o + 3] = 255;
    }

    fn fill_rounded_rect(
        &mut self,
        x0: f32,
        y0: f32,
        rw: f32,
        rh: f32,
        radius: f32,
        rgb: (f32, f32, f32),
        alpha: f32,
    ) {
        if rw <= 0.5 || rh <= 0.5 || alpha <= 0.001 {
            return;
        }
        let rr = radius.min(rw * 0.5).min(rh * 0.5).max(0.0);
        let max_w = self.w as i32;
        let max_h = self.h as i32;
        let ix0 = (x0.floor() as i32).clamp(0, max_w) as usize;
        let ix1 = ((x0 + rw).ceil() as i32).clamp(0, max_w) as usize;
        let iy0 = (y0.floor() as i32).clamp(0, max_h) as usize;
        let iy1 = ((y0 + rh).ceil() as i32).clamp(0, max_h) as usize;
        if ix0 >= ix1 || iy0 >= iy1 {
            return;
        }
        let cx0 = x0 + rr;
        let cx1 = x0 + rw - rr;
        let cy0 = y0 + rr;
        let cy1 = y0 + rh - rr;
        for y in iy0..iy1 {
            let yf = y as f32 + 0.5;
            let dy = if yf < cy0 {
                cy0 - yf
            } else if yf > cy1 {
                yf - cy1
            } else {
                0.0
            };
            if dy == 0.0 {
                for x in ix0..ix1 {
                    self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha);
                }
                continue;
            }
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let xf = x as f32 + 0.5;
                let dx = if xf < cx0 {
                    cx0 - xf
                } else if xf > cx1 {
                    xf - cx1
                } else {
                    0.0
                };
                if dx == 0.0 {
                    self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha);
                    continue;
                }
                let dist = (dx * dx + dy2).sqrt() - rr;
                let cov = (0.6 - dist).clamp(0.0, 1.0);
                if cov > 0.01 {
                    self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha * cov);
                }
            }
        }
    }

    fn stroke_rounded_rect(
        &mut self,
        x0: f32,
        y0: f32,
        rw: f32,
        rh: f32,
        radius: f32,
        thick: f32,
        rgb: (f32, f32, f32),
        alpha: f32,
    ) {
        if rw <= 1.0 || rh <= 1.0 || alpha <= 0.001 {
            return;
        }
        let rr = radius.min(rw * 0.5).min(rh * 0.5).max(0.0);
        let max_w = self.w as i32;
        let max_h = self.h as i32;
        let ix0 = ((x0 - thick).floor() as i32).clamp(0, max_w) as usize;
        let ix1 = ((x0 + rw + thick).ceil() as i32).clamp(0, max_w) as usize;
        let iy0 = ((y0 - thick).floor() as i32).clamp(0, max_h) as usize;
        let iy1 = ((y0 + rh + thick).ceil() as i32).clamp(0, max_h) as usize;
        if ix0 >= ix1 || iy0 >= iy1 {
            return;
        }
        let cx0 = x0 + rr;
        let cx1 = x0 + rw - rr;
        let cy0 = y0 + rr;
        let cy1 = y0 + rh - rr;
        let half = (thick * 0.5).max(0.5);
        let max_edge = half + 1.0;
        let inner_x0 = x0 + max_edge + 1.0;
        let inner_x1 = x0 + rw - max_edge - 1.0;
        let inner_y0 = y0 + max_edge + 1.0;
        let inner_y1 = y0 + rh - max_edge - 1.0;
        for y in iy0..iy1 {
            let yf = y as f32 + 0.5;
            let in_mid_y = yf > inner_y0 && yf < inner_y1;
            let dy = if yf < cy0 {
                cy0 - yf
            } else if yf > cy1 {
                yf - cy1
            } else {
                0.0
            };
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let xf = x as f32 + 0.5;
                if in_mid_y && xf > inner_x0 && xf < inner_x1 {
                    continue;
                }
                let dx = if xf < cx0 {
                    cx0 - xf
                } else if xf > cx1 {
                    xf - cx1
                } else {
                    0.0
                };
                let sdf = if dx > 0.0 || dy > 0.0 {
                    (dx * dx + dy2).sqrt() - rr
                } else {
                    let in_x = (xf - x0).min(x0 + rw - xf);
                    let in_y = (yf - y0).min(y0 + rh - yf);
                    -in_x.min(in_y)
                };
                let edge_dist = sdf.abs();
                if edge_dist <= max_edge {
                    let cov = (half + 0.6 - edge_dist).clamp(0.0, 1.0);
                    if cov > 0.01 {
                        self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha * cov);
                    }
                }
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, rgb: (f32, f32, f32), alpha: f32) {
        if r <= 0.2 || alpha <= 0.001 {
            return;
        }
        let max_w = self.w as i32;
        let max_h = self.h as i32;
        let ix0 = ((cx - r - 1.5).floor() as i32).clamp(0, max_w) as usize;
        let ix1 = ((cx + r + 1.5).ceil() as i32).clamp(0, max_w) as usize;
        let iy0 = ((cy - r - 1.5).floor() as i32).clamp(0, max_h) as usize;
        let iy1 = ((cy + r + 1.5).ceil() as i32).clamp(0, max_h) as usize;
        if ix0 >= ix1 || iy0 >= iy1 {
            return;
        }
        let max_d2 = (r + 1.0) * (r + 1.0);
        for y in iy0..iy1 {
            let dy = y as f32 + 0.5 - cy;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = x as f32 + 0.5 - cx;
                let d2 = dx * dx + dy2;
                if d2 > max_d2 {
                    continue;
                }
                let cov = (r + 0.6 - d2.sqrt()).clamp(0.0, 1.0);
                if cov > 0.01 {
                    self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha * cov);
                }
            }
        }
    }

    fn stroke_ring(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        thick: f32,
        rgb: (f32, f32, f32),
        alpha: f32,
    ) {
        if r <= 0.5 || alpha <= 0.001 {
            return;
        }
        let half = (thick * 0.5).max(0.5);
        let pad = half + 1.5;
        let max_w = self.w as i32;
        let max_h = self.h as i32;
        let ix0 = ((cx - r - pad).floor() as i32).clamp(0, max_w) as usize;
        let ix1 = ((cx + r + pad).ceil() as i32).clamp(0, max_w) as usize;
        let iy0 = ((cy - r - pad).floor() as i32).clamp(0, max_h) as usize;
        let iy1 = ((cy + r + pad).ceil() as i32).clamp(0, max_h) as usize;
        if ix0 >= ix1 || iy0 >= iy1 {
            return;
        }
        let r_out2 = (r + pad) * (r + pad);
        let r_in = (r - pad).max(0.0);
        let r_in2 = r_in * r_in;
        for y in iy0..iy1 {
            let dy = y as f32 + 0.5 - cy;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = x as f32 + 0.5 - cx;
                let d2 = dx * dx + dy2;
                if d2 > r_out2 || d2 < r_in2 {
                    continue;
                }
                let d = (d2.sqrt() - r).abs();
                if d <= half + 1.0 {
                    let cov = (half + 0.6 - d).clamp(0.0, 1.0);
                    if cov > 0.01 {
                        self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha * cov);
                    }
                }
            }
        }
    }

    fn draw_glow(&mut self, cx: f32, cy: f32, r: f32, rgb: (f32, f32, f32), alpha: f32) {
        if r <= 0.5 || alpha <= 0.001 {
            return;
        }
        let max_w = self.w as i32;
        let max_h = self.h as i32;
        let ix0 = ((cx - r).floor() as i32).clamp(0, max_w) as usize;
        let ix1 = ((cx + r).ceil() as i32).clamp(0, max_w) as usize;
        let iy0 = ((cy - r).floor() as i32).clamp(0, max_h) as usize;
        let iy1 = ((cy + r).ceil() as i32).clamp(0, max_h) as usize;
        if ix0 >= ix1 || iy0 >= iy1 {
            return;
        }
        let r2 = r * r;
        let inv_r = 1.0 / r.max(1e-4);
        for y in iy0..iy1 {
            let dy = y as f32 + 0.5 - cy;
            let dy2 = dy * dy;
            for x in ix0..ix1 {
                let dx = x as f32 + 0.5 - cx;
                let d2 = dx * dx + dy2;
                if d2 < r2 {
                    let falloff = (1.0 - d2.sqrt() * inv_r).powi(2);
                    self.blend(x, y, rgb.0, rgb.1, rgb.2, alpha * falloff);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 1. NOTIFICATIONS — Sound Waveform Strip & 24h Alert Timeline Bar
// ---------------------------------------------------------------------------

/// Renders a 2x HiDPI symmetric studio waveform strip from real preset PCM peaks.
/// When `progress` is `Some(0.0..=1.0)`, bars behind the playhead glow vibrant emerald green
/// with a glowing vertical sweep cursor.
pub fn render_sound_waveform_rgba(
    peaks: &[f32],
    progress: Option<f32>,
    enabled: bool,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let mut c = CanvasBuf::new(w, h);
    c.fill_vgrad((16.0, 17.0, 22.0), (12.0, 13.0, 17.0));

    let wf = c.w as f32;
    let hf = c.h as f32;
    let mid_y = hf * 0.5;
    let pad_x = (wf * 0.05).max(4.0);
    let usable_w = (wf - pad_x * 2.0).max(8.0);
    let max_half = (hf * 0.40).max(4.0);

    let cy = mid_y.round() as usize;
    for x in (pad_x as usize)..((wf - pad_x) as usize).min(c.w) {
        c.blend(x, cy, 255.0, 255.0, 255.0, 0.07);
    }

    let n = peaks.len().max(1);
    let slot = usable_w / n as f32;
    let bar_w = (slot * 0.62).max(2.0);
    let prog = progress.map(|p| p.clamp(0.0, 1.0));

    for (i, &amp) in peaks.iter().enumerate() {
        let bx = pad_x + i as f32 * slot + (slot - bar_w) * 0.5;
        let frac = (i as f32 + 0.5) / n as f32;
        let half_h = (amp.clamp(0.08, 1.0) * max_half).max(2.5);
        let (rgb, alpha) = match prog {
            Some(p) if frac <= p => {
                let near = (1.0 - (p - frac).abs() * 6.0).clamp(0.0, 1.0);
                ((57.0 + near * 140.0, 255.0, 20.0 + near * 165.0), 0.94)
            }
            Some(_) => ((120.0, 128.0, 142.0), 0.42),
            None if enabled => ((165.0, 235.0, 155.0), 0.58),
            None => ((113.0, 113.0, 122.0), 0.30),
        };
        c.fill_rounded_rect(bx, mid_y - half_h, bar_w, half_h * 2.0, bar_w * 0.48, rgb, alpha);
    }

    if let Some(p) = prog {
        let hx = pad_x + p * usable_w;
        c.draw_glow(hx, mid_y, hf * 0.42, (57.0, 255.0, 20.0), 0.34);
        c.fill_rounded_rect(hx - 1.2, 3.0, 2.4, hf - 6.0, 1.2, (220.0, 255.0, 210.0), 0.95);
    }

    c.px
}

/// Renders a crisp 2x HiDPI 24-hour Alert Timeline bar (`1120x56`) — pure vector bar + ticks +
/// glowing live local-time needle (paired with real crisp Forma UI hour & status labels!).
pub fn render_schedule_timeline_rgba(
    now_hour_f: f32,
    active_sounds: usize,
    total_sounds: usize,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let mut c = CanvasBuf::new(w, h);
    c.fill_vgrad((14.0, 15.0, 20.0), (11.0, 12.0, 16.0));

    let wf = c.w as f32;
    let hf = c.h as f32;
    let pad_x = 18.0;
    let bar_w = (wf - pad_x * 2.0).max(40.0);
    let bar_y = hf * 0.24;
    let bar_h = hf * 0.38;

    c.fill_rounded_rect(pad_x, bar_y, bar_w, bar_h, bar_h * 0.5, (28.0, 31.0, 44.0), 0.95);

    let active_ratio = if total_sounds > 0 {
        (active_sounds as f32 / total_sounds as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let day_x0 = pad_x + bar_w * (7.0 / 24.0);
    let day_w = bar_w * (15.0 / 24.0);
    if active_ratio > 0.01 {
        c.fill_rounded_rect(
            day_x0,
            bar_y + 2.0,
            day_w,
            bar_h - 4.0,
            (bar_h - 4.0) * 0.45,
            (57.0, 255.0, 20.0),
            0.22 + active_ratio * 0.36,
        );
        c.stroke_rounded_rect(
            day_x0,
            bar_y + 2.0,
            day_w,
            bar_h - 4.0,
            (bar_h - 4.0) * 0.45,
            1.4,
            (57.0, 255.0, 20.0),
            0.55,
        );
    }

    let n1_w = bar_w * (7.0 / 24.0);
    let n2_x = pad_x + bar_w * (22.0 / 24.0);
    let n2_w = bar_w * (2.0 / 24.0);
    c.fill_rounded_rect(pad_x + 2.0, bar_y + 2.5, n1_w - 4.0, bar_h - 5.0, 5.0, (99.0, 102.0, 241.0), 0.24);
    c.fill_rounded_rect(n2_x + 2.0, bar_y + 2.5, n2_w - 4.0, bar_h - 5.0, 5.0, (99.0, 102.0, 241.0), 0.24);

    for hr in 0..=24usize {
        let tx = pad_x + bar_w * (hr as f32 / 24.0);
        let major = hr % 6 == 0;
        let ty0 = bar_y + bar_h + 3.0;
        let ty1 = ty0 + if major { 9.0 } else { 4.5 };
        c.fill_rounded_rect(
            tx - 0.8,
            ty0,
            1.6,
            ty1 - ty0,
            0.8,
            (255.0, 255.0, 255.0),
            if major { 0.36 } else { 0.14 },
        );
    }

    let frac = (now_hour_f.rem_euclid(24.0)) / 24.0;
    let nx = pad_x + bar_w * frac;
    c.draw_glow(nx, bar_y + bar_h * 0.5, 20.0, (57.0, 255.0, 20.0), 0.42);
    c.fill_rounded_rect(nx - 1.5, bar_y - 6.0, 3.0, bar_h + 12.0, 1.5, (230.0, 255.0, 224.0), 0.96);
    c.fill_circle(nx, bar_y - 6.0, 4.5, (57.0, 255.0, 20.0), 0.98);

    c.px
}

// ---------------------------------------------------------------------------
// 2. PERFORMANCE — Live GPU Telemetry Sparkline (paired with real Forma UI pills)
// ---------------------------------------------------------------------------

pub fn render_perf_telemetry_rgba(
    frame_ms_hist: &[f32],
    reduced_motion: bool,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let mut c = CanvasBuf::new(w, h);
    c.fill_vgrad((11.0, 12.0, 17.0), (16.0, 18.0, 25.0));

    let hf = c.h as f32;
    let pad_t = 12.0;
    let pad_b = 14.0;
    let usable_h = (hf - pad_t - pad_b).max(12.0);
    let base_y = hf - pad_b;
    let max_ms = 32.0f32;

    let ms_to_y = |ms: f32| -> f32 {
        let norm = (ms / max_ms).clamp(0.0, 1.0);
        base_y - norm * usable_h
    };

    let y60 = ms_to_y(16.67).round() as usize;
    let y120 = ms_to_y(8.33).round() as usize;
    for x in 0..c.w {
        if (x / 10) % 2 == 0 {
            c.blend(x, y60, 250.0, 204.0, 21.0, 0.24);
            c.blend(x, y120, 57.0, 255.0, 20.0, 0.22);
        }
    }

    for seg in 1..6usize {
        let gx = (c.w * seg) / 6;
        for y in (pad_t as usize)..(base_y as usize).min(c.h) {
            if (y / 4) % 2 == 0 {
                c.blend(gx, y, 255.0, 255.0, 255.0, 0.045);
            }
        }
    }

    let plot_w = c.w.saturating_sub(18).max(4);
    let n = frame_ms_hist.len();
    let mut ys = vec![base_y; plot_w];
    let (line_rgb, fill_rgb) = if reduced_motion {
        ((56.0, 189.0, 248.0), (56.0, 189.0, 248.0))
    } else {
        ((120.0, 255.0, 96.0), (57.0, 255.0, 20.0))
    };

    for x in 0..plot_w {
        let ms = if n == 0 {
            6.5
        } else if n == 1 {
            frame_ms_hist[0]
        } else {
            let pos = (x as f32 / (plot_w - 1) as f32) * (n - 1) as f32;
            let i0 = (pos.floor() as usize).min(n - 1);
            let i1 = (i0 + 1).min(n - 1);
            let frac = pos - i0 as f32;
            frame_ms_hist[i0] * (1.0 - frac) + frame_ms_hist[i1] * frac
        };
        let py = ms_to_y(ms);
        ys[x] = py;
        let y0 = py.floor().max(pad_t) as usize;
        let y1 = (base_y as usize).min(c.h);
        for y in y0..y1 {
            let t = ((y as f32 - py) / (base_y - py).max(1.0)).clamp(0.0, 1.0);
            c.blend(x, y, fill_rgb.0, fill_rgb.1, fill_rgb.2, 0.34 * (1.0 - t * 0.85));
        }
    }

    for x in 0..plot_w {
        let y_cur = ys[x];
        let y_prev = if x > 0 { ys[x - 1] } else { y_cur };
        let ymin = y_cur.min(y_prev);
        let ymax = y_cur.max(y_prev);
        let iy0 = ((ymin - 4.0).floor() as i32).clamp(0, c.h as i32 - 1) as usize;
        let iy1 = ((ymax + 4.0).ceil() as i32).clamp(0, c.h as i32 - 1) as usize;
        for y in iy0..=iy1 {
            let yf = y as f32 + 0.5;
            let dist = if yf < ymin {
                ymin - yf
            } else if yf > ymax {
                yf - ymax
            } else {
                0.0
            };
            if dist <= 3.6 {
                let halo = ((3.6 - dist) / 3.6).powi(2) * 0.30;
                c.blend(x, y, fill_rgb.0, fill_rgb.1, fill_rgb.2, halo);
            }
            if dist <= 2.0 {
                let core = ((2.0 - dist) / 1.2).clamp(0.0, 1.0);
                c.blend(x, y, line_rgb.0, line_rgb.1, line_rgb.2, 0.95 * core);
            }
        }
    }

    let head_x = (plot_w - 1) as f32;
    let head_y = ys[plot_w - 1];
    c.draw_glow(head_x, head_y, 12.0, fill_rgb, 0.55);
    c.fill_circle(head_x, head_y, 3.6, (240.0, 255.0, 240.0), 0.98);

    c.px
}

// ---------------------------------------------------------------------------
// 3. IN-GAME OVERLAY — Atmospheric Dark Game Viewport Backdrop (pure graphics!)
//    Real Forma UI overlay cards are layered cleanly on top in `settings/mod.rs`.
// ---------------------------------------------------------------------------

pub fn render_overlay_backdrop_rgba(corner: &str, enabled: bool, w: u32, h: u32) -> Vec<u8> {
    let mut c = CanvasBuf::new(w, h);
    c.fill_vgrad((14.0, 18.0, 28.0), (9.0, 11.0, 16.0));

    let wf = c.w as f32;
    let hf = c.h as f32;
    let horizon = hf * 0.56;

    // Subtle glowing horizon + perspective arena floor grid
    c.draw_glow(wf * 0.5, horizon, wf * 0.32, (56.0, 189.0, 248.0), 0.08);
    for row in 0..7 {
        let frac = row as f32 / 6.0;
        let y = (horizon + frac * frac * (hf - horizon)).round() as usize;
        if y < c.h {
            for x in 0..c.w {
                c.blend(x, y, 56.0, 189.0, 248.0, 0.055 + frac * 0.045);
            }
        }
    }
    for col in -5..=5 {
        let top_x = wf * 0.5 + col as f32 * 44.0;
        let bot_x = wf * 0.5 + col as f32 * 160.0;
        let steps = (hf - horizon).max(1.0) as usize;
        for s in 0..steps {
            let f = s as f32 / steps as f32;
            let x = (top_x + (bot_x - top_x) * f).round() as i32;
            let y = (horizon as usize) + s;
            if x >= 0 && (x as usize) < c.w && y < c.h {
                c.blend(x as usize, y, 56.0, 189.0, 248.0, 0.04 + f * 0.035);
            }
        }
    }

    // Center subtle game reticle
    let cx = wf * 0.5;
    let cy = hf * 0.48;
    c.stroke_ring(cx, cy, 16.0, 1.4, (255.0, 255.0, 255.0), 0.14);
    c.fill_rounded_rect(cx - 24.0, cy - 0.8, 10.0, 1.6, 0.8, (255.0, 255.0, 255.0), 0.20);
    c.fill_rounded_rect(cx + 14.0, cy - 0.8, 10.0, 1.6, 0.8, (255.0, 255.0, 255.0), 0.20);
    c.fill_rounded_rect(cx - 0.8, cy - 24.0, 1.6, 10.0, 0.8, (255.0, 255.0, 255.0), 0.20);
    c.fill_rounded_rect(cx - 0.8, cy + 14.0, 1.6, 10.0, 0.8, (255.0, 255.0, 255.0), 0.20);

    // Subtle 4-corner anchor target brackets
    let corners = [
        ("top-left", 16.0, 16.0),
        ("top-right", wf - 16.0 - 24.0, 16.0),
        ("bottom-left", 16.0, hf - 16.0 - 24.0),
        ("bottom-right", wf - 16.0 - 24.0, hf - 16.0 - 24.0),
    ];
    for &(name, bx, by) in &corners {
        let is_sel = name == corner && enabled;
        let col = if is_sel { (57.0, 255.0, 20.0) } else { (255.0, 255.0, 255.0) };
        let a = if is_sel { 0.46 } else { 0.14 };
        c.stroke_rounded_rect(bx, by, 24.0, 24.0, 6.0, 1.6, col, a);
    }

    c.px
}

/// Helper returning local wall-clock hour as `0.0..24.0` for the 24h Notifications timeline needle.
pub fn current_local_hour_f32() -> f32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (h, m) = crate::local_hour_min(secs);
    h as f32 + m as f32 / 60.0
}
