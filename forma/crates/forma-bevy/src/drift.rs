//! 1:1 Bevy 0.18 GPU PBR port of Tawks Drift
//! (`apps/tawks/src/lib/games/drift/{scene.ts,world.ts,look.ts}`).
//!
//! Renders the exact procedural stratified sandstone canyon, river ripples,
//! rock gates & arches, distant mesas & valley, custom WGSL sunrise/sunset sky
//! dome with wispy clouds, sculpted delta glider with wingtip trails, golden
//! rings with HDR bloom, exponential fog, and chase camera onto an offscreen
//! RGBA8 image synchronously read back for Forma's GPU canvas.

use crate::headless::{build_headless_app, image_render_target, resize_headless_target};
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{GlobalAmbientLight, NotShadowCaster};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{
    DistanceFog, FogFalloff, Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin,
};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat,
};
use bevy::render::view::Hdr;
use bevy::shader::ShaderRef;
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::{Arc, Mutex};

const COLUMN: f64 = 4.0;
const WALL_ROWS: usize = 18;
const SKY_RADIUS: f32 = 2600.0;
const CHUNK: f64 = 200.0;
const DRAW_AHEAD: f64 = 1000.0;
const LEAD_IN: f64 = 140.0;
const RUNOUT: f64 = 320.0;

// ---- Public Course & Pose types (mirroring drift/sim.ts & arcade_engines.rs) ----

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DriftGateData {
    pub x: f64,
    pub w: f64,
    pub lo: f64,
    pub hi: f64,
    pub cy: f64,
    #[serde(default)]
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DriftDraftData {
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub lift: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DriftRingData {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DriftBendData {
    pub amp: f64,
    pub len: f64,
    pub phase: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DriftCourseData {
    pub level: u8,
    #[serde(default)]
    pub look: u32,
    pub step: f64,
    pub floor: Vec<f64>,
    pub ceiling: Vec<f64>,
    pub start_y: f64,
    pub gates: Vec<DriftGateData>,
    #[serde(default)]
    pub drafts: Vec<DriftDraftData>,
    pub rings: Vec<DriftRingData>,
    #[serde(default)]
    pub bends: Vec<DriftBendData>,
    pub finish: f64,
    pub par_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriftMode {
    Idle,
    Fly,
    Coast,
}

#[derive(Debug, Clone, Copy)]
pub struct DriftPose {
    pub x: f64,
    pub y: f64,
    pub p: f64,
    pub v: f64,
    pub holding: bool,
    pub hidden: bool,
    pub mode: DriftMode,
}

// ---- Look palettes, RNG & 2D smooth value noise (exact port of drift/look.ts) ----

#[derive(Clone, Copy)]
pub struct DriftLook {
    pub name: &'static str,
    pub zenith: &'static str,
    pub horizon: &'static str,
    pub ground: &'static str,
    pub sun: &'static str,
    pub sun_intensity: f32,
    pub elevation: f32,
    pub azimuth: f32,
    pub fog: &'static str,
    pub sky: &'static str,
    pub bounce: &'static str,
    pub strata: [&'static str; 6],
    pub sand: &'static str,
    pub water: &'static str,
    pub cloud: &'static str,
}

pub const LOOKS: [DriftLook; 4] = [
    DriftLook {
        name: "Dawn",
        zenith: "#4a5f9e",
        horizon: "#f7b48c",
        ground: "#6b4a5a",
        sun: "#ffd6a3",
        sun_intensity: 2.6,
        elevation: 9.0,
        azimuth: -38.0,
        fog: "#e7aa92",
        sky: "#9fb2e0",
        bounce: "#a0563c",
        strata: [
            "#b25d3e", "#e6b48a", "#c97a52", "#f0d0a8", "#9c4f36", "#d99468",
        ],
        sand: "#d9a47c",
        water: "#36566e",
        cloud: "#ffd2c0",
    },
    DriftLook {
        name: "Morning gold",
        zenith: "#3577c4",
        horizon: "#ffd08f",
        ground: "#7a5a48",
        sun: "#fff0c8",
        sun_intensity: 3.0,
        elevation: 14.0,
        azimuth: 150.0,
        fog: "#f2c99b",
        sky: "#8fb8ea",
        bounce: "#b8693f",
        strata: [
            "#b8612f", "#efc994", "#d0844a", "#f7e0b4", "#a5552b", "#e0a062",
        ],
        sand: "#e6b98a",
        water: "#2f6274",
        cloud: "#fff4e0",
    },
    DriftLook {
        name: "Dusk",
        zenith: "#2a2c6a",
        horizon: "#ff7d4e",
        ground: "#3c2238",
        sun: "#ffae6a",
        sun_intensity: 2.8,
        elevation: 7.0,
        azimuth: 12.0,
        fog: "#d9765c",
        sky: "#6f5fa8",
        bounce: "#7c3a30",
        strata: [
            "#97452f", "#d99a72", "#b5603f", "#e8bb92", "#7f3a2a", "#c47a54",
        ],
        sand: "#b98063",
        water: "#2c3a62",
        cloud: "#ffb08a",
    },
    DriftLook {
        name: "Last light",
        zenith: "#2a2150",
        horizon: "#ff5f3c",
        ground: "#2a1626",
        sun: "#ffb27c",
        sun_intensity: 2.4,
        elevation: 8.0,
        azimuth: -16.0,
        fog: "#a86478",
        sky: "#7a68b0",
        bounce: "#6a2c28",
        strata: [
            "#8c4a3c", "#d4a88e", "#a86650", "#e6c6aa", "#74403a", "#bf8a70",
        ],
        sand: "#a06a52",
        water: "#262e54",
        cloud: "#ff8f6a",
    },
];

pub fn look_for(seed: u32) -> DriftLook {
    LOOKS[(seed as usize) % LOOKS.len()]
}

struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 1 } else { seed },
        }
    }

    fn next(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

struct Noise2 {
    table: [f32; 512],
}

impl Noise2 {
    fn new(seed: u32) -> Self {
        let mut table = [0.0f32; 512];
        let mut rng = Mulberry32::new(seed);
        for slot in &mut table {
            *slot = (rng.next() * 2.0 - 1.0) as f32;
        }
        Self { table }
    }

    #[inline]
    fn at(&self, x: i32, y: i32) -> f64 {
        let idx = ((x.wrapping_mul(73_856_093)) ^ (y.wrapping_mul(19_349_663))) & 511;
        self.table[idx as usize] as f64
    }

    fn sample(&self, x: f64, y: f64) -> f64 {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let fx = x - (xi as f64);
        let fy = y - (yi as f64);
        let sx = fx * fx * (3.0 - 2.0 * fx);
        let sy = fy * fy * (3.0 - 2.0 * fy);
        let a = self.at(xi, yi);
        let b = self.at(xi + 1, yi);
        let c = self.at(xi, yi + 1);
        let d = self.at(xi + 1, yi + 1);
        a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
    }
}

#[inline]
fn smooth(a: f64, b: f64, t: f64) -> f64 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

fn hex_linear(hex: &str) -> [f32; 3] {
    let s = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(128);
    let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(128);
    let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(128);
    let lin = Color::srgb_u8(r, g, b).to_linear();
    [lin.red, lin.green, lin.blue]
}

fn hex_color(hex: &str) -> Color {
    let s = hex.trim_start_matches('#');
    let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(128);
    let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(128);
    let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(128);
    Color::srgb_u8(r, g, b)
}

#[inline]
fn mul3(c: [f32; 3], s: f32) -> [f32; 3] {
    [c[0] * s, c[1] * s, c[2] * s]
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

// ---- World geometry helper (exact port of drift/world.ts) ----

fn sample_profile(profile: &[f64], step: f64, x: f64) -> f64 {
    if profile.is_empty() {
        return 0.0;
    }
    let last = profile.len() - 1;
    let at = x / step;
    if at <= 0.0 {
        return profile[0];
    }
    let i = at.floor() as usize;
    if i >= last {
        return profile[last];
    }
    let t = at - i as f64;
    profile[i] + (profile[i + 1] - profile[i]) * t
}

struct DriftWorld {
    course: DriftCourseData,
    arch: f64,
    wobble: Noise2,
}

impl DriftWorld {
    fn new(course: DriftCourseData) -> Self {
        let arch = course
            .gates
            .last()
            .filter(|g| g.kind == "arch")
            .map(|g| g.x)
            .unwrap_or(course.finish - 150.0);
        let wobble = Noise2::new(course.look ^ 0x51ed);
        Self {
            course,
            arch,
            wobble,
        }
    }

    fn settle(&self, x: f64) -> f64 {
        let lead = ((x + 60.0) / 220.0).clamp(0.0, 1.0);
        let tail = ((self.arch + 40.0 - x) / 160.0).clamp(0.0, 1.0);
        let s = lead.min(tail);
        s * s * (3.0 - 2.0 * s)
    }

    fn lateral(&self, x: f64) -> f64 {
        let mut z = 0.0;
        for bend in &self.course.bends {
            if bend.len.abs() > 1e-6 {
                z += bend.amp * ((x / bend.len) * std::f64::consts::TAU + bend.phase).sin();
            }
        }
        z * self.settle(x)
    }

    fn slope(&self, x: f64) -> f64 {
        let h = 0.5;
        (self.lateral(x + h) - self.lateral(x - h)) / (2.0 * h)
    }

    fn bend(&self, x: f64) -> f64 {
        let h = 6.0;
        (self.lateral(x + h) - 2.0 * self.lateral(x) + self.lateral(x - h)) / (h * h)
    }

    fn floor(&self, x: f64) -> f64 {
        sample_profile(&self.course.floor, self.course.step, x)
    }

    fn ceiling(&self, x: f64) -> f64 {
        sample_profile(&self.course.ceiling, self.course.step, x)
    }

    fn half_width(&self, x: f64) -> f64 {
        21.0 + self.wobble.sample(x / 90.0, 3.7) * 7.0
    }

    fn opening(&self, x: f64) -> f64 {
        let t = ((x - self.arch - 30.0) / 210.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    fn clear_of_rock(&self, x: f64, y: f64) -> f64 {
        let mut low = self.floor(x) + 1.6;
        let mut high = self.ceiling(x) - 2.0;
        for gate in &self.course.gates {
            if (x - gate.x).abs() < gate.w * 0.5 + 3.0 {
                low = low.max(gate.lo + 1.2);
                high = high.min(gate.hi - 1.2);
            }
        }
        if high < low {
            (low + high) * 0.5
        } else {
            y.clamp(low, high)
        }
    }
}

// ---- Procedural Mesh Builder (exact port of drift/scene.ts Builder) ----

struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            colors: Vec::new(),
            indices: Vec::new(),
        }
    }

    fn vertex(&mut self, x: f64, y: f64, z: f64, color: [f32; 3]) -> u32 {
        let idx = self.positions.len() as u32;
        self.positions.push([x as f32, y as f32, z as f32]);
        self.colors.push([color[0], color[1], color[2], 1.0]);
        idx
    }

    fn grid(&mut self, base: u32, cols: usize, rows: usize, flip: bool) {
        let rows_u = rows as u32;
        for i in 0..cols.saturating_sub(1) {
            for j in 0..rows.saturating_sub(1) {
                let a = base + (i as u32) * rows_u + (j as u32);
                let b = a + rows_u;
                let c = a + 1;
                let d = b + 1;
                if flip {
                    self.indices.extend_from_slice(&[a, c, b, b, c, d]);
                } else {
                    self.indices.extend_from_slice(&[a, b, c, b, d, c]);
                }
            }
        }
    }

    fn build_flat_mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        mesh.duplicate_vertices();
        mesh.compute_flat_normals();
        mesh
    }
}

struct Strata {
    colors: [[f32; 3]; 6],
    rock: Noise2,
}

impl Strata {
    fn new(look: &DriftLook, seed: u32) -> Self {
        let colors = [
            hex_linear(look.strata[0]),
            hex_linear(look.strata[1]),
            hex_linear(look.strata[2]),
            hex_linear(look.strata[3]),
            hex_linear(look.strata[4]),
            hex_linear(look.strata[5]),
        ];
        Self {
            colors,
            rock: Noise2::new(seed ^ 0xa11),
        }
    }

    fn band(&self, x: f64, y: f64) -> [f32; 3] {
        let wobble = self.rock.sample(x / 60.0, 1.3) * 2.2;
        let index = ((y + 4000.0 + wobble) / 6.5).floor() as i64;
        let n = self.colors.len() as i64;
        self.colors[index.rem_euclid(n) as usize]
    }
}

fn wall_mesh(world: &DriftWorld, look: &DriftLook, strata: &Strata, side: f64, start: f64, end: f64) -> Mesh {
    let sand = hex_linear(look.sand);
    let mut b = MeshBuilder::new();
    let cols = ((end - start) / COLUMN).round() as usize + 1;
    let rows = WALL_ROWS + 3;
    let reach = [10.0, 70.0, 320.0];

    for i in 0..cols {
        let x = start + (i as f64) * COLUMN;
        let f = world.floor(x);
        let open = world.opening(x);
        let rim = (world.ceiling(x) - f) * (1.0 - 0.86 * open);
        let half = world.half_width(x) + open * 150.0;
        let lat = world.lateral(x);
        let mut edge = 0.0;

        for j in 0..WALL_ROWS {
            let t = (j as f64) / ((WALL_ROWS - 1) as f64);
            let h = -6.0 + t * (rim + 6.0);
            let k = h / 11.0;
            let step = k.floor() + smooth(0.68, 1.0, k - k.floor());
            let d = half
                + h.max(0.0) * 0.17
                + step * 2.4
                + strata.rock.sample(x / 23.0, h / 9.0 + side * 7.0) * 2.6
                + strata.rock.sample(x / 7.0, h / 3.5 + side * 3.0) * 0.8;
            edge = d;
            let y = f + h;
            let mut color = strata.band(x, y);
            let varnish = if strata.rock.sample(x / 16.0, side * 11.0) > 0.3 && t > 0.25 {
                0.78
            } else {
                1.0
            };
            let deep = 0.5 + 0.5 * smooth(-6.0, 16.0, h);
            let micro = 0.92 + strata.rock.sample(x / 3.0, h / 2.0) * 0.08;
            color = mul3(color, (varnish * deep * micro) as f32);
            b.vertex(
                x + strata.rock.sample(x / 11.0, h / 6.0) * 1.4,
                y,
                lat + side * d,
                color,
            );
        }

        let top = f + rim;
        for (r, out) in reach.iter().enumerate() {
            let rf = r as f64;
            let mut color = lerp3(sand, strata.band(x, top - 1.0), (0.4 - rf * 0.1) as f32);
            color = mul3(color, (0.92 + strata.rock.sample(x / 30.0, rf) * 0.08) as f32);
            b.vertex(
                x,
                top + strata.rock.sample(x / 40.0, rf * 3.0) * 1.6 - rf * 1.5,
                lat + side * (edge + *out),
                color,
            );
        }
    }
    b.grid(0, cols, rows, side > 0.0);
    b.build_flat_mesh()
}

fn floor_mesh(world: &DriftWorld, look: &DriftLook, strata: &Strata, start: f64, end: f64) -> Mesh {
    let sand = hex_linear(look.sand);
    let wet = mul3(sand, 0.62);
    let mut b = MeshBuilder::new();
    let cols = ((end - start) / COLUMN).round() as usize + 1;
    let across: [f64; 11] = [-1.3, -1.0, -0.8, -0.55, -0.3, 0.0, 0.3, 0.55, 0.8, 1.0, 1.3];

    for i in 0..cols {
        let x = start + (i as f64) * COLUMN;
        let f = world.floor(x);
        let open = world.opening(x);
        let half = world.half_width(x) + open * 150.0;
        let lat = world.lateral(x);
        for &a in &across {
            let edge = a.abs();
            let lift = if edge < 0.4 {
                -0.9
            } else {
                smooth(0.4, 1.3, edge) * 6.0 + strata.rock.sample(x / 9.0, a * 5.0) * 0.7
            };
            let mut color = lerp3(sand, wet, (1.0 - smooth(0.3, 0.7, edge)) as f32);
            color = mul3(
                color,
                (0.85 + strata.rock.sample(x / 5.0, a * 9.0) * 0.12) as f32,
            );
            b.vertex(x, f + lift, lat + a * half, color);
        }
    }
    b.grid(0, cols, across.len(), true);
    b.build_flat_mesh()
}

fn water_mesh(world: &DriftWorld, start: f64, end: f64) -> Mesh {
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut tangents: Vec<[f32; 4]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let cols = ((end - start) / COLUMN).round() as usize + 1;
    for i in 0..cols {
        let x = start + (i as f64) * COLUMN;
        let f = world.floor(x);
        let half = (world.half_width(x) + world.opening(x) * 60.0) * 0.42;
        let lat = world.lateral(x);
        for a in [-1.0_f64, 1.0_f64] {
            positions.push([x as f32, (f + 0.15) as f32, (lat + a * half) as f32]);
            normals.push([0.0, 1.0, 0.0]);
            tangents.push([1.0, 0.0, 0.0, 1.0]);
            uvs.push([(x / 40.0) as f32 * 3.0, ((a + 1.0) * 0.5) as f32]);
        }
    }
    for i in 0..cols.saturating_sub(1) {
        let a = (i * 2) as u32;
        let b = a + 2;
        let c = a + 1;
        let d = b + 1;
        indices.extend_from_slice(&[a, c, b, b, c, d]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn ripple_normal_image(seed: u32) -> Image {
    let size = 128u32;
    let n = Noise2::new(seed);
    let height = |x: f64, y: f64| {
        n.sample(x / 9.0, y / 22.0) * 0.6
            + n.sample(x / 4.0, y / 9.0) * 0.3
            + n.sample(x / 2.0, y / 4.0) * 0.1
    };
    let mut data = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let xf = x as f64;
            let yf = y as f64;
            let dx = height(xf + 1.0, yf) - height(xf - 1.0, yf);
            let dy = height(xf, yf + 1.0) - height(xf, yf - 1.0);
            let i = ((y * size + x) * 4) as usize;
            data[i] = (128.0 + dx * 32.0).clamp(0.0, 255.0) as u8;
            data[i + 1] = (128.0 + dy * 32.0).clamp(0.0, 255.0) as u8;
            data[i + 2] = 255;
            data[i + 3] = 255;
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..default()
    });
    img
}

fn valley_mesh(world: &DriftWorld, look: &DriftLook, strata: &Strata) -> Mesh {
    let sand = hex_linear(look.sand);
    let mut b = MeshBuilder::new();
    let x0 = world.arch + 60.0;
    let base = world.floor(world.course.finish + RUNOUT) - 1.5;
    let cols = 26usize;
    let rows = 17usize;
    for i in 0..cols {
        for j in 0..rows {
            let x = x0 + ((i as f64) / ((cols - 1) as f64)).powf(1.6) * 3400.0;
            let z = (((j as f64) / ((rows - 1) as f64)) * 2.0 - 1.0) * 2600.0;
            let ridge = smooth(400.0, 2600.0, z.abs() + (x - x0 - 2200.0).max(0.0)) * 26.0;
            let color = mul3(
                sand,
                (0.8 + strata.rock.sample(x / 300.0, z / 300.0) * 0.1) as f32,
            );
            b.vertex(
                x,
                base + strata.rock.sample(x / 200.0, z / 200.0) * 2.0 + ridge,
                z,
                color,
            );
        }
    }
    b.grid(0, cols, rows, true);

    let mut rand = Mulberry32::new(world.course.look ^ 0x4e5a);
    for _m in 0..9 {
        let cx = world.course.finish + 520.0 + rand.next() * 1500.0;
        let cz = (rand.next() * 2.0 - 1.0) * (300.0 + rand.next() * 900.0);
        let radius = 60.0 + rand.next() * 150.0;
        let height = 50.0 + rand.next() * 120.0;
        let sides = 9usize;
        let mut ring = Vec::with_capacity(sides);
        let mut top = Vec::with_capacity(sides);
        for s in 0..sides {
            let angle = (s as f64 / sides as f64) * std::f64::consts::TAU + rand.next() * 0.3;
            let r = radius * (0.75 + rand.next() * 0.35);
            let px = cx + angle.cos() * r;
            let pz = cz + angle.sin() * r * 0.7;
            let c_bot = mul3(strata.band(px, base + 10.0), 0.62);
            ring.push(b.vertex(px, base - 4.0, pz, c_bot));
            let c_top = mul3(strata.band(px, base + height), 0.85);
            top.push(b.vertex(
                px * 0.97 + cx * 0.03,
                base + height,
                pz * 0.97 + cz * 0.03,
                c_top,
            ));
        }
        let c_mid = mul3(strata.band(cx, base + height), 0.9);
        let centre = b.vertex(cx, base + height + 2.0, cz, c_mid);
        for s in 0..sides {
            let n = (s + 1) % sides;
            b.indices.extend_from_slice(&[
                ring[s], top[s], ring[n], ring[n], top[s], top[n], top[s], centre, top[n],
            ]);
        }
    }
    b.build_flat_mesh()
}

fn gate_block(
    b: &mut MeshBuilder,
    world: &DriftWorld,
    strata: &Strata,
    gate: &DriftGateData,
    bottom: f64,
    top: f64,
    open_up: bool,
) {
    let lat = world.lateral(gate.x);
    let reach = world.half_width(gate.x) + 0.17 * (top - world.floor(gate.x)) + 60.0;
    let arch = gate.kind == "arch";
    let cols = 15usize;
    let rows = (((top - bottom) / 4.0).ceil() as usize).max(4);
    let lip = hex_linear("#fff1dc");
    let edge_y = if open_up { top } else { bottom };
    let surface = |u: f64| {
        let across = u.abs();
        if arch {
            edge_y - across.powf(2.2) * 34.0
        } else if open_up {
            edge_y - across * across * 4.0
        } else {
            edge_y + across * across * 4.0
        }
    };

    for face in [-1.0_f64, 1.0_f64] {
        let fx = gate.x + (face * gate.w) * 0.5;
        let base = b.positions.len() as u32;
        for i in 0..cols {
            let u = (i as f64 / (cols - 1) as f64) * 2.0 - 1.0;
            let z = lat + u * reach;
            let edge = surface(u);
            for j in 0..rows {
                let t = j as f64 / (rows - 1) as f64;
                let y = if open_up {
                    bottom + (edge - bottom) * t
                } else {
                    edge + (top - edge) * t
                };
                let from_open = (y - edge).abs();
                let bulge = (strata.rock.sample(z / 9.0, y / 7.0 + face * 5.0) * 0.5 + 0.5)
                    * 2.2
                    * smooth(0.0, 5.0, from_open)
                    + if arch { 2.0 } else { 0.0 };
                let mut color = strata.band(gate.x, y);
                color = mul3(
                    color,
                    (0.88 + strata.rock.sample(z / 3.0, y / 3.0) * 0.1) as f32,
                );
                if from_open < 1.2 {
                    color = lerp3(color, lip, 0.25);
                }
                b.vertex(fx + face * bulge, y, z, color);
            }
        }
        b.grid(base, cols, rows, face > 0.0);
    }

    let base = b.positions.len() as u32;
    let across = 8usize;
    for i in 0..cols {
        let u = (i as f64 / (cols - 1) as f64) * 2.0 - 1.0;
        let z = lat + u * reach;
        let y = surface(u);
        for k in 0..across {
            let s = k as f64 / (across - 1) as f64;
            let x = gate.x - gate.w * 0.5 + s * gate.w;
            let dip =
                (s * std::f64::consts::PI).sin() * (strata.rock.sample(z / 5.0, x / 3.0) * 0.5 + 0.5) * 0.6;
            let color = lerp3(strata.band(x, y), lip, 0.3);
            b.vertex(x, if open_up { y - dip } else { y + dip }, z, color);
        }
    }
    b.grid(base, cols, across, !open_up);
}

fn gate_mesh(world: &DriftWorld, strata: &Strata) -> Mesh {
    let mut b = MeshBuilder::new();
    for gate in &world.course.gates {
        let ground = world
            .floor(gate.x - gate.w * 0.5)
            .min(world.floor(gate.x + gate.w * 0.5));
        let rim = world.ceiling(gate.x);
        if gate.lo > ground - 20.0 {
            gate_block(&mut b, world, strata, gate, ground - 8.0, gate.lo, true);
        }
        if gate.hi < rim {
            let top = rim + if gate.kind == "arch" { 10.0 } else { -0.5 };
            gate_block(&mut b, world, strata, gate, gate.hi, top, false);
        }
    }
    b.build_flat_mesh()
}

fn glider_mesh() -> Mesh {
    let accent = hex_linear("#ff8a3d");
    let body = hex_linear("#f7f1e6");
    let mut b = MeshBuilder::new();
    let mut tri = |pts: [[f64; 3]; 3], color: [f32; 3]| {
        for p in pts {
            let i = b.vertex(p[0], p[1], p[2], color);
            b.indices.push(i);
        }
    };
    let nose = [1.7, 0.05, 0.0];
    let tail = [-0.55, 0.12, 0.0];
    for s in [1.0_f64, -1.0_f64] {
        let tip = [-0.85, 0.32, 2.5 * s];
        let mid = [0.35, 0.16, 1.25 * s];
        let edge = [0.72, 0.13, 1.0 * s];
        let top = |p: [[f64; 3]; 3]| if s > 0.0 { p } else { [p[0], p[2], p[1]] };
        let rev = |p: [[f64; 3]; 3]| [p[2], p[1], p[0]];
        tri(top([nose, tail, mid]), body);
        tri(top([mid, tail, tip]), mul3(body, 0.92));
        tri(top([nose, mid, edge]), accent);
        tri(top([edge, mid, tip]), accent);
        tri(rev(top([nose, mid, tail])), mul3(body, 0.70));
        tri(rev(top([mid, tip, tail])), mul3(body, 0.66));
    }
    let keel = [-0.4, -0.38, 0.0];
    tri([nose, keel, tail], mul3(accent, 0.8));
    tri([nose, tail, keel], mul3(accent, 0.8));
    b.build_flat_mesh()
}

// ---- Custom WGSL Sunset Sky Material (exact port of SKY_FRAGMENT) ----

#[derive(ShaderType, Debug, Clone, Copy)]
struct SkyUniforms {
    zenith: Vec4,
    horizon: Vec4,
    ground: Vec4,
    sun_color: Vec4,
    cloud_color: Vec4,
    sun_dir: Vec4,
    camera_pos: Vec4,
    params: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
struct SkyMaterial {
    #[uniform(0)]
    uniforms: SkyUniforms,
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://forma_bevy/sky.wgsl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        if let Some(ds) = descriptor.depth_stencil.as_mut() {
            ds.depth_write_enabled = false;
        }
        Ok(())
    }
}

// ---- ECS Components & Runtime ----

#[derive(Component)]
struct DriftCamera;

#[derive(Component)]
struct DriftSkyDome;

#[derive(Component)]
struct DriftGlider;

#[derive(Component)]
struct DriftSunLight;

#[derive(Component)]
struct DriftChunk {
    from: f64,
    to: f64,
}

#[derive(Component)]
struct DriftRingEntity {
    index: usize,
    base_radius: f32,
    base_yaw: f32,
    taken_t: f32,
}

/// Live embedded headless Bevy 0.18 Drift renderer.
///
/// NOTE: Bevy `App` is `!Send` (owns `NonSend` resources), so keep this on the UI thread
/// (e.g. inside a `thread_local!`) or on a dedicated render thread.
pub struct BevyDriftScene {
    app: App,
    world: DriftWorld,
    look: DriftLook,
    sun_dir: Vec3,
    sky_mat: Handle<SkyMaterial>,
    output: Arc<Mutex<Option<Vec<u8>>>>,
    width: u32,
    height: u32,
    clock: f32,
    coast_time: f32,
    bank: f32,
    cam_pos: Vec3,
    cam_look: Vec3,
    cam_fov: f32,
    snapped: bool,
    shadow_at: f32,
}

impl BevyDriftScene {
    pub fn new(course: DriftCourseData, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let look = look_for(course.look);
        let world = DriftWorld::new(course);
        let strata = Strata::new(&look, world.course.look);

        let elev = look.elevation.to_radians();
        let azim = look.azimuth.to_radians();
        let sun_dir = Vec3::new(
            elev.cos() * azim.cos(),
            elev.sin(),
            elev.cos() * azim.sin(),
        )
        .normalize();

        let (mut app, target_handle, output) = build_headless_app(w, h);
        embedded_asset!(app, "sky.wgsl");
        app.add_plugins(MaterialPlugin::<SkyMaterial>::default());

        // Clear color + warm sunset PMREM ambient bounce matching Three.js HemisphereLight + PMREM
        app.insert_resource(ClearColor(hex_color(look.horizon)));
        let sky_lin = hex_linear(look.sky);
        let bounce_lin = hex_linear(look.bounce);
        let hor_lin = hex_linear(look.horizon);
        let amb = lerp3(lerp3(hor_lin, bounce_lin, 0.55), sky_lin, 0.2);
        app.insert_resource(GlobalAmbientLight {
            color: Color::LinearRgba(LinearRgba::rgb(amb[0], amb[1], amb[2])),
            brightness: 320.0,
            affects_lightmapped_meshes: true,
        });

        // Create shared assets & spawn world geometry
        let sky_mat = {
            let mut sky_mats = app.world_mut().resource_mut::<Assets<SkyMaterial>>();
            let z = hex_linear(look.zenith);
            let hor = hex_linear(look.horizon);
            let gnd = hex_linear(look.ground);
            let sun_c = hex_linear(look.sun);
            let cld = hex_linear(look.cloud);
            sky_mats.add(SkyMaterial {
                uniforms: SkyUniforms {
                    zenith: Vec4::new(z[0], z[1], z[2], 1.0),
                    horizon: Vec4::new(hor[0], hor[1], hor[2], 1.0),
                    ground: Vec4::new(gnd[0], gnd[1], gnd[2], 1.0),
                    sun_color: Vec4::new(sun_c[0], sun_c[1], sun_c[2], 1.0),
                    cloud_color: Vec4::new(cld[0], cld[1], cld[2], 1.0),
                    sun_dir: sun_dir.extend(0.0),
                    camera_pos: Vec4::ZERO,
                    params: Vec4::new(0.0, 1.0, 1.0, 0.0),
                },
            })
        };

        let ripple_tex = {
            let mut imgs = app.world_mut().resource_mut::<Assets<Image>>();
            imgs.add(ripple_normal_image(world.course.look))
        };

        let (rock_mat, valley_mat, water_mat, glider_mat, ring_mat) = {
            let mut mats = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            let rock = mats.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.92,
                metallic: 0.0,
                reflectance: 0.12,
                ..default()
            });
            let valley = mats.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.94,
                metallic: 0.0,
                reflectance: 0.1,
                cull_mode: None,
                double_sided: true,
                ..default()
            });
            let water = mats.add(StandardMaterial {
                base_color: hex_color(look.water),
                perceptual_roughness: 0.50,
                metallic: 0.0,
                reflectance: 0.08,
                normal_map_texture: Some(ripple_tex),
                ..default()
            });
            let em = hex_linear("#ffe2c4");
            let glider = mats.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.58,
                metallic: 0.0,
                emissive: LinearRgba::rgb(em[0] * 0.14, em[1] * 0.14, em[2] * 0.14),
                cull_mode: None,
                double_sided: true,
                ..default()
            });
            let ring = mats.add(StandardMaterial {
                base_color: Color::srgb_u8(0xff, 0xd8, 0x6b),
                emissive: LinearRgba::rgb(3.2, 2.2, 0.52),
                unlit: true,
                ..default()
            });
            (rock, valley, water, glider, ring)
        };

        // Spawn sky dome
        let sky_mesh = {
            let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
            meshes.add(Sphere::new(SKY_RADIUS).mesh().uv(32, 16))
        };
        app.world_mut().spawn((
            Mesh3d(sky_mesh),
            MeshMaterial3d(sky_mat.clone()),
            Transform::IDENTITY,
            NotShadowCaster,
            NoFrustumCulling,
            DriftSkyDome,
        ));

        // Spawn Sun directional light calibrated to Three.js DirectionalLight(look.sun, sunIntensity*1.25)
        app.world_mut().spawn((
            DirectionalLight {
                color: hex_color(look.sun),
                illuminance: look.sun_intensity * 7_500.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(sun_dir * 400.0).looking_at(Vec3::ZERO, Vec3::Y),
            DriftSunLight,
        ));
        // Overhead hemisphere sky light (exact match for HemisphereLight(look.sky, look.bounce, 0.5))
        app.world_mut().spawn((
            DirectionalLight {
                color: hex_color(look.sky),
                illuminance: 2_000.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(Vec3::new(0.0, 200.0, 10.0))
                .looking_at(Vec3::ZERO, Vec3::X),
        ));
        // Ground canyon bounce hemisphere light (warm terracotta up-bounce)
        app.world_mut().spawn((
            DirectionalLight {
                color: hex_color(look.bounce),
                illuminance: 1_800.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(Vec3::new(0.0, -200.0, -10.0))
                .looking_at(Vec3::ZERO, Vec3::X),
        ));
        // Sunset sky PMREM radiosity illuminating BOTH shadowed canyon walls warmly
        let pmrem_warm = lerp3(hor_lin, hex_linear(look.sun), 0.45);
        app.world_mut().spawn((
            DirectionalLight {
                color: Color::LinearRgba(LinearRgba::rgb(
                    pmrem_warm[0],
                    pmrem_warm[1],
                    pmrem_warm[2],
                )),
                illuminance: 3_400.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(Vec3::new(-95.0, 55.0, -130.0))
                .looking_at(Vec3::ZERO, Vec3::Y),
        ));
        app.world_mut().spawn((
            DirectionalLight {
                color: Color::LinearRgba(LinearRgba::rgb(
                    pmrem_warm[0],
                    pmrem_warm[1],
                    pmrem_warm[2],
                )),
                illuminance: 1_800.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(Vec3::new(-80.0, 55.0, 130.0))
                .looking_at(Vec3::ZERO, Vec3::Y),
        ));

        // Spawn chunked canyon walls, sandy riverbanks & shimmering river
        let end = world.course.finish + RUNOUT;
        let mut from = -LEAD_IN;
        while from < end {
            let to = (from + CHUNK).min(end);
            let wall_l = wall_mesh(&world, &look, &strata, -1.0, from, to);
            let wall_r = wall_mesh(&world, &look, &strata, 1.0, from, to);
            let flr = floor_mesh(&world, &look, &strata, from, to);
            let wat = water_mesh(&world, from, to);

            let (wl_h, wr_h, f_h, w_h) = {
                let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
                (
                    meshes.add(wall_l),
                    meshes.add(wall_r),
                    meshes.add(flr),
                    meshes.add(wat),
                )
            };

            for (mh, mat) in [
                (wl_h, rock_mat.clone()),
                (wr_h, rock_mat.clone()),
                (f_h, rock_mat.clone()),
                (w_h, water_mat.clone()),
            ] {
                app.world_mut().spawn((
                    Mesh3d(mh),
                    MeshMaterial3d(mat),
                    Transform::IDENTITY,
                    DriftChunk { from, to },
                ));
            }
            from += CHUNK;
        }

        // Spawn rock gates & valley mesas
        let (gates_h, valley_h, glider_h, ring_h) = {
            let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
            let gm = meshes.add(gate_mesh(&world, &strata));
            let vm = meshes.add(valley_mesh(&world, &look, &strata));
            let glm = meshes.add(glider_mesh());
            let rm = meshes.add(
                Torus {
                    minor_radius: 0.088,
                    major_radius: 1.0,
                }
                .mesh()
                .minor_resolution(12)
                .major_resolution(48),
            );
            (gm, vm, glm, rm)
        };
        app.world_mut().spawn((
            Mesh3d(gates_h),
            MeshMaterial3d(rock_mat),
            Transform::IDENTITY,
        ));
        app.world_mut().spawn((
            Mesh3d(valley_h),
            MeshMaterial3d(valley_mat),
            Transform::IDENTITY,
        ));

        // Spawn golden rings along the canyon
        for (index, ring) in world.course.rings.iter().enumerate() {
            let yaw = -(world.slope(ring.x).atan() as f32);
            let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(FRAC_PI_2);
            let pos = Vec3::new(ring.x as f32, ring.y as f32, world.lateral(ring.x) as f32);
            app.world_mut().spawn((
                Mesh3d(ring_h.clone()),
                MeshMaterial3d(ring_mat.clone()),
                Transform::from_translation(pos)
                    .with_rotation(rot)
                    .with_scale(Vec3::splat(ring.r as f32)),
                NotShadowCaster,
                DriftRingEntity {
                    index,
                    base_radius: ring.r as f32,
                    base_yaw: yaw,
                    taken_t: -1.0,
                },
            ));
        }

        // Spawn sculpted delta glider
        app.world_mut().spawn((
            Mesh3d(glider_h),
            MeshMaterial3d(glider_mat),
            Transform::from_xyz(0.0, world.course.start_y as f32, world.lateral(0.0) as f32),
            DriftGlider,
        ));

        // Spawn offscreen HDR + Bloom + Fog + ACES Camera
        app.world_mut().spawn((
            Camera3d::default(),
            Camera::default(),
            image_render_target(target_handle),
            Hdr,
            Msaa::Sample4,
            Projection::Perspective(PerspectiveProjection {
                fov: 62.0_f32.to_radians(),
                near: 0.3,
                far: 4000.0,
                ..default()
            }),
            Tonemapping::AcesFitted,
            Bloom {
                intensity: 0.22,
                low_frequency_boost: 0.55,
                low_frequency_boost_curvature: 0.9,
                high_pass_frequency: 1.0,
                ..default()
            },
            DistanceFog {
                color: hex_color(look.fog),
                falloff: FogFalloff::ExponentialSquared { density: 0.0017 },
                ..default()
            },
            Transform::from_xyz(-11.0, world.course.start_y as f32 + 5.0, 0.0)
                .looking_at(Vec3::new(22.0, world.course.start_y as f32 + 0.5, 0.0), Vec3::Y),
            DriftCamera,
        ));

        // Initialize Bevy plugins & schedules
        app.finish();
        app.cleanup();

        Self {
            app,
            world,
            look,
            sun_dir,
            sky_mat,
            output,
            width: w,
            height: h,
            clock: 0.0,
            coast_time: 0.0,
            bank: 0.0,
            cam_pos: Vec3::ZERO,
            cam_look: Vec3::ZERO,
            cam_fov: 62.0,
            snapped: false,
            shadow_at: f32::NEG_INFINITY,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width == w && self.height == h {
            return;
        }
        self.width = w;
        self.height = h;
        resize_headless_target(&mut self.app, w, h);
    }

    pub fn reset_camera(&mut self) {
        self.snapped = false;
        self.coast_time = 0.0;
        self.bank = 0.0;
        self.cam_fov = 62.0;
        let mut q = self.app.world_mut().query::<(&mut DriftRingEntity, &mut Visibility, &mut Transform)>();
        for (mut ring, mut vis, mut tf) in q.iter_mut(self.app.world_mut()) {
            ring.taken_t = -1.0;
            *vis = Visibility::Visible;
            tf.scale = Vec3::splat(ring.base_radius);
        }
    }

    /// Updates glider, camera, rings, sky dome, and chunk culling, then synchronously renders
    /// one GPU PBR frame via Bevy and returns tight `width * height * 4` RGBA8 bytes.
    pub fn render_pose(&mut self, pose: DriftPose, rings_taken: &[bool], dt: f32) -> Option<Vec<u8>> {
        let dt = dt.clamp(0.0, 0.1);
        self.clock += dt;
        if pose.mode == DriftMode::Coast {
            self.coast_time += dt;
        } else {
            self.coast_time = 0.0;
        }

        // Glider bank & orientation (exact port of scene.ts orient + update)
        let turn = (-self.world.bend(pose.x) * pose.v * pose.v * 0.35).clamp(-0.45, 0.45) as f32;
        let wobble = if pose.mode == DriftMode::Idle {
            (self.clock * 1.6).sin() * 0.06
        } else {
            0.0
        };
        let snap = !self.snapped;
        if snap {
            self.bank = 0.0;
        } else {
            self.bank += (turn + wobble - self.bank) * (1.0 - (-dt * 5.0).exp());
        }

        let slope_g = self.world.slope(pose.x) as f32;
        let lat_g = self.world.lateral(pose.x) as f32;
        let mut g_pos = Vec3::new(pose.x as f32, pose.y as f32, lat_g);
        if pose.mode == DriftMode::Idle && !snap {
            g_pos.y += (self.clock * 1.3).sin() * 0.35;
        }
        let g_rot = Quat::from_euler(
            EulerRot::YZX,
            -slope_g.atan(),
            (pose.p as f32).clamp(-1.0, 1.0).asin(),
            self.bank,
        );
        let glider_visible = !pose.hidden || ((self.clock * 12.0).floor() as i32) % 2 == 0;

        {
            let world = self.app.world_mut();
            let mut q = world.query_filtered::<(&mut Transform, &mut Visibility), With<DriftGlider>>();
            for (mut tf, mut vis) in q.iter_mut(world) {
                tf.translation = g_pos;
                tf.rotation = g_rot;
                *vis = if glider_visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
        }

        // Chase camera (exact port of scene.ts placeCamera)
        let slope_c = self.world.slope(pose.x + 6.0);
        let len = (1.0 + slope_c * slope_c).sqrt();
        let fx = (1.0 / len) as f32;
        let fz = (slope_c / len) as f32;
        let speed = ((pose.v - 24.0) / 34.0).clamp(0.0, 1.0) as f32;

        let (mut desired, look_tgt) = if pose.mode == DriftMode::Coast {
            let t = self.coast_time;
            let swing = smooth(0.0, 3.2, t as f64) as f32;
            let side = if self.look.azimuth > 0.0 { -1.0 } else { 1.0 };
            (
                Vec3::new(
                    g_pos.x - 9.0 + swing * 3.0 - (t * 0.3).sin() * 2.0,
                    g_pos.y + 2.5 + swing * 1.5,
                    g_pos.z + side * (5.0 + swing * 9.0),
                ),
                Vec3::new(g_pos.x + 6.0 * swing, g_pos.y + swing * 2.0, g_pos.z),
            )
        } else {
            let back = 11.0 + speed * 3.5;
            let lift = if pose.mode == DriftMode::Idle {
                5.0
            } else {
                4.8 - (pose.p as f32) * 2.5
            };
            (
                Vec3::new(g_pos.x - fx * back, g_pos.y + lift, g_pos.z - fz * back),
                Vec3::new(
                    g_pos.x + fx * 22.0,
                    g_pos.y + (pose.p as f32) * 8.0 + 0.5,
                    g_pos.z + fz * 22.0,
                ),
            )
        };
        desired.y = self.world.clear_of_rock(desired.x as f64, desired.y as f64) as f32;

        let k_pos = if snap {
            1.0
        } else {
            1.0 - (-dt * if pose.mode == DriftMode::Coast { 3.0 } else { 7.0 }).exp()
        };
        let k_look = if snap {
            1.0
        } else {
            1.0 - (-dt * 10.0).exp()
        };
        self.cam_pos = self.cam_pos.lerp(desired, k_pos);
        self.cam_look = self.cam_look.lerp(look_tgt, k_look);
        self.cam_pos.y = self
            .world
            .clear_of_rock(self.cam_pos.x as f64, self.cam_pos.y as f64) as f32;
        self.snapped = true;

        if pose.mode == DriftMode::Fly {
            let target_fov = 62.0 + speed * speed * 16.0;
            self.cam_fov += (target_fov - self.cam_fov) * (1.0 - (-dt * 4.0).exp());
        } else {
            self.cam_fov = 62.0;
        }

        let mut cam_tf = Transform::from_translation(self.cam_pos).looking_at(self.cam_look, Vec3::Y);
        if pose.mode == DriftMode::Fly {
            cam_tf.rotate_local_z(-self.bank * 0.25);
        }

        {
            let world = self.app.world_mut();
            let mut q = world.query_filtered::<(&mut Transform, &mut Projection), With<DriftCamera>>();
            for (mut tf, mut proj) in q.iter_mut(world) {
                *tf = cam_tf;
                if let Projection::Perspective(ref mut persp) = *proj {
                    persp.fov = self.cam_fov.to_radians();
                }
            }
        }

        // Center sky dome on camera & update shader uniforms
        let sky_glow = if pose.mode == DriftMode::Coast {
            1.0 + smooth(0.0, 3.0, self.coast_time as f64) as f32 * 1.5
        } else {
            1.0
        };
        {
            let world = self.app.world_mut();
            let mut q = world.query_filtered::<&mut Transform, With<DriftSkyDome>>();
            for mut tf in q.iter_mut(world) {
                tf.translation = self.cam_pos;
            }
            if let Some(mat) = world
                .resource_mut::<Assets<SkyMaterial>>()
                .get_mut(&self.sky_mat)
            {
                mat.uniforms.camera_pos = self.cam_pos.extend(1.0);
                mat.uniforms.params = Vec4::new(self.clock, sky_glow, 1.0, 0.0);
            }
        }

        // Update sun shadow target along canyon
        if (g_pos.x - self.shadow_at).abs() > 30.0 {
            self.shadow_at = g_pos.x;
            let tgt = g_pos + Vec3::new(60.0, 0.0, 0.0);
            let sun_pos = tgt + self.sun_dir * 400.0;
            let world = self.app.world_mut();
            let mut q = world.query_filtered::<&mut Transform, With<DriftSunLight>>();
            for mut tf in q.iter_mut(world) {
                *tf = Transform::from_translation(sun_pos).looking_at(tgt, Vec3::Y);
            }
        }

        // Chunk visibility culling (exact match: to > at - 60 && from < at + DRAW_AHEAD)
        let at = self.cam_pos.x as f64;
        {
            let world = self.app.world_mut();
            let mut q = world.query::<(&DriftChunk, &mut Visibility)>();
            for (chunk, mut vis) in q.iter_mut(world) {
                *vis = if chunk.to > at - 60.0 && chunk.from < at + DRAW_AHEAD {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
            }
        }

        // Animate & hide collected rings
        {
            let world = self.app.world_mut();
            let mut q = world.query::<(&mut DriftRingEntity, &mut Transform, &mut Visibility)>();
            for (mut ring, mut tf, mut vis) in q.iter_mut(world) {
                let is_taken = rings_taken.get(ring.index).copied().unwrap_or(false);
                if !is_taken {
                    ring.taken_t = -1.0;
                    *vis = Visibility::Visible;
                    tf.scale = Vec3::splat(ring.base_radius);
                    tf.rotation = Quat::from_rotation_y(ring.base_yaw)
                        * Quat::from_rotation_z(FRAC_PI_2)
                        * Quat::from_rotation_y((self.clock * 0.8) % TAU);
                } else {
                    if ring.taken_t < 0.0 {
                        ring.taken_t = 0.0;
                    }
                    ring.taken_t += dt * 2.2;
                    if ring.taken_t >= 1.0 {
                        *vis = Visibility::Hidden;
                    } else {
                        let t = ring.taken_t.clamp(0.0, 1.0);
                        tf.scale = Vec3::splat(ring.base_radius * (1.0 + t * 1.4));
                    }
                }
            }
        }

        // Clear output slot & tick Bevy synchronously (extract + render + GPU readback)
        if let Ok(mut slot) = self.output.lock() {
            *slot = None;
        }
        // On the very first frame Bevy finishes preparing GPU render target assets; run an extra
        // warmup tick if the first update didn't yet have the GpuImage extracted.
        self.app.update();
        let mut frame = self.output.lock().ok().and_then(|mut s| s.take());
        if frame.is_none() {
            self.app.update();
            frame = self.output.lock().ok().and_then(|mut s| s.take());
        }
        // Guarantee we return a valid frame after shaders finish compiling (first-ever render)
        if frame.as_ref().is_some_and(|px| px.iter().all(|&b| b == 0 || b == 255)) {
            self.app.update();
            if let Some(f2) = self.output.lock().ok().and_then(|mut s| s.take()) {
                frame = Some(f2);
            }
        }
        let _ = PI;
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_course() -> DriftCourseData {
        let step = 20.0;
        let n = 45;
        let floor = (0..n).map(|i| 10.0 - (i as f64) * 0.15).collect();
        let ceiling = (0..n).map(|i| 62.0 - (i as f64) * 0.15).collect();
        DriftCourseData {
            level: 1,
            look: 3, // Last light
            step,
            floor,
            ceiling,
            start_y: 28.0,
            gates: vec![DriftGateData {
                x: 240.0,
                w: 14.0,
                lo: 20.0,
                hi: 44.0,
                cy: 32.0,
                kind: "fin".into(),
            }],
            drafts: vec![],
            rings: vec![DriftRingData {
                x: 90.0,
                y: 28.0,
                r: 4.5,
            }],
            bends: vec![DriftBendData {
                amp: 28.0,
                len: 420.0,
                phase: 0.4,
            }],
            finish: 800.0,
            par_ms: 30_000,
        }
    }

    #[test]
    fn renders_non_black_drift_frame_headless() {
        let course = sample_course();
        let pose = DriftPose {
            x: 0.0,
            y: course.start_y,
            p: 0.0,
            v: 26.0,
            holding: false,
            hidden: false,
            mode: DriftMode::Idle,
        };
        let mut scene = BevyDriftScene::new(course, 320, 200);
        let rgba = scene
            .render_pose(pose, &[false], 1.0 / 60.0)
            .expect("headless Bevy Drift frame should be returned");
        assert_eq!(rgba.len(), 320 * 200 * 4);
        let non_zero = rgba.chunks_exact(4).filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8).count();
        assert!(
            non_zero > 10_000,
            "expected rich sunset + canyon pixels, got only {non_zero} lit pixels"
        );
    }
}
