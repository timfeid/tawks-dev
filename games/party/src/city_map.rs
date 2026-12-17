//! Procedural and classic city map geometry, spatial acceleration, and A* routing.
use crate::city_buildings::{
    self, Building, Door, Furniture, Kind, Rect, Room, Solid, BODY, CAR, WALL,
};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::OnceLock;

const DOOR: f32 = 2.4;
const SNOW_TOP_SPEED: f32 = 11.0;
const ROAD_TOP_SPEED: f32 = 15.0;
const ARTERIAL_TOP_SPEED: f32 = 19.0;
const BOULEVARD_TOP_SPEED: f32 = 20.0;
const REGULAR_ROAD_WIDTH: f32 = 5.4;
const ARTERIAL_ROAD_WIDTH: f32 = 7.4;
const BOULEVARD_ROAD_WIDTH: f32 = 9.0;
const CURB_REGULAR: f32 = 3.2;
const CURB_ARTERIAL: f32 = 4.6;
const CURB_BOULEVARD: f32 = 5.5;
const SPATIAL_CELL_SIZE: f32 = 16.0;
/// Larger than `CAR` (1.3) and `BODY + 0.05` (0.4) so grid-boundary lines never miss.
const SPATIAL_BLOCK_MARGIN: f32 = 1.5;
/// Extra slack for `WALL / 2` (0.2) protruding outside `Building::area`.
const SPATIAL_BUILDING_MARGIN: f32 = 1.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapSize {
    #[default]
    Classic,
    Standard,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum District {
    Downtown,
    Market,
    Industrial,
    Park,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroFeature {
    Classic,
    CentralPark,
    CanalBridges,
    Boulevard,
    RailCorridor,
}

#[derive(Clone, Debug, Serialize)]
pub struct RoadSegment {
    pub id: usize,
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub width: f32,
    pub speed_limit: f32,
    pub arterial: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TownProp {
    pub model: String,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub scale: f32,
    pub solid: Option<Rect>,
    pub district: District,
}

#[derive(Clone, Debug, Serialize)]
pub struct GarageSpot {
    pub id: &'static str,
    pub colour_index: usize,
    pub area: Rect,
    pub van: (f32, f32),
    pub kerb: (f32, f32),
    pub door_yaw: f32,
    pub building_index: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct HeistTarget {
    pub id: &'static str,
    pub name: &'static str,
    pub district: District,
    pub bank_area: Rect,
    pub vault: (f32, f32),
    pub cameras: (f32, f32),
    pub lookout: (f32, f32),
    pub power_area: Rect,
    pub power: (f32, f32),
    pub bank_building_index: usize,
    pub power_building_index: usize,
    pub bank_facing: u8,
    pub power_facing: u8,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct AlleyLight {
    pub at: (f32, f32),
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct CrossingZone {
    pub area: Rect,
    pub along_x: bool,
}

#[derive(Clone, Debug)]
pub struct SpatialGrid {
    cell_size: f32,
    min_coord: f32,
    max_coord: f32,
    dim: usize,
    blocks: Vec<Vec<usize>>,
    buildings: Vec<Vec<usize>>,
    water: Vec<Vec<usize>>,
}

impl SpatialGrid {
    fn new(
        half_extent: f32,
        cell_size: f32,
        blocks: &[Rect],
        buildings: &[Building],
        water_blocks: &[Rect],
    ) -> Self {
        let bound = half_extent + 4.0;
        let min_coord = -bound;
        let dim = ((bound * 2.0) / cell_size).ceil() as usize + 1;
        let max_coord = min_coord + dim as f32 * cell_size;
        let total = dim * dim;
        let mut grid = Self {
            cell_size,
            min_coord,
            max_coord,
            dim,
            blocks: vec![Vec::new(); total],
            buildings: vec![Vec::new(); total],
            water: vec![Vec::new(); total],
        };
        for (i, r) in blocks.iter().enumerate() {
            grid.insert_rect(r, SPATIAL_BLOCK_MARGIN, i, |g, c, idx| g.blocks[c].push(idx));
        }
        for (i, b) in buildings.iter().enumerate() {
            grid.insert_rect(&b.area, SPATIAL_BUILDING_MARGIN, i, |g, c, idx| {
                g.buildings[c].push(idx);
            });
        }
        for (i, r) in water_blocks.iter().enumerate() {
            grid.insert_rect(r, SPATIAL_BLOCK_MARGIN, i, |g, c, idx| g.water[c].push(idx));
        }
        grid
    }

    fn cell_coord(&self, v: f32) -> usize {
        ((v - self.min_coord) / self.cell_size)
            .floor()
            .clamp(0.0, (self.dim - 1) as f32) as usize
    }

    fn cell_index(&self, at: (f32, f32)) -> Option<usize> {
        if !at.0.is_finite()
            || !at.1.is_finite()
            || at.0 < self.min_coord
            || at.0 > self.max_coord
            || at.1 < self.min_coord
            || at.1 > self.max_coord
        {
            return None;
        }
        let cx = self.cell_coord(at.0);
        let cz = self.cell_coord(at.1);
        Some(cz * self.dim + cx)
    }

    fn insert_rect<F>(&mut self, r: &Rect, margin: f32, index: usize, mut push: F)
    where
        F: FnMut(&mut Self, usize, usize),
    {
        let x0 = self.cell_coord(r.min[0] - margin);
        let x1 = self.cell_coord(r.max[0] + margin);
        let z0 = self.cell_coord(r.min[1] - margin);
        let z1 = self.cell_coord(r.max[1] + margin);
        for cz in z0..=z1 {
            for cx in x0..=x1 {
                push(self, cz * self.dim + cx, index);
            }
        }
    }

    fn clip_segment(&self, a: (f32, f32), b: (f32, f32)) -> Option<((f32, f32), (f32, f32))> {
        if !a.0.is_finite() || !a.1.is_finite() || !b.0.is_finite() || !b.1.is_finite() {
            return None;
        }
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        let dx = b.0 - a.0;
        let dz = b.1 - a.1;
        for (start, delta) in [(a.0, dx), (a.1, dz)] {
            if delta.abs() < 1e-8 {
                if start < self.min_coord || start > self.max_coord {
                    return None;
                }
                continue;
            }
            let mut near = (self.min_coord - start) / delta;
            let mut far = (self.max_coord - start) / delta;
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            t0 = t0.max(near);
            t1 = t1.min(far);
            if t0 > t1 {
                return None;
            }
        }
        Some((
            (a.0 + dx * t0, a.1 + dz * t0),
            (a.0 + dx * t1, a.1 + dz * t1),
        ))
    }

    /// 2D DDA grid traversal over cells touched by segment `(a, b)`.
    /// Returns `true` immediately if `visit(cell_idx)` returns `true`.
    fn traverse_segment<F>(&self, a: (f32, f32), b: (f32, f32), mut visit: F) -> bool
    where
        F: FnMut(usize) -> bool,
    {
        let Some((p0, p1)) = self.clip_segment(a, b) else {
            return false;
        };
        let mut cx = self.cell_coord(p0.0);
        let mut cz = self.cell_coord(p0.1);
        let end_x = self.cell_coord(p1.0);
        let end_z = self.cell_coord(p1.1);

        if visit(cz * self.dim + cx) {
            return true;
        }
        if cx == end_x && cz == end_z {
            return false;
        }

        let dx = p1.0 - p0.0;
        let dz = p1.1 - p0.1;

        let step_x: isize = if cx == end_x {
            0
        } else if dx > 0.0 {
            1
        } else {
            -1
        };
        let step_z: isize = if cz == end_z {
            0
        } else if dz > 0.0 {
            1
        } else {
            -1
        };

        let t_delta_x = if step_x == 0 || dx.abs() < 1e-8 {
            f32::INFINITY
        } else {
            (self.cell_size / dx).abs()
        };
        let t_delta_z = if step_z == 0 || dz.abs() < 1e-8 {
            f32::INFINITY
        } else {
            (self.cell_size / dz).abs()
        };

        let mut t_max_x = if step_x > 0 {
            let next_edge = self.min_coord + (cx + 1) as f32 * self.cell_size;
            (next_edge - p0.0) / dx
        } else if step_x < 0 {
            let next_edge = self.min_coord + cx as f32 * self.cell_size;
            (next_edge - p0.0) / dx
        } else {
            f32::INFINITY
        };

        let mut t_max_z = if step_z > 0 {
            let next_edge = self.min_coord + (cz + 1) as f32 * self.cell_size;
            (next_edge - p0.1) / dz
        } else if step_z < 0 {
            let next_edge = self.min_coord + cz as f32 * self.cell_size;
            (next_edge - p0.1) / dz
        } else {
            f32::INFINITY
        };

        let max_steps = self.dim * 2 + 2;
        for _ in 0..max_steps {
            if cx == end_x && cz == end_z {
                break;
            }
            if t_max_x < t_max_z {
                if cx == end_x {
                    t_max_x = f32::INFINITY;
                    continue;
                }
                let next_cx = cx as isize + step_x;
                if next_cx < 0 || next_cx >= self.dim as isize {
                    break;
                }
                cx = next_cx as usize;
                t_max_x = if cx == end_x {
                    f32::INFINITY
                } else {
                    t_max_x + t_delta_x
                };
            } else {
                if cz == end_z {
                    t_max_z = f32::INFINITY;
                    continue;
                }
                let next_cz = cz as isize + step_z;
                if next_cz < 0 || next_cz >= self.dim as isize {
                    break;
                }
                cz = next_cz as usize;
                t_max_z = if cz == end_z {
                    f32::INFINITY
                } else {
                    t_max_z + t_delta_z
                };
            }
            if visit(cz * self.dim + cx) {
                return true;
            }
        }
        false
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CityMapSummary {
    pub seed: u64,
    pub size: MapSize,
    pub feature: MacroFeature,
    pub half_extent: f32,
    pub roads: Vec<RoadSegment>,
    pub water_channel: Option<Rect>,
    pub bridges: Vec<Rect>,
    pub park_rect: Option<Rect>,
    pub rail_z: Option<f32>,
    pub props: Vec<TownProp>,
    pub heist_buildings: Vec<Building>,
    pub lamp_spots: Vec<(f32, f32)>,
    pub alley_lights: Vec<AlleyLight>,
}

#[derive(Clone, Debug)]
pub struct CityMap {
    pub seed: u64,
    pub size: MapSize,
    pub feature: MacroFeature,
    pub half_extent: f32,
    pub streets_x: Vec<f32>,
    pub streets_z: Vec<f32>,
    pub arterial_x: Vec<bool>,
    pub arterial_z: Vec<bool>,
    pub roads: Vec<RoadSegment>,
    pub water_channel: Option<Rect>,
    pub bridges: Vec<Rect>,
    pub water_blocks: Vec<Rect>,
    pub park_rect: Option<Rect>,
    pub rail_z: Option<f32>,
    pub crossings: Vec<CrossingZone>,
    pub heist_buildings: Vec<Building>,
    pub targets: Vec<HeistTarget>,
    pub jail_area: Rect,
    pub jail: (f32, f32),
    pub jail_cell: (f32, f32),
    pub jail_exit: (f32, f32),
    pub jail_facing: u8,
    pub jail_building_index: usize,
    pub bay: (f32, f32),
    pub garages: Vec<GarageSpot>,
    pub crew_spawn: (f32, f32),
    pub patrol_points: Vec<(f32, f32)>,
    pub pad_spots: Vec<(f32, f32)>,
    pub lamp_spots: Vec<(f32, f32)>,
    pub alley_lights: Vec<AlleyLight>,
    pub props: Vec<TownProp>,
    pub blocks: Vec<Rect>,
    block_districts: Vec<Vec<District>>,
    spatial: SpatialGrid,
    nav_n: usize,
    nav_half: f32,
    walk_grid: Vec<bool>,
    road_grid: Vec<bool>,
}

impl CityMap {
    /// Builds the exact legacy `frozen.json` city (`half_extent = 68.0`).
    pub fn classic_frozen() -> Self {
        static CLASSIC: OnceLock<CityMap> = OnceLock::new();
        CLASSIC.get_or_init(build_classic_frozen).clone()
    }

    /// Generates a deterministic city map for `seed` and `size`.
    pub fn generate(seed: u64, size: MapSize) -> Self {
        if size == MapSize::Classic {
            return Self::classic_frozen();
        }
        for attempt in 0..16u64 {
            let attempt_seed = seed.wrapping_add(attempt.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut rng = StdRng::seed_from_u64(attempt_seed);
            if let Some(map) = try_generate_procedural(seed, size, &mut rng) {
                if validate_map(&map) {
                    return map;
                }
            }
        }
        // Guaranteed fallback with known-clean geometry.
        for fallback in 0..32u64 {
            let mut rng = StdRng::seed_from_u64(0xC095_5AFE_0000_0000u64 ^ fallback);
            if let Some(map) = try_generate_procedural(seed, size, &mut rng) {
                if validate_map(&map) {
                    return map;
                }
            }
        }
        Self::classic_frozen()
    }

    pub fn to_snapshot(&self) -> CityMapSummary {
        CityMapSummary {
            seed: self.seed,
            size: self.size,
            feature: self.feature,
            half_extent: self.half_extent,
            roads: self.roads.clone(),
            water_channel: self.water_channel,
            bridges: self.bridges.clone(),
            park_rect: self.park_rect,
            rail_z: self.rail_z,
            props: self.props.clone(),
            heist_buildings: self.heist_buildings.clone(),
            lamp_spots: self.lamp_spots.clone(),
            alley_lights: self.alley_lights.clone(),
        }
    }

    pub fn in_bounds(&self, at: (f32, f32)) -> bool {
        at.0.is_finite()
            && at.1.is_finite()
            && at.0.abs() < self.half_extent
            && at.1.abs() < self.half_extent
    }

    pub fn open_for_body(&self, at: (f32, f32)) -> bool {
        let Some(cell) = self.spatial.cell_index(at) else {
            return true;
        };
        for &bi in &self.spatial.blocks[cell] {
            if self.blocks[bi].contains(at, BODY) {
                return false;
            }
        }
        for &wi in &self.spatial.water[cell] {
            if self.water_blocks[wi].contains(at, BODY) {
                return false;
            }
        }
        for &hi in &self.spatial.buildings[cell] {
            let b = &self.heist_buildings[hi];
            if b.walls.iter().any(|w| w.area.contains(at, BODY))
                || b.furniture.iter().any(|f| f.area.contains(at, BODY))
            {
                return false;
            }
        }
        true
    }

    pub fn open_for_car(&self, at: (f32, f32)) -> bool {
        let Some(cell) = self.spatial.cell_index(at) else {
            return true;
        };
        for &bi in &self.spatial.blocks[cell] {
            if self.blocks[bi].contains(at, CAR) {
                return false;
            }
        }
        for &wi in &self.spatial.water[cell] {
            if self.water_blocks[wi].contains(at, CAR) {
                return false;
            }
        }
        for &hi in &self.spatial.buildings[cell] {
            if self.heist_buildings[hi].area.contains(at, CAR) {
                return false;
            }
        }
        true
    }

    pub fn walkable(&self, at: (f32, f32)) -> bool {
        self.in_bounds(at) && self.open_for_body(at)
    }

    pub fn drivable(&self, at: (f32, f32)) -> bool {
        self.in_bounds(at) && self.open_for_car(at)
    }

    /// Note: `water_blocks`, `bars`, and `furniture` do NOT block sight.
    pub fn sight_blocked(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        self.spatial.traverse_segment(a, b, |cell| {
            for &bi in &self.spatial.blocks[cell] {
                if self.blocks[bi].crosses(a, b, 0.1) {
                    return true;
                }
            }
            for &hi in &self.spatial.buildings[cell] {
                if self.heist_buildings[hi]
                    .walls
                    .iter()
                    .any(|w| !w.bars && w.area.crosses(a, b, 0.0))
                {
                    return true;
                }
            }
            false
        })
    }

    pub fn body_blocked(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let margin = BODY * 0.5;
        self.spatial.traverse_segment(a, b, |cell| {
            for &bi in &self.spatial.blocks[cell] {
                if self.blocks[bi].crosses(a, b, margin) {
                    return true;
                }
            }
            for &wi in &self.spatial.water[cell] {
                if self.water_blocks[wi].crosses(a, b, margin) {
                    return true;
                }
            }
            for &hi in &self.spatial.buildings[cell] {
                let hb = &self.heist_buildings[hi];
                if hb.walls.iter().any(|w| w.area.crosses(a, b, margin))
                    || hb.furniture.iter().any(|f| f.area.crosses(a, b, margin))
                {
                    return true;
                }
            }
            false
        })
    }

    pub fn clear_walk(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let margin = BODY + 0.05;
        !self.spatial.traverse_segment(a, b, |cell| {
            for &bi in &self.spatial.blocks[cell] {
                if self.blocks[bi].crosses(a, b, margin) {
                    return true;
                }
            }
            for &wi in &self.spatial.water[cell] {
                if self.water_blocks[wi].crosses(a, b, margin) {
                    return true;
                }
            }
            for &hi in &self.spatial.buildings[cell] {
                let hb = &self.heist_buildings[hi];
                if hb.walls.iter().any(|w| w.area.crosses(a, b, margin))
                    || hb.furniture.iter().any(|f| f.area.crosses(a, b, margin))
                {
                    return true;
                }
            }
            false
        })
    }

    pub fn room_at(&self, at: (f32, f32)) -> Option<&'static str> {
        let cell = self.spatial.cell_index(at)?;
        for &hi in &self.spatial.buildings[cell] {
            if let Some(room) = self.heist_buildings[hi]
                .rooms
                .iter()
                .find(|r| r.area.contains(at, 0.01))
            {
                return Some(room.id);
            }
        }
        None
    }

    pub fn reach(&self, at: (f32, f32), spot: (f32, f32), range: f32) -> bool {
        distance(at, spot) < range && self.room_at(at) == self.room_at(spot)
    }

    pub fn road_point(&self, at: (f32, f32)) -> (f32, f32) {
        let mut best = (0.0, 0.0);
        let mut best_d = f32::INFINITY;
        for seg in &self.roads {
            let p = closest_on_segment(at, (seg.a[0], seg.a[1]), (seg.b[0], seg.b[1]));
            let d = distance(at, p);
            if d < best_d {
                best_d = d;
                best = p;
            }
        }
        best
    }

    pub fn on_road(&self, at: (f32, f32)) -> bool {
        if !self.drivable(at) {
            return false;
        }
        self.roads.iter().any(|seg| {
            let p = closest_on_segment(at, (seg.a[0], seg.a[1]), (seg.b[0], seg.b[1]));
            distance(at, p) < seg.width * 0.5
        })
    }

    pub fn on_snow(&self, at: (f32, f32)) -> bool {
        self.drivable(at) && !self.on_road(at)
    }

    pub fn road_speed_limit(&self, at: (f32, f32)) -> f32 {
        if !self.drivable(at) {
            return SNOW_TOP_SPEED;
        }
        let mut best_limit: Option<f32> = None;
        for seg in &self.roads {
            let p = closest_on_segment(at, (seg.a[0], seg.a[1]), (seg.b[0], seg.b[1]));
            if distance(at, p) < seg.width * 0.5 {
                best_limit = Some(match best_limit {
                    Some(prev) => prev.max(seg.speed_limit),
                    None => seg.speed_limit,
                });
            }
        }
        best_limit.unwrap_or(SNOW_TOP_SPEED)
    }

    pub fn clear_lanes(&self, from: (f32, f32), facing: f32) -> Vec<((f32, f32), f32)> {
        let along = |yaw: f32, back: f32| {
            if wrap_angle(facing - yaw).abs() <= wrap_angle(facing - back).abs() {
                yaw
            } else {
                back
            }
        };
        let mut spots = Vec::new();
        for seg in &self.roads {
            let along_x = (seg.a[1] - seg.b[1]).abs() < 1e-3;
            let lane_offset = if seg.width >= 7.0 { 1.4 } else { 1.05 };
            if along_x {
                let z = seg.a[1];
                let x0 = seg.a[0].min(seg.b[0]);
                let x1 = seg.a[0].max(seg.b[0]);
                let yaw = along(FRAC_PI_2, -FRAC_PI_2);
                let mut t = (x0 / 2.0).ceil() * 2.0;
                while t <= x1 {
                    if self.streets_x.iter().all(|s| (t - *s).abs() > 5.0) {
                        for lane in [-lane_offset, lane_offset] {
                            spots.push(((t, z + lane), yaw));
                        }
                    }
                    t += 2.0;
                }
            } else {
                let x = seg.a[0];
                let z0 = seg.a[1].min(seg.b[1]);
                let z1 = seg.a[1].max(seg.b[1]);
                let yaw = along(0.0, PI);
                let mut t = (z0 / 2.0).ceil() * 2.0;
                while t <= z1 {
                    if self.streets_z.iter().all(|s| (t - *s).abs() > 5.0) {
                        for lane in [-lane_offset, lane_offset] {
                            spots.push(((x + lane, t), yaw));
                        }
                    }
                    t += 2.0;
                }
            }
        }
        spots.retain(|(at, yaw)| {
            let ahead = (at.0 + yaw.sin() * 2.0, at.1 + yaw.cos() * 2.0);
            let behind = (at.0 - yaw.sin() * 2.0, at.1 - yaw.cos() * 2.0);
            distance(*at, from) > 3.0
                && self.on_road(*at)
                && self.on_road(ahead)
                && self.on_road(behind)
        });
        spots.sort_by(|a, b| distance(a.0, from).total_cmp(&distance(b.0, from)));
        spots
    }

    pub fn district_at(&self, at: (f32, f32)) -> District {
        if let Some(park) = self.park_rect {
            if park.contains(at, 2.0) {
                return District::Park;
            }
        }
        if self.block_districts.is_empty() || self.streets_x.len() < 2 || self.streets_z.len() < 2
        {
            return District::Downtown;
        }
        let bx = block_index_for(at.0, &self.streets_x);
        let bz = block_index_for(at.1, &self.streets_z);
        self.block_districts[bx][bz]
    }

    pub fn route_avoiding(
        &self,
        from: (f32, f32),
        goal: (f32, f32),
        driving: bool,
        avoid: &[((f32, f32), f32)],
        blocked_rects: &[Rect],
    ) -> VecDeque<(f32, f32)> {
        let n = self.nav_n;
        let half = self.nav_half;
        let cell = |at: (f32, f32)| -> usize {
            let x = (at.0 + half).round().clamp(0.0, half * 2.0) as usize;
            let z = (at.1 + half).round().clamp(0.0, half * 2.0) as usize;
            z * n + x
        };
        let point = |id: usize| -> (f32, f32) { ((id % n) as f32 - half, (id / n) as f32 - half) };
        let passable = if driving {
            &self.road_grid
        } else {
            &self.walk_grid
        };
        let rect_margin = if driving { CAR } else { BODY };
        let rect_blocked = |p: (f32, f32)| {
            !blocked_rects.is_empty() && blocked_rects.iter().any(|r| r.contains(p, rect_margin))
        };
        let hazard = |p: (f32, f32)| avoid.iter().any(|(at, r)| distance(p, *at) < *r);

        let snap = |orig_id: usize, orig_pt: (f32, f32)| -> usize {
            if passable[orig_id] && !rect_blocked(orig_pt) {
                return orig_id;
            }
            let (gx, gz) = ((orig_id % n) as i32, (orig_id / n) as i32);
            (-3..=3)
                .flat_map(|dz| (-3..=3).map(move |dx| (gx + dx, gz + dz)))
                .filter(|&(x, z)| (0..n as i32).contains(&x) && (0..n as i32).contains(&z))
                .map(|(x, z)| z as usize * n + x as usize)
                .filter(|&id| passable[id] && !rect_blocked(point(id)))
                .min_by(|&a, &b| distance(point(a), orig_pt).total_cmp(&distance(point(b), orig_pt)))
                .unwrap_or(orig_id)
        };

        let start = snap(cell(from), from);
        let end = snap(cell(goal), goal);

        let (end_x, end_z) = ((end % n) as u32, (end / n) as u32);
        let heuristic = |id: usize| -> u32 {
            let x = (id % n) as u32;
            let z = (id / n) as u32;
            x.abs_diff(end_x) + z.abs_diff(end_z)
        };

        let total = n * n;
        let mut g_score = vec![u32::MAX; total];
        let mut prior = vec![usize::MAX; total];
        g_score[start] = 0;
        prior[start] = start;

        let mut heap = BinaryHeap::new();
        heap.push(Reverse((heuristic(start), 0u32, start)));

        while let Some(Reverse((_, g, id))) = heap.pop() {
            if id == end {
                break;
            }
            if g > g_score[id] {
                continue;
            }
            let x = id % n;
            let z = id / n;
            for (nx, nz) in [
                (x.wrapping_sub(1), z),
                (x + 1, z),
                (x, z.wrapping_sub(1)),
                (x, z + 1),
            ] {
                if nx >= n || nz >= n {
                    continue;
                }
                let next = nz * n + nx;
                if !passable[next] {
                    continue;
                }
                let p = point(next);
                if rect_blocked(p) || (next != end && hazard(p)) {
                    continue;
                }
                let ng = g + 1;
                if ng < g_score[next] {
                    g_score[next] = ng;
                    prior[next] = id;
                    heap.push(Reverse((ng + heuristic(next), ng, next)));
                }
            }
        }

        if prior[end] == usize::MAX {
            return VecDeque::new();
        }

        let mut cells = Vec::new();
        let mut id = end;
        while id != start {
            cells.push(point(id));
            id = prior[id];
        }
        cells.reverse();
        let goal_cell = cell(goal);
        if passable[goal_cell] && !rect_blocked(goal) {
            cells.push(goal);
        }
        if driving {
            return cells.into();
        }

        // String-pull foot paths with `clear_walk` while respecting `avoid` and `blocked_rects`.
        let mut path = VecDeque::new();
        let mut here = from;
        let mut index = 0;
        while index < cells.len() {
            let mut far = index;
            while far + 1 < cells.len()
                && self.clear_walk(here, cells[far + 1])
                && blocked_rects
                    .iter()
                    .all(|r| !r.crosses(here, cells[far + 1], BODY + 0.05))
                && avoid
                    .iter()
                    .all(|(at, r)| segment_distance(*at, here, cells[far + 1]) >= *r)
            {
                far += 1;
            }
            path.push_back(cells[far]);
            here = cells[far];
            index = far + 1;
        }
        path
    }
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    (a + PI).rem_euclid(2.0 * PI) - PI
}

fn closest_on_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let dx = b.0 - a.0;
    let dz = b.1 - a.1;
    let len_sq = dx * dx + dz * dz;
    if len_sq < 1e-6 {
        return a;
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / len_sq).clamp(0.0, 1.0);
    (a.0 + dx * t, a.1 + dz * t)
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    distance(p, closest_on_segment(p, a, b))
}

fn block_index_for(coord: f32, streets: &[f32]) -> usize {
    let blocks = streets.len().saturating_sub(1);
    if blocks == 0 {
        return 0;
    }
    for i in 0..blocks {
        if coord <= streets[i + 1] {
            return i;
        }
    }
    blocks - 1
}

fn rects_overlap(a: &Rect, b: &Rect, gap: f32) -> bool {
    a.min[0] < b.max[0] + gap
        && a.max[0] > b.min[0] - gap
        && a.min[1] < b.max[1] + gap
        && a.max[1] > b.min[1] - gap
}

fn rect_grown(r: Rect, margin: f32) -> Rect {
    Rect::new(
        r.min[0] - margin,
        r.min[1] - margin,
        r.max[0] + margin,
        r.max[1] + margin,
    )
}

fn build_nav_grids(
    half_extent: f32,
    map: &mut CityMap,
) {
    let nav_half = half_extent - 1.0;
    let nav_n = (nav_half * 2.0) as usize + 1;
    let total = nav_n * nav_n;
    let mut walk_grid = Vec::with_capacity(total);
    let mut road_grid = Vec::with_capacity(total);
    for id in 0..total {
        let p = ((id % nav_n) as f32 - nav_half, (id / nav_n) as f32 - nav_half);
        walk_grid.push(map.walkable(p));
        road_grid.push(map.on_road(p));
    }
    map.nav_n = nav_n;
    map.nav_half = nav_half;
    map.walk_grid = walk_grid;
    map.road_grid = road_grid;
}

fn build_classic_frozen() -> CityMap {
    let half_extent = 68.0;
    let streets_x = vec![-64.0, -40.0, -16.0, 16.0, 40.0, 64.0];
    let streets_z = vec![-64.0, -40.0, -16.0, 16.0, 40.0, 64.0];
    let arterial_x = vec![false; 6];
    let arterial_z = vec![false; 6];

    let mut roads = Vec::with_capacity(12);
    for &x in &streets_x {
        roads.push(RoadSegment {
            id: roads.len(),
            a: [x, -64.0],
            b: [x, 64.0],
            width: 4.4,
            speed_limit: ROAD_TOP_SPEED,
            arterial: false,
        });
    }
    for &z in &streets_z {
        roads.push(RoadSegment {
            id: roads.len(),
            a: [-64.0, z],
            b: [64.0, z],
            width: 4.4,
            speed_limit: ROAD_TOP_SPEED,
            arterial: false,
        });
    }

    let heist_buildings = city_buildings::heist_buildings().to_vec();
    let blocks = city_buildings::blocks().to_vec();

    // Parse frozen.json props for matching visual props and lamp spots.
    let frozen: serde_json::Value = serde_json::from_str(include_str!(
        "../../canvases/src/party/board/maps/frozen.json"
    ))
    .expect("classic frozen.json");
    let mut props = Vec::new();
    let mut lamp_spots = Vec::new();
    if let Some(arr) = frozen["props"].as_array() {
        for p in arr {
            let Some(model) = p["model"].as_str() else {
                continue;
            };
            let Some(x) = p["x"].as_f64().map(|v| v as f32) else {
                continue;
            };
            let Some(z) = p["z"].as_f64().map(|v| v as f32) else {
                continue;
            };
            let scale = p["scale"].as_f64().unwrap_or(1.0) as f32;
            let yaw = p["yaw"].as_f64().unwrap_or(0.0) as f32;
            if model == "lightpost-single" {
                lamp_spots.push((x, z));
            }
            let solid = city_buildings::model_half(model).map(|(hx, hz)| {
                let quarter = (yaw as f64).sin().abs() > 0.5;
                let (hx, hz) = if quarter { (hz, hx) } else { (hx, hz) };
                city_buildings::off_streets(Rect::new(
                    x - hx * scale,
                    z - hz * scale,
                    x + hx * scale,
                    z + hz * scale,
                ))
            });
            props.push(TownProp {
                model: model.to_string(),
                x,
                z,
                yaw,
                scale,
                solid,
                district: District::Downtown,
            });
        }
    }

    let targets = vec![HeistTarget {
        id: "bank",
        name: "Downtown Bank",
        district: District::Downtown,
        bank_area: city_buildings::BANK_AREA,
        vault: (8.0, 30.0),
        cameras: (-1.8, 33.2),
        lookout: (13.4, 36.6),
        power_area: city_buildings::POWER_AREA,
        power: (-9.0, 32.0),
        bank_building_index: 0,
        power_building_index: 1,
        bank_facing: 0,
        power_facing: 2,
    }];

    let jail_area = city_buildings::JAIL_AREA;
    let jail = (28.0, -29.0);
    let jail_cell = (28.0, -33.5);
    let jail_exit = (28.0, -22.0);
    let bay = (35.5, -28.0);
    let crew_spawn = (-28.0, 28.0);

    let patrol_points = vec![
        (16.0, 16.0),
        (40.0, 16.0),
        (40.0, 40.0),
        (-16.0, 40.0),
        (-40.0, 40.0),
        (-40.0, 16.0),
        (-40.0, -16.0),
        (-40.0, -40.0),
        (16.0, -40.0),
        (40.0, -40.0),
        (40.0, -16.0),
        (16.0, -16.0),
    ];

    let spatial = SpatialGrid::new(
        half_extent,
        SPATIAL_CELL_SIZE,
        &blocks,
        &heist_buildings,
        &[],
    );

    let mut map = CityMap {
        seed: 0,
        size: MapSize::Classic,
        feature: MacroFeature::Classic,
        half_extent,
        streets_x,
        streets_z,
        arterial_x,
        arterial_z,
        roads,
        water_channel: None,
        bridges: Vec::new(),
        water_blocks: Vec::new(),
        park_rect: None,
        rail_z: None,
        crossings: Vec::new(),
        heist_buildings,
        targets,
        jail_area,
        jail,
        jail_cell,
        jail_exit,
        jail_facing: 0,
        jail_building_index: 2,
        bay,
        garages: Vec::new(),
        crew_spawn,
        patrol_points,
        pad_spots: Vec::new(),
        lamp_spots,
        alley_lights: Vec::new(),
        props,
        blocks,
        block_districts: vec![vec![District::Downtown; 5]; 5],
        spatial,
        nav_n: 0,
        nav_half: 0.0,
        walk_grid: Vec::new(),
        road_grid: Vec::new(),
    };

    // Populate garages with accurate kerbs from `clear_lanes`.
    let mut garages = Vec::with_capacity(4);
    for (idx, g) in city_buildings::GARAGES.iter().enumerate() {
        let kerb = map
            .clear_lanes(g.van, 0.0)
            .into_iter()
            .min_by(|a, b| distance(a.0, g.van).total_cmp(&distance(b.0, g.van)))
            .map(|(p, _)| p)
            .unwrap_or_else(|| map.road_point(g.van));
        garages.push(GarageSpot {
            id: g.id,
            colour_index: idx,
            area: g.area,
            van: g.van,
            kerb,
            door_yaw: 0.0,
            building_index: 3 + idx,
        });
    }
    map.garages = garages;

    // Populate classic pad_spots matching `city_items::pad_spots`.
    let mut landmarks = vec![(8.0, 30.0), (-9.0, 32.0), jail, jail_exit, crew_spawn];
    landmarks.extend(map.garages.iter().map(|g| g.van));
    let mut pad_spots = Vec::new();
    for s in [-40.0, -16.0, 16.0, 40.0] {
        for t in [-52.0, -28.0, 4.0, 28.0, 52.0] {
            for p in [(s + 3.2, t), (t, s - 3.2)] {
                if map.walkable(p)
                    && map.room_at(p).is_none()
                    && landmarks.iter().all(|l| distance(*l, p) > 10.0)
                    && pad_spots.iter().all(|q: &(f32, f32)| distance(*q, p) > 12.0)
                {
                    pad_spots.push(p);
                }
            }
        }
    }
    pad_spots.truncate(20);
    map.pad_spots = pad_spots;

    build_nav_grids(half_extent, &mut map);
    map
}

// ---------------------------------------------------------------------------
// Local-space building templates & rigid 90-degree transforms
// ---------------------------------------------------------------------------

struct LocalLine {
    from: (f32, f32),
    to: (f32, f32),
    doors: Vec<(f32, f32)>,
    bars: bool,
}

fn build_local_building(
    kind: Kind,
    area: Rect,
    north_doors: Vec<(f32, f32)>,
    south_doors: Vec<(f32, f32)>,
    east_doors: Vec<(f32, f32)>,
    west_doors: Vec<(f32, f32)>,
    inner: Vec<LocalLine>,
    rooms: Vec<Room>,
    furniture: Vec<Furniture>,
) -> Building {
    let [x0, z0] = area.min;
    let [x1, z1] = area.max;
    let mut lines = vec![
        LocalLine {
            from: (x0, z1),
            to: (x1, z1),
            doors: north_doors,
            bars: false,
        },
        LocalLine {
            from: (x0, z0),
            to: (x1, z0),
            doors: south_doors,
            bars: false,
        },
        LocalLine {
            from: (x1, z0),
            to: (x1, z1),
            doors: east_doors,
            bars: false,
        },
        LocalLine {
            from: (x0, z0),
            to: (x0, z1),
            doors: west_doors,
            bars: false,
        },
    ];
    let outer = lines.len();
    lines.extend(inner);

    let mut walls = Vec::new();
    let mut doors = Vec::new();
    let half = WALL / 2.0;

    for (index, line) in lines.iter().enumerate() {
        let along_x = (line.to.1 - line.from.1).abs() < 1e-3;
        let (start, end, fixed) = if along_x {
            (
                line.from.0.min(line.to.0),
                line.from.0.max(line.to.0),
                line.from.1,
            )
        } else {
            (
                line.from.1.min(line.to.1),
                line.from.1.max(line.to.1),
                line.from.0,
            )
        };
        let mut cuts: Vec<(f32, f32)> = line
            .doors
            .iter()
            .map(|&(center, width)| (center - width / 2.0, center + width / 2.0))
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(center, width) in &line.doors {
            doors.push(Door {
                at: if along_x {
                    [center, fixed]
                } else {
                    [fixed, center]
                },
                along_x,
                width,
                outer: index < outer,
            });
        }
        let mut cursor = start - half;
        for (lo, hi) in cuts.into_iter().chain([(end + half, end + half)]) {
            if lo > cursor + 1e-3 {
                let wall_area = if along_x {
                    Rect::new(cursor, fixed - half, lo, fixed + half)
                } else {
                    Rect::new(fixed - half, cursor, fixed + half, lo)
                };
                walls.push(Solid {
                    area: wall_area,
                    bars: line.bars,
                });
            }
            cursor = hi;
        }
    }

    Building {
        kind,
        area,
        rooms,
        doors,
        walls,
        furniture,
    }
}

/// Rotates `(x, z)` so local North (`+Z`) faces `facing`:
/// `0` = North (+Z), `1` = East (+X), `2` = South (-Z), `3` = West (-X),
/// then translates by `origin`.
fn transform_point(p: (f32, f32), origin: (f32, f32), facing: u8) -> (f32, f32) {
    let (rx, rz) = match facing & 3 {
        0 => (p.0, p.1),
        1 => (p.1, -p.0),
        2 => (-p.0, -p.1),
        _ => (-p.1, p.0),
    };
    (origin.0 + rx, origin.1 + rz)
}

fn transform_rect(r: Rect, origin: (f32, f32), facing: u8) -> Rect {
    let a = transform_point((r.min[0], r.min[1]), origin, facing);
    let b = transform_point((r.max[0], r.max[1]), origin, facing);
    Rect::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// Rotates a local-space `Building` by `facing * 90°` around `(0, 0)` and translates to `origin`.
pub fn transform_building(local: &Building, origin: (f32, f32), facing: u8) -> Building {
    let quarter_turn = (facing & 3) % 2 == 1;
    Building {
        kind: local.kind,
        area: transform_rect(local.area, origin, facing),
        rooms: local
            .rooms
            .iter()
            .map(|r| Room {
                id: r.id,
                area: transform_rect(r.area, origin, facing),
            })
            .collect(),
        doors: local
            .doors
            .iter()
            .map(|d| {
                let p = transform_point((d.at[0], d.at[1]), origin, facing);
                Door {
                    at: [p.0, p.1],
                    along_x: if quarter_turn { !d.along_x } else { d.along_x },
                    width: d.width,
                    outer: d.outer,
                }
            })
            .collect(),
        walls: local
            .walls
            .iter()
            .map(|w| Solid {
                area: transform_rect(w.area, origin, facing),
                bars: w.bars,
            })
            .collect(),
        furniture: local
            .furniture
            .iter()
            .map(|f| Furniture {
                area: transform_rect(f.area, origin, facing),
                height: f.height,
                look: f.look,
            })
            .collect(),
    }
}

fn facing_yaw(facing: u8) -> f32 {
    match facing & 3 {
        0 => 0.0,
        1 => FRAC_PI_2,
        2 => PI,
        _ => -FRAC_PI_2,
    }
}

struct BankTemplate {
    building: Building,
    vault: (f32, f32),
    cameras: (f32, f32),
    lookout: (f32, f32),
}

fn bank_template(variant: usize) -> BankTemplate {
    match variant % 3 {
        // Classic-inspired wide bank with front door + central vault partition.
        0 => {
            let area = Rect::new(-6.5, -4.8, 6.5, 4.8);
            let building = build_local_building(
                Kind::Bank,
                area,
                vec![(-2.0, DOOR)],
                vec![],
                vec![],
                vec![],
                vec![LocalLine {
                    from: (0.8, -4.8),
                    to: (0.8, 4.8),
                    doors: vec![(0.0, 2.0)],
                    bars: false,
                }],
                vec![
                    Room {
                        id: "bank",
                        area: Rect::new(-6.5, -4.8, 0.8, 4.8),
                    },
                    Room {
                        id: "vault",
                        area: Rect::new(0.8, -4.8, 6.5, 4.8),
                    },
                ],
                vec![
                    Furniture {
                        area: Rect::new(-4.8, -3.2, -4.0, 1.4),
                        height: 1.1,
                        look: "counter",
                    },
                    Furniture {
                        area: Rect::new(5.4, -3.8, 6.2, -2.2),
                        height: 2.2,
                        look: "safe",
                    },
                    Furniture {
                        area: Rect::new(5.4, 2.2, 6.2, 3.8),
                        height: 2.2,
                        look: "safe",
                    },
                    Furniture {
                        area: Rect::new(2.8, -4.3, 4.2, -3.4),
                        height: 1.0,
                        look: "table",
                    },
                ],
            );
            BankTemplate {
                building,
                vault: (3.8, 0.0),
                cameras: (-5.2, 3.2),
                lookout: (4.6, 6.4),
            }
        }
        // Corner-entry bank with back-alley door.
        1 => {
            let area = Rect::new(-6.5, -4.8, 6.5, 4.8);
            let building = build_local_building(
                Kind::Bank,
                area,
                vec![(-3.4, DOOR)],
                vec![(-3.4, DOOR)],
                vec![],
                vec![],
                vec![LocalLine {
                    from: (0.8, -4.8),
                    to: (0.8, 4.8),
                    doors: vec![(1.4, 2.0)],
                    bars: false,
                }],
                vec![
                    Room {
                        id: "bank",
                        area: Rect::new(-6.5, -4.8, 0.8, 4.8),
                    },
                    Room {
                        id: "vault",
                        area: Rect::new(0.8, -4.8, 6.5, 4.8),
                    },
                ],
                vec![
                    Furniture {
                        area: Rect::new(-5.7, -2.0, -4.9, 2.0),
                        height: 1.1,
                        look: "counter",
                    },
                    Furniture {
                        area: Rect::new(5.4, -3.6, 6.2, -2.0),
                        height: 2.2,
                        look: "safe",
                    },
                    Furniture {
                        area: Rect::new(5.4, 2.0, 6.2, 3.6),
                        height: 2.2,
                        look: "safe",
                    },
                    Furniture {
                        area: Rect::new(2.8, -4.2, 4.2, -3.3),
                        height: 1.0,
                        look: "table",
                    },
                ],
            );
            BankTemplate {
                building,
                vault: (3.8, -0.4),
                cameras: (-0.8, 3.2),
                lookout: (4.6, 6.4),
            }
        }
        // Deep-vault square bank with front + west side door.
        _ => {
            let area = Rect::new(-5.6, -5.6, 5.6, 5.6);
            let building = build_local_building(
                Kind::Bank,
                area,
                vec![(0.0, DOOR)],
                vec![],
                vec![],
                vec![(2.2, DOOR)],
                vec![LocalLine {
                    from: (-5.6, -0.8),
                    to: (5.6, -0.8),
                    doors: vec![(1.8, 2.0)],
                    bars: false,
                }],
                vec![
                    Room {
                        id: "bank",
                        area: Rect::new(-5.6, -0.8, 5.6, 5.6),
                    },
                    Room {
                        id: "vault",
                        area: Rect::new(-5.6, -5.6, 5.6, -0.8),
                    },
                ],
                vec![
                    Furniture {
                        area: Rect::new(-3.8, 1.4, -3.0, 4.2),
                        height: 1.1,
                        look: "counter",
                    },
                    Furniture {
                        area: Rect::new(-4.8, -5.2, -3.2, -4.4),
                        height: 2.2,
                        look: "safe",
                    },
                    Furniture {
                        area: Rect::new(3.2, -5.2, 4.8, -4.4),
                        height: 2.2,
                        look: "safe",
                    },
                    Furniture {
                        area: Rect::new(-1.2, -5.1, 0.8, -4.3),
                        height: 1.0,
                        look: "table",
                    },
                ],
            );
            BankTemplate {
                building,
                vault: (0.0, -2.8),
                cameras: (3.9, 3.9),
                lookout: (4.2, 7.2),
            }
        }
    }
}

struct PowerTemplate {
    building: Building,
    power: (f32, f32),
}

fn power_template(variant: usize) -> PowerTemplate {
    match variant % 2 {
        0 => {
            let area = Rect::new(-3.6, -4.0, 3.6, 4.0);
            let building = build_local_building(
                Kind::Power,
                area,
                vec![(0.0, DOOR)],
                vec![],
                vec![],
                vec![],
                vec![],
                vec![Room { id: "power", area }],
                vec![
                    Furniture {
                        area: Rect::new(-1.2, -3.75, 1.2, -3.15),
                        height: 2.6,
                        look: "panel",
                    },
                    Furniture {
                        area: Rect::new(-3.2, -1.6, -2.0, 0.6),
                        height: 2.0,
                        look: "machine",
                    },
                    Furniture {
                        area: Rect::new(2.0, -1.6, 3.2, 0.6),
                        height: 2.0,
                        look: "machine",
                    },
                ],
            );
            PowerTemplate {
                building,
                power: (0.0, 0.0),
            }
        }
        _ => {
            let area = Rect::new(-4.0, -3.6, 4.0, 3.6);
            let building = build_local_building(
                Kind::Power,
                area,
                vec![(-1.4, DOOR)],
                vec![],
                vec![(0.0, DOOR)],
                vec![],
                vec![],
                vec![Room { id: "power", area }],
                vec![
                    Furniture {
                        area: Rect::new(-3.4, -3.3, -1.0, -2.7),
                        height: 2.6,
                        look: "panel",
                    },
                    Furniture {
                        area: Rect::new(1.6, -3.2, 3.4, -1.8),
                        height: 2.0,
                        look: "machine",
                    },
                ],
            );
            PowerTemplate {
                building,
                power: (0.0, 0.5),
            }
        }
    }
}

struct JailTemplate {
    building: Building,
    jail: (f32, f32),
    jail_cell: (f32, f32),
    jail_exit: (f32, f32),
}

fn jail_template(variant: usize) -> JailTemplate {
    match variant % 2 {
        0 => {
            let area = Rect::new(-2.9, -5.6, 2.9, 5.6);
            let building = build_local_building(
                Kind::Jail,
                area,
                vec![(-0.5, DOOR)],
                vec![],
                vec![],
                vec![],
                vec![LocalLine {
                    from: (-2.9, -0.6),
                    to: (2.9, -0.6),
                    doors: vec![],
                    bars: true,
                }],
                vec![
                    Room {
                        id: "jail",
                        area: Rect::new(-2.9, -0.6, 2.9, 5.6),
                    },
                    Room {
                        id: "cell",
                        area: Rect::new(-2.9, -5.6, 2.9, -0.6),
                    },
                ],
                vec![
                    Furniture {
                        area: Rect::new(1.4, 1.7, 2.4, 4.1),
                        height: 1.1,
                        look: "desk",
                    },
                    Furniture {
                        area: Rect::new(-2.45, 2.1, -1.75, 4.7),
                        height: 0.5,
                        look: "bench",
                    },
                ],
            );
            JailTemplate {
                building,
                jail: (-0.3, 1.8),
                jail_cell: (0.0, -3.1),
                jail_exit: (-0.5, 8.2),
            }
        }
        _ => {
            let area = Rect::new(-3.8, -5.0, 3.8, 5.0);
            let building = build_local_building(
                Kind::Jail,
                area,
                vec![(-1.0, DOOR)],
                vec![],
                vec![],
                vec![],
                vec![LocalLine {
                    from: (-3.8, -0.5),
                    to: (3.8, -0.5),
                    doors: vec![],
                    bars: true,
                }],
                vec![
                    Room {
                        id: "jail",
                        area: Rect::new(-3.8, -0.5, 3.8, 5.0),
                    },
                    Room {
                        id: "cell",
                        area: Rect::new(-3.8, -5.0, 3.8, -0.5),
                    },
                ],
                vec![
                    Furniture {
                        area: Rect::new(1.8, 1.5, 3.2, 3.8),
                        height: 1.1,
                        look: "desk",
                    },
                    Furniture {
                        area: Rect::new(-3.3, 1.8, -2.5, 4.0),
                        height: 0.5,
                        look: "bench",
                    },
                ],
            );
            JailTemplate {
                building,
                jail: (-0.5, 1.8),
                jail_cell: (0.0, -2.8),
                jail_exit: (-1.0, 7.6),
            }
        }
    }
}

fn garage_template(id: &'static str) -> (Building, (f32, f32)) {
    let area = Rect::new(-2.65, -5.6, 2.65, 5.6);
    let building = build_local_building(
        Kind::Garage,
        area,
        vec![(0.5, DOOR)],
        vec![(0.5, 3.0)],
        vec![],
        vec![],
        vec![],
        vec![Room { id, area }],
        vec![Furniture {
            area: Rect::new(-2.35, 3.5, -1.75, 5.3),
            height: 1.8,
            look: "shelf",
        }],
    );
    (building, (0.0, 0.4))
}

// ---------------------------------------------------------------------------
// Procedural map generation
// ---------------------------------------------------------------------------

fn generate_street_coords(count: usize, span: f32, rng: &mut StdRng) -> Vec<f32> {
    let gaps = count - 1;
    let total_span = span * 2.0;
    let mut coords = Vec::with_capacity(count);
    let mut cur = -span;
    coords.push(cur);
    let mut remaining = total_span;
    for k in 0..gaps {
        let rem_gaps = (gaps - 1 - k) as f32;
        if k == gaps - 1 {
            cur = span;
        } else {
            let lo = 22.0_f32.max(remaining - rem_gaps * 36.0);
            let hi = 36.0_f32.min(remaining - rem_gaps * 22.0);
            let raw = if hi > lo + 0.1 {
                rng.random_range(lo..=hi)
            } else {
                (lo + hi) * 0.5
            };
            let w = raw.round().clamp(lo, hi);
            cur += w;
            remaining -= w;
        }
        coords.push(cur);
    }
    coords
}

fn pick_arterials(
    n: usize,
    target_total: usize,
    boulevard: Option<(bool, usize)>,
    rng: &mut StdRng,
) -> (Vec<bool>, Vec<bool>) {
    let mut ax = vec![false; n];
    let mut az = vec![false; n];
    let mut count = 0;
    if let Some((is_x, mid)) = boulevard {
        if is_x {
            ax[mid] = true;
        } else {
            az[mid] = true;
        }
        count += 1;
    }
    let mut candidates: Vec<(bool, usize)> = Vec::new();
    for i in 1..(n - 1) {
        candidates.push((true, i));
        candidates.push((false, i));
    }
    candidates.shuffle(rng);
    for (is_x, idx) in candidates {
        if count >= target_total {
            break;
        }
        let arr = if is_x { &mut ax } else { &mut az };
        if arr[idx] {
            continue;
        }
        // Avoid two directly adjacent arterials when possible.
        if (idx > 0 && arr[idx - 1]) || (idx + 1 < n && arr[idx + 1]) {
            continue;
        }
        arr[idx] = true;
        count += 1;
    }
    (ax, az)
}

fn street_curb(arterial: bool, is_boulevard: bool) -> f32 {
    if is_boulevard {
        CURB_BOULEVARD
    } else if arterial {
        CURB_ARTERIAL
    } else {
        CURB_REGULAR
    }
}

fn block_buildable_rect(
    bx: usize,
    bz: usize,
    streets_x: &[f32],
    streets_z: &[f32],
    arterial_x: &[bool],
    arterial_z: &[bool],
    boulevard: Option<(bool, usize)>,
) -> Rect {
    let is_blvd = |is_x: bool, idx: usize| boulevard == Some((is_x, idx));
    let cw = street_curb(arterial_x[bx], is_blvd(true, bx));
    let ce = street_curb(arterial_x[bx + 1], is_blvd(true, bx + 1));
    let cs = street_curb(arterial_z[bz], is_blvd(false, bz));
    let cn = street_curb(arterial_z[bz + 1], is_blvd(false, bz + 1));
    Rect::new(
        streets_x[bx] + cw,
        streets_z[bz] + cs,
        streets_x[bx + 1] - ce,
        streets_z[bz + 1] - cn,
    )
}

/// Computes `(origin, facing)` inside `lot` so a building with `local.area`
/// sits inside `lot` with its front wall (`+Z` in local space) along the chosen street side.
fn place_in_block(
    local_area: Rect,
    lot: Rect,
    facing: u8,
    min_front_curb: f32,
    extra_curbs: [f32; 4], // [west, south, east, north]
) -> Option<(f32, f32)> {
    let [lx0, lz0] = local_area.min;
    let [lx1, lz1] = local_area.max;
    // Transform centered around (0,0) to see local extents relative to origin.
    let rel = transform_rect(Rect::new(lx0, lz0, lx1, lz1), (0.0, 0.0), facing);
    let bw = rel.max[0] - rel.min[0];
    let bh = rel.max[1] - rel.min[1];
    let avail_w = lot.max[0] - lot.min[0];
    let avail_h = lot.max[1] - lot.min[1];
    if avail_w < bw + 0.8 || avail_h < bh + 0.8 {
        return None;
    }

    let front_extra = match facing & 3 {
        0 => (min_front_curb - extra_curbs[3]).max(0.0),
        1 => (min_front_curb - extra_curbs[2]).max(0.0),
        2 => (min_front_curb - extra_curbs[1]).max(0.0),
        _ => (min_front_curb - extra_curbs[0]).max(0.0),
    };

    let cx = (lot.min[0] + lot.max[0]) * 0.5;
    let cz = (lot.min[1] + lot.max[1]) * 0.5;

    let origin = match facing & 3 {
        0 => (cx, lot.max[1] - front_extra - rel.max[1] - 0.2),
        1 => (lot.max[0] - front_extra - rel.max[0] - 0.2, cz),
        2 => (cx, lot.min[1] + front_extra - rel.min[1] + 0.2),
        _ => (lot.min[0] + front_extra - rel.min[0] + 0.2, cz),
    };

    let placed = transform_rect(local_area, origin, facing);
    if placed.min[0] < lot.min[0] - 0.01
        || placed.max[0] > lot.max[0] + 0.01
        || placed.min[1] < lot.min[1] - 0.01
        || placed.max[1] > lot.max[1] + 0.01
    {
        return None;
    }
    Some(origin)
}

fn try_generate_procedural(seed: u64, size: MapSize, rng: &mut StdRng) -> Option<CityMap> {
    let (half_extent, n_streets, target_count, garage_count, target_arterials, pad_target) =
        match size {
            MapSize::Classic => return Some(CityMap::classic_frozen()),
            MapSize::Standard => (100.0, 7, 2usize, 4usize, 3usize, 28usize),
            MapSize::Large => (130.0, 9, 3usize, 6usize, 4usize, 40usize),
        };
    let n_blocks = n_streets - 1;
    let span = half_extent - 8.0;

    let features = [
        MacroFeature::CentralPark,
        MacroFeature::CanalBridges,
        MacroFeature::Boulevard,
        MacroFeature::RailCorridor,
    ];
    let feature = features[((seed ^ (seed >> 8)) as usize) % 4];

    let streets_x = generate_street_coords(n_streets, span, rng);
    let streets_z = generate_street_coords(n_streets, span, rng);

    let boulevard = if feature == MacroFeature::Boulevard {
        Some((rng.random_bool(0.5), n_streets / 2))
    } else {
        None
    };

    let (arterial_x, arterial_z) = pick_arterials(n_streets, target_arterials, boulevard, rng);

    let mut roads = Vec::with_capacity(n_streets * 2);
    for (i, &x) in streets_x.iter().enumerate() {
        let is_blvd = boulevard == Some((true, i));
        let art = arterial_x[i];
        let (width, speed_limit) = if is_blvd {
            (BOULEVARD_ROAD_WIDTH, BOULEVARD_TOP_SPEED)
        } else if art {
            (ARTERIAL_ROAD_WIDTH, ARTERIAL_TOP_SPEED)
        } else {
            (REGULAR_ROAD_WIDTH, ROAD_TOP_SPEED)
        };
        roads.push(RoadSegment {
            id: roads.len(),
            a: [x, -span],
            b: [x, span],
            width,
            speed_limit,
            arterial: art,
        });
    }
    for (j, &z) in streets_z.iter().enumerate() {
        let is_blvd = boulevard == Some((false, j));
        let art = arterial_z[j];
        let (width, speed_limit) = if is_blvd {
            (BOULEVARD_ROAD_WIDTH, BOULEVARD_TOP_SPEED)
        } else if art {
            (ARTERIAL_ROAD_WIDTH, ARTERIAL_TOP_SPEED)
        } else {
            (REGULAR_ROAD_WIDTH, ROAD_TOP_SPEED)
        };
        roads.push(RoadSegment {
            id: roads.len(),
            a: [-span, z],
            b: [span, z],
            width,
            speed_limit,
            arterial: art,
        });
    }

    // Macro-feature geometry setup.
    let mut water_channel = None;
    let mut bridges = Vec::new();
    let mut water_blocks = Vec::new();
    let mut park_rect = None;
    let mut park_block: Option<(usize, usize)> = None;
    let mut canal_band: Option<(bool, usize)> = None; // (is_ew, block_gap_idx)
    let mut rail_z = None;
    let mut rail_row: Option<usize> = None;
    let mut crossings = Vec::new();

    match feature {
        MacroFeature::CentralPark => {
            let bx = if rng.random_bool(0.5) {
                n_blocks / 2 - 1
            } else {
                n_blocks / 2
            };
            let bz = if rng.random_bool(0.5) {
                n_blocks / 2 - 1
            } else {
                n_blocks / 2
            };
            let r = block_buildable_rect(
                bx,
                bz,
                &streets_x,
                &streets_z,
                &arterial_x,
                &arterial_z,
                boulevard,
            );
            park_rect = Some(Rect::new(
                r.min[0] + 0.6,
                r.min[1] + 0.6,
                r.max[0] - 0.6,
                r.max[1] - 0.6,
            ));
            park_block = Some((bx, bz));
        }
        MacroFeature::CanalBridges => {
            let ew = rng.random_bool(0.5);
            let gap_idx = if rng.random_bool(0.5) {
                n_blocks / 2
            } else {
                n_blocks / 2 - 1
            };
            canal_band = Some((ew, gap_idx));
            if ew {
                let cz = (streets_z[gap_idx] + streets_z[gap_idx + 1]) * 0.5;
                let chan = Rect::new(-half_extent, cz - 3.0, half_extent, cz + 3.0);
                water_channel = Some(chan);
                let mut cursor = -half_extent;
                for (si, &sx) in streets_x.iter().enumerate() {
                    let rw = if arterial_x[si] {
                        ARTERIAL_ROAD_WIDTH
                    } else {
                        REGULAR_ROAD_WIDTH
                    };
                    let half_bw = rw * 0.5 + 1.0;
                    let b0 = sx - half_bw;
                    let b1 = sx + half_bw;
                    if b0 > cursor + 0.2 {
                        water_blocks.push(Rect::new(cursor, cz - 3.0, b0, cz + 3.0));
                    }
                    let br = Rect::new(b0, cz - 3.2, b1, cz + 3.2);
                    bridges.push(br);
                    if si == n_streets / 2 || si == n_streets / 2 - 1 {
                        crossings.push(CrossingZone {
                            area: br,
                            along_x: false,
                        });
                    }
                    cursor = b1;
                }
                if half_extent > cursor + 0.2 {
                    water_blocks.push(Rect::new(cursor, cz - 3.0, half_extent, cz + 3.0));
                }
            } else {
                let cx = (streets_x[gap_idx] + streets_x[gap_idx + 1]) * 0.5;
                let chan = Rect::new(cx - 3.0, -half_extent, cx + 3.0, half_extent);
                water_channel = Some(chan);
                let mut cursor = -half_extent;
                for (si, &sz) in streets_z.iter().enumerate() {
                    let rw = if arterial_z[si] {
                        ARTERIAL_ROAD_WIDTH
                    } else {
                        REGULAR_ROAD_WIDTH
                    };
                    let half_bw = rw * 0.5 + 1.0;
                    let b0 = sz - half_bw;
                    let b1 = sz + half_bw;
                    if b0 > cursor + 0.2 {
                        water_blocks.push(Rect::new(cx - 3.0, cursor, cx + 3.0, b0));
                    }
                    let br = Rect::new(cx - 3.2, b0, cx + 3.2, b1);
                    bridges.push(br);
                    if si == n_streets / 2 || si == n_streets / 2 - 1 {
                        crossings.push(CrossingZone {
                            area: br,
                            along_x: true,
                        });
                    }
                    cursor = b1;
                }
                if half_extent > cursor + 0.2 {
                    water_blocks.push(Rect::new(cx - 3.0, cursor, cx + 3.0, half_extent));
                }
            }
        }
        MacroFeature::RailCorridor => {
            let bz = if rng.random_bool(0.5) { 1 } else { n_blocks - 2 };
            let rz = (streets_z[bz] + streets_z[bz + 1]) * 0.5;
            rail_z = Some(rz);
            rail_row = Some(bz);
            for (si, &sx) in streets_x.iter().enumerate() {
                let rw = if arterial_x[si] {
                    ARTERIAL_ROAD_WIDTH
                } else {
                    REGULAR_ROAD_WIDTH
                };
                crossings.push(CrossingZone {
                    area: Rect::new(
                        sx - rw * 0.5 - 1.0,
                        rz - 2.2,
                        sx + rw * 0.5 + 1.0,
                        rz + 2.2,
                    ),
                    along_x: true,
                });
            }
        }
        MacroFeature::Classic | MacroFeature::Boulevard => {}
    }

    // District assignment per block.
    let mut quad_districts = [District::Market, District::Industrial, District::Park];
    quad_districts.shuffle(rng);
    let mut block_districts = vec![vec![District::Downtown; n_blocks]; n_blocks];
    for bx in 0..n_blocks {
        for bz in 0..n_blocks {
            if park_block == Some((bx, bz)) {
                block_districts[bx][bz] = District::Park;
                continue;
            }
            let cx = (streets_x[bx] + streets_x[bx + 1]) * 0.5;
            let cz = (streets_z[bz] + streets_z[bz + 1]) * 0.5;
            if cx.abs() < half_extent * 0.35 && cz.abs() < half_extent * 0.35 {
                block_districts[bx][bz] = District::Downtown;
            } else {
                let q = match (cx >= 0.0, cz >= 0.0) {
                    (false, false) => quad_districts[0],
                    (true, false) => quad_districts[1],
                    (false, true) => quad_districts[2],
                    (true, true) => quad_districts[0],
                };
                block_districts[bx][bz] = q;
            }
        }
    }

    let is_block_reserved = |bx: usize, bz: usize| -> bool {
        if park_block == Some((bx, bz)) {
            return true;
        }
        if let Some((ew, idx)) = canal_band {
            if (ew && bz == idx) || (!ew && bx == idx) {
                return true;
            }
        }
        if rail_row == Some(bz) {
            return true;
        }
        false
    };

    let block_curbs = |bx: usize, bz: usize| -> [f32; 4] {
        let is_blvd = |is_x: bool, idx: usize| boulevard == Some((is_x, idx));
        [
            street_curb(arterial_x[bx], is_blvd(true, bx)),
            street_curb(arterial_z[bz], is_blvd(false, bz)),
            street_curb(arterial_x[bx + 1], is_blvd(true, bx + 1)),
            street_curb(arterial_z[bz + 1], is_blvd(false, bz + 1)),
        ]
    };

    let mut used_blocks = vec![vec![false; n_blocks]; n_blocks];
    let mut heist_buildings: Vec<Building> = Vec::new();
    let mut occupied_rects: Vec<Rect> = Vec::new();
    if let Some(pr) = park_rect {
        occupied_rects.push(rect_grown(pr, 0.5));
    }
    if let Some(wc) = water_channel {
        occupied_rects.push(rect_grown(wc, 2.5));
    }
    if let Some(rz) = rail_z {
        occupied_rects.push(Rect::new(-half_extent, rz - 3.5, half_extent, rz + 3.5));
    }

    let reserve_building =
        |b: &Building, extra_spots: &[(f32, f32)], occupied: &mut Vec<Rect>| {
            occupied.push(rect_grown(b.area, 1.8));
            for d in &b.doors {
                if d.outer {
                    occupied.push(Rect::new(
                        d.at[0] - 2.4,
                        d.at[1] - 2.4,
                        d.at[0] + 2.4,
                        d.at[1] + 2.4,
                    ));
                }
            }
            for &s in extra_spots {
                occupied.push(Rect::new(s.0 - 2.2, s.1 - 2.2, s.0 + 2.2, s.1 + 2.2));
            }
        };

    // 1. Place Jail in an outer quadrant block.
    let mut jail_candidates: Vec<(usize, usize)> = Vec::new();
    for bx in 0..n_blocks {
        for bz in 0..n_blocks {
            if is_block_reserved(bx, bz) {
                continue;
            }
            let edge = bx == 0 || bx == n_blocks - 1 || bz == 0 || bz == n_blocks - 1;
            if edge {
                jail_candidates.push((bx, bz));
            }
        }
    }
    jail_candidates.shuffle(rng);
    let jail_tpl = jail_template(rng.random_range(0..2));
    let mut jail_placed = None;
    for (bx, bz) in jail_candidates {
        let lot = block_buildable_rect(
            bx,
            bz,
            &streets_x,
            &streets_z,
            &arterial_x,
            &arterial_z,
            boulevard,
        );
        let curbs = block_curbs(bx, bz);
        let mut facings = [0u8, 1, 2, 3];
        facings.shuffle(rng);
        for facing in facings {
            if let Some(origin) = place_in_block(jail_tpl.building.area, lot, facing, 4.6, curbs) {
                let jb = transform_building(&jail_tpl.building, origin, facing);
                let j_pt = transform_point(jail_tpl.jail, origin, facing);
                let j_cell = transform_point(jail_tpl.jail_cell, origin, facing);
                let j_exit = transform_point(jail_tpl.jail_exit, origin, facing);
                if j_exit.0.abs() >= half_extent - 2.0 || j_exit.1.abs() >= half_extent - 2.0 {
                    continue;
                }
                used_blocks[bx][bz] = true;
                jail_placed = Some((bx, bz, jb, j_pt, j_cell, j_exit, facing));
                break;
            }
        }
        if jail_placed.is_some() {
            break;
        }
    }
    let (jail_bx, jail_bz, jail_building, jail, jail_cell, jail_exit, jail_facing) = jail_placed?;
    let jail_area = jail_building.area;
    let jail_building_index = heist_buildings.len();
    reserve_building(&jail_building, &[jail_exit], &mut occupied_rects);
    heist_buildings.push(jail_building);

    // Place motor-pool repair bay beside the jail (inside the jail block if wide enough,
    // otherwise on a clear road lane near `jail_exit`).
    let jail_lot = block_buildable_rect(
        jail_bx,
        jail_bz,
        &streets_x,
        &streets_z,
        &arterial_x,
        &arterial_z,
        boulevard,
    );
    let bay_candidates = [
        (jail_area.max[0] + 3.2, (jail_area.min[1] + jail_area.max[1]) * 0.5),
        (jail_area.min[0] - 3.2, (jail_area.min[1] + jail_area.max[1]) * 0.5),
        ((jail_area.min[0] + jail_area.max[0]) * 0.5, jail_area.max[1] + 3.2),
        ((jail_area.min[0] + jail_area.max[0]) * 0.5, jail_area.min[1] - 3.2),
    ];
    let bay = bay_candidates
        .into_iter()
        .find(|&p| {
            p.0 > jail_lot.min[0] + 1.5
                && p.0 < jail_lot.max[0] - 1.5
                && p.1 > jail_lot.min[1] + 1.5
                && p.1 < jail_lot.max[1] - 1.5
                && !jail_area.contains(p, CAR + 0.4)
                && distance(p, jail_exit) > 3.0
        })
        .unwrap_or_else(|| {
            // Fallback: on the nearest street segment beside jail_exit.
            let mut best = jail_exit;
            let mut best_d = f32::INFINITY;
            for seg in &roads {
                let p = closest_on_segment(jail_exit, (seg.a[0], seg.a[1]), (seg.b[0], seg.b[1]));
                let d = distance(p, jail_exit);
                if d < best_d && !jail_area.contains(p, CAR + 0.2) {
                    best_d = d;
                    best = p;
                }
            }
            best
        });
    occupied_rects.push(Rect::new(bay.0 - 2.6, bay.1 - 2.6, bay.0 + 2.6, bay.1 + 2.6));

    // 2. Place HeistTargets (2 for Standard, 3 for Large).
    let target_specs: [(&'static str, &'static str); 3] = [
        ("bank", "Downtown Bank"),
        ("market_exchange", "Market Exchange"),
        ("harbor_vault", "Harbor Vault"),
    ];
    let mut targets = Vec::with_capacity(target_count);

    for t_idx in 0..target_count {
        let mut bank_blocks: Vec<(usize, usize)> = Vec::new();
        for bx in 0..n_blocks {
            for bz in 0..n_blocks {
                if used_blocks[bx][bz] || is_block_reserved(bx, bz) {
                    continue;
                }
                bank_blocks.push((bx, bz));
            }
        }
        // Sort so target 0 prefers central Downtown blocks, later targets prefer spread across distinct quadrants.
        bank_blocks.shuffle(rng);
        bank_blocks.sort_by(|&(ax, az), &(bx_i, bz_i)| {
            let ac = (
                (streets_x[ax] + streets_x[ax + 1]) * 0.5,
                (streets_z[az] + streets_z[az + 1]) * 0.5,
            );
            let bc = (
                (streets_x[bx_i] + streets_x[bx_i + 1]) * 0.5,
                (streets_z[bz_i] + streets_z[bz_i + 1]) * 0.5,
            );
            if t_idx == 0 {
                let ad = ac.0.hypot(ac.1);
                let bd = bc.0.hypot(bc.1);
                ad.total_cmp(&bd)
            } else {
                let a_min = targets
                    .iter()
                    .map(|t: &HeistTarget| distance(ac, t.vault))
                    .fold(f32::INFINITY, f32::min);
                let b_min = targets
                    .iter()
                    .map(|t: &HeistTarget| distance(bc, t.vault))
                    .fold(f32::INFINITY, f32::min);
                b_min.total_cmp(&a_min)
            }
        });

        let bank_tpl = bank_template((seed as usize).wrapping_add(t_idx) + rng.random_range(0..3));
        let power_tpl = power_template((seed as usize).wrapping_add(t_idx) + rng.random_range(0..2));

        let mut placed_target = None;
        for &(bbx, bbz) in &bank_blocks {
            let blot = block_buildable_rect(
                bbx,
                bbz,
                &streets_x,
                &streets_z,
                &arterial_x,
                &arterial_z,
                boulevard,
            );
            let bcurbs = block_curbs(bbx, bbz);
            let mut bfacings = [0u8, 1, 2, 3];
            bfacings.shuffle(rng);
            for bfacing in bfacings {
                let Some(borigin) =
                    place_in_block(bank_tpl.building.area, blot, bfacing, 4.8, bcurbs)
                else {
                    continue;
                };
                let bank_b = transform_building(&bank_tpl.building, borigin, bfacing);
                let vault = transform_point(bank_tpl.vault, borigin, bfacing);
                let cameras = transform_point(bank_tpl.cameras, borigin, bfacing);
                let lookout = transform_point(bank_tpl.lookout, borigin, bfacing);
                if lookout.0.abs() >= half_extent - 2.0 || lookout.1.abs() >= half_extent - 2.0 {
                    continue;
                }
                if occupied_rects.iter().any(|r| rects_overlap(r, &bank_b.area, 0.5)) {
                    continue;
                }

                // Find Power block with `24.0 <= distance(vault, power) <= 62.0`.
                let mut power_blocks: Vec<(usize, usize)> = Vec::new();
                for pbx in 0..n_blocks {
                    for pbz in 0..n_blocks {
                        if (pbx == bbx && pbz == bbz)
                            || used_blocks[pbx][pbz]
                            || is_block_reserved(pbx, pbz)
                        {
                            continue;
                        }
                        let pc = (
                            (streets_x[pbx] + streets_x[pbx + 1]) * 0.5,
                            (streets_z[pbz] + streets_z[pbz + 1]) * 0.5,
                        );
                        let d = distance(vault, pc);
                        if (18.0..=72.0).contains(&d) {
                            power_blocks.push((pbx, pbz));
                        }
                    }
                }
                power_blocks.shuffle(rng);

                for (pbx, pbz) in power_blocks {
                    let plot = block_buildable_rect(
                        pbx,
                        pbz,
                        &streets_x,
                        &streets_z,
                        &arterial_x,
                        &arterial_z,
                        boulevard,
                    );
                    let pcurbs = block_curbs(pbx, pbz);
                    let mut pfacings = [0u8, 1, 2, 3];
                    pfacings.shuffle(rng);
                    for pfacing in pfacings {
                        let Some(porigin) =
                            place_in_block(power_tpl.building.area, plot, pfacing, 4.4, pcurbs)
                        else {
                            continue;
                        };
                        let power_b = transform_building(&power_tpl.building, porigin, pfacing);
                        let power = transform_point(power_tpl.power, porigin, pfacing);
                        let dvp = distance(vault, power);
                        if !(24.0..=62.0).contains(&dvp) {
                            continue;
                        }
                        if occupied_rects
                            .iter()
                            .any(|r| rects_overlap(r, &power_b.area, 0.5))
                        {
                            continue;
                        }
                        placed_target = Some((
                            bbx,
                            bbz,
                            bank_b.clone(),
                            vault,
                            cameras,
                            lookout,
                            bfacing,
                            pbx,
                            pbz,
                            power_b,
                            power,
                            pfacing,
                        ));
                        break;
                    }
                    if placed_target.is_some() {
                        break;
                    }
                }
                if placed_target.is_some() {
                    break;
                }
            }
            if placed_target.is_some() {
                break;
            }
        }

        let (bbx, bbz, bank_b, vault, cameras, lookout, bfacing, pbx, pbz, power_b, power, pfacing) =
            placed_target?;
        used_blocks[bbx][bbz] = true;
        used_blocks[pbx][pbz] = true;
        let bank_area = bank_b.area;
        let power_area = power_b.area;
        let bank_building_index = heist_buildings.len();
        reserve_building(&bank_b, &[lookout], &mut occupied_rects);
        heist_buildings.push(bank_b);
        let power_building_index = heist_buildings.len();
        reserve_building(&power_b, &[], &mut occupied_rects);
        heist_buildings.push(power_b);

        let (tid, tname) = target_specs[t_idx];
        targets.push(HeistTarget {
            id: tid,
            name: tname,
            district: block_districts[bbx][bbz],
            bank_area,
            vault,
            cameras,
            lookout,
            power_area,
            power,
            bank_building_index,
            power_building_index,
            bank_facing: bfacing,
            power_facing: pfacing,
        });
    }

    // 3. Place Garages (4 for Standard, 6 for Large).
    const GARAGE_IDS: [&'static str; 6] = [
        "garage",
        "garage_east",
        "garage_west",
        "garage_south",
        "garage_north",
        "garage_yard",
    ];
    let primary_vault = targets[0].vault;
    let mut garages: Vec<GarageSpot> = Vec::with_capacity(garage_count);
    let mut garage_blocks: Vec<(usize, usize)> = Vec::new();
    for bx in 0..n_blocks {
        for bz in 0..n_blocks {
            if !used_blocks[bx][bz] && !is_block_reserved(bx, bz) {
                garage_blocks.push((bx, bz));
            }
        }
    }
    garage_blocks.shuffle(rng);

    for (g_idx, &gid) in GARAGE_IDS.iter().take(garage_count).enumerate() {
        // Prefer blocks well separated from existing garages and primary vault.
        garage_blocks.sort_by(|&(ax, az), &(bx_i, bz_i)| {
            let ac = (
                (streets_x[ax] + streets_x[ax + 1]) * 0.5,
                (streets_z[az] + streets_z[az + 1]) * 0.5,
            );
            let bc = (
                (streets_x[bx_i] + streets_x[bx_i + 1]) * 0.5,
                (streets_z[bz_i] + streets_z[bz_i + 1]) * 0.5,
            );
            let a_min = garages
                .iter()
                .map(|g| distance(ac, g.van))
                .fold(f32::INFINITY, f32::min);
            let b_min = garages
                .iter()
                .map(|g| distance(bc, g.van))
                .fold(f32::INFINITY, f32::min);
            b_min.total_cmp(&a_min)
        });

        let (local_g, local_van) = garage_template(gid);
        let mut placed_g = None;
        for &(gbx, gbz) in &garage_blocks {
            if used_blocks[gbx][gbz] {
                continue;
            }
            let glot = block_buildable_rect(
                gbx,
                gbz,
                &streets_x,
                &streets_z,
                &arterial_x,
                &arterial_z,
                boulevard,
            );
            let gcurbs = block_curbs(gbx, gbz);
            let mut gfacings = [0u8, 1, 2, 3];
            gfacings.shuffle(rng);
            for gfacing in gfacings {
                let Some(gorigin) = place_in_block(local_g.area, glot, gfacing, 4.4, gcurbs)
                else {
                    continue;
                };
                let van = transform_point(local_van, gorigin, gfacing);
                if distance(van, primary_vault) < 30.0 {
                    continue;
                }
                if garages.iter().any(|g| distance(van, g.van) < 35.0) {
                    continue;
                }
                let gb = transform_building(&local_g, gorigin, gfacing);
                if occupied_rects.iter().any(|r| rects_overlap(r, &gb.area, 0.5)) {
                    continue;
                }
                placed_g = Some((gbx, gbz, gb, van, gfacing));
                break;
            }
            if placed_g.is_some() {
                break;
            }
        }
        let (gbx, gbz, gb, van, gfacing) = placed_g?;
        used_blocks[gbx][gbz] = true;
        let building_index = heist_buildings.len();
        let area = gb.area;
        reserve_building(&gb, &[], &mut occupied_rects);
        heist_buildings.push(gb);
        garages.push(GarageSpot {
            id: gid,
            colour_index: g_idx,
            area,
            van,
            kerb: van, // filled after roads/blocks are ready
            door_yaw: facing_yaw(gfacing),
            building_index,
        });
    }

    // 4. Populate town blocks, alleys, props, and alley lights.
    let mut props: Vec<TownProp> = Vec::new();
    let mut blocks: Vec<Rect> = Vec::new();
    let mut alley_lights: Vec<AlleyLight> = Vec::new();

    // Decorate CentralPark if present.
    if let Some(pr) = park_rect {
        let pc = pr.center();
        let fountain_solid = Rect::new(pc.0 - 1.4, pc.1 - 1.4, pc.0 + 1.4, pc.1 + 1.4);
        blocks.push(fountain_solid);
        props.push(TownProp {
            model: "fountain-round".to_string(),
            x: pc.0,
            z: pc.1,
            yaw: 0.0,
            scale: 1.4,
            solid: Some(fountain_solid),
            district: District::Park,
        });
        let offsets = [
            (-0.32, -0.32),
            (0.32, -0.32),
            (-0.32, 0.32),
            (0.32, 0.32),
            (0.0, -0.36),
            (0.0, 0.36),
        ];
        let pw = pr.max[0] - pr.min[0];
        let ph = pr.max[1] - pr.min[1];
        for (ti, (ox, oz)) in offsets.iter().enumerate() {
            let tx = pc.0 + ox * pw;
            let tz = pc.1 + oz * ph;
            if tx > pr.min[0] + 2.0
                && tx < pr.max[0] - 2.0
                && tz > pr.min[1] + 2.0
                && tz < pr.max[1] - 2.0
                && distance((tx, tz), pc) > 3.5
            {
                let trunk = Rect::new(tx - 0.4, tz - 0.4, tx + 0.4, tz + 0.4);
                blocks.push(trunk);
                props.push(TownProp {
                    model: if ti % 2 == 0 {
                        "tree_pineSmallB"
                    } else {
                        "tree_pineRoundA"
                    }
                    .to_string(),
                    x: tx,
                    z: tz,
                    yaw: rng.random_range(0.0..PI * 2.0),
                    scale: 1.4,
                    solid: Some(trunk),
                    district: District::Park,
                });
            }
        }
    }

    // Boulevard edge lamps / plaza accents (off the carriageway).
    if let Some((is_x, mid)) = boulevard {
        let b_coord = if is_x { streets_x[mid] } else { streets_z[mid] };
        let offset = BOULEVARD_ROAD_WIDTH * 0.5 + 0.8;
        let mut t = -span + 10.0;
        while t <= span - 10.0 {
            let on_cross = if is_x {
                streets_z.iter().any(|s| (t - *s).abs() < 6.0)
            } else {
                streets_x.iter().any(|s| (t - *s).abs() < 6.0)
            };
            if !on_cross {
                for side in [-offset, offset] {
                    let (lx, lz) = if is_x {
                        (b_coord + side, t)
                    } else {
                        (t, b_coord + side)
                    };
                    props.push(TownProp {
                        model: "lightpost-single".to_string(),
                        x: lx,
                        z: lz,
                        yaw: 0.0,
                        scale: 1.8,
                        solid: None,
                        district: District::Downtown,
                    });
                }
            }
            t += 20.0;
        }
    }

    let downtown_models = [
        "town-building-skyscraper-a",
        "town-building-skyscraper-b",
        "town-building-skyscraper-c",
        "town-building-skyscraper-d",
        "town-building-skyscraper-e",
        "town-building-i",
        "town-building-j",
        "town-building-n",
    ];
    let market_models = [
        "town-building-a",
        "town-building-b",
        "town-building-c",
        "town-building-d",
        "town-building-f",
        "town-building-g",
        "town-building-h",
        "town-building-m",
    ];
    let industrial_models = [
        "town-building-e",
        "town-building-j",
        "town-building-k",
        "town-building-l",
        "town-building-n",
    ];
    let park_models = [
        "town-building-a",
        "town-building-c",
        "town-building-f",
        "town-building-g",
        "town-building-h",
    ];

    let mut non_heist_blocks = 0usize;
    let mut alley_blocks = 0usize;

    for bx in 0..n_blocks {
        for bz in 0..n_blocks {
            if park_block == Some((bx, bz)) {
                continue;
            }
            let district = block_districts[bx][bz];
            let interior = block_buildable_rect(
                bx,
                bz,
                &streets_x,
                &streets_z,
                &arterial_x,
                &arterial_z,
                boulevard,
            );
            let iw = interior.max[0] - interior.min[0];
            let ih = interior.max[1] - interior.min[1];
            if iw < 4.5 || ih < 4.5 {
                continue;
            }

            let has_heist = used_blocks[bx][bz];
            if !has_heist {
                non_heist_blocks += 1;
            }

            // Guarantee >= 60% of non-heist blocks get a 3.6m walk-only alley!
            let want_alley = !has_heist && (iw > 10.0 || ih > 10.0) && {
                let ratio_low = alley_blocks * 10 < non_heist_blocks * 7;
                ratio_low || rng.random_bool(0.75)
            };

            let mut sub_lots: Vec<Rect> = Vec::new();
            if want_alley {
                alley_blocks += 1;
                let split_x = if iw >= ih * 1.15 {
                    true
                } else if ih >= iw * 1.15 {
                    false
                } else {
                    rng.random_bool(0.5)
                };
                if split_x {
                    let frac = rng.random_range(0.42..=0.58);
                    let ax = interior.min[0] + iw * frac;
                    let left = Rect::new(interior.min[0], interior.min[1], ax - 1.8, interior.max[1]);
                    let right = Rect::new(ax + 1.8, interior.min[1], interior.max[0], interior.max[1]);
                    // Subdivide tall strips along Z as well.
                    for strip in [left, right] {
                        if strip.max[1] - strip.min[1] > 16.0 {
                            let mz = (strip.min[1] + strip.max[1]) * 0.5;
                            sub_lots.push(Rect::new(strip.min[0], strip.min[1], strip.max[0], mz - 0.8));
                            sub_lots.push(Rect::new(strip.min[0], mz + 0.8, strip.max[0], strip.max[1]));
                        } else {
                            sub_lots.push(strip);
                        }
                    }
                    let mid = (ax, (interior.min[1] + interior.max[1]) * 0.5);
                    if !occupied_rects.iter().any(|r| r.contains(mid, 0.5)) {
                        alley_lights.push(AlleyLight {
                            at: mid,
                            radius: 7.5,
                        });
                    }
                } else {
                    let frac = rng.random_range(0.42..=0.58);
                    let az = interior.min[1] + ih * frac;
                    let south = Rect::new(interior.min[0], interior.min[1], interior.max[0], az - 1.8);
                    let north = Rect::new(interior.min[0], az + 1.8, interior.max[0], interior.max[1]);
                    for strip in [south, north] {
                        if strip.max[0] - strip.min[0] > 16.0 {
                            let mx = (strip.min[0] + strip.max[0]) * 0.5;
                            sub_lots.push(Rect::new(strip.min[0], strip.min[1], mx - 0.8, strip.max[1]));
                            sub_lots.push(Rect::new(mx + 0.8, strip.min[1], strip.max[0], strip.max[1]));
                        } else {
                            sub_lots.push(strip);
                        }
                    }
                    let mid = ((interior.min[0] + interior.max[0]) * 0.5, az);
                    if !occupied_rects.iter().any(|r| r.contains(mid, 0.5)) {
                        alley_lights.push(AlleyLight {
                            at: mid,
                            radius: 7.5,
                        });
                    }
                }
            } else {
                // Subdivide blocks without a central alley into 2-4 quadrants if big enough.
                if iw > 16.0 && ih > 16.0 {
                    let mx = (interior.min[0] + interior.max[0]) * 0.5;
                    let mz = (interior.min[1] + interior.max[1]) * 0.5;
                    sub_lots.push(Rect::new(interior.min[0], interior.min[1], mx - 0.6, mz - 0.6));
                    sub_lots.push(Rect::new(mx + 0.6, interior.min[1], interior.max[0], mz - 0.6));
                    sub_lots.push(Rect::new(interior.min[0], mz + 0.6, mx - 0.6, interior.max[1]));
                    sub_lots.push(Rect::new(mx + 0.6, mz + 0.6, interior.max[0], interior.max[1]));
                } else {
                    sub_lots.push(interior);
                }
            }

            let pool: &[&str] = match district {
                District::Downtown => &downtown_models,
                District::Market => &market_models,
                District::Industrial => &industrial_models,
                District::Park => &park_models,
            };

            for lot in sub_lots {
                let lw = lot.max[0] - lot.min[0];
                let lh = lot.max[1] - lot.min[1];
                if lw < 3.6 || lh < 3.6 {
                    continue;
                }
                // Check if lot overlaps any occupied zone; if partially overlapped, try shrinking/skipping.
                if occupied_rects.iter().any(|r| rects_overlap(r, &lot, 0.0)) {
                    // Only skip the overlapped piece; try a smaller corner if not heist-occupied.
                    if has_heist {
                        continue;
                    }
                    // For canal/rail blocks, trim the lot away from water_channel / rail_z.
                    let mut trimmed = lot;
                    if let Some(wc) = water_channel {
                        let g = rect_grown(wc, 2.5);
                        if rects_overlap(&g, &trimmed, 0.0) {
                            if canal_band.map(|(ew, _)| ew).unwrap_or(true) {
                                if trimmed.center().1 < g.center().1 {
                                    trimmed.max[1] = trimmed.max[1].min(g.min[1]);
                                } else {
                                    trimmed.min[1] = trimmed.min[1].max(g.max[1]);
                                }
                            } else if trimmed.center().0 < g.center().0 {
                                trimmed.max[0] = trimmed.max[0].min(g.min[0]);
                            } else {
                                trimmed.min[0] = trimmed.min[0].max(g.max[0]);
                            }
                        }
                    }
                    if let Some(rz) = rail_z {
                        let g = Rect::new(-half_extent, rz - 3.5, half_extent, rz + 3.5);
                        if rects_overlap(&g, &trimmed, 0.0) {
                            if trimmed.center().1 < rz {
                                trimmed.max[1] = trimmed.max[1].min(g.min[1]);
                            } else {
                                trimmed.min[1] = trimmed.min[1].max(g.max[1]);
                            }
                        }
                    }
                    if trimmed.max[0] - trimmed.min[0] < 3.6
                        || trimmed.max[1] - trimmed.min[1] < 3.6
                        || occupied_rects.iter().any(|r| rects_overlap(r, &trimmed, 0.0))
                    {
                        continue;
                    }
                    place_town_building_in_lot(
                        trimmed,
                        district,
                        pool,
                        &occupied_rects,
                        &mut blocks,
                        &mut props,
                        rng,
                    );
                } else {
                    place_town_building_in_lot(
                        lot,
                        district,
                        pool,
                        &occupied_rects,
                        &mut blocks,
                        &mut props,
                        rng,
                    );
                }
            }
        }
    }

    // 5. Place street kerb lamp_spots clear of junctions, water, buildings, and doors.
    let mut lamp_spots = Vec::new();
    for seg in &roads {
        let along_x = (seg.a[1] - seg.b[1]).abs() < 1e-3;
        let offset = seg.width * 0.5 + 0.85;
        let (start, end, fixed) = if along_x {
            (seg.a[0].min(seg.b[0]), seg.a[0].max(seg.b[0]), seg.a[1])
        } else {
            (seg.a[1].min(seg.b[1]), seg.a[1].max(seg.b[1]), seg.a[0])
        };
        let mut t = start + 12.0;
        let mut side_flip = false;
        while t <= end - 12.0 {
            let near_cross = if along_x {
                streets_x.iter().any(|s| (t - *s).abs() < 6.0)
            } else {
                streets_z.iter().any(|s| (t - *s).abs() < 6.0)
            };
            if !near_cross {
                let sign = if side_flip { 1.0 } else { -1.0 };
                side_flip = !side_flip;
                let p = if along_x {
                    (t, fixed + sign * offset)
                } else {
                    (fixed + sign * offset, t)
                };
                let clear_water = water_channel.is_none_or(|w| !w.contains(p, 1.0));
                let clear_blocks = blocks.iter().all(|b| !b.contains(p, 0.6));
                let clear_heist = heist_buildings.iter().all(|h| !h.area.contains(p, 0.8));
                if clear_water && clear_blocks && clear_heist {
                    lamp_spots.push(p);
                }
            }
            t += 24.0;
        }
    }

    // 6. Patrol loop covering downtown + outer arterial intersections.
    let mut patrol_points = Vec::new();
    let ix_lo = 1;
    let ix_hi = n_streets - 2;
    let iz_lo = 1;
    let iz_hi = n_streets - 2;
    let mid_x = n_streets / 2;
    let mid_z = n_streets / 2;
    // Clockwise perimeter of [ix_lo..=ix_hi] x [iz_lo..=iz_hi] with a central downtown dip.
    patrol_points.push((streets_x[ix_lo], streets_z[iz_lo]));
    patrol_points.push((streets_x[ix_hi], streets_z[iz_lo]));
    patrol_points.push((streets_x[ix_hi], streets_z[mid_z]));
    patrol_points.push((streets_x[mid_x], streets_z[mid_z]));
    patrol_points.push((streets_x[mid_x], streets_z[iz_hi]));
    patrol_points.push((streets_x[ix_hi], streets_z[iz_hi]));
    patrol_points.push((streets_x[ix_lo], streets_z[iz_hi]));
    patrol_points.push((streets_x[ix_lo], streets_z[mid_z]));
    patrol_points.dedup_by(|a, b| distance(*a, *b) < 1.0);

    let spatial = SpatialGrid::new(
        half_extent,
        SPATIAL_CELL_SIZE,
        &blocks,
        &heist_buildings,
        &water_blocks,
    );

    let mut map = CityMap {
        seed,
        size,
        feature,
        half_extent,
        streets_x,
        streets_z,
        arterial_x,
        arterial_z,
        roads,
        water_channel,
        bridges,
        water_blocks,
        park_rect,
        rail_z,
        crossings,
        heist_buildings,
        targets,
        jail_area,
        jail,
        jail_cell,
        jail_exit,
        jail_facing,
        jail_building_index,
        bay,
        garages,
        crew_spawn: (0.0, 0.0),
        patrol_points,
        pad_spots: Vec::new(),
        lamp_spots,
        alley_lights,
        props,
        blocks,
        block_districts,
        spatial,
        nav_n: 0,
        nav_half: 0.0,
        walk_grid: Vec::new(),
        road_grid: Vec::new(),
    };

    // Fill garage kerbs using `clear_lanes`.
    for i in 0..map.garages.len() {
        let van = map.garages[i].van;
        let kerb = map
            .clear_lanes(van, 0.0)
            .into_iter()
            .min_by(|a, b| distance(a.0, van).total_cmp(&distance(b.0, van)))
            .map(|(p, _)| p)
            .unwrap_or_else(|| map.road_point(van));
        map.garages[i].kerb = kerb;
    }

    // Choose crew_spawn on a walkable outdoor sidewalk/alley 35..=75m from primary vault, >=30m from jail.
    let mut spawn_candidates: Vec<(f32, f32)> = Vec::new();
    for al in &map.alley_lights {
        spawn_candidates.push(al.at);
    }
    for &sx in &map.streets_x {
        for &sz in &map.streets_z {
            for (dx, dz) in [(3.6, 3.6), (-3.6, 3.6), (3.6, -3.6), (-3.6, -3.6)] {
                spawn_candidates.push((sx + dx, sz + dz));
            }
        }
    }
    spawn_candidates.shuffle(rng);
    let crew_spawn = spawn_candidates
        .into_iter()
        .find(|&p| {
            map.walkable(p)
                && map.room_at(p).is_none()
                && !map.on_road(p)
                && (35.0..=75.0).contains(&distance(p, primary_vault))
                && distance(p, map.jail) >= 30.0
        })?;
    map.crew_spawn = crew_spawn;

    // Collect pad_spots (28 Standard / 40 Large), >10m from landmarks and >14m apart.
    let mut landmarks = vec![map.jail, map.jail_exit, map.crew_spawn, map.bay];
    for t in &map.targets {
        landmarks.push(t.vault);
        landmarks.push(t.power);
        landmarks.push(t.lookout);
    }
    for g in &map.garages {
        landmarks.push(g.van);
    }
    let mut pad_candidates: Vec<(f32, f32)> = map.alley_lights.iter().map(|a| a.at).collect();
    for (si, &sx) in map.streets_x.iter().enumerate() {
        let curb_off = if map.arterial_x[si] { 4.2 } else { 3.1 };
        for bz in 0..n_blocks {
            let mid_z = (map.streets_z[bz] + map.streets_z[bz + 1]) * 0.5;
            pad_candidates.push((sx + curb_off, mid_z));
            pad_candidates.push((sx - curb_off, mid_z));
        }
    }
    for (sj, &sz) in map.streets_z.iter().enumerate() {
        let curb_off = if map.arterial_z[sj] { 4.2 } else { 3.1 };
        for bx in 0..n_blocks {
            let mid_x = (map.streets_x[bx] + map.streets_x[bx + 1]) * 0.5;
            pad_candidates.push((mid_x, sz + curb_off));
            pad_candidates.push((mid_x, sz - curb_off));
        }
    }
    pad_candidates.shuffle(rng);
    let mut pad_spots = Vec::with_capacity(pad_target);
    for p in pad_candidates {
        if pad_spots.len() >= pad_target {
            break;
        }
        if map.walkable(p)
            && map.room_at(p).is_none()
            && !map.on_road(p)
            && landmarks.iter().all(|l| distance(*l, p) > 10.0)
            && pad_spots.iter().all(|q| distance(*q, p) > 14.0)
        {
            pad_spots.push(p);
        }
    }
    map.pad_spots = pad_spots;

    build_nav_grids(half_extent, &mut map);
    Some(map)
}

fn place_town_building_in_lot(
    lot: Rect,
    district: District,
    pool: &[&str],
    occupied_rects: &[Rect],
    blocks: &mut Vec<Rect>,
    props: &mut Vec<TownProp>,
    rng: &mut StdRng,
) {
    let lw = lot.max[0] - lot.min[0];
    let lh = lot.max[1] - lot.min[1];
    let model = pool[rng.random_range(0..pool.len())];
    let Some((raw_hx, raw_hz)) = city_buildings::model_half(model) else {
        return;
    };
    let yaws = [0.0f32, FRAC_PI_2, PI, -FRAC_PI_2];
    let yaw = yaws[rng.random_range(0..yaws.len())];
    let quarter = yaw.sin().abs() > 0.5;
    let (hx, hz) = if quarter {
        (raw_hz, raw_hx)
    } else {
        (raw_hx, raw_hz)
    };
    let max_scale_x = (lw - 0.6) / (2.0 * hx);
    let max_scale_z = (lh - 0.6) / (2.0 * hz);
    let max_scale = max_scale_x.min(max_scale_z);
    if max_scale < 2.2 {
        return;
    }
    let scale = max_scale.min(rng.random_range(4.2..=6.4));
    let (cx, cz) = lot.center();
    let solid_rect = Rect::new(
        cx - hx * scale,
        cz - hz * scale,
        cx + hx * scale,
        cz + hz * scale,
    );
    if occupied_rects
        .iter()
        .any(|r| rects_overlap(r, &solid_rect, 0.0))
    {
        return;
    }
    blocks.push(solid_rect);
    props.push(TownProp {
        model: model.to_string(),
        x: cx,
        z: cz,
        yaw,
        scale,
        solid: Some(solid_rect),
        district,
    });

    // Optional small district flavor prop if there's spare edge room in the lot.
    if lw - 2.0 * hx * scale > 2.8 && rng.random_bool(0.35) {
        let flavor = match district {
            District::Market => {
                if rng.random_bool(0.5) {
                    "stall-red"
                } else {
                    "stall-green"
                }
            }
            District::Industrial => {
                if rng.random_bool(0.5) {
                    "crate"
                } else {
                    "barrel"
                }
            }
            District::Park | District::Downtown => {
                if rng.random_bool(0.5) {
                    "tree_pineSmallB"
                } else {
                    "tree_pineRoundA"
                }
            }
        };
        let px = lot.min[0] + 0.9;
        let pz = cz;
        let prop_solid = Rect::new(px - 0.45, pz - 0.45, px + 0.45, pz + 0.45);
        if !rects_overlap(&prop_solid, &solid_rect, 0.3)
            && !occupied_rects
                .iter()
                .any(|r| rects_overlap(r, &prop_solid, 0.2))
        {
            blocks.push(prop_solid);
            props.push(TownProp {
                model: flavor.to_string(),
                x: px,
                z: pz,
                yaw: 0.0,
                scale: 1.2,
                solid: Some(prop_solid),
                district,
            });
        }
    }
}

fn validate_map(map: &CityMap) -> bool {
    if map.targets.is_empty() || map.garages.is_empty() {
        return false;
    }
    for b in &map.heist_buildings {
        for d in &b.doors {
            if !map.open_for_body((d.at[0], d.at[1])) {
                return false;
            }
        }
    }
    for t in &map.targets {
        if !map.open_for_body(t.vault)
            || !map.open_for_body(t.power)
            || !map.open_for_body(t.cameras)
            || !map.open_for_body(t.lookout)
        {
            return false;
        }
        if map
            .route_avoiding(map.crew_spawn, t.power, false, &[], &[])
            .is_empty()
        {
            return false;
        }
        if map
            .route_avoiding(map.crew_spawn, t.vault, false, &[], &[])
            .is_empty()
        {
            return false;
        }
    }
    for p in [map.jail, map.jail_cell, map.jail_exit, map.bay, map.crew_spawn] {
        if !map.open_for_body(p) {
            return false;
        }
    }
    if !map.drivable(map.bay) {
        return false;
    }
    if map
        .route_avoiding(map.crew_spawn, map.jail, false, &[], &[])
        .is_empty()
    {
        return false;
    }
    for g in &map.garages {
        if !map.open_for_body(g.van) || !map.open_for_body(g.kerb) || !map.drivable(g.kerb) {
            return false;
        }
        if map
            .route_avoiding(map.crew_spawn, g.van, false, &[], &[])
            .is_empty()
        {
            return false;
        }
    }
    if map.patrol_points.len() < 4 {
        return false;
    }
    for i in 0..map.patrol_points.len() {
        let a = map.patrol_points[i];
        let b = map.patrol_points[(i + 1) % map.patrol_points.len()];
        if map.route_avoiding(a, b, true, &[], &[]).is_empty() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn brute_open_for_body(map: &CityMap, at: (f32, f32)) -> bool {
        map.blocks.iter().all(|r| !r.contains(at, BODY))
            && map.water_blocks.iter().all(|r| !r.contains(at, BODY))
            && map.heist_buildings.iter().all(|b| {
                b.walls.iter().all(|w| !w.area.contains(at, BODY))
                    && b.furniture.iter().all(|f| !f.area.contains(at, BODY))
            })
    }

    fn brute_sight_blocked(map: &CityMap, a: (f32, f32), b: (f32, f32)) -> bool {
        map.blocks.iter().any(|r| r.crosses(a, b, 0.1))
            || map.heist_buildings.iter().any(|hb| {
                hb.walls
                    .iter()
                    .any(|w| !w.bars && w.area.crosses(a, b, 0.0))
            })
    }

    #[test]
    fn classic_map_matches_legacy_geometry() {
        let map = CityMap::classic_frozen();
        assert_eq!(map.size, MapSize::Classic);
        assert_eq!(map.feature, MacroFeature::Classic);
        assert_eq!(map.half_extent, 68.0);
        assert_eq!(map.targets.len(), 1);
        assert_eq!(map.targets[0].vault, (8.0, 30.0));
        assert_eq!(map.targets[0].power, (-9.0, 32.0));
        assert_eq!(map.targets[0].cameras, (-1.8, 33.2));
        assert_eq!(map.targets[0].lookout, (13.4, 36.6));
        assert_eq!(map.jail, (28.0, -29.0));
        assert_eq!(map.jail_cell, (28.0, -33.5));
        assert_eq!(map.jail_exit, (28.0, -22.0));
        assert_eq!(map.bay, (35.5, -28.0));
        assert_eq!(map.garages.len(), 4);
        for (i, legacy) in city_buildings::GARAGES.iter().enumerate() {
            assert_eq!(map.garages[i].id, legacy.id);
            assert_eq!(map.garages[i].area, legacy.area);
            assert_eq!(map.garages[i].van, legacy.van);
        }

        // Sample points across walls, doors, rooms, streets, and blocks.
        let sample_points = [
            (-1.0, 35.0),
            (1.0, 35.0),
            (5.0, 30.0),
            (5.0, 27.0),
            (8.0, 30.0),
            (-9.0, 32.0),
            (-0.5, 29.0),
            (28.0, -31.0),
            (28.0, -24.8),
            (28.0, -29.0),
            (28.0, -33.5),
            (-28.0, -36.0),
            (-28.5, -30.0),
            (16.0, 30.0),
            (0.0, 40.0),
            (-70.0, -58.0),
            (35.5, -28.0),
            (13.4, 36.6),
            (-28.0, 28.0),
        ];
        for p in sample_points {
            assert_eq!(
                map.open_for_body(p),
                city_buildings::open_for_body(p),
                "open_for_body mismatch at {p:?}"
            );
            assert_eq!(
                map.open_for_car(p),
                city_buildings::open_for_car(p),
                "open_for_car mismatch at {p:?}"
            );
            assert_eq!(
                map.room_at(p),
                city_buildings::room_at(p),
                "room_at mismatch at {p:?}"
            );
        }

        let sight_pairs = [
            ((28.0, -29.0), (28.0, -33.0)),
            ((0.0, 40.0), (8.0, 30.0)),
            ((1.0, 40.0), (1.0, 30.0)),
            ((-2.0, 29.0), (1.0, 29.0)),
            ((-40.0, -40.0), (40.0, 40.0)),
            ((-16.0, 16.0), (16.0, 16.0)),
        ];
        for (a, b) in sight_pairs {
            assert_eq!(
                map.sight_blocked(a, b),
                city_buildings::sight_blocked(a, b),
                "sight_blocked mismatch for {a:?} -> {b:?}"
            );
        }
    }

    #[test]
    fn procedural_maps_are_distinct_bigger_and_always_valid() {
        let mut features_seen = HashSet::new();
        let mut standard_signatures = HashSet::new();
        let mut large_signatures = HashSet::new();

        for (size, expected_half, expected_targets, expected_garages) in [
            (MapSize::Standard, 100.0f32, 2usize, 4usize),
            (MapSize::Large, 130.0f32, 3usize, 6usize),
        ] {
            for seed in 1u64..=16u64 {
                let map = CityMap::generate(seed, size);
                assert_eq!(map.half_extent, expected_half);
                assert_eq!(map.targets.len(), expected_targets);
                assert_eq!(map.garages.len(), expected_garages);
                features_seen.insert(format!("{:?}", map.feature));

                let sig = format!(
                    "{:?}:{:?}:{:?}",
                    map.streets_x, map.streets_z, map.targets[0].vault
                );
                if size == MapSize::Standard {
                    standard_signatures.insert(sig);
                } else {
                    large_signatures.insert(sig);
                }

                // Every heist building door is walkable and no two heist buildings overlap.
                for (i, b) in map.heist_buildings.iter().enumerate() {
                    for d in &b.doors {
                        assert!(
                            map.open_for_body((d.at[0], d.at[1])),
                            "seed {seed} {size:?} door blocked at {:?}",
                            d.at
                        );
                    }
                    for (j, other) in map.heist_buildings.iter().enumerate() {
                        if i != j {
                            assert!(
                                !rects_overlap(&b.area, &other.area, 0.0),
                                "seed {seed} {size:?} overlapping heist buildings"
                            );
                        }
                    }
                }

                // Check all stations & spawn points.
                for p in [
                    map.jail,
                    map.jail_cell,
                    map.jail_exit,
                    map.bay,
                    map.crew_spawn,
                ] {
                    assert!(map.open_for_body(p), "seed {seed} {size:?} blocked at {p:?}");
                }
                assert!(map.drivable(map.bay), "seed {seed} {size:?} bay not drivable");

                for t in &map.targets {
                    for p in [t.vault, t.power, t.cameras, t.lookout] {
                        assert!(map.open_for_body(p), "seed {seed} {size:?} target blocked at {p:?}");
                    }
                    assert!(
                        !map.route_avoiding(map.crew_spawn, t.power, false, &[], &[])
                            .is_empty(),
                        "seed {seed} {size:?} no foot route to power"
                    );
                    assert!(
                        !map.route_avoiding(map.crew_spawn, t.vault, false, &[], &[])
                            .is_empty(),
                        "seed {seed} {size:?} no foot route to vault"
                    );
                }
                assert!(
                    !map.route_avoiding(map.crew_spawn, map.jail, false, &[], &[])
                        .is_empty(),
                    "seed {seed} {size:?} no foot route to jail"
                );
                for g in &map.garages {
                    assert!(map.open_for_body(g.van));
                    assert!(map.open_for_body(g.kerb));
                    assert!(map.drivable(g.kerb));
                    assert!(
                        !map.route_avoiding(map.crew_spawn, g.van, false, &[], &[])
                            .is_empty(),
                        "seed {seed} {size:?} no foot route to garage {}",
                        g.id
                    );
                }

                // Patrol car routes.
                for i in 0..map.patrol_points.len() {
                    let a = map.patrol_points[i];
                    let b = map.patrol_points[(i + 1) % map.patrol_points.len()];
                    assert!(
                        !map.route_avoiding(a, b, true, &[], &[]).is_empty(),
                        "seed {seed} {size:?} no car patrol route {a:?} -> {b:?}"
                    );
                }

                // Spatial grid agreement with brute-force across 200 random point pairs (on seed 1 & 2,
                // and smaller checks on others).
                let mut check_rng = StdRng::seed_from_u64(seed * 1000 + expected_half as u64);
                let bound = map.half_extent - 1.0;
                for _ in 0..200 {
                    let a = (
                        check_rng.random_range(-bound..=bound),
                        check_rng.random_range(-bound..=bound),
                    );
                    let b = (
                        check_rng.random_range(-bound..=bound),
                        check_rng.random_range(-bound..=bound),
                    );
                    assert_eq!(
                        map.open_for_body(a),
                        brute_open_for_body(&map, a),
                        "seed {seed} {size:?} spatial open_for_body mismatch at {a:?}"
                    );
                    assert_eq!(
                        map.sight_blocked(a, b),
                        brute_sight_blocked(&map, a, b),
                        "seed {seed} {size:?} spatial sight_blocked mismatch for {a:?} -> {b:?}"
                    );
                }
            }
        }

        assert_eq!(
            features_seen.len(),
            4,
            "expected all 4 MacroFeatures across seeds, saw {features_seen:?}"
        );
        assert!(
            standard_signatures.len() >= 12,
            "expected distinct Standard maps across 16 seeds"
        );
        assert!(
            large_signatures.len() >= 12,
            "expected distinct Large maps across 16 seeds"
        );
    }

    #[test]
    fn spatial_features_district_speed_and_avoidance() {
        // Seed 2 produces CanalBridges (since (2 ^ 0) % 4 == 2 -> Boulevard, seed 1 -> CanalBridges).
        // Test all 4 features explicitly by finding one seed per feature.
        let mut canal_map = None;
        let mut blvd_map = None;
        let mut park_map = None;
        let mut rail_map = None;
        for s in 0..8u64 {
            let m = CityMap::generate(s, MapSize::Standard);
            match m.feature {
                MacroFeature::CanalBridges => canal_map = Some(m),
                MacroFeature::Boulevard => blvd_map = Some(m),
                MacroFeature::CentralPark => park_map = Some(m),
                MacroFeature::RailCorridor => rail_map = Some(m),
                MacroFeature::Classic => {}
            }
        }

        let canal = canal_map.expect("CanalBridges map");
        assert!(canal.water_channel.is_some());
        assert!(!canal.bridges.is_empty());
        assert!(!canal.water_blocks.is_empty());
        assert!(!canal.crossings.is_empty());
        // Water blocks bodies and cars, but NOT sight.
        let wb = canal.water_blocks[0];
        let wc = wb.center();
        assert!(!canal.open_for_body(wc));
        assert!(!canal.open_for_car(wc));
        assert!(!canal.sight_blocked((wc.0, wc.1 - 5.0), (wc.0, wc.1 + 5.0)));

        let blvd = blvd_map.expect("Boulevard map");
        let blvd_seg = blvd
            .roads
            .iter()
            .find(|r| r.speed_limit == BOULEVARD_TOP_SPEED)
            .expect("boulevard road");
        let bmid = (
            (blvd_seg.a[0] + blvd_seg.b[0]) * 0.5,
            (blvd_seg.a[1] + blvd_seg.b[1]) * 0.5,
        );
        assert_eq!(blvd.road_speed_limit(bmid), BOULEVARD_TOP_SPEED);

        let park = park_map.expect("CentralPark map");
        let pr = park.park_rect.expect("park_rect");
        assert_eq!(park.district_at(pr.center()), District::Park);

        let rail = rail_map.expect("RailCorridor map");
        assert!(rail.rail_z.is_some());
        assert!(!rail.crossings.is_empty());

        // Snapshot serialization succeeds.
        let json = serde_json::to_string(&canal.to_snapshot()).expect("serialize snapshot");
        assert!(json.contains("canal_bridges"));

        // `route_avoiding` respects `blocked_rects` and `avoid` and `clear_lanes` finds lanes.
        let lanes = canal.clear_lanes(canal.crew_spawn, 0.0);
        assert!(!lanes.is_empty());
        assert!(canal.on_road(lanes[0].0));
        let route = canal.route_avoiding(
            canal.crew_spawn,
            canal.targets[0].power,
            false,
            &[(canal.targets[0].vault, 3.0)],
            &[],
        );
        assert!(!route.is_empty());
    }
}
