//! Pure-Rust 3D Toon & glTF 2.0 (`.glb`) Avatar Renderer matching Three.js `CharacterPreview`
//! (`open/games/canvases/src/party/characters.ts`, `reactions/face.ts`, `toon.ts`,
//! `models/custom-model-rig.ts`, and `costumes/pumpkin.ts`).
//!
//! Renders real `.glb` character models (`robot`, `cowboy`, `goblin`, `knight`, `ninja`, `pirate`),
//! real `pumpkin-head.glb`, and exact procedural Three.js Tawkathon character geometry with skeletal
//! `Idle` animation evaluation, 3-step cel/toon shading (`[90, 175, 255]`), Hemisphere + Directional
//! lighting, ACES Filmic tone mapping, and sRGB encoding.

use crate::shell_data::{CardLookSpec, CharacterLookSpec};
use serde_json::Value;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

// ── Embedded glTF 2.0 `.glb` Assets (CC0) ────────────────────────────────────

const GLB_PUMPKIN_HEAD: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/costumes/models/pumpkin-head.glb");

const GLB_MODEL_ROBOT: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/models/catalog/robot.glb");
const GLB_MODEL_COWBOY: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/models/catalog/cowboy.glb");
const GLB_MODEL_GOBLIN: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/models/catalog/goblin.glb");
const GLB_MODEL_KNIGHT: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/models/catalog/knight.glb");
const GLB_MODEL_NINJA: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/models/catalog/ninja.glb");
const GLB_MODEL_PIRATE: &[u8] =
    include_bytes!("../../../../games/canvases/src/party/models/catalog/pirate.glb");

// ── Linear Algebra Primitives ────────────────────────────────────────────────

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
    pub fn scale(self, s: f32) -> Self {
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
    pub fn normalize(self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self.scale(1.0 / l)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }
    #[inline]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub fn from_axis_angle(axis: Vec3, angle: f32) -> Self {
        let half = angle * 0.5;
        let s = half.sin();
        let a = axis.normalize();
        Self {
            x: a.x * s,
            y: a.y * s,
            z: a.z * s,
            w: half.cos(),
        }
    }

    pub fn from_euler_xyz(rx: f32, ry: f32, rz: f32) -> Self {
        let qx = Self::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), rx);
        let qy = Self::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), ry);
        let qz = Self::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), rz);
        qx.mul(qy).mul(qz)
    }

    #[inline]
    pub fn mul(self, b: Self) -> Self {
        Self {
            x: self.w * b.x + self.x * b.w + self.y * b.z - self.z * b.y,
            y: self.w * b.y - self.x * b.z + self.y * b.w + self.z * b.x,
            z: self.w * b.z + self.x * b.y - self.y * b.x + self.z * b.w,
            w: self.w * b.w - self.x * b.x - self.y * b.y - self.z * b.z,
        }
    }

    #[inline]
    pub fn normalize(self) -> Self {
        let l = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if l > 1e-6 {
            Self {
                x: self.x / l,
                y: self.y / l,
                z: self.z / l,
                w: self.w / l,
            }
        } else {
            Self::IDENTITY
        }
    }

    #[inline]
    pub fn nlerp(self, mut b: Self, t: f32) -> Self {
        let dot = self.x * b.x + self.y * b.y + self.z * b.z + self.w * b.w;
        if dot < 0.0 {
            b.x = -b.x;
            b.y = -b.y;
            b.z = -b.z;
            b.w = -b.w;
        }
        Self {
            x: self.x + (b.x - self.x) * t,
            y: self.y + (b.y - self.y) * t,
            z: self.z + (b.z - self.z) * t,
            w: self.w + (b.w - self.w) * t,
        }
        .normalize()
    }
}

/// Column-major 4x4 matrix (exact glTF / OpenGL / Three.js convention).
#[derive(Clone, Copy, Debug)]
pub struct Mat4(pub [f32; 16]);

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self([
        1.0, 0.0, 0.0, 0.0, // col 0
        0.0, 1.0, 0.0, 0.0, // col 1
        0.0, 0.0, 1.0, 0.0, // col 2
        0.0, 0.0, 0.0, 1.0, // col 3
    ]);

    pub fn from_trs(t: Vec3, q: Quat, s: Vec3) -> Self {
        let q = q.normalize();
        let x2 = q.x + q.x;
        let y2 = q.y + q.y;
        let z2 = q.z + q.z;
        let xx = q.x * x2;
        let xy = q.x * y2;
        let xz = q.x * z2;
        let yy = q.y * y2;
        let yz = q.y * z2;
        let zz = q.z * z2;
        let wx = q.w * x2;
        let wy = q.w * y2;
        let wz = q.w * z2;

        Self([
            (1.0 - (yy + zz)) * s.x,
            (xy + wz) * s.x,
            (xz - wy) * s.x,
            0.0,
            (xy - wz) * s.y,
            (1.0 - (xx + zz)) * s.y,
            (yz + wx) * s.y,
            0.0,
            (xz + wy) * s.z,
            (yz - wx) * s.z,
            (1.0 - (xx + yy)) * s.z,
            0.0,
            t.x,
            t.y,
            t.z,
            1.0,
        ])
    }

    pub fn translate(t: Vec3) -> Self {
        Self::from_trs(t, Quat::IDENTITY, Vec3::new(1.0, 1.0, 1.0))
    }

    pub fn scale(s: Vec3) -> Self {
        Self::from_trs(Vec3::default(), Quat::IDENTITY, s)
    }

    pub fn rotate_y(rad: f32) -> Self {
        Self::from_trs(
            Vec3::default(),
            Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), rad),
            Vec3::new(1.0, 1.0, 1.0),
        )
    }

    #[inline]
    pub fn mul(self, b: Self) -> Self {
        let a = &self.0;
        let b = &b.0;
        let mut o = [0.0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                o[col * 4 + row] = a[0 * 4 + row] * b[col * 4 + 0]
                    + a[1 * 4 + row] * b[col * 4 + 1]
                    + a[2 * 4 + row] * b[col * 4 + 2]
                    + a[3 * 4 + row] * b[col * 4 + 3];
            }
        }
        Self(o)
    }

    #[inline]
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let m = &self.0;
        Vec3::new(
            m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
        )
    }

    #[inline]
    pub fn transform_dir(&self, d: Vec3) -> Vec3 {
        let m = &self.0;
        Vec3::new(
            m[0] * d.x + m[4] * d.y + m[8] * d.z,
            m[1] * d.x + m[5] * d.y + m[9] * d.z,
            m[2] * d.x + m[6] * d.y + m[10] * d.z,
        )
    }

    #[inline]
    pub fn project4(&self, p: Vec3) -> [f32; 4] {
        let m = &self.0;
        [
            m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12],
            m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13],
            m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14],
            m[3] * p.x + m[7] * p.y + m[11] * p.z + m[15],
        ]
    }

    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let f = target.sub(eye).normalize();
        let r = f.cross(up).normalize();
        let u = r.cross(f);
        Self([
            r.x,
            u.x,
            -f.x,
            0.0,
            r.y,
            u.y,
            -f.y,
            0.0,
            r.z,
            u.z,
            -f.z,
            0.0,
            -r.dot(eye),
            -u.dot(eye),
            f.dot(eye),
            1.0,
        ])
    }

    pub fn perspective(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fov_y_rad * 0.5).tan();
        let nf = 1.0 / (near - far);
        Self([
            f / aspect.max(0.01),
            0.0,
            0.0,
            0.0,
            0.0,
            f,
            0.0,
            0.0,
            0.0,
            0.0,
            (far + near) * nf,
            -1.0,
            0.0,
            0.0,
            2.0 * far * near * nf,
            0.0,
        ])
    }
}

// ── Color Space & Tone Mapping (Matches Three.js ACESFilmic + sRGB) ──────────

#[inline]
fn srgb_u8_to_linear(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn hex_to_linear(hex: &str, fallback: [f32; 3]) -> [f32; 3] {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return [
                srgb_u8_to_linear(r),
                srgb_u8_to_linear(g),
                srgb_u8_to_linear(b),
            ];
        }
    }
    fallback
}

#[inline]
fn aces_filmic(x: f32) -> f32 {
    let x = x.max(0.0);
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

#[inline]
fn linear_to_srgb_u8(l: f32) -> u8 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

// ── Texture & Material ───────────────────────────────────────────────────────

#[derive(Clone)]
pub struct TextureRgba {
    pub w: u32,
    pub h: u32,
    /// Pre-linearized RGB + alpha `[r, g, b, a]` per pixel in `0.0..=1.0`.
    pub data: Vec<[f32; 4]>,
}

impl TextureRgba {
    fn from_png_bytes(bytes: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        let mut data = Vec::with_capacity((w * h) as usize);
        for p in img.pixels() {
            data.push([
                srgb_u8_to_linear(p[0]),
                srgb_u8_to_linear(p[1]),
                srgb_u8_to_linear(p[2]),
                p[3] as f32 / 255.0,
            ]);
        }
        Some(Self { w, h, data })
    }

    #[inline]
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let u = u.rem_euclid(1.0);
        let v = v.rem_euclid(1.0);
        let fx = u * (self.w as f32 - 1.0);
        let fy = v * (self.h as f32 - 1.0);
        let x0 = (fx.floor() as u32).min(self.w - 1);
        let y0 = (fy.floor() as u32).min(self.h - 1);
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let c00 = self.data[(y0 * self.w + x0) as usize];
        let c10 = self.data[(y0 * self.w + x1) as usize];
        let c01 = self.data[(y1 * self.w + x0) as usize];
        let c11 = self.data[(y1 * self.w + x1) as usize];
        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let a = c00[i] + (c10[i] - c00[i]) * tx;
            let b = c01[i] + (c11[i] - c01[i]) * tx;
            out[i] = a + (b - a) * ty;
        }
        out
    }
}

#[derive(Clone)]
pub enum Material {
    /// Three.js `MeshToonMaterial` with 3-step ramp `[90, 175, 255]` (`toon.ts`).
    ToonColor([f32; 3]),
    /// Three.js `MeshToonMaterial` over a texture (`toonTextured` in `toon.ts`).
    ToonTexture(Arc<TextureRgba>),
    /// Three.js `MeshStandardMaterial` (smooth Lambert + Hemisphere, for authored GLBs).
    StandardColor([f32; 3]),
    /// Three.js `MeshStandardMaterial` over a texture (for `pumpkin-head.glb`).
    StandardTexture(Arc<TextureRgba>),
    /// Unlit flat / emissive (`MeshBasicMaterial`).
    Unlit([f32; 3], f32),
}

// ── Scene Geometry Container ─────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Vertex {
    pos: Vec3,
    norm: Vec3,
    uv: [f32; 2],
}

struct DrawMesh {
    verts: Vec<Vertex>,
    indices: Vec<u32>,
    mat: Material,
    double_sided: bool,
}

#[derive(Default)]
struct Scene3D {
    meshes: Vec<DrawMesh>,
}

impl Scene3D {
    fn bounds(&self) -> (Vec3, Vec3) {
        let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for m in &self.meshes {
            for v in &m.verts {
                mn.x = mn.x.min(v.pos.x);
                mn.y = mn.y.min(v.pos.y);
                mn.z = mn.z.min(v.pos.z);
                mx.x = mx.x.max(v.pos.x);
                mx.y = mx.y.max(v.pos.y);
                mx.z = mx.z.max(v.pos.z);
            }
        }
        if !mn.x.is_finite() {
            (Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 1.5, 0.5))
        } else {
            (mn, mx)
        }
    }

    fn push_transformed(
        &mut self,
        verts: &[Vertex],
        indices: &[u32],
        xform: Mat4,
        mat: Material,
        double_sided: bool,
    ) {
        let mut out_v = Vec::with_capacity(verts.len());
        for v in verts {
            out_v.push(Vertex {
                pos: xform.transform_point(v.pos),
                norm: xform.transform_dir(v.norm).normalize(),
                uv: v.uv,
            });
        }
        self.meshes.push(DrawMesh {
            verts: out_v,
            indices: indices.to_vec(),
            mat,
            double_sided,
        });
    }
}

// ── glTF 2.0 `.glb` Loader + Skeletal Animation ──────────────────────────────

struct GlbPrimitive {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<[f32; 2]>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
    material_idx: Option<usize>,
}

struct GlbNode {
    name: String,
    children: Vec<usize>,
    mesh: Option<usize>,
    skin: Option<usize>,
    translation: Vec3,
    rotation: Quat,
    scale: Vec3,
    matrix: Option<Mat4>,
}

struct GlbSkin {
    joints: Vec<usize>,
    inv_bind: Vec<Mat4>,
}

enum AnimValues {
    Vec3(Vec<Vec3>),
    Quat(Vec<Quat>),
}

struct AnimChannel {
    node: usize,
    path: u8, // 0 = translation, 1 = rotation, 2 = scale
    times: Vec<f32>,
    values: AnimValues,
}

struct GlbAnim {
    name: String,
    duration: f32,
    channels: Vec<AnimChannel>,
}

struct GlbMaterial {
    base_color: [f32; 3], // linear
    texture: Option<Arc<TextureRgba>>,
}

struct GlbAsset {
    root_nodes: Vec<usize>,
    nodes: Vec<GlbNode>,
    meshes: Vec<Vec<GlbPrimitive>>,
    skins: Vec<GlbSkin>,
    materials: Vec<GlbMaterial>,
    animations: Vec<GlbAnim>,
}

fn read_accessor_bytes<'a>(
    j: &Value,
    bin: &'a [u8],
    acc_idx: usize,
) -> Option<(&'a [u8], usize, usize, u64, usize)> {
    let acc = j.get("accessors")?.get(acc_idx)?;
    let bv_idx = acc.get("bufferView")?.as_u64()? as usize;
    let bv = j.get("bufferViews")?.get(bv_idx)?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let count = acc.get("count")?.as_u64()? as usize;
    let comp_type = acc.get("componentType")?.as_u64()?;
    let ty_str = acc.get("type")?.as_str()?;
    let comps = match ty_str {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        "MAT4" => 16,
        _ => return None,
    };
    let comp_sz = match comp_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return None,
    };
    let elem_sz = comps * comp_sz;
    let stride = bv
        .get("byteStride")
        .and_then(|v| v.as_u64())
        .map(|s| s as usize)
        .unwrap_or(elem_sz);
    let start = bv_off + acc_off;
    if start >= bin.len() {
        return None;
    }
    Some((&bin[start..], count, stride, comp_type, comps))
}

#[inline]
fn read_f32(b: &[u8]) -> f32 {
    f32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
#[inline]
fn read_u16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}
#[inline]
fn read_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn read_vec3_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<Vec3> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    if comp != 5126 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        if o + 12 <= data.len() {
            out.push(Vec3::new(
                read_f32(&data[o..]),
                read_f32(&data[o + 4..]),
                read_f32(&data[o + 8..]),
            ));
        }
    }
    out
}

fn read_vec2_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<[f32; 2]> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    if comp != 5126 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        if o + 8 <= data.len() {
            out.push([read_f32(&data[o..]), read_f32(&data[o + 4..])]);
        }
    }
    out
}

fn read_vec4_f32_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<[f32; 4]> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        match comp {
            5126 if o + 16 <= data.len() => out.push([
                read_f32(&data[o..]),
                read_f32(&data[o + 4..]),
                read_f32(&data[o + 8..]),
                read_f32(&data[o + 12..]),
            ]),
            5121 if o + 4 <= data.len() => out.push([
                data[o] as f32 / 255.0,
                data[o + 1] as f32 / 255.0,
                data[o + 2] as f32 / 255.0,
                data[o + 3] as f32 / 255.0,
            ]),
            5123 if o + 8 <= data.len() => out.push([
                read_u16(&data[o..]) as f32 / 65535.0,
                read_u16(&data[o + 2..]) as f32 / 65535.0,
                read_u16(&data[o + 4..]) as f32 / 65535.0,
                read_u16(&data[o + 6..]) as f32 / 65535.0,
            ]),
            _ => {}
        }
    }
    out
}

fn read_joints_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<[u16; 4]> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        match comp {
            5121 if o + 4 <= data.len() => {
                out.push([data[o] as u16, data[o + 1] as u16, data[o + 2] as u16, data[o + 3] as u16])
            }
            5123 if o + 8 <= data.len() => out.push([
                read_u16(&data[o..]),
                read_u16(&data[o + 2..]),
                read_u16(&data[o + 4..]),
                read_u16(&data[o + 6..]),
            ]),
            _ => {}
        }
    }
    out
}

fn read_indices_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<u32> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        match comp {
            5121 if o < data.len() => out.push(data[o] as u32),
            5123 if o + 2 <= data.len() => out.push(read_u16(&data[o..]) as u32),
            5125 if o + 4 <= data.len() => out.push(read_u32(&data[o..])),
            _ => {}
        }
    }
    out
}

fn read_scalar_f32_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<f32> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    if comp != 5126 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        if o + 4 <= data.len() {
            out.push(read_f32(&data[o..]));
        }
    }
    out
}

fn read_mat4_accessor(j: &Value, bin: &[u8], idx: usize) -> Vec<Mat4> {
    let Some((data, count, stride, comp, _)) = read_accessor_bytes(j, bin, idx) else {
        return Vec::new();
    };
    if comp != 5126 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let o = i * stride;
        if o + 64 <= data.len() {
            let mut m = [0.0f32; 16];
            for k in 0..16 {
                m[k] = read_f32(&data[o + k * 4..]);
            }
            out.push(Mat4(m));
        }
    }
    out
}

fn parse_glb(bytes: &[u8]) -> Option<GlbAsset> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return None;
    }
    let mut off = 12usize;
    let mut json_bytes: Option<&[u8]> = None;
    let mut bin_bytes: &[u8] = &[];
    while off + 8 <= bytes.len() {
        let c_len = read_u32(&bytes[off..]) as usize;
        let c_type = read_u32(&bytes[off + 4..]);
        off += 8;
        if off + c_len > bytes.len() {
            break;
        }
        if c_type == 0x4E4F534A {
            json_bytes = Some(&bytes[off..off + c_len]);
        } else if c_type == 0x004E4942 {
            bin_bytes = &bytes[off..off + c_len];
        }
        off += c_len;
    }
    let j: Value = serde_json::from_slice(json_bytes?).ok()?;

    // Decode embedded PNG images
    let mut images: Vec<Option<Arc<TextureRgba>>> = Vec::new();
    if let Some(arr) = j.get("images").and_then(|v| v.as_array()) {
        for im in arr {
            let tex = im.get("bufferView").and_then(|v| v.as_u64()).and_then(|bv_i| {
                let bv = j.get("bufferViews")?.get(bv_i as usize)?;
                let bo = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let bl = bv.get("byteLength")?.as_u64()? as usize;
                TextureRgba::from_png_bytes(bin_bytes.get(bo..bo + bl)?).map(Arc::new)
            });
            images.push(tex);
        }
    }

    let mut textures: Vec<Option<Arc<TextureRgba>>> = Vec::new();
    if let Some(arr) = j.get("textures").and_then(|v| v.as_array()) {
        for t in arr {
            let src = t
                .get("source")
                .and_then(|v| v.as_u64())
                .and_then(|i| images.get(i as usize).cloned())
                .flatten();
            textures.push(src);
        }
    }

    let mut materials: Vec<GlbMaterial> = Vec::new();
    if let Some(arr) = j.get("materials").and_then(|v| v.as_array()) {
        for m in arr {
            let pbr = m.get("pbrMetallicRoughness");
            let base_color = pbr
                .and_then(|p| p.get("baseColorFactor"))
                .and_then(|a| a.as_array())
                .filter(|a| a.len() >= 3)
                .map(|a| {
                    [
                        a[0].as_f64().unwrap_or(1.0) as f32,
                        a[1].as_f64().unwrap_or(1.0) as f32,
                        a[2].as_f64().unwrap_or(1.0) as f32,
                    ]
                })
                .unwrap_or([0.85, 0.85, 0.85]);
            let texture = pbr
                .and_then(|p| p.get("baseColorTexture"))
                .and_then(|t| t.get("index"))
                .and_then(|i| i.as_u64())
                .and_then(|i| textures.get(i as usize).cloned())
                .flatten();
            materials.push(GlbMaterial {
                base_color,
                texture,
            });
        }
    }

    let mut meshes: Vec<Vec<GlbPrimitive>> = Vec::new();
    if let Some(arr) = j.get("meshes").and_then(|v| v.as_array()) {
        for m in arr {
            let mut prims = Vec::new();
            if let Some(parr) = m.get("primitives").and_then(|v| v.as_array()) {
                for p in parr {
                    let attrs = match p.get("attributes") {
                        Some(a) => a,
                        None => continue,
                    };
                    let Some(pos_idx) = attrs.get("POSITION").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let positions = read_vec3_accessor(&j, bin_bytes, pos_idx as usize);
                    let mut normals = attrs
                        .get("NORMAL")
                        .and_then(|v| v.as_u64())
                        .map(|i| read_vec3_accessor(&j, bin_bytes, i as usize))
                        .unwrap_or_default();
                    let uvs = attrs
                        .get("TEXCOORD_0")
                        .and_then(|v| v.as_u64())
                        .map(|i| read_vec2_accessor(&j, bin_bytes, i as usize))
                        .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
                    let joints = attrs
                        .get("JOINTS_0")
                        .and_then(|v| v.as_u64())
                        .map(|i| read_joints_accessor(&j, bin_bytes, i as usize))
                        .unwrap_or_default();
                    let weights = attrs
                        .get("WEIGHTS_0")
                        .and_then(|v| v.as_u64())
                        .map(|i| read_vec4_f32_accessor(&j, bin_bytes, i as usize))
                        .unwrap_or_default();
                    let indices = p
                        .get("indices")
                        .and_then(|v| v.as_u64())
                        .map(|i| read_indices_accessor(&j, bin_bytes, i as usize))
                        .unwrap_or_else(|| (0..positions.len() as u32).collect());
                    if normals.len() != positions.len() {
                        normals = vec![Vec3::new(0.0, 1.0, 0.0); positions.len()];
                        for tri in indices.chunks_exact(3) {
                            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                            if i0 < positions.len() && i1 < positions.len() && i2 < positions.len() {
                                let e1 = positions[i1].sub(positions[i0]);
                                let e2 = positions[i2].sub(positions[i0]);
                                let n = e1.cross(e2);
                                normals[i0] = normals[i0].add(n);
                                normals[i1] = normals[i1].add(n);
                                normals[i2] = normals[i2].add(n);
                            }
                        }
                        for n in &mut normals {
                            *n = n.normalize();
                        }
                    }
                    prims.push(GlbPrimitive {
                        positions,
                        normals,
                        uvs,
                        joints,
                        weights,
                        indices,
                        material_idx: p.get("material").and_then(|v| v.as_u64()).map(|u| u as usize),
                    });
                }
            }
            meshes.push(prims);
        }
    }

    let mut nodes: Vec<GlbNode> = Vec::new();
    if let Some(arr) = j.get("nodes").and_then(|v| v.as_array()) {
        for n in arr {
            let translation = n
                .get("translation")
                .and_then(|a| a.as_array())
                .filter(|a| a.len() == 3)
                .map(|a| {
                    Vec3::new(
                        a[0].as_f64().unwrap_or(0.0) as f32,
                        a[1].as_f64().unwrap_or(0.0) as f32,
                        a[2].as_f64().unwrap_or(0.0) as f32,
                    )
                })
                .unwrap_or_default();
            let rotation = n
                .get("rotation")
                .and_then(|a| a.as_array())
                .filter(|a| a.len() == 4)
                .map(|a| Quat {
                    x: a[0].as_f64().unwrap_or(0.0) as f32,
                    y: a[1].as_f64().unwrap_or(0.0) as f32,
                    z: a[2].as_f64().unwrap_or(0.0) as f32,
                    w: a[3].as_f64().unwrap_or(1.0) as f32,
                })
                .unwrap_or(Quat::IDENTITY);
            let scale = n
                .get("scale")
                .and_then(|a| a.as_array())
                .filter(|a| a.len() == 3)
                .map(|a| {
                    Vec3::new(
                        a[0].as_f64().unwrap_or(1.0) as f32,
                        a[1].as_f64().unwrap_or(1.0) as f32,
                        a[2].as_f64().unwrap_or(1.0) as f32,
                    )
                })
                .unwrap_or(Vec3::new(1.0, 1.0, 1.0));
            let matrix = n
                .get("matrix")
                .and_then(|a| a.as_array())
                .filter(|a| a.len() == 16)
                .map(|a| {
                    let mut m = [0.0f32; 16];
                    for i in 0..16 {
                        m[i] = a[i].as_f64().unwrap_or(0.0) as f32;
                    }
                    Mat4(m)
                });
            let children = n
                .get("children")
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_u64().map(|u| u as usize))
                        .collect()
                })
                .unwrap_or_default();
            nodes.push(GlbNode {
                name: n
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                children,
                mesh: n.get("mesh").and_then(|v| v.as_u64()).map(|u| u as usize),
                skin: n.get("skin").and_then(|v| v.as_u64()).map(|u| u as usize),
                translation,
                rotation,
                scale,
                matrix,
            });
        }
    }

    let mut skins: Vec<GlbSkin> = Vec::new();
    if let Some(arr) = j.get("skins").and_then(|v| v.as_array()) {
        for s in arr {
            let joints: Vec<usize> = s
                .get("joints")
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_u64().map(|u| u as usize))
                        .collect()
                })
                .unwrap_or_default();
            let inv_bind = s
                .get("inverseBindMatrices")
                .and_then(|v| v.as_u64())
                .map(|i| read_mat4_accessor(&j, bin_bytes, i as usize))
                .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
            skins.push(GlbSkin { joints, inv_bind });
        }
    }

    let mut animations: Vec<GlbAnim> = Vec::new();
    if let Some(arr) = j.get("animations").and_then(|v| v.as_array()) {
        for a in arr {
            let name = a
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let samplers = a.get("samplers").and_then(|v| v.as_array());
            let mut channels = Vec::new();
            let mut duration = 0.0f32;
            if let (Some(ch_arr), Some(samp_arr)) =
                (a.get("channels").and_then(|v| v.as_array()), samplers)
            {
                for ch in ch_arr {
                    let Some(target) = ch.get("target") else {
                        continue;
                    };
                    let Some(node) = target.get("node").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let path = match target.get("path").and_then(|v| v.as_str()) {
                        Some("translation") => 0u8,
                        Some("rotation") => 1u8,
                        Some("scale") => 2u8,
                        _ => continue,
                    };
                    let Some(s_idx) = ch.get("sampler").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let Some(samp) = samp_arr.get(s_idx as usize) else {
                        continue;
                    };
                    let Some(in_idx) = samp.get("input").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let Some(out_idx) = samp.get("output").and_then(|v| v.as_u64()) else {
                        continue;
                    };
                    let times = read_scalar_f32_accessor(&j, bin_bytes, in_idx as usize);
                    if let Some(&last) = times.last() {
                        duration = duration.max(last);
                    }
                    let interp = samp
                        .get("interpolation")
                        .and_then(|v| v.as_str())
                        .unwrap_or("LINEAR");
                    let values = if path == 1 {
                        let raw = read_vec4_f32_accessor(&j, bin_bytes, out_idx as usize);
                        let qs = if interp == "CUBICSPLINE" {
                            raw.chunks_exact(3)
                                .map(|c| Quat {
                                    x: c[1][0],
                                    y: c[1][1],
                                    z: c[1][2],
                                    w: c[1][3],
                                })
                                .collect()
                        } else {
                            raw.into_iter()
                                .map(|q| Quat {
                                    x: q[0],
                                    y: q[1],
                                    z: q[2],
                                    w: q[3],
                                })
                                .collect()
                        };
                        AnimValues::Quat(qs)
                    } else {
                        let raw = read_vec3_accessor(&j, bin_bytes, out_idx as usize);
                        let vs = if interp == "CUBICSPLINE" {
                            raw.chunks_exact(3).map(|c| c[1]).collect()
                        } else {
                            raw
                        };
                        AnimValues::Vec3(vs)
                    };
                    channels.push(AnimChannel {
                        node: node as usize,
                        path,
                        times,
                        values,
                    });
                }
            }
            animations.push(GlbAnim {
                name,
                duration,
                channels,
            });
        }
    }

    let scene_idx = j.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let root_nodes: Vec<usize> = j
        .get("scenes")
        .and_then(|v| v.get(scene_idx))
        .and_then(|s| s.get("nodes"))
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_u64().map(|u| u as usize))
                .collect()
        })
        .unwrap_or_default();

    Some(GlbAsset {
        root_nodes,
        nodes,
        meshes,
        skins,
        materials,
        animations,
    })
}

fn sample_keyframe(times: &[f32], t: f32) -> (usize, usize, f32) {
    if times.len() <= 1 || t <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let idx = times.partition_point(|&kt| kt <= t).saturating_sub(1);
    let next = (idx + 1).min(last);
    let span = (times[next] - times[idx]).max(1e-6);
    (idx, next, ((t - times[idx]) / span).clamp(0.0, 1.0))
}

struct EvaluatedGlb {
    meshes: Vec<DrawMesh>,
    min: Vec3,
    max: Vec3,
    head_pos: Option<Vec3>,
}

impl GlbAsset {
    fn evaluate(
        &self,
        t: f32,
        use_toon: bool,
        coat_override: Option<Arc<TextureRgba>>,
        skip_head_mesh: bool,
    ) -> EvaluatedGlb {
        let n = self.nodes.len();
        let mut trans: Vec<Vec3> = self.nodes.iter().map(|nd| nd.translation).collect();
        let mut rots: Vec<Quat> = self.nodes.iter().map(|nd| nd.rotation).collect();
        let mut scales: Vec<Vec3> = self.nodes.iter().map(|nd| nd.scale).collect();

        // Find Idle animation (or first clip)
        let anim = self
            .animations
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("idle"))
            .or_else(|| self.animations.first());
        if let Some(a) = anim {
            let at = if a.duration > 1e-4 {
                t.rem_euclid(a.duration)
            } else {
                0.0
            };
            for ch in &a.channels {
                if ch.node >= n || ch.times.is_empty() {
                    continue;
                }
                let (i0, i1, frac) = sample_keyframe(&ch.times, at);
                match (&ch.values, ch.path) {
                    (AnimValues::Vec3(vs), 0) if i1 < vs.len() => {
                        trans[ch.node] = vs[i0].lerp(vs[i1], frac);
                    }
                    (AnimValues::Quat(qs), 1) if i1 < qs.len() => {
                        rots[ch.node] = qs[i0].nlerp(qs[i1], frac);
                    }
                    (AnimValues::Vec3(vs), 2) if i1 < vs.len() => {
                        scales[ch.node] = vs[i0].lerp(vs[i1], frac);
                    }
                    _ => {}
                }
            }
        }

        // Compute world matrices top-down
        let mut world = vec![Mat4::IDENTITY; n];
        fn visit(
            asset: &GlbAsset,
            idx: usize,
            parent: Mat4,
            trans: &[Vec3],
            rots: &[Quat],
            scales: &[Vec3],
            world: &mut [Mat4],
        ) {
            let nd = &asset.nodes[idx];
            let local = nd
                .matrix
                .unwrap_or_else(|| Mat4::from_trs(trans[idx], rots[idx], scales[idx]));
            let w = parent.mul(local);
            world[idx] = w;
            for &c in &nd.children {
                visit(asset, c, w, trans, rots, scales, world);
            }
        }
        for &r in &self.root_nodes {
            visit(self, r, Mat4::IDENTITY, &trans, &rots, &scales, &mut world);
        }

        // Frosty's Idle clip places `StaffWalk_0453` right against his carrot nose/face;
        // shift the cane slightly forward & down so his hands grip it cleanly below his jaw.
        for (i, nd) in self.nodes.iter().enumerate() {
            if nd.name.starts_with("StaffWalk") {
                world[i].0[13] -= 0.16;
                world[i].0[14] += 0.16;
            }
        }

        // Track head bone position (for swapping pumpkin/seasonal head on rigged characters)
        let mut head_pos: Option<Vec3> = None;
        for (i, nd) in self.nodes.iter().enumerate() {
            if nd.mesh.is_none() && nd.name.eq_ignore_ascii_case("head") {
                head_pos = Some(world[i].transform_point(Vec3::default()));
                break;
            }
        }

        let mut out_meshes = Vec::new();
        let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);

        for (node_idx, nd) in self.nodes.iter().enumerate() {
            let Some(m_idx) = nd.mesh else { continue };
            if skip_head_mesh && nd.name.to_ascii_lowercase().contains("head") {
                continue;
            }
            let Some(prims) = self.meshes.get(m_idx) else {
                continue;
            };
            let skin_mats: Option<Vec<Mat4>> = nd.skin.and_then(|s_idx| self.skins.get(s_idx)).map(|sk| {
                sk.joints
                    .iter()
                    .enumerate()
                    .map(|(j_i, &joint_node)| {
                        let jw = world.get(joint_node).copied().unwrap_or(Mat4::IDENTITY);
                        let ib = sk.inv_bind.get(j_i).copied().unwrap_or(Mat4::IDENTITY);
                        jw.mul(ib)
                    })
                    .collect()
            });
            let node_w = world[node_idx];

            for prim in prims {
                let mut verts = Vec::with_capacity(prim.positions.len());
                let skinned = skin_mats.is_some()
                    && prim.joints.len() == prim.positions.len()
                    && prim.weights.len() == prim.positions.len();

                for vi in 0..prim.positions.len() {
                    let p0 = prim.positions[vi];
                    let n0 = prim.normals[vi];
                    let (pos, norm) = if skinned {
                        let sm = skin_mats.as_ref().unwrap();
                        let js = prim.joints[vi];
                        let ws = prim.weights[vi];
                        let mut p_acc = Vec3::default();
                        let mut n_acc = Vec3::default();
                        let mut w_sum = 0.0f32;
                        for k in 0..4 {
                            let w = ws[k];
                            if w > 1e-5 {
                                let m = sm.get(js[k] as usize).copied().unwrap_or(Mat4::IDENTITY);
                                p_acc = p_acc.add(m.transform_point(p0).scale(w));
                                n_acc = n_acc.add(m.transform_dir(n0).scale(w));
                                w_sum += w;
                            }
                        }
                        if w_sum > 1e-4 {
                            (p_acc.scale(1.0 / w_sum), n_acc.normalize())
                        } else {
                            (
                                node_w.transform_point(p0),
                                node_w.transform_dir(n0).normalize(),
                            )
                        }
                    } else {
                        (
                            node_w.transform_point(p0),
                            node_w.transform_dir(n0).normalize(),
                        )
                    };
                    mn.x = mn.x.min(pos.x);
                    mn.y = mn.y.min(pos.y);
                    mn.z = mn.z.min(pos.z);
                    mx.x = mx.x.max(pos.x);
                    mx.y = mx.y.max(pos.y);
                    mx.z = mx.z.max(pos.z);
                    verts.push(Vertex {
                        pos,
                        norm,
                        uv: prim.uvs.get(vi).copied().unwrap_or([0.0, 0.0]),
                    });
                }

                let mat = if let Some(ref coat) = coat_override {
                    if use_toon {
                        Material::ToonTexture(coat.clone())
                    } else {
                        Material::StandardTexture(coat.clone())
                    }
                } else if let Some(gm) = prim.material_idx.and_then(|i| self.materials.get(i)) {
                    if let Some(ref tex) = gm.texture {
                        if use_toon {
                            Material::ToonTexture(tex.clone())
                        } else {
                            Material::StandardTexture(tex.clone())
                        }
                    } else if use_toon {
                        Material::ToonColor(gm.base_color)
                    } else {
                        Material::StandardColor(gm.base_color)
                    }
                } else if use_toon {
                    Material::ToonColor([0.8, 0.8, 0.8])
                } else {
                    Material::StandardColor([0.8, 0.8, 0.8])
                };

                out_meshes.push(DrawMesh {
                    verts,
                    indices: prim.indices.clone(),
                    mat,
                    double_sided: false,
                });
            }
        }

        EvaluatedGlb {
            meshes: out_meshes,
            min: mn,
            max: mx,
            head_pos,
        }
    }
}

// ── Cached Embedded GLBs & Coat Textures ─────────────────────────────────────

fn cached_glb(key: &str) -> Option<Arc<GlbAsset>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<GlbAsset>>>>> = OnceLock::new();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = map.lock() {
        if let Some(existing) = g.get(key) {
            return existing.clone();
        }
    }
    let bytes: Option<&'static [u8]> = match key {
        "pumpkin-head" => Some(GLB_PUMPKIN_HEAD),
        "model-robot" | "robot" => Some(GLB_MODEL_ROBOT),
        "model-cowboy" | "cowboy" => Some(GLB_MODEL_COWBOY),
        "model-goblin" | "goblin" => Some(GLB_MODEL_GOBLIN),
        "model-knight" | "knight" => Some(GLB_MODEL_KNIGHT),
        "model-ninja" | "ninja" => Some(GLB_MODEL_NINJA),
        "model-pirate" | "pirate" => Some(GLB_MODEL_PIRATE),
        _ => None,
    };
    let parsed = bytes.and_then(parse_glb).map(Arc::new);
    if let Ok(mut g) = map.lock() {
        g.insert(key.to_string(), parsed.clone());
    }
    parsed
}

// ── Procedural 3D Primitives (Matching Three.js Geometries) ──────────────────

fn gen_sphere(
    radius: f32,
    w_segs: u32,
    h_segs: u32,
    theta_start: f32,
    theta_len: f32,
) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    for iy in 0..=h_segs {
        let v = iy as f32 / h_segs as f32;
        let theta = theta_start + v * theta_len;
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for ix in 0..=w_segs {
            let u = ix as f32 / w_segs as f32;
            let phi = u * 2.0 * PI;
            let nx = -phi.cos() * sin_t;
            let ny = cos_t;
            let nz = phi.sin() * sin_t;
            verts.push(Vertex {
                pos: Vec3::new(nx * radius, ny * radius, nz * radius),
                norm: Vec3::new(nx, ny, nz),
                uv: [u, v],
            });
        }
    }
    let row = w_segs + 1;
    for iy in 0..h_segs {
        for ix in 0..w_segs {
            let a = iy * row + ix + 1;
            let b = iy * row + ix;
            let c = (iy + 1) * row + ix;
            let d = (iy + 1) * row + ix + 1;
            if iy != 0 || theta_start > 0.0 {
                idx.extend_from_slice(&[a, b, d]);
            }
            if iy != h_segs - 1 || theta_start + theta_len < PI {
                idx.extend_from_slice(&[b, c, d]);
            }
        }
    }
    (verts, idx)
}

fn gen_capsule(radius: f32, length: f32, cap_segs: u32, rad_segs: u32) -> (Vec<Vertex>, Vec<u32>) {
    let half = length * 0.5;
    let total_rings = cap_segs * 2 + 1;
    let mut ring_pts: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(total_rings as usize + 1);
    // Top cap
    for i in 0..=cap_segs {
        let a = (i as f32 / cap_segs as f32) * (PI * 0.5);
        ring_pts.push((radius * a.sin(), half + radius * a.cos(), a.sin(), a.cos()));
    }
    // Bottom cap
    for i in 0..=cap_segs {
        let a = (PI * 0.5) + (i as f32 / cap_segs as f32) * (PI * 0.5);
        ring_pts.push((radius * a.sin(), -half + radius * a.cos(), a.sin(), a.cos()));
    }
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let rings = ring_pts.len() as u32;
    for &(rr, y, nr, ny) in &ring_pts {
        for ix in 0..=rad_segs {
            let phi = (ix as f32 / rad_segs as f32) * 2.0 * PI;
            let cx = phi.cos();
            let sz = phi.sin();
            verts.push(Vertex {
                pos: Vec3::new(rr * cx, y, rr * sz),
                norm: Vec3::new(nr * cx, ny, nr * sz).normalize(),
                uv: [ix as f32 / rad_segs as f32, 0.5],
            });
        }
    }
    let row = rad_segs + 1;
    for iy in 0..rings - 1 {
        for ix in 0..rad_segs {
            let a = iy * row + ix;
            let b = iy * row + ix + 1;
            let c = (iy + 1) * row + ix;
            let d = (iy + 1) * row + ix + 1;
            idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    (verts, idx)
}

fn gen_cylinder(
    r_top: f32,
    r_bot: f32,
    height: f32,
    segs: u32,
    open_ended: bool,
    theta_start: f32,
    theta_len: f32,
) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let half = height * 0.5;
    let slope = (r_bot - r_top) / height.max(1e-4);
    for ix in 0..=segs {
        let u = ix as f32 / segs as f32;
        let a = theta_start + u * theta_len;
        let sx = a.sin();
        let cz = a.cos();
        let n = Vec3::new(sx, slope, cz).normalize();
        verts.push(Vertex {
            pos: Vec3::new(r_top * sx, half, r_top * cz),
            norm: n,
            uv: [u, 0.0],
        });
        verts.push(Vertex {
            pos: Vec3::new(r_bot * sx, -half, r_bot * cz),
            norm: n,
            uv: [u, 1.0],
        });
    }
    for ix in 0..segs {
        let a = ix * 2;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        idx.extend_from_slice(&[a, b, c, b, d, c]);
    }
    if !open_ended {
        if r_top > 1e-4 {
            let center = verts.len() as u32;
            verts.push(Vertex {
                pos: Vec3::new(0.0, half, 0.0),
                norm: Vec3::new(0.0, 1.0, 0.0),
                uv: [0.5, 0.5],
            });
            let ring_start = verts.len() as u32;
            for ix in 0..=segs {
                let a = theta_start + (ix as f32 / segs as f32) * theta_len;
                verts.push(Vertex {
                    pos: Vec3::new(r_top * a.sin(), half, r_top * a.cos()),
                    norm: Vec3::new(0.0, 1.0, 0.0),
                    uv: [0.5, 0.5],
                });
            }
            for ix in 0..segs {
                idx.extend_from_slice(&[center, ring_start + ix, ring_start + ix + 1]);
            }
        }
        if r_bot > 1e-4 {
            let center = verts.len() as u32;
            verts.push(Vertex {
                pos: Vec3::new(0.0, -half, 0.0),
                norm: Vec3::new(0.0, -1.0, 0.0),
                uv: [0.5, 0.5],
            });
            let ring_start = verts.len() as u32;
            for ix in 0..=segs {
                let a = theta_start + (ix as f32 / segs as f32) * theta_len;
                verts.push(Vertex {
                    pos: Vec3::new(r_bot * a.sin(), -half, r_bot * a.cos()),
                    norm: Vec3::new(0.0, -1.0, 0.0),
                    uv: [0.5, 0.5],
                });
            }
            for ix in 0..segs {
                idx.extend_from_slice(&[center, ring_start + ix + 1, ring_start + ix]);
            }
        }
    }
    (verts, idx)
}

fn gen_torus(major: f32, tube: f32, rad_segs: u32, tub_segs: u32, arc: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    for j in 0..=rad_segs {
        let v = (j as f32 / rad_segs as f32) * 2.0 * PI;
        let cv = v.cos();
        let sv = v.sin();
        for i in 0..=tub_segs {
            let u = (i as f32 / tub_segs as f32) * arc;
            let cu = u.cos();
            let su = u.sin();
            let x = (major + tube * cv) * cu;
            let y = (major + tube * cv) * su;
            let z = tube * sv;
            let cx = major * cu;
            let cy = major * su;
            let n = Vec3::new(x - cx, y - cy, z).normalize();
            verts.push(Vertex {
                pos: Vec3::new(x, y, z),
                norm: n,
                uv: [0.5, 0.5],
            });
        }
    }
    let row = tub_segs + 1;
    for j in 0..rad_segs {
        for i in 0..tub_segs {
            let a = (j + 1) * row + i;
            let b = j * row + i;
            let c = j * row + i + 1;
            let d = (j + 1) * row + i + 1;
            idx.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
    (verts, idx)
}

fn gen_box(w: f32, h: f32, d: f32) -> (Vec<Vertex>, Vec<u32>) {
    let (hx, hy, hz) = (w * 0.5, h * 0.5, d * 0.5);
    let faces: [([Vec3; 4], Vec3); 6] = [
        (
            [
                Vec3::new(-hx, -hy, hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(-hx, hy, hz),
            ],
            Vec3::new(0.0, 0.0, 1.0),
        ),
        (
            [
                Vec3::new(hx, -hy, -hz),
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(hx, hy, -hz),
            ],
            Vec3::new(0.0, 0.0, -1.0),
        ),
        (
            [
                Vec3::new(-hx, hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::new(0.0, 1.0, 0.0),
        ),
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(-hx, -hy, hz),
            ],
            Vec3::new(0.0, -1.0, 0.0),
        ),
        (
            [
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(hx, hy, hz),
            ],
            Vec3::new(1.0, 0.0, 0.0),
        ),
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(-hx, hy, hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
        ),
    ];
    let mut verts = Vec::with_capacity(24);
    let mut idx = Vec::with_capacity(36);
    for (pts, n) in faces {
        let base = verts.len() as u32;
        for p in pts {
            verts.push(Vertex {
                pos: p,
                norm: n,
                uv: [0.5, 0.5],
            });
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, idx)
}

fn gen_circle(radius: f32, segs: u32, theta_start: f32, theta_len: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(segs as usize + 2);
    let mut idx = Vec::with_capacity(segs as usize * 3);
    verts.push(Vertex {
        pos: Vec3::new(0.0, 0.0, 0.0),
        norm: Vec3::new(0.0, 0.0, 1.0),
        uv: [0.5, 0.5],
    });
    for i in 0..=segs {
        let a = theta_start + (i as f32 / segs as f32) * theta_len;
        verts.push(Vertex {
            pos: Vec3::new(a.cos() * radius, a.sin() * radius, 0.0),
            norm: Vec3::new(0.0, 0.0, 1.0),
            uv: [0.5, 0.5],
        });
    }
    for i in 1..=segs {
        idx.extend_from_slice(&[0, i, i + 1]);
    }
    (verts, idx)
}

// ── Roster Palette (Exact `open/games/canvases/src/party/roster.json`) ───────

pub fn roster_linear_palette(color_id: &str, seed: &str) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let id = if !color_id.is_empty() {
        color_id
    } else if seed.eq_ignore_ascii_case("dazed") {
        "vex"
    } else {
        const IDS: &[&str] = &[
            "sunny", "clover", "blip", "rosie", "bruno", "vex", "frost", "bolt",
        ];
        let mut h = 0usize;
        for b in seed.bytes() {
            h = h.wrapping_mul(31).wrapping_add(b as usize);
        }
        IDS[h % IDS.len()]
    };
    let (body, accent, belly) = match id {
        "clover" => ("#62c370", "#2d7f45", "#dff5d8"),
        "blip" | "sky" => ("#4d96ff", "#1d4ea3", "#d6e6ff"),
        "rosie" | "coral" | "berry" => ("#ff6f9f", "#c2185b", "#ffe0ea"),
        "bruno" => ("#b07a4f", "#6b4226", "#f1dcc3"),
        "vex" | "lilac" => ("#9b5de5", "#4f1d8a", "#eadcff"),
        "frost" | "mint" => ("#e9f3fa", "#3f9bd8", "#ffffff"),
        "bolt" => ("#ff5e5b", "#2b2d42", "#ffe1d6"),
        "onyx" | "obsidian" => ("#2b2b35", "#9aa3b5", "#4b4b58"),
        _ => ("#ffd23f", "#ff7b29", "#fff3c4"), // sunny
    };
    (
        hex_to_linear(body, [0.9, 0.7, 0.1]),
        hex_to_linear(accent, [0.8, 0.3, 0.05]),
        hex_to_linear(belly, [0.95, 0.9, 0.7]),
    )
}

// ── Tawkathon Character + Pet + Stand 3D Scene Assembly ──────────────────────

fn add_pumpkin_head(scene: &mut Scene3D, parent: Mat4, width: f32) {
    let Some(asset) = cached_glb("pumpkin-head") else {
        return;
    };
    let eval = asset.evaluate(0.0, false, None, false);
    // Exact `pumpkinFit` from `open/games/canvases/src/party/costumes/pumpkin-fit.ts`
    let cx = (eval.min.x + eval.max.x) * 0.5;
    let cz = (eval.min.z + eval.max.z) * 0.5;
    let span = (eval.max.x - eval.min.x).max(eval.max.z - eval.min.z).max(0.001);
    let mut crown = eval.min.y;
    for m in &eval.meshes {
        for v in &m.verts {
            if (v.pos.x - cx).hypot(v.pos.z - cz) >= span * 0.1 {
                crown = crown.max(v.pos.y);
            }
        }
    }
    let scale = width / span;
    let cy = (eval.min.y + crown) * 0.5;
    let fit = Mat4::from_trs(
        Vec3::new(-cx * scale, -cy * scale, -cz * scale),
        Quat::IDENTITY,
        Vec3::new(scale, scale, scale),
    );
    let xf = parent.mul(fit);
    for m in eval.meshes {
        scene.push_transformed(&m.verts, &m.indices, xf, m.mat, false);
    }
}

fn add_seasonal_built_head(scene: &mut Scene3D, head_xf: Mat4, head_low: &str) {
    let white = Material::ToonColor(hex_to_linear("#f8fafc", [0.95, 0.95, 0.98]));
    let dark = Material::ToonColor(hex_to_linear("#18181b", [0.02, 0.02, 0.03]));
    let orange = Material::ToonColor(hex_to_linear("#f97316", [0.9, 0.2, 0.02]));
    let (sp_v, sp_i) = gen_sphere(0.40, 20, 14, 0.0, PI);
    let (eye_v, eye_i) = gen_sphere(0.055, 10, 8, 0.0, PI);
    if head_low.contains("snowman") {
        scene.push_transformed(&sp_v, &sp_i, head_xf, white, false);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &eye_v,
                &eye_i,
                head_xf.mul(Mat4::translate(Vec3::new(side * 0.14, 0.08, 0.36))),
                dark.clone(),
                false,
            );
        }
        let (nose_v, nose_i) = gen_cylinder(0.0, 0.06, 0.24, 12, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &nose_v,
            &nose_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.0, 0.44),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            orange,
            false,
        );
    } else if head_low.contains("gingerbread") {
        let cookie = Material::ToonColor(hex_to_linear("#b8733c", [0.48, 0.17, 0.04]));
        scene.push_transformed(&sp_v, &sp_i, head_xf, cookie, false);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &eye_v,
                &eye_i,
                head_xf.mul(Mat4::translate(Vec3::new(side * 0.14, 0.06, 0.36))),
                white.clone(),
                false,
            );
        }
        let (sm_v, sm_i) = gen_torus(0.09, 0.022, 6, 14, PI);
        scene.push_transformed(
            &sm_v,
            &sm_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.08, 0.38),
                Quat::from_euler_xyz(0.0, 0.0, PI),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            white,
            false,
        );
    } else if head_low.contains("penguin") {
        let navy = Material::ToonColor(hex_to_linear("#1e293b", [0.02, 0.03, 0.05]));
        scene.push_transformed(&sp_v, &sp_i, head_xf, navy, false);
        let (mask_v, mask_i) = gen_sphere(0.32, 16, 12, 0.0, PI);
        scene.push_transformed(
            &mask_v,
            &mask_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.04, 0.14),
                Quat::IDENTITY,
                Vec3::new(0.95, 0.9, 0.85),
            )),
            white,
            false,
        );
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &eye_v,
                &eye_i,
                head_xf.mul(Mat4::translate(Vec3::new(side * 0.13, 0.06, 0.37))),
                dark.clone(),
                false,
            );
        }
        let (beak_v, beak_i) = gen_cylinder(0.0, 0.08, 0.16, 10, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &beak_v,
            &beak_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.04, 0.43),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.1, 1.0, 0.7),
            )),
            orange,
            false,
        );
    } else if head_low.contains("turkey") {
        let brown = Material::ToonColor(hex_to_linear("#7c4a26", [0.2, 0.07, 0.02]));
        let red = Material::ToonColor(hex_to_linear("#dc2626", [0.7, 0.02, 0.02]));
        scene.push_transformed(&sp_v, &sp_i, head_xf, brown, false);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &eye_v,
                &eye_i,
                head_xf.mul(Mat4::translate(Vec3::new(side * 0.13, 0.06, 0.37))),
                dark.clone(),
                false,
            );
        }
        let (beak_v, beak_i) = gen_cylinder(0.0, 0.065, 0.16, 10, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &beak_v,
            &beak_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.02, 0.43),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            orange,
            false,
        );
        scene.push_transformed(
            &eye_v,
            &eye_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.03, -0.10, 0.41),
                Quat::IDENTITY,
                Vec3::new(0.6, 1.4, 0.6),
            )),
            red,
            false,
        );
    }
}

fn add_headwear_and_extras(
    scene: &mut Scene3D,
    head_xf: Mat4,
    character: &CharacterLookSpec,
    body_col: [f32; 3],
    accent_col: [f32; 3],
    t: f32,
) {
    let hat_low = character.hat.to_ascii_lowercase();
    let has_extra = |needle: &str| {
        character
            .extras
            .iter()
            .any(|e| e.to_ascii_lowercase().contains(needle))
    };
    let hat_col = hex_to_linear(&character.hat_tint, accent_col);
    let extra_col = hex_to_linear(&character.extra_tint, accent_col);
    let white = Material::ToonColor([0.96, 0.96, 0.98]);
    let dark = Material::ToonColor(hex_to_linear("#18181b", [0.02, 0.02, 0.025]));

    // Glasses (`extra-glasses`)
    if has_extra("glass") || has_extra("shade") {
        let frame = Material::ToonColor(hex_to_linear("#26262e", [0.03, 0.03, 0.04]));
        let (lens_v, lens_i) = gen_torus(0.105, 0.018, 6, 18, 2.0 * PI);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &lens_v,
                &lens_i,
                head_xf.mul(Mat4::translate(Vec3::new(side * 0.14, 0.05, 0.414))),
                frame.clone(),
                false,
            );
        }
        let (br_v, br_i) = gen_box(0.09, 0.025, 0.025);
        scene.push_transformed(
            &br_v,
            &br_i,
            head_xf.mul(Mat4::translate(Vec3::new(0.0, 0.05, 0.42))),
            frame,
            false,
        );
    }

    // Cigar (`extra-cigar`)
    if has_extra("cigar") {
        let (c_v, c_i) = gen_cylinder(0.026, 0.026, 0.27, 10, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &c_v,
            &c_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.045, -0.12, 0.51),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            Material::ToonColor(hex_to_linear("#6f4029", [0.16, 0.05, 0.02])),
            false,
        );
        let (tip_v, tip_i) = gen_sphere(0.027, 8, 6, 0.0, PI);
        scene.push_transformed(
            &tip_v,
            &tip_i,
            head_xf.mul(Mat4::translate(Vec3::new(0.045, -0.12, 0.65))),
            Material::Unlit(hex_to_linear("#f97316", [1.0, 0.25, 0.02]), 1.0),
            false,
        );
    }

    // Headphones (`extra-headphones`)
    if has_extra("headphone") {
        let (band_v, band_i) = gen_torus(0.43, 0.03, 6, 22, PI);
        scene.push_transformed(
            &band_v,
            &band_i,
            head_xf.mul(Mat4::translate(Vec3::new(0.0, 0.04, 0.0))),
            dark.clone(),
            false,
        );
        let (cup_v, cup_i) = gen_cylinder(0.12, 0.12, 0.08, 14, false, 0.0, 2.0 * PI);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &cup_v,
                &cup_i,
                head_xf.mul(Mat4::from_trs(
                    Vec3::new(side * 0.43, 0.02, 0.0),
                    Quat::from_euler_xyz(0.0, 0.0, PI * 0.5),
                    Vec3::new(1.0, 1.0, 1.0),
                )),
                Material::ToonColor(extra_col),
                false,
            );
        }
    }

    // Halo (`extra-halo`)
    if has_extra("halo") {
        let bob = (t * 3.0).sin() * 0.025;
        let (h_v, h_i) = gen_torus(0.26, 0.035, 6, 24, 2.0 * PI);
        scene.push_transformed(
            &h_v,
            &h_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.72 + bob, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            Material::Unlit(hex_to_linear("#fde68a", [1.0, 0.85, 0.35]), 1.0),
            false,
        );
    }

    // Antlers (`extra-antlers`)
    if has_extra("antler") {
        let horn = Material::ToonColor(hex_to_linear("#8b5a2b", [0.25, 0.1, 0.025]));
        let (s_v, s_i) = gen_cylinder(0.025, 0.036, 0.36, 8, false, 0.0, 2.0 * PI);
        let (p_v, p_i) = gen_cylinder(0.016, 0.024, 0.16, 8, false, 0.0, 2.0 * PI);
        for side in [-1.0f32, 1.0] {
            let root = head_xf.mul(Mat4::from_trs(
                Vec3::new(side * 0.21, 0.44, -0.03),
                Quat::from_euler_xyz(0.0, 0.0, side * -0.35),
                Vec3::new(1.0, 1.0, 1.0),
            ));
            scene.push_transformed(&s_v, &s_i, root, horn.clone(), false);
            scene.push_transformed(
                &p_v,
                &p_i,
                root.mul(Mat4::from_trs(
                    Vec3::new(side * 0.06, 0.06, 0.0),
                    Quat::from_euler_xyz(0.0, 0.0, side * -0.9),
                    Vec3::new(1.0, 1.0, 1.0),
                )),
                horn.clone(),
                false,
            );
        }
    }

    // Holiday hats or standard hats (`characters.ts:647-765`)
    let hat_tilt = Mat4::from_trs(
        Vec3::new(0.0, 0.075, 0.0),
        Quat::from_euler_xyz(-0.3, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 1.0),
    );
    if has_extra("santa") {
        let red = Material::ToonColor(hex_to_linear("#dc2626", [0.7, 0.02, 0.02]));
        let (br_v, br_i) = gen_torus(0.38, 0.065, 8, 22, 2.0 * PI);
        let (cn_v, cn_i) = gen_cylinder(0.0, 0.36, 0.65, 16, false, 0.0, 2.0 * PI);
        let (pm_v, pm_i) = gen_sphere(0.085, 10, 8, 0.0, PI);
        let hf = head_xf.mul(hat_tilt);
        scene.push_transformed(
            &br_v,
            &br_i,
            hf.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.14, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            white.clone(),
            false,
        );
        scene.push_transformed(
            &cn_v,
            &cn_i,
            hf.mul(Mat4::from_trs(
                Vec3::new(0.08, 0.44, -0.05),
                Quat::from_euler_xyz(0.0, 0.0, -0.32),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            red,
            false,
        );
        scene.push_transformed(
            &pm_v,
            &pm_i,
            hf.mul(Mat4::translate(Vec3::new(0.22, 0.72, -0.05))),
            white,
            false,
        );
    } else if has_extra("elf") {
        let green = Material::ToonColor(hex_to_linear("#16a34a", [0.02, 0.38, 0.07]));
        let red = Material::ToonColor(hex_to_linear("#dc2626", [0.7, 0.02, 0.02]));
        let (br_v, br_i) = gen_torus(0.37, 0.055, 8, 20, 2.0 * PI);
        let (cn_v, cn_i) = gen_cylinder(0.0, 0.34, 0.72, 16, false, 0.0, 2.0 * PI);
        let hf = head_xf.mul(hat_tilt);
        scene.push_transformed(
            &br_v,
            &br_i,
            hf.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.14, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            red,
            false,
        );
        scene.push_transformed(
            &cn_v,
            &cn_i,
            hf.mul(Mat4::from_trs(
                Vec3::new(0.04, 0.48, 0.0),
                Quat::from_euler_xyz(0.0, 0.0, -0.18),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            green,
            false,
        );
    } else if hat_low.contains("cap") {
        let mat = Material::ToonColor(hat_col);
        let cap = head_xf.mul(hat_tilt);
        let (cr_v, cr_i) = gen_sphere(0.41, 20, 10, 0.0, PI * 0.5);
        scene.push_transformed(&cr_v, &cr_i, cap.mul(Mat4::translate(Vec3::new(0.0, 0.07, 0.0))), mat.clone(), false);
        let (br_v, br_i) = gen_cylinder(0.26, 0.26, 0.04, 16, false, -PI * 0.5, PI);
        scene.push_transformed(&br_v, &br_i, cap.mul(Mat4::translate(Vec3::new(0.0, 0.10, 0.24))), mat, false);
        let (bt_v, bt_i) = gen_sphere(0.05, 8, 6, 0.0, PI);
        scene.push_transformed(&bt_v, &bt_i, cap.mul(Mat4::translate(Vec3::new(0.0, 0.48, 0.0))), white, false);
    } else if hat_low.contains("beanie") {
        let mat = Material::ToonColor(hat_col);
        let bn = head_xf.mul(hat_tilt);
        let (cr_v, cr_i) = gen_sphere(0.42, 20, 10, 0.0, PI / 2.1);
        scene.push_transformed(&cr_v, &cr_i, bn.mul(Mat4::translate(Vec3::new(0.0, 0.05, 0.0))), mat, false);
        let (bd_v, bd_i) = gen_torus(0.39, 0.06, 8, 22, 2.0 * PI);
        scene.push_transformed(
            &bd_v,
            &bd_i,
            bn.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.12, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            white.clone(),
            false,
        );
        let (pm_v, pm_i) = gen_sphere(0.10, 10, 8, 0.0, PI);
        scene.push_transformed(&pm_v, &pm_i, bn.mul(Mat4::translate(Vec3::new(0.0, 0.50, 0.0))), white, false);
    } else if hat_low.contains("crown") {
        let gold = Material::Unlit(hex_to_linear("#f5c542", [0.92, 0.56, 0.06]), 1.0);
        let cr = head_xf.mul(Mat4::from_trs(
            Vec3::new(0.0, 0.30, 0.0),
            Quat::from_euler_xyz(-0.15, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 1.0),
        ));
        let (rg_v, rg_i) = gen_cylinder(0.27, 0.27, 0.12, 18, true, 0.0, 2.0 * PI);
        scene.push_transformed(&rg_v, &rg_i, cr.mul(Mat4::translate(Vec3::new(0.0, 0.08, 0.0))), gold.clone(), true);
        let (pt_v, pt_i) = gen_cylinder(0.0, 0.06, 0.16, 8, false, 0.0, 2.0 * PI);
        let (gm_v, gm_i) = gen_sphere(0.035, 8, 6, 0.0, PI);
        for i in 0..5 {
            let a = (i as f32 / 5.0) * 2.0 * PI;
            scene.push_transformed(&pt_v, &pt_i, cr.mul(Mat4::translate(Vec3::new(a.sin() * 0.25, 0.21, a.cos() * 0.25))), gold.clone(), false);
            scene.push_transformed(&gm_v, &gm_i, cr.mul(Mat4::translate(Vec3::new(a.sin() * 0.275, 0.08, a.cos() * 0.275))), Material::ToonColor(accent_col), false);
        }
    } else if hat_low.contains("tophat") || hat_low.contains("top_hat") || hat_low.contains("top hat") {
        let felt = if !character.hat_tint.is_empty() {
            Material::ToonColor(hat_col)
        } else {
            dark.clone()
        };
        let th = head_xf.mul(Mat4::from_trs(
            Vec3::new(0.0, 0.30, 0.0),
            Quat::from_euler_xyz(-0.15, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 1.0),
        ));
        let (br_v, br_i) = gen_cylinder(0.40, 0.40, 0.04, 20, false, 0.0, 2.0 * PI);
        let (cr_v, cr_i) = gen_cylinder(0.25, 0.27, 0.42, 18, false, 0.0, 2.0 * PI);
        let (bd_v, bd_i) = gen_cylinder(0.275, 0.275, 0.07, 18, false, 0.0, 2.0 * PI);
        scene.push_transformed(&br_v, &br_i, th.mul(Mat4::translate(Vec3::new(0.0, 0.06, 0.0))), felt.clone(), false);
        scene.push_transformed(&cr_v, &cr_i, th.mul(Mat4::translate(Vec3::new(0.0, 0.29, 0.0))), felt, false);
        scene.push_transformed(&bd_v, &bd_i, th.mul(Mat4::translate(Vec3::new(0.0, 0.12, 0.0))), Material::ToonColor(accent_col), false);
    } else if hat_low.contains("wizard") {
        let wiz_col = if !character.hat_tint.is_empty() {
            hat_col
        } else {
            hex_to_linear("#6b21a8", [0.16, 0.015, 0.39])
        };
        let mat = Material::ToonColor(wiz_col);
        let wz = head_xf.mul(hat_tilt);
        let (br_v, br_i) = gen_cylinder(0.50, 0.50, 0.03, 20, false, 0.0, 2.0 * PI);
        let (cn_v, cn_i) = gen_cylinder(0.0, 0.34, 0.70, 18, false, 0.0, 2.0 * PI);
        scene.push_transformed(&br_v, &br_i, wz.mul(Mat4::translate(Vec3::new(0.0, 0.12, 0.0))), mat.clone(), false);
        scene.push_transformed(
            &cn_v,
            &cn_i,
            wz.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.48, 0.0),
                Quat::from_euler_xyz(0.0, 0.0, 0.12),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            mat,
            false,
        );
        let (st_v, st_i) = gen_sphere(0.055, 8, 6, 0.0, PI);
        scene.push_transformed(
            &st_v,
            &st_i,
            wz.mul(Mat4::translate(Vec3::new(0.06, 0.45, 0.25))),
            Material::Unlit(hex_to_linear("#fde047", [1.0, 0.76, 0.06]), 1.0),
            false,
        );
    } else if hat_low.contains("visor") {
        let (vs_v, vs_i) = gen_cylinder(0.42, 0.42, 0.16, 18, false, -PI * 0.42, PI * 0.84);
        scene.push_transformed(&vs_v, &vs_i, head_xf.mul(Mat4::translate(Vec3::new(0.0, 0.06, 0.0))), Material::ToonColor(hat_col), false);
        let (lt_v, lt_i) = gen_box(0.34, 0.025, 0.02);
        scene.push_transformed(
            &lt_v,
            &lt_i,
            head_xf.mul(Mat4::translate(Vec3::new(0.0, 0.06, 0.425))),
            Material::Unlit(hex_to_linear("#7df9ff", [0.22, 0.95, 1.0]), 1.0),
            false,
        );
    } else if hat_low.contains("horns") {
        let (hn_v, hn_i) = gen_cylinder(0.0, 0.08, 0.26, 10, false, 0.0, 2.0 * PI);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &hn_v,
                &hn_i,
                head_xf.mul(Mat4::from_trs(
                    Vec3::new(side * 0.20, 0.40, 0.0),
                    Quat::from_euler_xyz(0.0, 0.0, side * -0.45),
                    Vec3::new(1.0, 1.0, 1.0),
                )),
                Material::ToonColor(hat_col),
                false,
            );
        }
    } else if hat_low.contains("ears") || hat_low.contains("rabbit") || hat_low.contains("bunny") {
        let (e_v, e_i) = gen_capsule(0.09, 0.40, 4, 10);
        let (in_v, in_i) = gen_capsule(0.05, 0.30, 4, 8);
        for side in [-1.0f32, 1.0] {
            let ex = head_xf.mul(Mat4::from_trs(
                Vec3::new(side * 0.17, 0.55, -0.02),
                Quat::from_euler_xyz(0.0, 0.0, side * -0.2),
                Vec3::new(1.0, 1.0, 1.0),
            ));
            scene.push_transformed(&e_v, &e_i, ex, Material::ToonColor(body_col), false);
            scene.push_transformed(
                &in_v,
                &in_i,
                ex.mul(Mat4::translate(Vec3::new(0.0, 0.01, 0.06))),
                Material::ToonColor(hat_col),
                false,
            );
        }
    }
}

fn build_standard_character(
    scene: &mut Scene3D,
    root: Mat4,
    character: &CharacterLookSpec,
    body_col: [f32; 3],
    accent_col: [f32; 3],
    belly_col: [f32; 3],
    is_sit: bool,
    t: f32,
) {
    let body_mat = Material::ToonColor(body_col);
    let accent_mat = Material::ToonColor(accent_col);
    let belly_mat = Material::ToonColor(belly_col);
    let white_mat = Material::ToonColor([0.98, 0.98, 1.0]);
    let dark_mat = Material::ToonColor(hex_to_linear("#18181b", [0.015, 0.015, 0.02]));
    let ink_mat = Material::ToonColor(hex_to_linear("#231942", [0.02, 0.01, 0.05]));
    let cheek_mat = Material::Unlit(hex_to_linear("#ff8fa3", [1.0, 0.27, 0.36]), 1.0);

    let breath = (t * 2.4).sin() * 0.025;
    let arm_swing = (t * 2.4).cos() * 0.08;
    let has_shirt = !character.shirt.is_empty() || !character.jersey_body.is_empty();

    // 1. Legs (`characters.ts:78-82`)
    let (leg_v, leg_i) = gen_capsule(0.10, 0.12, 4, 10);
    let pants_low = character.pants.to_ascii_lowercase();
    let leg_mat = if !pants_low.is_empty() {
        let pcol = if pants_low.contains("jeans") {
            "#315b88"
        } else if pants_low.contains("track") {
            "#172435"
        } else {
            "#444b5d"
        };
        Material::ToonColor(hex_to_linear(pcol, accent_col))
    } else {
        accent_mat.clone()
    };
    for side in [-1.0f32, 1.0] {
        let leg_xf = if is_sit {
            root.mul(Mat4::from_trs(
                Vec3::new(side * 0.19, 0.12, 0.16),
                Quat::from_euler_xyz(PI * 0.45, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            ))
        } else {
            root.mul(Mat4::translate(Vec3::new(side * 0.17, 0.16, 0.0)))
        };
        scene.push_transformed(&leg_v, &leg_i, leg_xf, leg_mat.clone(), false);
    }

    // Optional shoes (`characters.ts:164-190`)
    let shoes_low = character.shoes.to_ascii_lowercase();
    if !shoes_low.is_empty() {
        let (sh_v, sh_i) = gen_sphere(0.145, 12, 8, 0.0, PI);
        let s_col = if shoes_low.contains("sneaker") {
            hex_to_linear("#f5f5f0", [0.92, 0.92, 0.88])
        } else if shoes_low.contains("skate") {
            hex_to_linear("#1d2129", [0.02, 0.025, 0.035])
        } else {
            hex_to_linear("#7a4a2a", [0.2, 0.07, 0.025])
        };
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &sh_v,
                &sh_i,
                root.mul(Mat4::from_trs(
                    Vec3::new(side * 0.17, 0.09, 0.055),
                    Quat::IDENTITY,
                    Vec3::new(0.95, 0.62, 1.45),
                )),
                Material::ToonColor(s_col),
                false,
            );
        }
    }

    // 2. Torso & Belly (`characters.ts:84-94`)
    let torso_y = if is_sit { 0.48 } else { 0.55 } + breath * 0.5;
    let torso_xf = root.mul(Mat4::translate(Vec3::new(0.0, torso_y, 0.0)));
    let (body_v, body_i) = gen_sphere(0.42, 22, 14, 0.0, PI);
    scene.push_transformed(
        &body_v,
        &body_i,
        torso_xf.mul(Mat4::scale(Vec3::new(1.0, 1.08, 0.95))),
        body_mat.clone(),
        false,
    );

    if has_shirt {
        let shirt_low = character.shirt.to_ascii_lowercase();
        let scol = if !character.jersey_body.is_empty() {
            hex_to_linear(&character.jersey_body, accent_col)
        } else if !character.shirt_tint.is_empty() {
            hex_to_linear(&character.shirt_tint, accent_col)
        } else if shirt_low.contains("hockey") {
            hex_to_linear("#164b77", accent_col)
        } else if shirt_low.contains("hoodie") {
            hex_to_linear("#26344c", accent_col)
        } else {
            hex_to_linear("#f5f5ef", [0.92, 0.92, 0.88])
        };
        let smat = Material::ToonColor(scol);
        let (sh_v, sh_i) = gen_sphere(0.445, 22, 14, 0.0, 2.25);
        scene.push_transformed(
            &sh_v,
            &sh_i,
            torso_xf.mul(Mat4::scale(Vec3::new(1.0, 1.08, 0.97))),
            smat,
            false,
        );
        let trim = hex_to_linear(&character.jersey_trim, accent_col);
        let (hem_v, hem_i) = gen_torus(0.35, 0.028, 6, 22, 2.0 * PI);
        scene.push_transformed(
            &hem_v,
            &hem_i,
            torso_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.28, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 0.97, 1.0),
            )),
            Material::ToonColor(trim),
            false,
        );
        if shirt_low.contains("hockey") || !character.jersey_body.is_empty() {
            let (cr_v, cr_i) = gen_circle(0.11, 6, 0.0, 2.0 * PI);
            scene.push_transformed(
                &cr_v,
                &cr_i,
                torso_xf.mul(Mat4::translate(Vec3::new(0.0, 0.10, 0.44))),
                Material::ToonColor(trim),
                true,
            );
        }
    } else {
        let (bel_v, bel_i) = gen_sphere(0.30, 18, 12, 0.0, PI);
        scene.push_transformed(
            &bel_v,
            &bel_i,
            torso_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.05, 0.27),
                Quat::IDENTITY,
                Vec3::new(1.0, 1.1, 0.45),
            )),
            belly_mat,
            false,
        );
    }

    // 3. Arms + White Hands (`characters.ts:104-115`)
    let (arm_v, arm_i) = gen_capsule(0.075, 0.20, 4, 10);
    let (hand_v, hand_i) = gen_sphere(0.085, 10, 8, 0.0, PI);
    let hand_mat = if !character.gloves.is_empty() {
        accent_mat.clone()
    } else {
        white_mat.clone()
    };
    for side in [-1.0f32, 1.0] {
        let shoulder = torso_xf.mul(Mat4::from_trs(
            Vec3::new(side * 0.38, 0.17, 0.0),
            Quat::from_euler_xyz(0.0, 0.0, side * (0.35 + arm_swing)),
            Vec3::new(1.0, 1.0, 1.0),
        ));
        scene.push_transformed(
            &arm_v,
            &arm_i,
            shoulder.mul(Mat4::translate(Vec3::new(0.0, -0.14, 0.0))),
            body_mat.clone(),
            false,
        );
        scene.push_transformed(
            &hand_v,
            &hand_i,
            shoulder.mul(Mat4::translate(Vec3::new(0.0, -0.28, 0.0))),
            hand_mat.clone(),
            false,
        );
    }

    // Neckwear (`scarf`, `bowtie`, `medal`)
    let has_extra = |needle: &str| {
        character
            .extras
            .iter()
            .any(|e| e.to_ascii_lowercase().contains(needle))
    };
    let extra_col = hex_to_linear(&character.extra_tint, hex_to_linear("#dc2626", accent_col));
    if has_extra("scarf") {
        let (sc_v, sc_i) = gen_torus(0.32, 0.072, 8, 22, 2.0 * PI);
        scene.push_transformed(
            &sc_v,
            &sc_i,
            torso_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.30, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            Material::ToonColor(extra_col),
            false,
        );
    }
    if has_extra("bowtie") {
        let (bt_v, bt_i) = gen_cylinder(0.0, 0.07, 0.14, 4, false, 0.0, 2.0 * PI);
        for side in [-1.0f32, 1.0] {
            scene.push_transformed(
                &bt_v,
                &bt_i,
                torso_xf.mul(Mat4::from_trs(
                    Vec3::new(side * 0.065, 0.22, 0.43),
                    Quat::from_euler_xyz(0.0, 0.0, side * PI * 0.5),
                    Vec3::new(1.0, 1.0, 1.0),
                )),
                Material::ToonColor(extra_col),
                false,
            );
        }
    }
    if has_extra("medal") {
        let (md_v, md_i) = gen_cylinder(0.075, 0.075, 0.024, 14, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &md_v,
            &md_i,
            torso_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, 0.04, 0.44),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            Material::ToonColor(hex_to_linear("#f5c542", [0.92, 0.56, 0.06])),
            false,
        );
    }

    // 4. Head & Face (`characters.ts:95-101` + `reactions/face.ts:60-93`)
    let head_y = torso_y + 0.53 + breath * 0.35;
    let head_xf = root.mul(Mat4::translate(Vec3::new(0.0, head_y, 0.0)));
    let head_low = character.head.to_ascii_lowercase();
    if head_low.contains("pumpkin") {
        add_pumpkin_head(scene, head_xf, 0.94);
    } else if head_low.contains("snowman")
        || head_low.contains("gingerbread")
        || head_low.contains("penguin")
        || head_low.contains("turkey")
    {
        add_seasonal_built_head(scene, head_xf, &head_low);
    } else {
        // Default round head (`SphereGeometry(0.40)`)
        let (hd_v, hd_i) = gen_sphere(0.40, 22, 16, 0.0, PI);
        scene.push_transformed(&hd_v, &hd_i, head_xf, body_mat, false);

        // Eyes with periodic blink (`face.ts:62-73`)
        let blink = t.rem_euclid(3.8) > 3.65;
        let (ew_v, ew_i) = gen_sphere(0.10, 12, 8, 0.0, PI);
        let (ep_v, ep_i) = gen_sphere(0.05, 10, 8, 0.0, PI);
        let (ck_v, ck_i) = gen_circle(0.06, 12, 0.0, 2.0 * PI);
        let (bk_v, bk_i) = gen_torus(0.062, 0.017, 5, 12, PI);
        for side in [-1.0f32, 1.0] {
            if blink {
                scene.push_transformed(
                    &bk_v,
                    &bk_i,
                    head_xf.mul(Mat4::from_trs(
                        Vec3::new(side * 0.14, 0.03, 0.383),
                        Quat::from_euler_xyz(0.0, side * 0.36, 0.0),
                        Vec3::new(1.0, 1.0, 1.0),
                    )),
                    ink_mat.clone(),
                    false,
                );
            } else {
                scene.push_transformed(
                    &ew_v,
                    &ew_i,
                    head_xf.mul(Mat4::from_trs(
                        Vec3::new(side * 0.14, 0.05, 0.33),
                        Quat::IDENTITY,
                        Vec3::new(0.9, 1.25, 0.55),
                    )),
                    white_mat.clone(),
                    false,
                );
                scene.push_transformed(
                    &ep_v,
                    &ep_i,
                    head_xf.mul(Mat4::translate(Vec3::new(side * 0.135, 0.04, 0.385))),
                    dark_mat.clone(),
                    false,
                );
            }
            // Rosy blush cheeks (`#ff8fa3`)
            scene.push_transformed(
                &ck_v,
                &ck_i,
                head_xf.mul(Mat4::from_trs(
                    Vec3::new(side * 0.24, -0.10, 0.33),
                    Quat::from_euler_xyz(0.0, side * 0.55, 0.0),
                    Vec3::new(1.0, 1.0, 1.0),
                )),
                cheek_mat.clone(),
                true,
            );
        }

        // Smile arc (`TorusGeometry(0.07, 0.019, PI)` rotated Z by PI)
        let (sm_v, sm_i) = gen_torus(0.072, 0.019, 6, 14, PI);
        scene.push_transformed(
            &sm_v,
            &sm_i,
            head_xf.mul(Mat4::from_trs(
                Vec3::new(0.0, -0.08, 0.388),
                Quat::from_euler_xyz(0.0, 0.0, PI),
                Vec3::new(1.0, 1.0, 1.0),
            )),
            ink_mat,
            false,
        );
    }

    add_headwear_and_extras(scene, head_xf, character, body_col, accent_col, t);
}

fn add_catalog_model(
    scene: &mut Scene3D,
    root: Mat4,
    model_id: &str,
    character: &CharacterLookSpec,
    t: f32,
) -> bool {
    let key = model_id.to_ascii_lowercase();
    let asset_key = if key.contains("robot") {
        "model-robot"
    } else if key.contains("cowboy") {
        "model-cowboy"
    } else if key.contains("goblin") {
        "model-goblin"
    } else if key.contains("knight") {
        "model-knight"
    } else if key.contains("ninja") {
        "model-ninja"
    } else if key.contains("pirate") {
        "model-pirate"
    } else {
        return false;
    };
    let Some(asset) = cached_glb(asset_key) else {
        return false;
    };
    let head_low = character.head.to_ascii_lowercase();
    let has_swapped_head = head_low.contains("pumpkin")
        || head_low.contains("snowman")
        || head_low.contains("gingerbread")
        || head_low.contains("penguin")
        || head_low.contains("turkey");
    // Evaluate full body bounds first (including head) so normalization matches `custom-model-rig.ts:63-68`
    let full_eval = asset.evaluate(t, false, None, false);
    let dim = full_eval.max.sub(full_eval.min);
    let height = 1.8f32;
    let scale = (height / dim.y.max(1e-4)).min(2.2 / dim.x.max(dim.z).max(1e-4));
    let cx = (full_eval.min.x + full_eval.max.x) * 0.5;
    let cz = (full_eval.min.z + full_eval.max.z) * 0.5;
    let norm_xf = root.mul(Mat4::from_trs(
        Vec3::new(-cx * scale, -full_eval.min.y * scale, -cz * scale),
        Quat::IDENTITY,
        Vec3::new(scale, scale, scale),
    ));

    let eval = if has_swapped_head {
        asset.evaluate(t, false, None, true)
    } else {
        full_eval
    };
    for m in eval.meshes {
        scene.push_transformed(&m.verts, &m.indices, norm_xf, m.mat, false);
    }

    if has_swapped_head {
        let head_world = eval
            .head_pos
            .map(|p| norm_xf.transform_point(p))
            .unwrap_or_else(|| root.transform_point(Vec3::new(0.0, 1.48, 0.0)));
        let head_xf = root.mul(Mat4::translate(Vec3::new(
            0.0,
            (head_world.y + 0.14).min(1.58),
            0.0,
        )));
        if head_low.contains("pumpkin") {
            add_pumpkin_head(scene, head_xf, 0.88);
        } else {
            add_seasonal_built_head(scene, head_xf, &head_low);
        }
    }
    true
}

fn add_platform_and_stand(scene: &mut Scene3D, stand: &str, accent_hex: &str, show_platform: bool) {
    if show_platform {
        // Exact `character-preview.svelte:219-225` platform base + gold ring!
        let (bv, bi) = gen_cylinder(0.80, 0.90, 0.12, 32, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &bv,
            &bi,
            Mat4::translate(Vec3::new(0.0, -0.07, 0.0)),
            Material::StandardColor(hex_to_linear("#182539", [0.01, 0.02, 0.045])),
            false,
        );
        let (rv, ri) = gen_torus(0.82, 0.025, 6, 36, 2.0 * PI);
        scene.push_transformed(
            &rv,
            &ri,
            Mat4::from_trs(
                Vec3::new(0.0, 0.005, 0.0),
                Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 1.0),
            ),
            Material::Unlit(hex_to_linear("#fcd34d", [0.98, 0.65, 0.08]), 1.0),
            false,
        );
        return;
    }
    let accent = hex_to_linear(accent_hex, [0.04, 0.5, 0.9]);
    match stand {
        "stand-haybale" => {
            let (hv, hi) = gen_box(1.75, 0.42, 0.95);
            scene.push_transformed(
                &hv,
                &hi,
                Mat4::translate(Vec3::new(0.22, -0.21, 0.0)),
                Material::ToonColor(hex_to_linear("#eab308", [0.82, 0.45, 0.005])),
                false,
            );
        }
        "stand-podium" => {
            let (pv, pi) = gen_cylinder(0.95, 1.02, 0.24, 28, false, 0.0, 2.0 * PI);
            scene.push_transformed(
                &pv,
                &pi,
                Mat4::translate(Vec3::new(0.22, -0.12, 0.0)),
                Material::ToonColor(hex_to_linear("#eab308", [0.82, 0.45, 0.005])),
                false,
            );
        }
        "stand-rink" => {
            let (rv, ri) = gen_cylinder(0.98, 1.0, 0.08, 28, false, 0.0, 2.0 * PI);
            scene.push_transformed(
                &rv,
                &ri,
                Mat4::translate(Vec3::new(0.22, -0.04, 0.0)),
                Material::ToonColor(hex_to_linear("#bae6fd", [0.5, 0.78, 0.98])),
                false,
            );
        }
        "stand-neon" => {
            let (rv, ri) = gen_torus(0.88, 0.032, 6, 32, 2.0 * PI);
            scene.push_transformed(
                &rv,
                &ri,
                Mat4::from_trs(
                    Vec3::new(0.22, 0.01, 0.0),
                    Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
                    Vec3::new(1.0, 1.0, 1.0),
                ),
                Material::Unlit(accent, 1.0),
                false,
            );
        }
        "stand-cloud" | "stand-snowdrift" => {
            let (cv, ci) = gen_sphere(0.32, 14, 10, 0.0, PI);
            let cloud = Material::ToonColor(hex_to_linear("#f1f5f9", [0.88, 0.91, 0.95]));
            for &(x, y, sx, sy) in &[
                (-0.22f32, -0.08f32, 1.25f32, 0.42f32),
                (0.24, -0.05, 1.45, 0.48),
                (0.70, -0.09, 1.15, 0.40),
            ] {
                scene.push_transformed(
                    &cv,
                    &ci,
                    Mat4::from_trs(Vec3::new(x, y, 0.0), Quat::IDENTITY, Vec3::new(sx, sy, 0.9)),
                    cloud.clone(),
                    false,
                );
            }
        }
        _ => {}
    }
}

fn add_pumpkin_props(scene: &mut Scene3D) {
    // 3 decorative pumpkins matching `tauri/overlay_user_profile_card_1280x800.png`
    let (pv, pi) = gen_sphere(0.16, 14, 10, 0.0, PI);
    let (sv, si) = gen_cylinder(0.016, 0.024, 0.08, 6, false, 0.0, 2.0 * PI);
    let orange = Material::ToonColor(hex_to_linear("#ea580c", [0.82, 0.1, 0.005]));
    let stem = Material::ToonColor(hex_to_linear("#4d7c0f", [0.08, 0.2, 0.005]));
    for &(x, z, sc) in &[(-0.62f32, 0.52f32, 1.0f32), (-0.02, 0.68, 0.78), (0.64, 0.64, 0.86)] {
        let y = 0.08 * sc;
        scene.push_transformed(
            &pv,
            &pi,
            Mat4::from_trs(Vec3::new(x, y, z), Quat::IDENTITY, Vec3::new(1.15 * sc, 0.88 * sc, 1.15 * sc)),
            orange.clone(),
            false,
        );
        scene.push_transformed(
            &sv,
            &si,
            Mat4::from_trs(
                Vec3::new(x, y + 0.15 * sc, z),
                Quat::from_euler_xyz(0.0, 0.0, -0.15),
                Vec3::new(sc, sc, sc),
            ),
            stem.clone(),
            false,
        );
    }
}

// ── Software Z-Buffered Toon Triangle Rasterizer ─────────────────────────────

#[inline]
fn shade_pixel(mat: &Material, n: Vec3, u: f32, v: f32) -> ([f32; 3], f32) {
    // Exact `character-preview.svelte:215-218`:
    //   HemisphereLight('#ffffff', '#64748b', 2.4)
    //   DirectionalLight('#fff4db', 2.8) at (-3, 5, 4)
    //   toonRamp = [90/255, 175/255, 255/255] (`toon.ts:8`)
    let lx = -0.424264f32;
    let ly = 0.707107f32;
    let lz = 0.565685f32;

    match mat {
        Material::Unlit(col, a) => (*col, *a),
        Material::ToonColor(col) => {
            let ndl = (n.x * lx + n.y * ly + n.z * lz).max(0.0);
            let step = if ndl > 0.55 {
                1.0
            } else if ndl > 0.16 {
                175.0 / 255.0
            } else {
                90.0 / 255.0
            };
            let hemi_t = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
            let hr = 0.13 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hg = 0.18 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hb = 0.26 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let lr = hr * 0.28 + step * 0.88;
            let lg = hg * 0.28 + step * 0.85;
            let lb = hb * 0.28 + step * 0.78;
            ([col[0] * lr, col[1] * lg, col[2] * lb], 1.0)
        }
        Material::ToonTexture(tex) => {
            let s = tex.sample(u, v);
            let ndl = (n.x * lx + n.y * ly + n.z * lz).max(0.0);
            let step = if ndl > 0.55 {
                1.0
            } else if ndl > 0.16 {
                175.0 / 255.0
            } else {
                90.0 / 255.0
            };
            let hemi_t = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
            let hr = 0.13 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hg = 0.18 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hb = 0.26 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let lr = hr * 0.28 + step * 0.88;
            let lg = hg * 0.28 + step * 0.85;
            let lb = hb * 0.28 + step * 0.78;
            ([s[0] * lr, s[1] * lg, s[2] * lb], s[3])
        }
        Material::StandardColor(col) => {
            let ndl = (n.x * lx + n.y * ly + n.z * lz).max(0.0);
            let hemi_t = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
            let hr = 0.13 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hg = 0.18 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hb = 0.26 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let lr = hr * 0.45 + ndl * 1.12;
            let lg = hg * 0.45 + ndl * 1.08;
            let lb = hb * 0.45 + ndl * 0.98;
            ([col[0] * lr, col[1] * lg, col[2] * lb], 1.0)
        }
        Material::StandardTexture(tex) => {
            let s = tex.sample(u, v);
            let ndl = (n.x * lx + n.y * ly + n.z * lz).max(0.0);
            let hemi_t = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
            let hr = 0.13 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hg = 0.18 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let hb = 0.26 * (1.0 - hemi_t) + 1.0 * hemi_t;
            let lr = hr * 0.45 + ndl * 1.12;
            let lg = hg * 0.45 + ndl * 1.08;
            let lb = hb * 0.45 + ndl * 0.98;
            ([s[0] * lr, s[1] * lg, s[2] * lb], s[3])
        }
    }
}

fn rasterize_scene(
    scene: &Scene3D,
    view: Mat4,
    proj: Mat4,
    px: &mut [u8],
    w: u32,
    h: u32,
) {
    let vp = proj.mul(view);
    let wf = w as f32;
    let hf = h as f32;
    let mut zbuf = vec![f32::INFINITY; (w * h) as usize];
    let exposure = 0.98f32;

    for mesh in &scene.meshes {
        // Project all vertices of this mesh once
        let mut proj_v: Vec<([f32; 4], f32, f32, f32, f32)> = Vec::with_capacity(mesh.verts.len());
        for v in &mesh.verts {
            let c = vp.project4(v.pos);
            let inv_w = if c[3].abs() > 1e-5 { 1.0 / c[3] } else { 0.0 };
            let sx = (c[0] * inv_w * 0.5 + 0.5) * wf;
            let sy = (0.5 - c[1] * inv_w * 0.5) * hf;
            let sz = c[2] * inv_w;
            proj_v.push((c, sx, sy, sz, inv_w));
        }

        for tri in mesh.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= mesh.verts.len() || i1 >= mesh.verts.len() || i2 >= mesh.verts.len() {
                continue;
            }
            let (c0, x0, y0, z0, iw0) = proj_v[i0];
            let (c1, x1, y1, z1, iw1) = proj_v[i1];
            let (c2, x2, y2, z2, iw2) = proj_v[i2];
            if c0[3] <= 0.05 || c1[3] <= 0.05 || c2[3] <= 0.05 {
                continue;
            }

            // Screen-space signed area (Y-down screen coords: CCW in clip space has negative area)
            let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
            if area.abs() < 1e-4 {
                continue;
            }
            if !mesh.double_sided && area > 0.0 {
                continue;
            }
            let inv_area = 1.0 / area;

            let min_x = x0.min(x1).min(x2).floor().max(0.0) as i32;
            let max_x = x0.max(x1).max(x2).ceil().min(wf - 1.0) as i32;
            let min_y = y0.min(y1).min(y2).floor().max(0.0) as i32;
            let max_y = y0.max(y1).max(y2).ceil().min(hf - 1.0) as i32;
            if min_x > max_x || min_y > max_y {
                continue;
            }

            let v0 = &mesh.verts[i0];
            let v1 = &mesh.verts[i1];
            let v2 = &mesh.verts[i2];
            let flip_n = if area > 0.0 { -1.0 } else { 1.0 };

            let u0w = v0.uv[0] * iw0;
            let v0w = v0.uv[1] * iw0;
            let u1w = v1.uv[0] * iw1;
            let v1w = v1.uv[1] * iw1;
            let u2w = v2.uv[0] * iw2;
            let v2w = v2.uv[1] * iw2;

            for py in min_y..=max_y {
                let fy = py as f32 + 0.5;
                let row_off = py as u32 * w;
                for px_i in min_x..=max_x {
                    let fx = px_i as f32 + 0.5;
                    let w0 = ((x1 - fx) * (y2 - fy) - (y1 - fy) * (x2 - fx)) * inv_area;
                    let w1 = ((x2 - fx) * (y0 - fy) - (y2 - fy) * (x0 - fx)) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let z = w0 * z0 + w1 * z1 + w2 * z2;
                    let p_idx = (row_off + px_i as u32) as usize;
                    if z < -1.0 || z >= zbuf[p_idx] {
                        continue;
                    }
                    let iw = w0 * iw0 + w1 * iw1 + w2 * iw2;
                    let u = if iw > 1e-6 { (w0 * u0w + w1 * u1w + w2 * u2w) / iw } else { 0.0 };
                    let vv = if iw > 1e-6 { (w0 * v0w + w1 * v1w + w2 * v2w) / iw } else { 0.0 };
                    let n = Vec3::new(
                        (v0.norm.x * w0 + v1.norm.x * w1 + v2.norm.x * w2) * flip_n,
                        (v0.norm.y * w0 + v1.norm.y * w1 + v2.norm.y * w2) * flip_n,
                        (v0.norm.z * w0 + v1.norm.z * w1 + v2.norm.z * w2) * flip_n,
                    )
                    .normalize();
                    let (lin, alpha) = shade_pixel(&mesh.mat, n, u, vv);
                    if alpha < 0.05 {
                        continue;
                    }
                    zbuf[p_idx] = z;
                    let r = linear_to_srgb_u8(aces_filmic(lin[0] * exposure));
                    let g = linear_to_srgb_u8(aces_filmic(lin[1] * exposure));
                    let b = linear_to_srgb_u8(aces_filmic(lin[2] * exposure));
                    let o = p_idx * 4;
                    if alpha >= 0.99 {
                        px[o] = r;
                        px[o + 1] = g;
                        px[o + 2] = b;
                        px[o + 3] = 255;
                    } else {
                        let a = alpha.clamp(0.0, 1.0);
                        let da = px[o + 3] as f32 / 255.0;
                        let oa = a + da * (1.0 - a);
                        if oa > 1e-4 {
                            px[o] = ((r as f32 * a + px[o] as f32 * da * (1.0 - a)) / oa) as u8;
                            px[o + 1] = ((g as f32 * a + px[o + 1] as f32 * da * (1.0 - a)) / oa) as u8;
                            px[o + 2] = ((b as f32 * a + px[o + 2] as f32 * da * (1.0 - a)) / oa) as u8;
                            px[o + 3] = (oa * 255.0) as u8;
                        }
                    }
                }
            }
        }
    }
}

// ── Public Entry Points ──────────────────────────────────────────────────────

/// Renders the full 3D Toon Tawkathon character + stand/platform,
/// matching Three.js `CharacterPreview` (`character-preview.svelte`).
pub fn render_character_scene_rgba(
    user_id: &str,
    display_name: &str,
    is_bot: bool,
    look: &CardLookSpec,
    character: &CharacterLookSpec,
    w: u32,
    h: u32,
    t: f32,
    show_platform: bool,
    transparent_bg: bool,
) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    if !transparent_bg {
        // Subtle radial glow matching `character-preview.svelte:310`
        let wf = w as f32;
        let hf = h as f32;
        let (bc, _, _) = roster_linear_palette(
            &character.color_id,
            if display_name.is_empty() { user_id } else { display_name },
        );
        let gr = linear_to_srgb_u8(bc[0]) as f32;
        let gg = linear_to_srgb_u8(bc[1]) as f32;
        let gb = linear_to_srgb_u8(bc[2]) as f32;
        for y in 0..h {
            let ny = (y as f32 / hf - 0.56) / 0.55;
            for x in 0..w {
                let nx = (x as f32 / wf - 0.50) / 0.55;
                let glow = (1.0 - nx.hypot(ny)).clamp(0.0, 1.0).powi(2) * 0.16;
                let o = ((y * w + x) * 4) as usize;
                px[o] = (20.0 + gr * glow).min(255.0) as u8;
                px[o + 1] = (20.0 + gg * glow).min(255.0) as u8;
                px[o + 2] = (24.0 + gb * glow).min(255.0) as u8;
                px[o + 3] = 255;
            }
        }
    }

    let mut scene = Scene3D::default();
    let yaw = 0.15 + (t * 0.6).sin() * 0.22;
    let char_root = Mat4::rotate_y(yaw);
    let is_sit = look.pose.contains("sit");

    let (body_col, accent_col, belly_col) = if is_bot {
        (
            hex_to_linear("#94a3b8", [0.3, 0.36, 0.48]),
            hex_to_linear("#38bdf8", [0.04, 0.5, 0.94]),
            hex_to_linear("#e2e8f0", [0.75, 0.8, 0.87]),
        )
    } else {
        roster_linear_palette(
            &character.color_id,
            if display_name.is_empty() { user_id } else { display_name },
        )
    };

    let used_catalog = if !is_bot && !character.model_id.is_empty() {
        add_catalog_model(&mut scene, char_root, &character.model_id, character, t)
    } else {
        false
    };
    if !used_catalog {
        build_standard_character(
            &mut scene,
            char_root,
            character,
            body_col,
            accent_col,
            belly_col,
            is_sit,
            t,
        );
    }

    // Platform or card stand
    add_platform_and_stand(&mut scene, &look.stand, &look.accent, show_platform);

    // Seasonal pumpkins (`bag-pumpkin` / `stand-pumpkin`)
    if character.bag.to_ascii_lowercase().contains("pumpkin")
        || look.stand.to_ascii_lowercase().contains("pumpkin")
    {
        add_pumpkin_props(&mut scene);
    }

    // Stable rest-pose camera framing (never recomputed from animated sway/hop bounds so the camera never jitters!)
    let has_pumpkins = character.bag.to_ascii_lowercase().contains("pumpkin")
        || look.stand.to_ascii_lowercase().contains("pumpkin");
    let min_x = if has_pumpkins {
        -0.84f32
    } else if show_platform {
        -0.92
    } else if used_catalog {
        -0.65
    } else {
        -0.55
    };
    let max_x = if !is_bot {
        if used_catalog { 1.24 } else { 1.02 }
    } else if show_platform {
        0.92
    } else {
        0.55
    };
    let min_y = if show_platform {
        -0.14f32
    } else if matches!(look.stand.as_str(), "stand-haybale") {
        -0.42
    } else if matches!(look.stand.as_str(), "stand-podium") {
        -0.24
    } else {
        -0.02
    };
    let max_y = if used_catalog {
        2.02f32
    } else if !character.hat.is_empty() || !character.head.is_empty() {
        1.88
    } else {
        1.58
    };
    let mn = Vec3::new(min_x, min_y, -0.60);
    let mx = Vec3::new(max_x, max_y, 0.72);
    let size = mx.sub(mn);
    let center = mn.add(mx).scale(0.5);
    let aspect = w as f32 / h.max(1) as f32;
    let fov = 35.0_f32.to_radians();
    let tan_half = (fov * 0.5).tan();
    let dist = ((size.y.max(size.x / aspect)) / (2.0 * tan_half)) * 1.16 + size.z * 0.5;
    let eye = Vec3::new(center.x, center.y + 0.10, dist.max(3.1));
    let view = Mat4::look_at(eye, center, Vec3::new(0.0, 1.0, 0.0));
    let proj = Mat4::perspective(fov, aspect, 0.1, 30.0);

    rasterize_scene(&scene, view, proj, &mut px, w, h);
    apply_edge_aa(&mut px, w, h);
    px
}

/// Fast luma/alpha-directed FXAA-lite edge smoothing pass (~1ms at 748x520) that removes
/// jagged 1-bit triangle stair-stepping on 3D toon silhouettes, glasses, and podium rings
/// while keeping interior shading and crisp details sharp.
fn apply_edge_aa(px: &mut [u8], w: u32, h: u32) {
    let wi = w as usize;
    let hi = h as usize;
    if wi < 3 || hi < 3 || px.len() < wi * hi * 4 {
        return;
    }
    let src = px.to_vec();
    let luma = |o: usize| -> f32 {
        let a = src[o + 3] as f32 * (1.0 / 255.0);
        (0.299 * src[o] as f32 + 0.587 * src[o + 1] as f32 + 0.114 * src[o + 2] as f32) * a
            + 255.0 * (1.0 - a) * 0.5
    };
    for y in 1..(hi - 1) {
        let row = y * wi;
        for x in 1..(wi - 1) {
            let c = (row + x) * 4;
            let n = ((y - 1) * wi + x) * 4;
            let s = ((y + 1) * wi + x) * 4;
            let l = (row + x - 1) * 4;
            let r = (row + x + 1) * 4;

            let lc = luma(c);
            let ln = luma(n);
            let ls = luma(s);
            let ll = luma(l);
            let lr = luma(r);

            let lmin = lc.min(ln.min(ls)).min(ll.min(lr));
            let lmax = lc.max(ln.max(ls)).max(ll.max(lr));
            let contrast = lmax - lmin;
            if contrast < 16.0 {
                continue;
            }
            // Detect whether edge is predominantly horizontal or vertical and blend perpendicular to it
            let grad_v = (ln - ls).abs();
            let grad_h = (ll - lr).abs();
            let (p1, p2) = if grad_v >= grad_h { (n, s) } else { (l, r) };
            let blend = ((contrast - 16.0) / 96.0).clamp(0.0, 0.35);
            let keep = 1.0 - blend;
            let half = blend * 0.5;
            for ch in 0..4 {
                let v = src[c + ch] as f32 * keep
                    + (src[p1 + ch] as f32 + src[p2 + ch] as f32) * half;
                px[c + ch] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Renders a single Store / Wardrobe item in real 3D toon shading (`store-thumbnails.ts` parity!).
/// Returns `Some(rgba)` for 3D character models, hats, shirts, pants,
/// shoes, gloves, extras, and reactions; returns `None` for non-3D items (card effects, snowdrift, etc.).
pub fn render_store_3d_thumbnail(
    product_id: &str,
    name: &str,
    _ptype: &str,
    w: u32,
    h: u32,
    t: f32,
    transparent_bg: bool,
) -> Option<Vec<u8>> {
    let low = name.to_ascii_lowercase();
    let pid = product_id.to_ascii_lowercase();

    // Only handle Tawkathon 3D character / wearable items here
    let is_model = pid.contains("model-")
        || low.contains("robot")
        || low.contains("cowboy")
        || low.contains("goblin")
        || low.contains("knight")
        || low.contains("ninja")
        || low.contains("pirate");
    let is_head = pid.contains("head-") || low.contains("pumpkin head");
    let is_wearable = pid.contains("hat-")
        || pid.contains("shirt-")
        || pid.contains("pants-")
        || pid.contains("shoes-")
        || pid.contains("gloves-")
        || pid.contains("extra-")
        || low.contains("beanie")
        || (low.contains("cap") && !low.contains("cape"))
        || low.contains("visor")
        || low.contains("top hat")
        || low.contains("wizard")
        || low.contains("santa hat")
        || low.contains("elf hat")
        || low.contains("antler")
        || low.contains("horn")
        || low.contains("rabbit")
        || low.contains("bunny")
        || low.contains("crown")
        || low.contains("halo")
        || low.contains("headphone")
        || low.contains("glass")
        || low.contains("hoodie")
        || low.contains("jersey")
        || low.contains("t-shirt")
        || low.contains("jeans")
        || low.contains("shorts")
        || low.contains("track pants")
        || low.contains("sneaker")
        || low.contains("skate")
        || low.contains("boots")
        || low.contains("mitten")
        || low.contains("glove")
        || low.contains("cigar")
        || low.contains("bow tie")
        || low.contains("scarf")
        || low.contains("medal");

    if !is_model && !is_head && !is_wearable {
        return None;
    }

    let mut px = vec![0u8; (w * h * 4) as usize];
    if !transparent_bg {
        // Exact `store-tile.svelte` `.product-art` studio backdrop (`linear-gradient(145deg, #323236, #19191b)`)
        let wf = w as f32;
        let hf = h as f32;
        let cx = wf * 0.5;
        for y in 0..h {
            let ty = y as f32 / hf;
            for x in 0..w {
                let tx = x as f32 / wf;
                let diag = (tx * 0.55 + ty * 0.85).clamp(0.0, 1.0);
                let fx = (x as f32 - cx) / (wf * 0.52);
                let fy = (y as f32 - hf * 0.44) / (hf * 0.60);
                let spot = (1.0 - fx.hypot(fy)).clamp(0.0, 1.0).powi(2) * 18.0;
                let base = 46.0 * (1.0 - diag) + 21.0 * diag + spot;
                let o = ((y * w + x) * 4) as usize;
                px[o] = base.clamp(0.0, 255.0) as u8;
                px[o + 1] = base.clamp(0.0, 255.0) as u8;
                px[o + 2] = (base + 2.0).clamp(0.0, 255.0) as u8;
                px[o + 3] = 255;
            }
        }
    }

    let mut scene = Scene3D::default();
    let yaw = 0.20 + (t * 0.7).sin() * 0.25;
    let mut focus_head = false;

    if is_model {
        let ch = CharacterLookSpec::default();
        let mid = if low.contains("cowboy") || pid.contains("cowboy") {
            "model-cowboy"
        } else if low.contains("goblin") || pid.contains("goblin") {
            "model-goblin"
        } else if low.contains("knight") || pid.contains("knight") {
            "model-knight"
        } else if low.contains("ninja") || pid.contains("ninja") {
            "model-ninja"
        } else if low.contains("pirate") || pid.contains("pirate") {
            "model-pirate"
        } else {
            "model-robot"
        };
        add_catalog_model(&mut scene, Mat4::rotate_y(yaw), mid, &ch, t);
    } else {
        let mut ch = CharacterLookSpec {
            color_id: "sunny".to_string(),
            ..Default::default()
        };
        if is_head {
            ch.head = if low.contains("snowman") {
                "head-snowman".into()
            } else if low.contains("gingerbread") {
                "head-gingerbread".into()
            } else if low.contains("penguin") {
                "head-penguin".into()
            } else if low.contains("turkey") {
                "head-turkey".into()
            } else {
                "head-pumpkin".into()
            };
            focus_head = true;
        }
        if low.contains("beanie") {
            ch.hat = "hat-beanie".into();
            focus_head = true;
        } else if low.contains("cap") && !low.contains("cape") {
            ch.hat = "hat-cap".into();
            focus_head = true;
        } else if low.contains("visor") {
            ch.hat = "hat-visor".into();
            focus_head = true;
        } else if low.contains("top hat") {
            ch.hat = "hat-tophat".into();
            focus_head = true;
        } else if low.contains("wizard") {
            ch.hat = "hat-wizard".into();
            focus_head = true;
        } else if low.contains("crown") {
            ch.hat = "hat-crown".into();
            focus_head = true;
        } else if low.contains("horn") {
            ch.hat = "hat-horns".into();
            focus_head = true;
        } else if low.contains("rabbit") || low.contains("bunny") || pid.contains("hat-ears") {
            ch.hat = "hat-ears".into();
            focus_head = true;
        }
        if low.contains("santa hat") {
            ch.extras.push("extra-santa-hat".into());
            focus_head = true;
        }
        if low.contains("elf hat") {
            ch.extras.push("extra-elf-hat".into());
            focus_head = true;
        }
        if low.contains("antler") {
            ch.extras.push("extra-antlers".into());
            focus_head = true;
        }
        if low.contains("halo") {
            ch.extras.push("extra-halo".into());
            focus_head = true;
        }
        if low.contains("headphone") {
            ch.extras.push("extra-headphones".into());
            focus_head = true;
        }
        if low.contains("glass") || low.contains("shade") {
            ch.extras.push("extra-glasses".into());
            focus_head = true;
        }
        if low.contains("cigar") {
            ch.extras.push("extra-cigar".into());
            focus_head = true;
        }
        if low.contains("scarf") {
            ch.extras.push("extra-scarf".into());
        }
        if low.contains("bow tie") || low.contains("bowtie") {
            ch.extras.push("extra-bowtie".into());
        }
        if low.contains("medal") {
            ch.extras.push("extra-medal".into());
        }
        if low.contains("hoodie") {
            ch.shirt = "shirt-hoodie".into();
        } else if low.contains("hockey") || low.contains("jersey") {
            ch.shirt = "shirt-hockey".into();
        } else if low.contains("t-shirt") || low.contains("shirt") {
            ch.shirt = "shirt-tee".into();
        }
        if low.contains("jeans") {
            ch.pants = "pants-jeans".into();
        } else if low.contains("track") {
            ch.pants = "pants-tracksuit".into();
        } else if low.contains("shorts") {
            ch.pants = "pants-shorts".into();
        }
        if low.contains("sneaker") {
            ch.shoes = "shoes-sneakers".into();
        } else if low.contains("skate") {
            ch.shoes = "shoes-skates".into();
        } else if low.contains("boots") {
            ch.shoes = "shoes-boots".into();
        }
        if low.contains("mitten") || low.contains("glove") {
            ch.gloves = "gloves-mittens".into();
        }

        let (bc, ac, blc) = roster_linear_palette("sunny", name);
        build_standard_character(&mut scene, Mat4::rotate_y(yaw), &ch, bc, ac, blc, false, t);
    }

    let (mn, mx) = scene.bounds();
    let (size, center) = if focus_head {
        // Close-up framing on head & hat (`costumes/framing.ts` parity!)
        let c = Vec3::new(0.0, 1.18, 0.0);
        let s = Vec3::new(1.05, 1.05, 1.05);
        (s, c)
    } else {
        (mx.sub(mn), mn.add(mx).scale(0.5))
    };
    let aspect = w as f32 / h.max(1) as f32;
    let fov = 35.0_f32.to_radians();
    let tan_half = (fov * 0.5).tan();
    let dist = ((size.y.max(size.x / aspect)) / (2.0 * tan_half)) * 1.18 + size.z * 0.5;
    let eye = Vec3::new(center.x, center.y + 0.08, dist.max(1.8));
    let view = Mat4::look_at(eye, center, Vec3::new(0.0, 1.0, 0.0));
    let proj = Mat4::perspective(fov, aspect, 0.1, 30.0);

    rasterize_scene(&scene, view, proj, &mut px, w, h);
    apply_edge_aa(&mut px, w, h);
    Some(px)
}

// ── Tawkathon Snowdrift Champion 3D Models & Portraits (50 Champions) ───────

const CHAMPION_SKIN_GLBS: [&str; 50] = [
    "crownfall/skins/cinderfox_fox.glb",
    "crownfall/skins/shadepaw_cat.glb",
    "crownfall/skins/runewisp_robot.glb",
    "crownfall/skins/thornhide_golem.glb",
    "crownfall/skins/medidrone.glb",
    "crownfall/skins/voltkit_squirrel.glb",
    "crownfall/skins/frosty.glb",
    "crownfall/skins/sunhound_wolf.glb",
    "crownfall/skins/mechashark.glb",
    "crownfall/skins/inksplash.glb",
    "crownfall/skins/flintfinch_meatboy.glb",
    "crownfall/skins/hookbill_squid_pirate.glb",
    "crownfall/skins/nightfang.glb",
    "crownfall/skins/duskquill_kera.glb",
    "crownfall/skins/voltbun.glb",
    "crownfall/skins/flutterbell.glb",
    "crownfall/skins/lavahound.glb",
    "crownfall/skins/morserbot.glb",
    "crownfall/skins/miretoad_warrior.glb",
    "crownfall/skins/starweaver_jellyfish.glb",
    "crownfall/skins/skygriff.glb",
    "crownfall/skins/rexbone.glb",
    "crownfall/skins/sootwhisker_rocket.glb",
    "crownfall/skins/borealis_elk.glb",
    "crownfall/skins/nightlynx_ninja.glb",
    "crownfall/skins/anvilbear.glb",
    "crownfall/skins/rimebull_minotaur.glb",
    "crownfall/skins/gritfang_turtle.glb",
    "crownfall/skins/detecpanda.glb",
    "crownfall/skins/hexgnome.glb",
    "crownfall/skins/steampango.glb",
    "crownfall/skins/snapjaws_raccoon.glb",
    "crownfall/skins/buzzzbear.glb",
    "crownfall/skins/cluckblade.glb",
    "crownfall/skins/glassveil_chameleon.glb",
    "crownfall/skins/micpigeon.glb",
    "crownfall/skins/mantisnip.glb",
    "crownfall/skins/bombabeetle.glb",
    "crownfall/skins/whipviper.glb",
    "crownfall/skins/loommoth_luna.glb",
    "crownfall/skins/clockowl_watcher.glb",
    "crownfall/skins/spitjet_bigfish.glb",
    "crownfall/skins/pebblepop_penguin.glb",
    "crownfall/skins/snapclaw_crabulb.glb",
    "crownfall/skins/puffguard_fishie.glb",
    "crownfall/skins/scrapclaw_golem.glb",
    "crownfall/skins/tuskram_mammoth.glb",
    "crownfall/skins/hamchime.glb",
    "crownfall/skins/salabloom.glb",
    "crownfall/skins/portalduck.glb",
];

fn tawkathon_assets_dir() -> Option<std::path::PathBuf> {
    static DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Ok(env_dir) = std::env::var("TAWKATHON_ASSETS_DIR") {
            let p = std::path::PathBuf::from(env_dir);
            if p.join("crownfall").is_dir() {
                return Some(p);
            }
        }
        let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let candidates = [
            manifest.join("../../../../apps/tawkathon-native/assets"),
        ];
        for c in candidates {
            if c.join("crownfall").is_dir() {
                return Some(c);
            }
        }
        None
    })
    .clone()
}

/// Resolves the `file://` PNG portrait URL for any of the 50 Snowdrift champions
/// (`grey = true` returns the desaturated `_grey.png` portrait for banned/locked tiles).
pub fn champion_portrait_url(champ: usize, grey: bool) -> Option<String> {
    let dir = tawkathon_assets_dir()?;
    let idx = champ % tawks_games::party_client::CHAMPIONS.len();
    let slug = tawks_games::party_client::CHAMPIONS[idx].to_ascii_lowercase();
    let suffix = if grey { "_grey.png" } else { ".png" };
    let primary = dir.join("crownfall/portraits").join(format!("{slug}{suffix}"));
    if primary.is_file() {
        return Some(format!("file://{}", primary.display()));
    }
    let fallback_slug = match slug.as_str() {
        "hexgnome" => "vesperwing",
        "runebot" => "runewisp",
        "meatboy" => "flintfinch",
        "krakbeard" => "hookbill",
        "foxbow" => "duskquill",
        _ => "cinderfox",
    };
    let fb = dir
        .join("crownfall/portraits")
        .join(format!("{fallback_slug}{suffix}"));
    if fb.is_file() {
        Some(format!("file://{}", fb.display()))
    } else {
        None
    }
}

fn cached_champion_glb(champ: usize) -> Option<Arc<GlbAsset>> {
    static CACHE: OnceLock<Mutex<HashMap<usize, Option<Arc<GlbAsset>>>>> = OnceLock::new();
    let idx = champ % CHAMPION_SKIN_GLBS.len();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = map.lock() {
        if let Some(hit) = g.get(&idx) {
            return hit.clone();
        }
    }
    let loaded = tawkathon_assets_dir().and_then(|dir| {
        let p = dir.join(CHAMPION_SKIN_GLBS[idx]);
        let bytes = std::fs::read(&p).ok()?;
        parse_glb(&bytes).map(Arc::new)
    });
    if let Ok(mut g) = map.lock() {
        // Keep cache bounded so browsing all 50 champions stays lightweight in RAM.
        if g.len() >= 16 {
            g.clear();
        }
        g.insert(idx, loaded.clone());
    }
    loaded
}

/// Renders one of the 50 Tawkathon Snowdrift champions in real 3D from its sculpted `.glb`
/// on a dark League-style hextech pedestal stage with accent spotlight & turntable spin.
pub fn render_champion_glb_rgba(
    champ: usize,
    w: u32,
    h: u32,
    yaw_offset: f32,
    t: f32,
    accent_rgb: [u8; 3],
) -> Vec<u8> {
    let w = w.max(1);
    let h = h.max(1);
    let mut px = vec![0u8; (w * h * 4) as usize];

    // 1. Dark League obsidian-hextech radial spotlight background
    let ar = accent_rgb[0] as f32;
    let ag = accent_rgb[1] as f32;
    let ab = accent_rgb[2] as f32;
    for y in 0..h {
        let ny = y as f32 / h as f32;
        for x in 0..w {
            let nx = x as f32 / w as f32;
            let dx = (nx - 0.5) * 1.6;
            let dy = (ny - 0.44) * 1.7;
            let dist = (dx * dx + dy * dy).sqrt();
            let glow = (1.0 - dist).clamp(0.0, 1.0).powf(2.2);
            let floor_glow = if ny > 0.68 {
                let fy = ((ny - 0.68) / 0.32).clamp(0.0, 1.0);
                let fx = (1.0 - ((nx - 0.5) * 2.4).abs()).clamp(0.0, 1.0);
                fy * fx * 0.22
            } else {
                0.0
            };
            let base_r = 10.0 + (1.0 - ny) * 8.0 + glow * ar * 0.24 + floor_glow * ar * 0.35;
            let base_g = 14.0 + (1.0 - ny) * 12.0 + glow * ag * 0.24 + floor_glow * ag * 0.35;
            let base_b = 24.0 + (1.0 - ny) * 18.0 + glow * ab * 0.28 + floor_glow * ab * 0.40;
            let i = ((y * w + x) * 4) as usize;
            px[i] = base_r.clamp(0.0, 255.0) as u8;
            px[i + 1] = base_g.clamp(0.0, 255.0) as u8;
            px[i + 2] = base_b.clamp(0.0, 255.0) as u8;
            px[i + 3] = 255;
        }
    }

    let mut scene = Scene3D::default();

    // 2. Hextech circular pedestal disc + gold trim ring at y = 0
    let (pv, pi) = gen_cylinder(0.88, 0.96, 0.08, 28, false, 0.0, 2.0 * PI);
    scene.push_transformed(
        &pv,
        &pi,
        Mat4::translate(Vec3::new(0.0, -0.04, 0.0)),
        Material::ToonColor(hex_to_linear("#162033", [0.06, 0.09, 0.16])),
        false,
    );
    let (rv, ri) = gen_torus(0.92, 0.022, 6, 32, 2.0 * PI);
    scene.push_transformed(
        &rv,
        &ri,
        Mat4::from_trs(
            Vec3::new(0.0, 0.005, 0.0),
            Quat::from_euler_xyz(PI * 0.5, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 1.0),
        ),
        Material::ToonColor([
            (accent_rgb[0] as f32 / 255.0).powf(2.2),
            (accent_rgb[1] as f32 / 255.0).powf(2.2),
            (accent_rgb[2] as f32 / 255.0).powf(2.2),
        ]),
        false,
    );

    // 3. Evaluate sculpted champion GLB normalized cleanly onto the pedestal
    let yaw = yaw_offset + (t * 0.55).sin() * 0.28;
    let bob = (t * 2.1).sin() * 0.025;
    if let Some(asset) = cached_champion_glb(champ) {
        let eval = asset.evaluate(t, false, None, false);
        let dim = eval.max.sub(eval.min);
        let max_horiz = dim.x.max(dim.z).max(1e-3);
        let scale = (1.68 / dim.y.max(1e-3)).min(1.68 / max_horiz);
        let cx = (eval.min.x + eval.max.x) * 0.5;
        let cz = (eval.min.z + eval.max.z) * 0.5;
        let root = Mat4::from_trs(
            Vec3::new(0.0, 0.02 + bob, 0.0),
            Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw),
            Vec3::new(1.0, 1.0, 1.0),
        );
        let norm_xf = root.mul(Mat4::from_trs(
            Vec3::new(-cx * scale, -eval.min.y * scale, -cz * scale),
            Quat::IDENTITY,
            Vec3::new(scale, scale, scale),
        ));
        for m in eval.meshes {
            scene.push_transformed(&m.verts, &m.indices, norm_xf, m.mat, false);
        }
    } else {
        // Fallback crystal totem if assets dir unavailable (offline CI)
        let (cv, ci) = gen_cylinder(0.02, 0.42, 1.25, 6, false, 0.0, 2.0 * PI);
        scene.push_transformed(
            &cv,
            &ci,
            Mat4::from_trs(
                Vec3::new(0.0, 0.72 + bob, 0.0),
                Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw),
                Vec3::new(1.0, 1.0, 1.0),
            ),
            Material::ToonColor([
                (accent_rgb[0] as f32 / 255.0).powf(2.2),
                (accent_rgb[1] as f32 / 255.0).powf(2.2),
                (accent_rgb[2] as f32 / 255.0).powf(2.2),
            ]),
            false,
        );
    }

    let aspect = w as f32 / h as f32;
    let fov = 34.0_f32.to_radians();
    let eye = Vec3::new(0.0, 1.22, 3.65);
    let target = Vec3::new(0.0, 0.80, 0.0);
    let view = Mat4::look_at(eye, target, Vec3::new(0.0, 1.0, 0.0));
    let proj = Mat4::perspective(fov, aspect, 0.1, 30.0);

    rasterize_scene(&scene, view, proj, &mut px, w, h);
    apply_edge_aa(&mut px, w, h);
    px
}
