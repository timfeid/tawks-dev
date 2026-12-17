//! Lightweight, high-speed Z-buffered 3D perspective software rasterizer for the 6 Tawks Arcade games.
//! Supports atmospheric sky domes, directional + hemisphere lighting, distance fog, additive bloom
//! beams & radial glow sprites, shaded 3D primitives, and exact `unproject_ray` ground picking.

#[derive(Clone, Copy, Debug, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    #[inline]
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    #[inline]
    pub fn norm(self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self.mul(1.0 / l)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }
}

pub fn hex_rgb(hex: &str) -> [f32; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() >= 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(200) as f32 / 255.0;
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(200) as f32 / 255.0;
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(200) as f32 / 255.0;
        [r, g, b]
    } else {
        [0.8, 0.8, 0.8]
    }
}

pub fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct Camera3D {
    pub pos: Vec3,
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub tan_half_fov: f32,
    pub aspect: f32,
    pub near: f32,
}

impl Camera3D {
    pub fn look_at(pos: Vec3, target: Vec3, world_up: Vec3, fov_deg: f32, w: u32, h: u32) -> Self {
        let forward = target.sub(pos).norm();
        let right = forward.cross(world_up).norm();
        let up = right.cross(forward).norm();
        Self {
            pos,
            forward,
            right,
            up,
            tan_half_fov: (fov_deg.to_radians() * 0.5).tan(),
            aspect: (w.max(1) as f32) / (h.max(1) as f32),
            near: 0.25,
        }
    }

    #[inline]
    pub fn to_cam(&self, p: Vec3) -> Vec3 {
        let d = p.sub(self.pos);
        Vec3::new(d.dot(self.right), d.dot(self.up), d.dot(self.forward))
    }

    /// Project a world-space point into `(sx, sy, cam_z)`. Returns `None` if behind near plane.
    #[inline]
    pub fn project(&self, p: Vec3, w: f32, h: f32) -> Option<(f32, f32, f32)> {
        let c = self.to_cam(p);
        if c.z <= self.near {
            return None;
        }
        let f = 1.0 / (c.z * self.tan_half_fov);
        let ndc_x = (c.x * f) / self.aspect;
        let ndc_y = c.y * f;
        Some(((ndc_x * 0.5 + 0.5) * w, (0.5 - ndc_y * 0.5) * h, c.z))
    }

    /// Project an already camera-space point `(cx, cy, cz)`.
    #[inline]
    fn project_cam(&self, c: Vec3, w: f32, h: f32) -> (f32, f32, f32) {
        let inv = 1.0 / (c.z.max(self.near) * self.tan_half_fov);
        let ndc_x = (c.x * inv) / self.aspect;
        let ndc_y = c.y * inv;
        ((ndc_x * 0.5 + 0.5) * w, (0.5 - ndc_y * 0.5) * h, c.z)
    }

    /// Unproject a canvas pixel `(sx, sy)` into a world-space ray `(origin, unit_dir)`.
    pub fn unproject_ray(&self, sx: f32, sy: f32, w: f32, h: f32) -> (Vec3, Vec3) {
        let ndc_x = (sx / w.max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - (sy / h.max(1.0)) * 2.0;
        let dx = ndc_x * self.aspect * self.tan_half_fov;
        let dy = ndc_y * self.tan_half_fov;
        let dir = self
            .forward
            .add(self.right.mul(dx))
            .add(self.up.mul(dy))
            .norm();
        (self.pos, dir)
    }

    /// Intersect a pixel ray with horizontal plane `y = plane_y`.
    pub fn ray_plane_y(&self, sx: f32, sy: f32, w: f32, h: f32, plane_y: f32) -> Option<Vec3> {
        let (orig, dir) = self.unproject_ray(sx, sy, w, h);
        if dir.y.abs() < 1e-5 {
            return None;
        }
        let t = (plane_y - orig.y) / dir.y;
        if t <= 0.0 {
            return None;
        }
        Some(orig.add(dir.mul(t)))
    }
}

pub struct Scene3D {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
    pub zbuf: Vec<f32>,
    pub sun_dir: Vec3,
    pub sun_color: [f32; 3],
    pub hemi_sky: [f32; 3],
    pub hemi_ground: [f32; 3],
    pub fog_color: [f32; 3],
    pub fog_near: f32,
    pub fog_far: f32,
}

impl Scene3D {
    pub fn new(w: u32, h: u32) -> Self {
        let n = (w * h) as usize;
        let mut px = vec![0u8; n * 4];
        for c in px.chunks_exact_mut(4) {
            c[3] = 255;
        }
        Self {
            w,
            h,
            px,
            zbuf: vec![f32::INFINITY; n],
            sun_dir: Vec3::new(0.45, 0.78, 0.42).norm(),
            sun_color: [1.0, 0.94, 0.84],
            hemi_sky: [0.55, 0.65, 0.85],
            hemi_ground: [0.24, 0.20, 0.18],
            fog_color: [0.1, 0.12, 0.18],
            fog_near: 40.0,
            fog_far: 180.0,
        }
    }

    pub fn fill_sky(
        &mut self,
        top: [f32; 3],
        mid: [f32; 3],
        horizon: [f32; 3],
        ground: [f32; 3],
        horizon_y: f32,
    ) {
        let hf = self.h as f32;
        let hy = horizon_y.clamp(0.05, 0.95);
        for y in 0..self.h {
            let v = y as f32 / hf;
            let col = if v < hy {
                let t = v / hy;
                if t < 0.55 {
                    mix3(top, mid, t / 0.55)
                } else {
                    mix3(mid, horizon, (t - 0.55) / 0.45)
                }
            } else {
                let t = ((v - hy) / (1.0 - hy)).powf(0.65);
                mix3(horizon, ground, t)
            };
            let r = (col[0].clamp(0.0, 1.0) * 255.0) as u8;
            let g = (col[1].clamp(0.0, 1.0) * 255.0) as u8;
            let b = (col[2].clamp(0.0, 1.0) * 255.0) as u8;
            let row = (y * self.w * 4) as usize;
            for x in 0..self.w as usize {
                let i = row + x * 4;
                self.px[i] = r;
                self.px[i + 1] = g;
                self.px[i + 2] = b;
                self.px[i + 3] = 255;
            }
        }
    }

    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, col: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || col[3] == 0 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        if col[3] == 255 {
            self.px[idx] = col[0];
            self.px[idx + 1] = col[1];
            self.px[idx + 2] = col[2];
            self.px[idx + 3] = 255;
            return;
        }
        let a = col[3] as f32 / 255.0;
        let inv = 1.0 - a;
        self.px[idx] = (col[0] as f32 * a + self.px[idx] as f32 * inv) as u8;
        self.px[idx + 1] = (col[1] as f32 * a + self.px[idx + 1] as f32 * inv) as u8;
        self.px[idx + 2] = (col[2] as f32 * a + self.px[idx + 2] as f32 * inv) as u8;
        self.px[idx + 3] = 255;
    }

    #[inline]
    pub fn add_px(&mut self, x: i32, y: i32, rgb: [f32; 3], strength: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || strength <= 0.001 {
            return;
        }
        let idx = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.px[idx] = (self.px[idx] as f32 + rgb[0] * 255.0 * strength).min(255.0) as u8;
        self.px[idx + 1] = (self.px[idx + 1] as f32 + rgb[1] * 255.0 * strength).min(255.0) as u8;
        self.px[idx + 2] = (self.px[idx + 2] as f32 + rgb[2] * 255.0 * strength).min(255.0) as u8;
    }

    /// Shade a surface normal with hemisphere + directional sun light.
    #[inline]
    fn shade_normal(&self, n: Vec3, base: [f32; 3]) -> [f32; 3] {
        let hemi_t = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
        let amb = mix3(self.hemi_ground, self.hemi_sky, hemi_t);
        let ndl = n.dot(self.sun_dir).max(0.0);
        [
            (base[0] * (amb[0] * 0.72 + self.sun_color[0] * ndl * 0.78)).clamp(0.0, 1.0),
            (base[1] * (amb[1] * 0.72 + self.sun_color[1] * ndl * 0.78)).clamp(0.0, 1.0),
            (base[2] * (amb[2] * 0.72 + self.sun_color[2] * ndl * 0.78)).clamp(0.0, 1.0),
        ]
    }

    #[inline]
    fn apply_fog(&self, rgb: [f32; 3], depth: f32) -> [u8; 3] {
        let f = if self.fog_far > self.fog_near {
            ((depth - self.fog_near) / (self.fog_far - self.fog_near)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let out = mix3(rgb, self.fog_color, f * f * 0.85);
        [
            (out[0].clamp(0.0, 1.0) * 255.0) as u8,
            (out[1].clamp(0.0, 1.0) * 255.0) as u8,
            (out[2].clamp(0.0, 1.0) * 255.0) as u8,
        ]
    }

    /// Rasterize a world-space 3D triangle with near-plane clipping, Z-buffer, lighting, and distance fog.
    pub fn tri_lit(
        &mut self,
        cam: &Camera3D,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        base_rgb: [f32; 3],
        alpha: f32,
        unlit: bool,
    ) {
        let n = p1.sub(p0).cross(p2.sub(p0)).norm();
        // Flip normal toward camera for double-sided readability if needed
        let to_cam = cam.pos.sub(p0);
        let lit_n = if n.dot(to_cam) < 0.0 { n.mul(-1.0) } else { n };
        let shaded = if unlit {
            base_rgb
        } else {
            self.shade_normal(lit_n, base_rgb)
        };

        // Clip against near plane in camera space
        let c = [cam.to_cam(p0), cam.to_cam(p1), cam.to_cam(p2)];
        let mut inside = Vec::with_capacity(4);
        let near = cam.near;
        for i in 0..3 {
            let a = c[i];
            let b = c[(i + 1) % 3];
            let a_in = a.z >= near;
            let b_in = b.z >= near;
            if a_in {
                inside.push(a);
            }
            if a_in != b_in {
                let t = (near - a.z) / (b.z - a.z);
                inside.push(Vec3::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * t,
                    near,
                ));
            }
        }
        if inside.len() < 3 {
            return;
        }
        let wf = self.w as f32;
        let hf = self.h as f32;
        let v0 = cam.project_cam(inside[0], wf, hf);
        for k in 1..inside.len() - 1 {
            let v1 = cam.project_cam(inside[k], wf, hf);
            let v2 = cam.project_cam(inside[k + 1], wf, hf);
            self.raster_tri_screen(v0, v1, v2, shaded, alpha);
        }
    }

    fn raster_tri_screen(
        &mut self,
        v0: (f32, f32, f32),
        v1: (f32, f32, f32),
        v2: (f32, f32, f32),
        shaded: [f32; 3],
        alpha: f32,
    ) {
        let min_x = v0.0.min(v1.0).min(v2.0).floor().max(0.0) as i32;
        let max_x = v0.0.max(v1.0).max(v2.0).ceil().min((self.w - 1) as f32) as i32;
        let min_y = v0.1.min(v1.1).min(v2.1).floor().max(0.0) as i32;
        let max_y = v0.1.max(v1.1).max(v2.1).ceil().min((self.h - 1) as f32) as i32;
        if min_x > max_x || min_y > max_y {
            return;
        }
        let area = (v1.0 - v0.0) * (v2.1 - v0.1) - (v2.0 - v0.0) * (v1.1 - v0.1);
        if area.abs() < 0.25 {
            return;
        }
        let inv_area = 1.0 / area;
        let avg_z = (v0.2 + v1.2 + v2.2) / 3.0;
        let rgb = self.apply_fog(shaded, avg_z);
        let a_u8 = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
        let opaque = a_u8 >= 254;
        let inv_z0 = 1.0 / v0.2.max(0.05);
        let inv_z1 = 1.0 / v1.2.max(0.05);
        let inv_z2 = 1.0 / v2.2.max(0.05);

        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            let row_off = (py as u32 * self.w) as usize;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let w0 = ((v1.0 - fx) * (v2.1 - fy) - (v2.0 - fx) * (v1.1 - fy)) * inv_area;
                let w1 = ((v2.0 - fx) * (v0.1 - fy) - (v0.0 - fx) * (v2.1 - fy)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let depth = 1.0 / (w0 * inv_z0 + w1 * inv_z1 + w2 * inv_z2).max(1e-6);
                let zidx = row_off + px as usize;
                if depth < self.zbuf[zidx] {
                    if opaque {
                        self.zbuf[zidx] = depth;
                        let i = zidx * 4;
                        self.px[i] = rgb[0];
                        self.px[i + 1] = rgb[1];
                        self.px[i + 2] = rgb[2];
                        self.px[i + 3] = 255;
                    } else {
                        self.blend_px(px, py, [rgb[0], rgb[1], rgb[2], a_u8]);
                    }
                }
            }
        }
    }

    pub fn quad_lit(
        &mut self,
        cam: &Camera3D,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        base_rgb: [f32; 3],
        alpha: f32,
        unlit: bool,
    ) {
        self.tri_lit(cam, p0, p1, p2, base_rgb, alpha, unlit);
        self.tri_lit(cam, p0, p2, p3, base_rgb, alpha, unlit);
    }

    pub fn box_lit(
        &mut self,
        cam: &Camera3D,
        center: Vec3,
        half: Vec3,
        side_rgb: [f32; 3],
        top_rgb: [f32; 3],
        alpha: f32,
    ) {
        let (x0, x1) = (center.x - half.x, center.x + half.x);
        let (y0, y1) = (center.y - half.y, center.y + half.y);
        let (z0, z1) = (center.z - half.z, center.z + half.z);
        let c000 = Vec3::new(x0, y0, z0);
        let c100 = Vec3::new(x1, y0, z0);
        let c110 = Vec3::new(x1, y1, z0);
        let c010 = Vec3::new(x0, y1, z0);
        let c001 = Vec3::new(x0, y0, z1);
        let c101 = Vec3::new(x1, y0, z1);
        let c111 = Vec3::new(x1, y1, z1);
        let c011 = Vec3::new(x0, y1, z1);
        // Top (+Y)
        if cam.pos.y > y1 - 0.01 {
            self.quad_lit(cam, c010, c110, c111, c011, top_rgb, alpha, false);
        }
        // Front (+Z)
        if cam.pos.z > z1 - 0.01 {
            self.quad_lit(cam, c001, c101, c111, c011, side_rgb, alpha, false);
        }
        // Back (-Z)
        if cam.pos.z < z0 + 0.01 {
            self.quad_lit(cam, c100, c000, c010, c110, side_rgb, alpha, false);
        }
        // Right (+X)
        if cam.pos.x > x1 - 0.01 {
            self.quad_lit(cam, c101, c100, c110, c111, side_rgb, alpha, false);
        }
        // Left (-X)
        if cam.pos.x < x0 + 0.01 {
            self.quad_lit(cam, c000, c001, c011, c010, side_rgb, alpha, false);
        }
    }

    /// Architectural voxel building cube with recessed dark-glass/glowing windows (`Skyline` style!).
    pub fn building_voxel(
        &mut self,
        cam: &Camera3D,
        center: Vec3,
        half: Vec3,
        facade: [f32; 3],
        roof: [f32; 3],
        window_rgb: [f32; 3],
    ) {
        self.box_lit(cam, center, half, facade, roof, 1.0);
        // Draw 2x2 architectural window panes on visible vertical walls
        let (x0, x1) = (center.x - half.x, center.x + half.x);
        let (y0, y1) = (center.y - half.y, center.y + half.y);
        let (z0, z1) = (center.z - half.z, center.z + half.z);
        let eps = 0.012;
        for ry in [0.28f32, 0.70] {
            let wy0 = y0 + (y1 - y0) * (ry - 0.13);
            let wy1 = y0 + (y1 - y0) * (ry + 0.13);
            for rx in [0.28f32, 0.72] {
                let wx0 = x0 + (x1 - x0) * (rx - 0.12);
                let wx1 = x0 + (x1 - x0) * (rx + 0.12);
                let wz0 = z0 + (z1 - z0) * (rx - 0.12);
                let wz1 = z0 + (z1 - z0) * (rx + 0.12);
                if cam.pos.z > z1 {
                    self.quad_lit(
                        cam,
                        Vec3::new(wx0, wy0, z1 + eps),
                        Vec3::new(wx1, wy0, z1 + eps),
                        Vec3::new(wx1, wy1, z1 + eps),
                        Vec3::new(wx0, wy1, z1 + eps),
                        window_rgb,
                        0.92,
                        true,
                    );
                }
                if cam.pos.x > x1 {
                    self.quad_lit(
                        cam,
                        Vec3::new(x1 + eps, wy0, wz0),
                        Vec3::new(x1 + eps, wy0, wz1),
                        Vec3::new(x1 + eps, wy1, wz1),
                        Vec3::new(x1 + eps, wy1, wz0),
                        window_rgb,
                        0.92,
                        true,
                    );
                }
                if cam.pos.x < x0 {
                    self.quad_lit(
                        cam,
                        Vec3::new(x0 - eps, wy0, wz1),
                        Vec3::new(x0 - eps, wy0, wz0),
                        Vec3::new(x0 - eps, wy1, wz0),
                        Vec3::new(x0 - eps, wy1, wz1),
                        window_rgb,
                        0.92,
                        true,
                    );
                }
            }
        }
    }

    pub fn octahedron_lit(
        &mut self,
        cam: &Camera3D,
        c: Vec3,
        rx: f32,
        ry: f32,
        rz: f32,
        rgb: [f32; 3],
        unlit: bool,
    ) {
        let top = Vec3::new(c.x, c.y + ry, c.z);
        let bot = Vec3::new(c.x, c.y - ry, c.z);
        let pts = [
            Vec3::new(c.x + rx, c.y, c.z),
            Vec3::new(c.x, c.y, c.z + rz),
            Vec3::new(c.x - rx, c.y, c.z),
            Vec3::new(c.x, c.y, c.z - rz),
        ];
        for i in 0..4 {
            let a = pts[i];
            let b = pts[(i + 1) % 4];
            self.tri_lit(cam, top, a, b, rgb, 1.0, unlit);
            self.tri_lit(cam, bot, b, a, rgb, 1.0, unlit);
        }
    }

    pub fn cylinder_lit(
        &mut self,
        cam: &Camera3D,
        base: Vec3,
        r: f32,
        h: f32,
        segs: usize,
        rgb: [f32; 3],
        top_rgb: [f32; 3],
    ) {
        let top_c = Vec3::new(base.x, base.y + h, base.z);
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let b0 = Vec3::new(base.x + a0.cos() * r, base.y, base.z + a0.sin() * r);
            let b1 = Vec3::new(base.x + a1.cos() * r, base.y, base.z + a1.sin() * r);
            let t0 = Vec3::new(b0.x, base.y + h, b0.z);
            let t1 = Vec3::new(b1.x, base.y + h, b1.z);
            self.quad_lit(cam, b0, b1, t1, t0, rgb, 1.0, false);
            self.tri_lit(cam, top_c, t0, t1, top_rgb, 1.0, false);
        }
    }

    /// Draw a glowing 3D beam (additive or alpha) respecting Z-buffer depth.
    pub fn beam_3d(
        &mut self,
        cam: &Camera3D,
        a: Vec3,
        b: Vec3,
        width_px: f32,
        rgb: [f32; 3],
        additive: bool,
        strength: f32,
    ) {
        let ca = cam.to_cam(a);
        let cb = cam.to_cam(b);
        let near = cam.near;
        if ca.z < near && cb.z < near {
            return;
        }
        let (pa, pb) = if ca.z < near {
            let t = (near - ca.z) / (cb.z - ca.z);
            (
                Vec3::new(ca.x + (cb.x - ca.x) * t, ca.y + (cb.y - ca.y) * t, near),
                cb,
            )
        } else if cb.z < near {
            let t = (near - cb.z) / (ca.z - cb.z);
            (
                ca,
                Vec3::new(cb.x + (ca.x - cb.x) * t, cb.y + (ca.y - cb.y) * t, near),
            )
        } else {
            (ca, cb)
        };
        let wf = self.w as f32;
        let hf = self.h as f32;
        let sa = cam.project_cam(pa, wf, hf);
        let sb = cam.project_cam(pb, wf, hf);
        let dist = (sb.0 - sa.0).hypot(sb.1 - sa.1);
        let steps = (dist * 1.2).ceil().clamp(1.0, 900.0) as i32;
        let rad = (width_px * 0.5).max(0.75);
        let r_i = rad.ceil() as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let sx = sa.0 + (sb.0 - sa.0) * t;
            let sy = sa.1 + (sb.1 - sa.1) * t;
            let z = sa.2 + (sb.2 - sa.2) * t;
            let cx = sx.round() as i32;
            let cy = sy.round() as i32;
            for dy in -r_i..=r_i {
                for dx in -r_i..=r_i {
                    let px = cx + dx;
                    let py = cy + dy;
                    if px < 0 || py < 0 || px >= self.w as i32 || py >= self.h as i32 {
                        continue;
                    }
                    let d = ((px as f32 - sx).powi(2) + (py as f32 - sy).powi(2)).sqrt();
                    if d > rad + 0.6 {
                        continue;
                    }
                    let zidx = (py as u32 * self.w + px as u32) as usize;
                    if z <= self.zbuf[zidx] + 0.35 {
                        let falloff = (1.0 - d / (rad + 0.6)).powf(1.4) * strength;
                        if additive {
                            self.add_px(px, py, rgb, falloff);
                        } else {
                            self.blend_px(
                                px,
                                py,
                                [
                                    (rgb[0] * 255.0) as u8,
                                    (rgb[1] * 255.0) as u8,
                                    (rgb[2] * 255.0) as u8,
                                    (falloff.clamp(0.0, 1.0) * 255.0) as u8,
                                ],
                            );
                        }
                    }
                }
            }
        }
    }

    /// Soft radial additive bloom glow at screen position `(sx, sy)`.
    pub fn glow_2d(&mut self, sx: f32, sy: f32, rad: f32, rgb: [f32; 3], strength: f32) {
        let x0 = (sx - rad).floor().max(0.0) as i32;
        let x1 = (sx + rad).ceil().min((self.w - 1) as f32) as i32;
        let y0 = (sy - rad).floor().max(0.0) as i32;
        let y1 = (sy + rad).ceil().min((self.h - 1) as f32) as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 - sx).powi(2) + (py as f32 - sy).powi(2)).sqrt() / rad.max(1.0);
                if d < 1.0 {
                    let g = (1.0 - d).powf(2.2) * strength;
                    self.add_px(px, py, rgb, g);
                }
            }
        }
    }

    pub fn glow_3d(&mut self, cam: &Camera3D, pos: Vec3, world_r: f32, rgb: [f32; 3], strength: f32) {
        if let Some((sx, sy, z)) = cam.project(pos, self.w as f32, self.h as f32) {
            let px_r = ((world_r / (z * cam.tan_half_fov)) * self.h as f32 * 0.5).clamp(4.0, 96.0);
            self.glow_2d(sx, sy, px_r, rgb, strength);
        }
    }

    // ── Crisp 2D HUD overlays on top of the 3D scene ──

    pub fn rect_2d(&mut self, x: i32, y: i32, rw: i32, rh: i32, col: [u8; 4]) {
        for py in y.max(0)..(y + rh).min(self.h as i32) {
            for px in x.max(0)..(x + rw).min(self.w as i32) {
                self.blend_px(px, py, col);
            }
        }
    }

    pub fn rect_outline_2d(&mut self, x: i32, y: i32, rw: i32, rh: i32, t: i32, col: [u8; 4]) {
        self.rect_2d(x, y, rw, t, col);
        self.rect_2d(x, y + rh - t, rw, t, col);
        self.rect_2d(x, y, t, rh, col);
        self.rect_2d(x + rw - t, y, t, rh, col);
    }

    pub fn circle_2d(&mut self, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
        let x0 = (cx - r - 1.0).floor().max(0.0) as i32;
        let x1 = (cx + r + 1.0).ceil().min((self.w - 1) as f32) as i32;
        let y0 = (cy - r - 1.0).floor().max(0.0) as i32;
        let y1 = (cy + r + 1.0).ceil().min((self.h - 1) as f32) as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
                if d <= r + 0.5 {
                    let aa = (r + 0.5 - d).clamp(0.0, 1.0);
                    self.blend_px(px, py, [col[0], col[1], col[2], (col[3] as f32 * aa) as u8]);
                }
            }
        }
    }

    pub fn ring_2d(&mut self, cx: f32, cy: f32, r: f32, thick: f32, col: [u8; 4]) {
        let half = (thick * 0.5).max(0.75);
        let x0 = (cx - r - half - 1.0).floor().max(0.0) as i32;
        let x1 = (cx + r + half + 1.0).ceil().min((self.w - 1) as f32) as i32;
        let y0 = (cy - r - half - 1.0).floor().max(0.0) as i32;
        let y1 = (cy + r + half + 1.0).ceil().min((self.h - 1) as f32) as i32;
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 - cx).powi(2) + (py as f32 - cy).powi(2)).sqrt();
                let dist = (d - r).abs();
                if dist <= half + 0.5 {
                    let aa = (half + 0.5 - dist).clamp(0.0, 1.0);
                    self.blend_px(px, py, [col[0], col[1], col[2], (col[3] as f32 * aa) as u8]);
                }
            }
        }
    }

    pub fn line_2d(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, col: [u8; 4]) {
        let dist = (x1 - x0).hypot(y1 - y0);
        let steps = (dist * 1.3).ceil().clamp(1.0, 900.0) as i32;
        let rad = (thick * 0.5).max(0.65);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            self.circle_2d(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, rad, col);
        }
    }

    pub fn text_2d(&mut self, x: i32, y: i32, s: &str, scale: i32, col: [u8; 4]) {
        let mut cx = x;
        for ch in s.chars() {
            let rows = glyph_5x7(ch.to_ascii_uppercase());
            for (ry, &bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if (bits >> (4 - rx)) & 1 != 0 {
                        self.rect_2d(cx + rx * scale, y + ry as i32 * scale, scale, scale, col);
                    }
                }
            }
            cx += 6 * scale;
        }
    }
}

fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x04],
        '%' => [0x19, 0x19, 0x02, 0x04, 0x08, 0x13, 0x13],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '$' => [0x04, 0x0F, 0x14, 0x0E, 0x05, 0x1E, 0x04],
        _ => [0; 7],
    }
}
