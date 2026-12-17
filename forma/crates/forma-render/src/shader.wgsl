struct Uniforms {
    viewport: vec2<f32>,
    time: f32,
    reduced_motion: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_samp: sampler;
@group(0) @binding(3) var image_tex: texture_2d<f32>;
@group(0) @binding(4) var image_samp: sampler;
@group(0) @binding(5) var video_y_tex: texture_2d<f32>;
@group(0) @binding(6) var video_u_tex: texture_2d<f32>;
@group(0) @binding(7) var video_v_tex: texture_2d<f32>;

struct Instance {
    @location(0) rect: vec4<f32>,         // x, y, w, h in physical px (expanded by glow_pad for glowing rects)
    @location(1) uv: vec4<f32>,           // glyph UVs (kind=1) OR [glow_r, glow_g, glow_b, glow_radius] (kind=0)
    @location(2) bg: vec4<f32>,           // fill color (or text/particle color)
    @location(3) border_color: vec4<f32>, // border color
    @location(4) params: vec4<f32>,       // [border_width, kind (0=rect,1=glyph,2=particle), effect_id, rotation_rad]
    @location(5) clip: vec4<f32>,         // clip_x0, clip_y0, clip_x1, clip_y1
    @location(6) radii: vec4<f32>,        // tl, tr, br, bl in physical px
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) pos_px: vec2<f32>,
    @location(1) local_px: vec2<f32>,
    @location(2) size_px: vec2<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) bg: vec4<f32>,
    @location(5) border_color: vec4<f32>,
    @location(6) params: vec4<f32>,
    @location(7) clip: vec4<f32>,
    @location(8) radii: vec4<f32>,
    @location(9) glow: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: Instance) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[vid];
    let local_px = c * inst.rect.zw;
    let center = inst.rect.xy + inst.rect.zw * 0.5;
    let rel = local_px - inst.rect.zw * 0.5;

    let rot = inst.params.w;
    var rotated = rel;
    if (abs(rot) > 0.0001) {
        let cs = cos(rot);
        let sn = sin(rot);
        rotated = vec2<f32>(rel.x * cs - rel.y * sn, rel.x * sn + rel.y * cs);
    }
    let pos_px = center + rotated;

    let ndc_x = (pos_px.x / u.viewport.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (pos_px.y / u.viewport.y) * 2.0;

    var out: VsOut;
    out.pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.pos_px = pos_px;
    out.local_px = local_px;
    out.size_px = inst.rect.zw;
    out.uv = mix(inst.uv.xy, inst.uv.zw, c);
    out.bg = inst.bg;
    out.border_color = inst.border_color;
    out.params = inst.params;
    out.clip = inst.clip;
    out.radii = inst.radii;
    out.glow = inst.uv;
    return out;
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, radii: vec4<f32>) -> f32 {
    let r_right = select(radii.y, radii.z, p.y > 0.0);
    let r_left  = select(radii.x, radii.w, p.y > 0.0);
    let r = min(select(r_left, r_right, p.x > 0.0), min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn rainbow(t: f32) -> vec3<f32> {
    let a = vec3<f32>(0.5, 0.5, 0.5);
    let b = vec3<f32>(0.5, 0.5, 0.5);
    let c = vec3<f32>(1.0, 1.0, 1.0);
    let d = vec3<f32>(0.00, 0.33, 0.67);
    return a + b * cos(6.28318 * (c * t + d));
}

fn hash11(x: f32) -> f32 {
    let s = sin(x * 127.1) * 43758.5453;
    return fract(s);
}

fn apply_fx(base_rgb: vec3<f32>, uv01: vec2<f32>, d_outer: f32, fx_id: f32, t_raw: f32) -> vec3<f32> {
    let t = select(t_raw, 1.25, u.reduced_motion > 0.5);
    var rgb = base_rgb;

    // 1: Holographic iridescent sheen
    if (fx_id > 0.5 && fx_id < 1.5) {
        let diag = uv01.x * 1.15 + uv01.y * 0.65;
        let sweep = fract(diag - t * 0.28);
        let band = smoothstep(0.08, 0.35, sweep) * (1.0 - smoothstep(0.35, 0.62, sweep));
        let spec = rainbow(diag * 1.4 - t * 0.35);
        let shimmer = 0.08 + 0.34 * band;
        rgb = mix(rgb, spec, shimmer);
        // Subtle specular highlight ridge
        let ridge = pow(max(0.0, 1.0 - abs(sweep - 0.35) * 6.0), 3.0);
        rgb += vec3<f32>(0.22, 0.25, 0.28) * ridge;
    }
    // 2: Rising inferno flames along bottom edge
    else if (fx_id >= 1.5 && fx_id < 2.5) {
        let inv_y = clamp(1.0 - uv01.y, 0.0, 1.0);
        let wave = sin(uv01.x * 13.0 + t * 4.2) * 0.09
                 + sin(uv01.x * 27.0 - t * 6.5) * 0.05
                 + cos(uv01.x * 7.0 + t * 2.4) * 0.07;
        let height = clamp(0.42 + wave, 0.15, 0.72);
        let mask = smoothstep(height, 0.0, uv01.y);
        let hot = smoothstep(0.28 + wave * 0.6, 0.0, uv01.y);
        let flame_col = mix(vec3<f32>(0.92, 0.22, 0.06), vec3<f32>(1.0, 0.72, 0.14), hot);
        rgb += flame_col * mask * 0.68;
        // Rising embers
        let ember_x = fract(uv01.x * 9.0 + sin(t + uv01.y * 5.0) * 0.15);
        let ember_y = fract(uv01.y * 4.0 + t * 0.9);
        let ember = smoothstep(0.14, 0.0, length(vec2<f32>(ember_x - 0.5, ember_y - 0.5))) * inv_y;
        rgb += vec3<f32>(1.0, 0.85, 0.35) * ember * 0.55;
    }
    // 3: Crystalline cryo frost along edges
    else if (fx_id >= 2.5 && fx_id < 3.5) {
        let edge = exp(d_outer * 0.045);
        let facet = 0.5 + 0.5 * sin(uv01.x * 28.0 + uv01.y * 19.0 + t * 1.4) * cos(uv01.x * 17.0 - uv01.y * 23.0);
        let frost_col = mix(vec3<f32>(0.22, 0.74, 0.97), vec3<f32>(0.85, 0.96, 1.0), facet);
        rgb = mix(rgb, frost_col, edge * (0.28 + 0.22 * facet));
        let glint = pow(max(0.0, sin(uv01.x * 12.0 - t * 2.2) * cos(uv01.y * 9.0 + t * 1.5)), 8.0);
        rgb += vec3<f32>(0.7, 0.95, 1.0) * glint * 0.35;
    }
    // 4: Metallic diagonal shimmer sweep
    else if (fx_id >= 3.5 && fx_id < 4.5) {
        let pos = uv01.x * 0.85 + uv01.y * 0.45;
        let sweep = fract(t * 0.42) * 1.9 - 0.3;
        let band = smoothstep(0.18, 0.0, abs(pos - sweep));
        rgb += vec3<f32>(0.32, 0.38, 0.44) * band;
    }
    // 5: Periodic cyber glitch scanlines + RGB slice flash
    else if (fx_id >= 4.5 && fx_id < 5.5) {
        let tick = floor(t * 8.0);
        let burst = step(0.68, hash11(tick));
        let row = floor(uv01.y * 16.0);
        let slice = step(0.75, hash11(row + tick * 13.7)) * burst;
        let scan = 0.04 * sin(uv01.y * 180.0);
        rgb += vec3<f32>(scan, scan, scan);
        rgb += vec3<f32>(0.22, 1.0, 0.08) * slice * 0.28;
        rgb += vec3<f32>(0.96, 0.25, 0.65) * slice * step(0.5, uv01.x) * 0.24;
    }

    return rgb;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.pos_px.x < in.clip.x || in.pos_px.y < in.clip.y ||
        in.pos_px.x > in.clip.z || in.pos_px.y > in.clip.w) {
        discard;
    }

    let kind = in.params.y;

    // Kind 1: GPU glyph & icon atlas alpha mask (with Skia-grade perceptual gamma for text!)
    if (kind > 0.5 && kind < 1.5) {
        var cov = textureSample(atlas_tex, atlas_samp, in.uv).r;
        if (in.params.z > 0.5 && cov > 0.001 && cov < 0.999) {
            // Subtle sRGB-blend stem calibration for FreeType FT_LOAD_TARGET_LIGHT matching Chrome/Skia
            let luma = dot(in.bg.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
            let inv_gamma = mix(1.0, 0.92, clamp(luma, 0.0, 1.0));
            cov = pow(cov, inv_gamma);
        }
        let a = cov * in.bg.a;
        if (a <= 0.002) {
            discard;
        }
        return vec4<f32>(in.bg.rgb, a);
    }

    // Kind 4: Dedicated Hardware-Sampled GPU Planar YUV (I420) Video (BT.709 limited range)
    if (kind >= 3.5) {
        let half = in.size_px * 0.5;
        let p = in.local_px - half;
        let d_outer = sd_rounded_box(p, half, in.radii);
        let outer_alpha = 1.0 - smoothstep(-0.5, 0.5, d_outer);
        if (outer_alpha <= 0.001) {
            discard;
        }
        let y_s = (textureSample(video_y_tex, image_samp, in.uv).r - 0.0627451) * 1.1643836;
        let u_s = textureSample(video_u_tex, image_samp, in.uv).r - 0.5019608;
        let v_s = textureSample(video_v_tex, image_samp, in.uv).r - 0.5019608;
        var rgb = clamp(vec3<f32>(
            y_s + 1.792741 * v_s,
            y_s - 0.213249 * u_s - 0.532909 * v_s,
            y_s + 2.112402 * u_s,
        ), vec3<f32>(0.0), vec3<f32>(1.0));
        if (in.params.z > 0.5) {
            rgb = pow(rgb, vec3<f32>(2.2));
        }
        return vec4<f32>(rgb, in.bg.a * outer_alpha);
    }

    // Kind 3: Rounded-corner SDF RGBA Image (avatars, attachments, thumbnails)
    if (kind >= 2.5) {
        let half = in.size_px * 0.5;
        let p = in.local_px - half;
        let bw = in.params.x;
        let d_outer = sd_rounded_box(p, half, in.radii);
        let outer_alpha = 1.0 - smoothstep(-0.5, 0.5, d_outer);
        if (outer_alpha <= 0.001) {
            discard;
        }
        let tex = textureSample(image_tex, image_samp, in.uv);
        var out_col = vec4<f32>(tex.rgb, tex.a * in.bg.a * outer_alpha);
        if (bw > 0.0 && in.border_color.a > 0.0) {
            let d_inner = d_outer + bw;
            let fill_mask = 1.0 - smoothstep(-0.5, 0.5, d_inner);
            let border_mask = clamp(outer_alpha - fill_mask, 0.0, 1.0);
            let fill_a = tex.a * in.bg.a * fill_mask;
            let bord_a = in.border_color.a * border_mask;
            let final_a = fill_a + bord_a * (1.0 - fill_a);
            if (final_a > 0.001) {
                let final_rgb = (tex.rgb * fill_a + in.border_color.rgb * bord_a * (1.0 - fill_a)) / final_a;
                out_col = vec4<f32>(final_rgb, final_a);
            }
        }
        if (out_col.a <= 0.002) {
            discard;
        }
        return out_col;
    }

    // Kind 2: GPU Particle (confetti rectangle or glowing circular spark)
    if (kind >= 1.5 && kind < 2.5) {
        let half = in.size_px * 0.5;
        let p = in.local_px - half;
        let r = in.radii.x;
        let d = sd_rounded_box(p, half, vec4<f32>(r, r, r, r));
        let alpha = (1.0 - smoothstep(-0.6, 0.6, d)) * in.bg.a;
        if (alpha <= 0.002) {
            discard;
        }
        return vec4<f32>(in.bg.rgb, alpha);
    }

    // Kind 0: Anti-aliased per-corner SDF rounded rectangle + optional GPU glow + WGSL FX + border
    let glow_r = in.glow.w;
    let pad = glow_r * 1.5;
    let inner_size = max(in.size_px - vec2<f32>(pad * 2.0, pad * 2.0), vec2<f32>(1.0, 1.0));
    let half = inner_size * 0.5;
    let p = in.local_px - in.size_px * 0.5;
    let bw = in.params.x;
    let fx_id = in.params.z;

    let d_outer = sd_rounded_box(p, half, in.radii);
    let outer_alpha = 1.0 - smoothstep(-0.5, 0.5, d_outer);

    // Outer neon SDF bloom OR crisp physical drop shadow when glow color is dark (`#000000`)
    let is_shadow = (in.glow.r + in.glow.g + in.glow.b) < 0.05;
    var glow_col = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    if (glow_r > 0.5 && d_outer > -1.0) {
        if (is_shadow) {
            let d_sh = sd_rounded_box(p - vec2<f32>(0.0, glow_r * 0.22), half, in.radii);
            let s_falloff = exp(-max(d_sh, 0.0) / max(glow_r * 0.46, 1.0));
            let s_alpha = s_falloff * 0.62 * in.bg.a;
            glow_col = vec4<f32>(0.0, 0.0, 0.0, s_alpha);
        } else {
            let pulse = select(0.86 + 0.14 * sin(u.time * 2.6), 1.0, u.reduced_motion > 0.5);
            let g_falloff = exp(-max(d_outer, 0.0) / max(glow_r * 0.42, 1.0));
            let g_alpha = g_falloff * 0.58 * pulse * in.bg.a;
            glow_col = vec4<f32>(in.glow.rgb, g_alpha);
        }
    }

    if (outer_alpha <= 0.001) {
        if (glow_col.a <= 0.002) {
            discard;
        }
        return glow_col;
    }

    let uv01 = clamp((p + half) / inner_size, vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    var fill_rgb = in.bg.rgb;
    var fill_a_mod = 1.0;
    if (fx_id > 5.5 && fx_id < 6.5) {
        if (u.reduced_motion < 0.5) {
            let wave = 0.5 + 0.5 * sin(u.time * 3.5);
            fill_a_mod = 0.42 + 0.58 * wave;
        }
    } else if (fx_id > 0.5) {
        fill_rgb = apply_fx(fill_rgb, uv01, d_outer, fx_id, u.time);
    }
    // Subtle inner neon rim when colored glow is enabled (skipped for physical black drop shadows)
    if (glow_r > 0.5 && !is_shadow) {
        let inner_rim = exp(d_outer * 0.14) * 0.25;
        fill_rgb = mix(fill_rgb, in.glow.rgb, inner_rim);
    }

    let is_dashed = bw < 0.0;
    let bw_abs = abs(bw);
    var box_rgba = vec4<f32>(fill_rgb, in.bg.a * fill_a_mod * outer_alpha);
    if (bw_abs > 0.0 && in.border_color.a > 0.0) {
        let d_inner = d_outer + bw_abs;
        let fill_mask = 1.0 - smoothstep(-0.5, 0.5, d_inner);
        var border_mask = clamp(outer_alpha - fill_mask, 0.0, 1.0);
        if (is_dashed && border_mask > 0.001) {
            let dash = max(bw_abs * 3.0, 3.0);
            let gap = max(bw_abs * 2.5, 2.5);
            let period = dash + gap;
            let on_h = abs(p.y) * inner_size.x >= abs(p.x) * inner_size.y;
            let coord = select(p.y + half.y, p.x + half.x, on_h);
            let phase = coord - floor(coord / period) * period;
            let dash_mask = 1.0 - smoothstep(dash - 0.4, dash + 0.4, phase);
            border_mask *= dash_mask;
        }

        let fill_a = in.bg.a * fill_mask;
        let bord_a = in.border_color.a * border_mask;
        let out_a = fill_a + bord_a * (1.0 - fill_a);
        if (out_a > 0.001) {
            let out_rgb = (fill_rgb * fill_a + in.border_color.rgb * bord_a * (1.0 - fill_a)) / out_a;
            box_rgba = vec4<f32>(out_rgb, out_a);
        }
    }

    // Composite box over outer glow cleanly
    if (glow_col.a > 0.001) {
        let final_a = box_rgba.a + glow_col.a * (1.0 - box_rgba.a);
        if (final_a <= 0.001) {
            discard;
        }
        let final_rgb = (box_rgba.rgb * box_rgba.a + glow_col.rgb * glow_col.a * (1.0 - box_rgba.a)) / final_a;
        return vec4<f32>(final_rgb, final_a);
    }

    if (box_rgba.a <= 0.001) {
        discard;
    }
    return box_rgba;
}
