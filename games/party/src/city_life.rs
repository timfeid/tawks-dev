//! Living City Engine for procedural (`Standard` / `Large`) Cops & Robbers matches:
//! - Multi-class graph-based traffic with intersection signals, siren yielding,
//!   moving LOS cover (`Delivery`, `Snowplow`), and snowplow road-clearing trails.
//! - Reactive sidewalk crowds with calm-walk robber blend-in cover, panic/scatter
//!   ripples (`commotions`), and LOS-gated directional witness tips.
//! - Mid-night dynamic events: car-only roadwork detours, timed drawbridge/rail
//!   crossings, and motion-sensor alley floodlights.

use crate::city_buildings::{BODY, CAR, Rect};
use crate::city_heist::Streets;
use crate::city_map::{CityMap, District, MacroFeature, MapSize};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const LANE_OFFSET: f32 = 1.15;
const SIGNAL_PERIOD: f32 = 16.0;
const SIGNAL_GREEN: f32 = 6.5;
const SIREN_YIELD_RANGE: f32 = 14.0;
const PULL_OVER_MAX: f32 = 1.2;
const PINNED_CLEAR_SECONDS: f32 = 2.0;
const SNOWPLOW_TRAIL_MAX: usize = 10;
const SNOWPLOW_TRAIL_TTL: f32 = 20.0;
const SNOWPLOW_CLEAR_RADIUS: f32 = 3.5;
const VEHICLE_SIGHT_RADIUS: f32 = 1.3;

const CROWD_WALK_SPEED: f32 = 1.2;
const CROWD_FLEE_SPEED: f32 = 3.4;
const PANIC_SECONDS: f32 = 5.0;
const WITNESS_SECONDS: f32 = 5.0;
const WITNESS_RANGE: f32 = 12.0;
const BLEND_RADIUS: f32 = 4.5;
const BLEND_MAX_SPEED: f32 = 4.2;
const COMMOTION_MAX: usize = 12;
const COMMOTION_TTL: f32 = 4.0;
const COMMOTION_DEDUP_DIST: f32 = 8.0;

const CROSSING_FIRST_AT: f32 = 30.0;
const CROSSING_PERIOD: f32 = 65.0;
const CROSSING_WARN_END: f32 = 4.0;
const CROSSING_CLOSE_END: f32 = 16.0;
const ALLEY_LIGHT_TTL: f32 = 4.5;
const ALLEY_TRIGGER_SPEED: f32 = 3.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VehicleClass {
    Sedan,
    Taxi,
    Suv,
    Delivery,
    Snowplow,
}

impl VehicleClass {
    pub fn speed(self) -> f32 {
        match self {
            VehicleClass::Sedan => 5.2,
            VehicleClass::Taxi => 6.4,
            VehicleClass::Suv => 4.8,
            VehicleClass::Delivery => 3.6,
            VehicleClass::Snowplow => 3.2,
        }
    }

    pub fn half_length(self) -> f32 {
        match self {
            VehicleClass::Sedan | VehicleClass::Taxi => 0.9,
            VehicleClass::Suv => 1.0,
            VehicleClass::Delivery => 1.6,
            VehicleClass::Snowplow => 1.7,
        }
    }

    pub fn blocks_sight(self) -> bool {
        matches!(self, VehicleClass::Delivery | VehicleClass::Snowplow)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CityTrafficView {
    pub id: u16,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub speed: f32,
    pub class: VehicleClass,
    pub braking: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CityCrowdView {
    pub id: u16,
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub variant: u8,
    pub panicked: bool,
    pub witness_yaw: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RoadworkView {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub half_w: f32,
    pub half_d: f32,
}

#[derive(Clone, Debug)]
struct Edge {
    from: usize,
    to: usize,
    to_grid: (usize, usize),
    from_pos: (f32, f32),
    to_pos: (f32, f32),
    dir: (f32, f32),
    right: (f32, f32),
    yaw: f32,
    length: f32,
    axis_x: bool,
    interior: bool,
    road_width: f32,
    roadwork_blocked: bool,
}

#[derive(Clone, Debug)]
struct TrafficCar {
    id: u16,
    class: VehicleClass,
    edge: usize,
    s: f32,
    at: (f32, f32),
    old: (f32, f32),
    yaw: f32,
    speed: f32,
    braking: bool,
    shove: (f32, f32),
    turn_offset: (f32, f32),
    spin: f32,
    stall: f32,
    pinned: f32,
    parked: bool,
    trail: VecDeque<((f32, f32), f32)>,
}

#[derive(Clone, Debug)]
struct Civilian {
    id: u16,
    at: (f32, f32),
    yaw: f32,
    goal: (f32, f32),
    variant: u8,
    panicked_until: f32,
    flee_dir: (f32, f32),
    witness_until: f32,
    witness_yaw: f32,
    commotion_cooldown: f32,
}

#[derive(Clone, Copy, Debug)]
struct Commotion {
    at: (f32, f32),
    age: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LifeActorInput {
    pub at: (f32, f32),
    pub speed: f32,
    pub in_car: bool,
    pub carrying_robber: bool,
    pub dir: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct CityLife {
    pub time: f32,
    pub traffic_level: u8,
    pub roadworks: Vec<RoadworkView>,
    pub roadwork_rects: Vec<Rect>,
    pub crossing_warning: bool,
    pub crossing_closed: bool,
    pub alley_timers: Vec<f32>,
    edges: Vec<Edge>,
    outgoing: Vec<Vec<usize>>,
    cars: Vec<TrafficCar>,
    crowds: Vec<Civilian>,
    waypoints: Vec<(f32, f32)>,
    commotions: Vec<Commotion>,
    max_seen_impact_id: u32,
    rng: StdRng,
}

impl CityLife {
    pub fn new(map: &CityMap, seed: u64) -> Self {
        let rng = StdRng::seed_from_u64(seed ^ 0xA11C_E571_CAFE_BEEFu64);
        let nx = map.streets_x.len();
        let nz = map.streets_z.len();
        let mut nodes = Vec::with_capacity(nx * nz);
        for iz in 0..nz {
            for ix in 0..nx {
                nodes.push((map.streets_x[ix], map.streets_z[iz]));
            }
        }
        let mut edges = Vec::new();
        let mut outgoing = vec![Vec::new(); nodes.len()];
        let mut add_edge = |fx: usize, fz: usize, tx: usize, tz: usize| {
            let from = fz * nx + fx;
            let to = tz * nx + tx;
            let from_pos = nodes[from];
            let to_pos = nodes[to];
            let dx = to_pos.0 - from_pos.0;
            let dz = to_pos.1 - from_pos.1;
            let length = dx.hypot(dz);
            if length < 1.0 {
                return;
            }
            let dir = (dx / length, dz / length);
            let right = (-dir.1, dir.0);
            let yaw = dir.0.atan2(dir.1);
            let axis_x = dir.0.abs() > 0.5;
            let mid = ((from_pos.0 + to_pos.0) * 0.5, (from_pos.1 + to_pos.1) * 0.5);
            let road_width = road_width_at(map, mid, axis_x);
            let interior = if axis_x {
                fz > 0 && fz + 1 < nz && fx > 0 && tx > 0 && fx + 1 < nx && tx + 1 < nx
            } else {
                fx > 0 && fx + 1 < nx && fz > 0 && tz > 0 && fz + 1 < nz && tz + 1 < nz
            };
            let idx = edges.len();
            edges.push(Edge {
                from,
                to,
                to_grid: (tx, tz),
                from_pos,
                to_pos,
                dir,
                right,
                yaw,
                length,
                axis_x,
                interior,
                road_width,
                roadwork_blocked: false,
            });
            outgoing[from].push(idx);
        };

        if nx >= 2 && nz >= 2 {
            for iz in 0..nz {
                for ix in 0..nx {
                    if ix + 1 < nx {
                        add_edge(ix, iz, ix + 1, iz);
                        add_edge(ix + 1, iz, ix, iz);
                    }
                    if iz + 1 < nz {
                        add_edge(ix, iz, ix, iz + 1);
                        add_edge(ix, iz + 1, ix, iz);
                    }
                }
            }
        }

        let mut life = Self {
            time: 0.0,
            traffic_level: 2,
            roadworks: Vec::new(),
            roadwork_rects: Vec::new(),
            crossing_warning: false,
            crossing_closed: false,
            alley_timers: vec![0.0; map.alley_lights.len()],
            edges,
            outgoing,
            cars: Vec::new(),
            crowds: Vec::new(),
            waypoints: Vec::new(),
            commotions: Vec::new(),
            max_seen_impact_id: 0,
            rng,
        };

        life.roll_roadworks(map, seed ^ 0x524F_4144_574F_524Bu64);
        life.spawn_traffic(map);
        life.spawn_crowds(map);
        life
    }

    fn lane_pos(edge: &Edge, s: f32) -> (f32, f32) {
        (
            edge.from_pos.0 + edge.dir.0 * s + edge.right.0 * LANE_OFFSET,
            edge.from_pos.1 + edge.dir.1 * s + edge.right.1 * LANE_OFFSET,
        )
    }

    fn spawn_traffic(&mut self, map: &CityMap) {
        let count: usize = match map.size {
            MapSize::Classic => 0,
            MapSize::Standard => 52,
            MapSize::Large => 76,
        };
        if count == 0 || self.edges.is_empty() {
            return;
        }
        let snowplows = ((count * 6) / 100).max(2);
        let deliveries = ((count * 16) / 100).max(6);
        let suvs = (count * 18) / 100;
        let taxis = (count * 25) / 100;
        let sedans = count.saturating_sub(snowplows + deliveries + suvs + taxis);

        let mut classes = Vec::with_capacity(count);
        classes.extend(std::iter::repeat_n(VehicleClass::Snowplow, snowplows));
        classes.extend(std::iter::repeat_n(VehicleClass::Delivery, deliveries));
        classes.extend(std::iter::repeat_n(VehicleClass::Suv, suvs));
        classes.extend(std::iter::repeat_n(VehicleClass::Taxi, taxis));
        classes.extend(std::iter::repeat_n(VehicleClass::Sedan, sedans));
        classes.shuffle(&mut self.rng);

        let open_edges: Vec<usize> = (0..self.edges.len())
            .filter(|&i| !self.edges[i].roadwork_blocked && self.edges[i].length > 8.0)
            .collect();
        if open_edges.is_empty() {
            return;
        }

        for (i, class) in classes.into_iter().enumerate() {
            let mut chosen = None;
            for min_sep in [7.5_f32, 5.5, 3.8] {
                for _ in 0..48 {
                    let edge_idx = open_edges[self.rng.random_range(0..open_edges.len())];
                    let edge = &self.edges[edge_idx];
                    let s = self.rng.random_range(3.0..=(edge.length - 3.5).max(3.1));
                    let pos = Self::lane_pos(edge, s);
                    if self.roadwork_rects.iter().any(|r| r.contains(pos, CAR)) {
                        continue;
                    }
                    let clear = self
                        .cars
                        .iter()
                        .all(|other| distance(other.at, pos) >= min_sep);
                    if clear {
                        chosen = Some((edge_idx, s, pos));
                        break;
                    }
                }
                if chosen.is_some() {
                    break;
                }
            }
            let (edge_idx, s, pos) = chosen.unwrap_or_else(|| {
                let edge_idx = open_edges[i % open_edges.len()];
                let edge = &self.edges[edge_idx];
                let s = (edge.length * 0.5).clamp(2.0, (edge.length - 2.0).max(2.0));
                (edge_idx, s, Self::lane_pos(edge, s))
            });
            let yaw = self.edges[edge_idx].yaw;
            let mut trail = VecDeque::new();
            if class == VehicleClass::Snowplow {
                trail.push_back((pos, 0.0));
            }
            self.cars.push(TrafficCar {
                id: i as u16,
                class,
                edge: edge_idx,
                s,
                at: pos,
                old: pos,
                yaw,
                speed: class.speed(),
                braking: false,
                shove: (0.0, 0.0),
                turn_offset: (0.0, 0.0),
                spin: 0.0,
                stall: 0.0,
                pinned: 0.0,
                parked: false,
                trail,
            });
        }
    }

    fn spawn_crowds(&mut self, map: &CityMap) {
        let count: usize = match map.size {
            MapSize::Classic => 0,
            MapSize::Standard => 36,
            MapSize::Large => 56,
        };
        if count == 0 {
            return;
        }
        let span = map.half_extent - 8.0;
        let mut candidates: Vec<((f32, f32), usize)> = Vec::new();
        let mut waypoints: Vec<(f32, f32)> = Vec::new();

        let valid_ped_spot = |p: (f32, f32)| -> bool {
            map.walkable(p)
                && map.room_at(p).is_none()
                && !map.on_road(p)
                && map.crossings.iter().all(|c| !c.area.contains(p, 1.0))
        };

        for (ix, &x) in map.streets_x.iter().enumerate() {
            let rw = if map.arterial_x.get(ix).copied().unwrap_or(false) {
                7.4
            } else {
                5.4
            };
            let off = rw * 0.5 + 1.3;
            for side in [-off, off] {
                let mut z = -span;
                while z <= span {
                    let p = (x + side, z);
                    if valid_ped_spot(p) {
                        let w = district_weight(map.district_at(p));
                        candidates.push((p, w));
                    }
                    z += 4.0;
                }
                for &sz in &map.streets_z {
                    for dz in [-3.8_f32, 3.8] {
                        let wp = (x + side, sz + dz);
                        if valid_ped_spot(wp) {
                            waypoints.push(wp);
                        }
                    }
                }
            }
        }
        for (iz, &z) in map.streets_z.iter().enumerate() {
            let rw = if map.arterial_z.get(iz).copied().unwrap_or(false) {
                7.4
            } else {
                5.4
            };
            let off = rw * 0.5 + 1.3;
            for side in [-off, off] {
                let mut x = -span;
                while x <= span {
                    let p = (x, z + side);
                    if valid_ped_spot(p) {
                        let w = district_weight(map.district_at(p));
                        candidates.push((p, w));
                    }
                    x += 4.0;
                }
                for &sx in &map.streets_x {
                    for dx in [-3.8_f32, 3.8] {
                        let wp = (sx + dx, z + side);
                        if valid_ped_spot(wp) {
                            waypoints.push(wp);
                        }
                    }
                }
            }
        }
        if let Some(park) = map.park_rect {
            let mut px = park.min[0] + 1.5;
            while px <= park.max[0] - 1.5 {
                let mut pz = park.min[1] + 1.5;
                while pz <= park.max[1] - 1.5 {
                    let p = (px, pz);
                    if valid_ped_spot(p) {
                        candidates.push((p, 2));
                        waypoints.push(p);
                    }
                    pz += 4.5;
                }
                px += 4.5;
            }
        }

        if candidates.is_empty() {
            return;
        }
        if waypoints.is_empty() {
            waypoints = candidates.iter().map(|(p, _)| *p).collect();
        }
        self.waypoints = waypoints;

        let mut weighted_pool: Vec<(f32, f32)> = Vec::with_capacity(candidates.len() * 2);
        for (p, w) in &candidates {
            for _ in 0..*w {
                weighted_pool.push(*p);
            }
        }

        for id in 0..count {
            let mut pos = None;
            for min_sep in [2.6_f32, 1.4, 0.0] {
                for _ in 0..40 {
                    let pick = weighted_pool[self.rng.random_range(0..weighted_pool.len())];
                    if self.crowds.iter().all(|c| distance(c.at, pick) >= min_sep) {
                        pos = Some(pick);
                        break;
                    }
                }
                if pos.is_some() {
                    break;
                }
            }
            let at = pos.unwrap_or_else(|| candidates[id % candidates.len()].0);
            let goal = self.pick_waypoint(map, at);
            let yaw = (goal.0 - at.0).atan2(goal.1 - at.1);
            let variant = self.rng.random_range(0..6u8);
            self.crowds.push(Civilian {
                id: id as u16,
                at,
                yaw,
                goal,
                variant,
                panicked_until: -1.0,
                flee_dir: (0.0, 1.0),
                witness_until: -1.0,
                witness_yaw: 0.0,
                commotion_cooldown: 0.0,
            });
        }
    }

    fn pick_waypoint(&mut self, map: &CityMap, from: (f32, f32)) -> (f32, f32) {
        if self.waypoints.is_empty() {
            return from;
        }
        let mut fallback = from;
        for _ in 0..16 {
            let wp = self.waypoints[self.rng.random_range(0..self.waypoints.len())];
            let d = distance(from, wp);
            if d > 5.0 && d < 38.0 && map.clear_walk(from, wp) {
                return wp;
            }
            if d > 3.0 && map.clear_walk(from, wp) {
                fallback = wp;
            }
        }
        if fallback != from {
            return fallback;
        }
        self.waypoints
            .iter()
            .copied()
            .filter(|wp| distance(from, *wp) > 4.0 && map.clear_walk(from, *wp))
            .min_by(|a, b| distance(from, *a).total_cmp(&distance(from, *b)))
            .unwrap_or(from)
    }

    pub fn roll_roadworks(&mut self, map: &CityMap, seed: u64) {
        for e in &mut self.edges {
            e.roadwork_blocked = false;
        }
        self.roadworks.clear();
        self.roadwork_rects.clear();

        let target_count = match map.size {
            MapSize::Classic => 0,
            MapSize::Standard => 1,
            MapSize::Large => 2,
        };
        if target_count == 0 || self.edges.is_empty() {
            return;
        }

        let mut exclude_points: Vec<(f32, f32)> = vec![map.jail];
        for t in &map.targets {
            exclude_points.push(t.vault);
            exclude_points.push(t.power);
        }
        for g in &map.garages {
            exclude_points.push(g.kerb);
        }

        let mut candidates: Vec<(usize, (f32, f32), bool, f32)> = Vec::new();
        for (idx, e) in self.edges.iter().enumerate() {
            if !e.interior || e.from > e.to || e.length < 12.0 {
                continue;
            }
            let mid = (
                (e.from_pos.0 + e.to_pos.0) * 0.5,
                (e.from_pos.1 + e.to_pos.1) * 0.5,
            );
            if exclude_points.iter().any(|p| distance(mid, *p) <= 18.0) {
                continue;
            }
            if map.crossings.iter().any(|c| c.area.contains(mid, 4.5))
                || map.water_channel.is_some_and(|w| w.contains(mid, 4.5))
                || map.rail_z.is_some_and(|rz| (mid.1 - rz).abs() < 5.0)
            {
                continue;
            }
            candidates.push((idx, mid, e.axis_x, e.road_width));
        }
        if candidates.is_empty() {
            return;
        }

        let mut rw_rng = StdRng::seed_from_u64(seed ^ 0xD170_0200_5700_0001u64);
        candidates.shuffle(&mut rw_rng);

        let mut picked_mids: Vec<(f32, f32)> = Vec::new();
        for (edge_idx, mid, axis_x, road_width) in candidates {
            if self.roadworks.len() >= target_count {
                break;
            }
            if picked_mids.iter().any(|p| distance(*p, mid) < 25.0) {
                continue;
            }
            let half_w = (road_width * 0.5).max(2.4);
            let half_d = 2.6;
            let yaw = if axis_x { FRAC_PI_2 } else { 0.0 };
            let rect = if axis_x {
                Rect::new(
                    mid.0 - half_d,
                    mid.1 - half_w,
                    mid.0 + half_d,
                    mid.1 + half_w,
                )
            } else {
                Rect::new(
                    mid.0 - half_w,
                    mid.1 - half_d,
                    mid.0 + half_w,
                    mid.1 + half_d,
                )
            };
            self.roadworks.push(RoadworkView {
                x: mid.0,
                z: mid.1,
                yaw,
                half_w,
                half_d,
            });
            self.roadwork_rects.push(rect);
            picked_mids.push(mid);

            let u = self.edges[edge_idx].from;
            let v = self.edges[edge_idx].to;
            for e in &mut self.edges {
                if (e.from == u && e.to == v) || (e.from == v && e.to == u) {
                    e.roadwork_blocked = true;
                }
            }
        }

        self.relocate_cars_out_of_roadworks();
    }

    fn relocate_cars_out_of_roadworks(&mut self) {
        if self.roadwork_rects.is_empty() {
            return;
        }
        let open_edges: Vec<usize> = (0..self.edges.len())
            .filter(|&i| !self.edges[i].roadwork_blocked && self.edges[i].length > 8.0)
            .collect();
        if open_edges.is_empty() {
            return;
        }
        for i in 0..self.cars.len() {
            let car = &self.cars[i];
            if car.parked {
                continue;
            }
            let on_blocked = self.edges[car.edge].roadwork_blocked
                || self.roadwork_rects.iter().any(|r| r.contains(car.at, 2.0));
            if !on_blocked {
                continue;
            }
            let id = car.id;
            if let Some((edge_idx, s, pos, yaw)) = self.find_clear_spot(&open_edges, id, &[]) {
                let car = &mut self.cars[i];
                car.edge = edge_idx;
                car.s = s;
                car.at = pos;
                car.old = pos;
                car.yaw = yaw;
                car.shove = (0.0, 0.0);
                car.turn_offset = (0.0, 0.0);
                car.spin = 0.0;
                car.stall = 0.0;
                car.pinned = 0.0;
            }
        }
    }

    fn find_clear_spot(
        &mut self,
        open_edges: &[usize],
        car_id: u16,
        obstacles: &[(f32, f32)],
    ) -> Option<(usize, f32, (f32, f32), f32)> {
        let mut best: Option<(usize, f32, (f32, f32), f32, f32)> = None;
        for _ in 0..32 {
            let edge_idx = open_edges[self.rng.random_range(0..open_edges.len())];
            let edge = &self.edges[edge_idx];
            let s = self.rng.random_range(3.0..=(edge.length - 3.5).max(3.1));
            let pos = Self::lane_pos(edge, s);
            if self.roadwork_rects.iter().any(|r| r.contains(pos, CAR)) {
                continue;
            }
            let min_car = self
                .cars
                .iter()
                .filter(|c| c.id != car_id && !c.parked)
                .map(|c| distance(c.at, pos))
                .fold(f32::INFINITY, f32::min);
            let min_obs = obstacles
                .iter()
                .map(|o| distance(*o, pos))
                .fold(f32::INFINITY, f32::min);
            let score = min_car.min(min_obs);
            if min_car > 9.0 && min_obs > 12.0 {
                return Some((edge_idx, s, pos, edge.yaw));
            }
            if best.is_none_or(|b| score > b.4) {
                best = Some((edge_idx, s, pos, edge.yaw, score));
            }
        }
        best.map(|(e, s, p, y, _)| (e, s, p, y))
    }

    pub fn set_traffic_level(&mut self, level: u8) {
        self.traffic_level = level;
        for car in &mut self.cars {
            let keep = level >= 2 || (level == 1 && car.id % 3 == 0);
            if keep && car.parked {
                car.parked = false;
                let edge = &self.edges[car.edge];
                let pos = Self::lane_pos(edge, car.s);
                car.at = pos;
                car.old = pos;
                car.yaw = edge.yaw;
                car.shove = (0.0, 0.0);
                car.turn_offset = (0.0, 0.0);
                car.spin = 0.0;
                car.stall = 0.0;
                car.pinned = 0.0;
            } else if !keep {
                car.parked = true;
                car.at = (9999.0, 9999.0);
                car.old = car.at;
                car.speed = 0.0;
                car.braking = false;
            }
        }
    }

    pub fn blocked_car_rects(&self, map: &CityMap) -> Vec<Rect> {
        let mut rects = self.roadwork_rects.clone();
        if self.crossing_closed {
            rects.extend(map.crossings.iter().map(|c| c.area));
        }
        rects
    }

    pub fn blocked_foot_rects(&self, map: &CityMap) -> Vec<Rect> {
        if self.crossing_closed {
            map.crossings.iter().map(|c| c.area).collect()
        } else {
            Vec::new()
        }
    }

    pub fn blocks_body(&self, map: &CityMap, at: (f32, f32)) -> bool {
        self.crossing_closed && map.crossings.iter().any(|c| c.area.contains(at, BODY))
    }

    pub fn blocks_car(&self, map: &CityMap, at: (f32, f32)) -> bool {
        self.roadwork_rects.iter().any(|r| r.contains(at, CAR))
            || (self.crossing_closed && map.crossings.iter().any(|c| c.area.contains(at, CAR)))
    }

    pub fn sight_blocked_by_vehicle(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        for car in &self.cars {
            if car.parked || !car.class.blocks_sight() {
                continue;
            }
            let hl = car.class.half_length();
            let fwd = (car.yaw.sin(), car.yaw.cos());
            let p0 = (car.at.0 - fwd.0 * hl, car.at.1 - fwd.1 * hl);
            let p1 = (car.at.0 + fwd.0 * hl, car.at.1 + fwd.1 * hl);
            if segment_distance(a, p0, p1) <= VEHICLE_SIGHT_RADIUS
                || segment_distance(b, p0, p1) <= VEHICLE_SIGHT_RADIUS
            {
                continue;
            }
            if segment_pair_distance(a, b, p0, p1) <= VEHICLE_SIGHT_RADIUS {
                return true;
            }
        }
        false
    }

    pub fn snow_cleared(&self, at: (f32, f32)) -> bool {
        for car in &self.cars {
            if car.parked || car.class != VehicleClass::Snowplow {
                continue;
            }
            if distance(car.at, at) <= SNOWPLOW_CLEAR_RADIUS {
                return true;
            }
            if car.trail.iter().any(|&(pos, t)| {
                self.time - t <= SNOWPLOW_TRAIL_TTL && distance(pos, at) <= SNOWPLOW_CLEAR_RADIUS
            }) {
                return true;
            }
        }
        false
    }

    pub fn crowd_blended(&self, at: (f32, f32), speed: f32, carrying: bool) -> bool {
        if carrying || speed >= BLEND_MAX_SPEED {
            return false;
        }
        let calm_near = self
            .crowds
            .iter()
            .filter(|c| c.panicked_until <= self.time && distance(c.at, at) <= BLEND_RADIUS)
            .count();
        calm_near >= 2
    }

    pub fn alley_flashes(&self, map: &CityMap) -> Vec<[f32; 3]> {
        map.alley_lights
            .iter()
            .zip(self.alley_timers.iter())
            .filter(|&(_, &t)| t > 0.0)
            .map(|(light, &t)| [light.at.0, light.at.1, t])
            .collect()
    }

    pub fn active_event(&self, map: &CityMap, brownout: Option<District>) -> Option<&'static str> {
        if self.crossing_closed || self.crossing_warning {
            return Some(match map.feature {
                MacroFeature::CanalBridges => "BRIDGE LIFTING",
                MacroFeature::RailCorridor => "TRAIN CROSSING",
                _ => "TRAIN CROSSING",
            });
        }
        if brownout.is_some() {
            return Some("DISTRICT BROWNOUT");
        }
        if !self.roadworks.is_empty() && self.time < 12.0 {
            return Some("ROADWORKS DETOUR");
        }
        None
    }

    pub fn traffic_views(&self) -> Vec<CityTrafficView> {
        self.cars
            .iter()
            .filter(|c| !c.parked)
            .map(|c| CityTrafficView {
                id: c.id,
                x: c.at.0,
                z: c.at.1,
                yaw: c.yaw,
                speed: c.speed,
                class: c.class,
                braking: c.braking,
            })
            .collect()
    }

    pub fn crowd_views(&self) -> Vec<CityCrowdView> {
        self.crowds
            .iter()
            .map(|c| CityCrowdView {
                id: c.id,
                x: c.at.0,
                z: c.at.1,
                yaw: c.yaw,
                variant: c.variant,
                panicked: c.panicked_until > self.time,
                witness_yaw: (c.witness_until > self.time).then_some(c.witness_yaw),
            })
            .collect()
    }

    pub fn commotion_views(&self) -> Vec<[f32; 3]> {
        self.commotions
            .iter()
            .map(|c| [c.at.0, c.at.1, c.age])
            .collect()
    }

    pub(crate) fn tick(
        &mut self,
        dt: f32,
        map: &CityMap,
        obstacles: &[(f32, f32)],
        sirens: &[(f32, f32)],
        smokes: &[(f32, f32)],
        impacts: &[(u32, f32, f32)],
        alarm_spot: Option<(f32, f32)>,
        actors: &[LifeActorInput],
    ) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.05);
        self.time += dt;

        self.update_crossings(map);
        self.update_alley_lights(dt, map, actors);
        self.tick_traffic(dt, map, obstacles, sirens);
        self.tick_crowds(dt, map, sirens, smokes, impacts, alarm_spot, actors);
    }

    fn update_crossings(&mut self, map: &CityMap) {
        if map.crossings.is_empty() || self.time < CROSSING_FIRST_AT {
            self.crossing_warning = false;
            self.crossing_closed = false;
            return;
        }
        let phase = (self.time - CROSSING_FIRST_AT).rem_euclid(CROSSING_PERIOD);
        self.crossing_warning = phase < CROSSING_WARN_END;
        self.crossing_closed = (CROSSING_WARN_END..CROSSING_CLOSE_END).contains(&phase);
    }

    fn update_alley_lights(&mut self, dt: f32, map: &CityMap, actors: &[LifeActorInput]) {
        if self.alley_timers.len() != map.alley_lights.len() {
            self.alley_timers.resize(map.alley_lights.len(), 0.0);
        }
        for (i, light) in map.alley_lights.iter().enumerate() {
            self.alley_timers[i] = (self.alley_timers[i] - dt).max(0.0);
            if actors.iter().any(|a| {
                (a.in_car || a.speed > ALLEY_TRIGGER_SPEED)
                    && distance(a.at, light.at) <= light.radius
            }) {
                self.alley_timers[i] = ALLEY_LIGHT_TTL;
            }
        }
    }

    fn tick_traffic(
        &mut self,
        dt: f32,
        map: &CityMap,
        obstacles: &[(f32, f32)],
        sirens: &[(f32, f32)],
    ) {
        if self.cars.is_empty() || self.edges.is_empty() {
            return;
        }

        let snapshot: Vec<(u16, usize, f32, (f32, f32), f32, bool)> = self
            .cars
            .iter()
            .map(|c| (c.id, c.edge, c.s, c.at, c.class.half_length(), c.parked))
            .collect();

        let crossing_halt = self.crossing_warning || self.crossing_closed;
        let mut pinned_indices = Vec::new();

        for i in 0..self.cars.len() {
            if self.cars[i].parked {
                continue;
            }
            let car_id = self.cars[i].id;
            let car_class = self.cars[i].class;
            let edge_idx = self.cars[i].edge;
            let s = self.cars[i].s;
            let cur_at = self.cars[i].at;
            let cur_yaw = self.cars[i].yaw;
            let half_len = car_class.half_length();
            let edge = &self.edges[edge_idx];

            self.cars[i].old = cur_at;
            let mut travel = car_class.speed() * dt;

            // 1. Stop before red intersection light.
            if !intersection_green(self.time, edge.to_grid.0, edge.to_grid.1, edge.axis_x) {
                let stop_line = (edge.length - 3.8).max(0.0);
                if s <= stop_line + 0.25 && s + travel > stop_line {
                    travel = travel.min((stop_line - s).max(0.0));
                }
            }

            // 2. Stop before closed/warning drawbridge or rail crossings (clear if already inside).
            if crossing_halt && !map.crossings.is_empty() {
                for cr in &map.crossings {
                    let already_inside = cr.area.contains(cur_at, half_len);
                    if already_inside {
                        continue;
                    }
                    let c = cr.area.center();
                    let rel = (c.0 - cur_at.0, c.1 - cur_at.1);
                    let along = rel.0 * edge.dir.0 + rel.1 * edge.dir.1;
                    let across = (rel.0 * edge.right.0 + rel.1 * edge.right.1).abs();
                    let cr_half_along = if edge.axis_x {
                        (cr.area.max[0] - cr.area.min[0]) * 0.5
                    } else {
                        (cr.area.max[1] - cr.area.min[1]) * 0.5
                    };
                    let cr_half_across = if edge.axis_x {
                        (cr.area.max[1] - cr.area.min[1]) * 0.5
                    } else {
                        (cr.area.max[0] - cr.area.min[0]) * 0.5
                    };
                    if across <= cr_half_across + 1.5 && along > 0.0 {
                        let stop_gap = cr_half_along + half_len + 1.4;
                        if along < stop_gap + travel {
                            travel = travel.min((along - stop_gap).max(0.0));
                        }
                    }
                }
            }

            // 3. Stop before roadworks.
            for rw in &self.roadwork_rects {
                let c = rw.center();
                let rel = (c.0 - cur_at.0, c.1 - cur_at.1);
                let along = rel.0 * edge.dir.0 + rel.1 * edge.dir.1;
                let across = (rel.0 * edge.right.0 + rel.1 * edge.right.1).abs();
                let rw_half_along = if edge.axis_x {
                    (rw.max[0] - rw.min[0]) * 0.5
                } else {
                    (rw.max[1] - rw.min[1]) * 0.5
                };
                let rw_half_across = if edge.axis_x {
                    (rw.max[1] - rw.min[1]) * 0.5
                } else {
                    (rw.max[0] - rw.min[0]) * 0.5
                };
                if across <= rw_half_across + 1.2 && along > 0.0 {
                    let stop_gap = rw_half_along + half_len + 1.2;
                    if along < stop_gap + travel {
                        travel = travel.min((along - stop_gap).max(0.0));
                    }
                }
            }

            // 4. Stop before ahead cars on the same edge or immediately ahead along heading.
            for &(oid, oedge, os, oat, ohl, oparked) in &snapshot {
                if oid == car_id || oparked {
                    continue;
                }
                let min_gap = half_len + ohl + 1.4;
                if oedge == edge_idx && os > s {
                    let gap = os - s;
                    travel = travel.min((gap - min_gap).max(0.0));
                } else {
                    let rel = (oat.0 - cur_at.0, oat.1 - cur_at.1);
                    let along = rel.0 * edge.dir.0 + rel.1 * edge.dir.1;
                    let across = (rel.0 * edge.right.0 + rel.1 * edge.right.1).abs();
                    if along > 0.0 && along < min_gap + travel && across < 1.85 {
                        travel = travel.min((along - min_gap).max(0.0));
                    }
                }
            }

            // 5. Stop before patrol cars / getaway van obstacles (swept distance check).
            if !obstacles.is_empty() {
                for &obs in obstacles {
                    let rel = (obs.0 - cur_at.0, obs.1 - cur_at.1);
                    let along = rel.0 * edge.dir.0 + rel.1 * edge.dir.1;
                    let across = (rel.0 * edge.right.0 + rel.1 * edge.right.1).abs();
                    if across < 2.15 && along > -0.2 && along < half_len + 1.9 + travel {
                        travel = travel.min((along - (half_len + 1.9)).max(0.0));
                    }
                }
            }

            // 6. Yield to sirens: pull over toward right curb up to 1.2m and stop.
            let yielding = sirens
                .iter()
                .any(|&siren| distance(siren, cur_at) < SIREN_YIELD_RANGE);
            if yielding {
                travel = 0.0;
                let right = edge.right;
                let edged = self.cars[i].shove.0 * right.0 + self.cars[i].shove.1 * right.1;
                let step = (PULL_OVER_MAX - edged).clamp(0.0, 1.8 * dt);
                self.cars[i].shove.0 += right.0 * step;
                self.cars[i].shove.1 += right.1 * step;
                self.cars[i].stall = self.cars[i].stall.max(0.25);
            }

            let touching_obs = obstacles
                .iter()
                .any(|&o| distance(o, cur_at) < half_len + 2.2);
            if travel < 0.001 && touching_obs {
                self.cars[i].pinned += dt;
            } else if !touching_obs {
                self.cars[i].pinned = 0.0;
            }

            if self.cars[i].stall > 0.0 {
                self.cars[i].stall = (self.cars[i].stall - dt).max(0.0);
                if !yielding && self.cars[i].stall <= 0.0 {
                    // Ready to settle after stall expires.
                }
                travel = 0.0;
            } else {
                let settle = (-0.9 * dt).exp();
                self.cars[i].shove.0 *= settle;
                self.cars[i].shove.1 *= settle;
                if self.cars[i].shove.0.hypot(self.cars[i].shove.1) < 0.02 {
                    self.cars[i].shove = (0.0, 0.0);
                }
            }

            let turn_settle = (-4.5 * dt).exp();
            self.cars[i].turn_offset.0 *= turn_settle;
            self.cars[i].turn_offset.1 *= turn_settle;
            if self.cars[i].turn_offset.0.hypot(self.cars[i].turn_offset.1) < 0.02 {
                self.cars[i].turn_offset = (0.0, 0.0);
            }
            self.cars[i].spin *= (-5.0 * dt).exp();

            let mut next_edge_idx = edge_idx;
            let mut next_s = s + travel;
            let edge_len = self.edges[edge_idx].length;
            if next_s >= edge_len {
                let chosen = self.choose_next_edge(edge_idx);
                let prev_pos = Self::lane_pos(&self.edges[edge_idx], edge_len);
                let prev_yaw = cur_yaw;
                next_edge_idx = chosen;
                next_s = (next_s - edge_len).min(self.edges[chosen].length * 0.5);
                let new_lane = Self::lane_pos(&self.edges[chosen], next_s);
                self.cars[i].turn_offset.0 += prev_pos.0 - new_lane.0;
                self.cars[i].turn_offset.1 += prev_pos.1 - new_lane.1;
                self.cars[i].spin = wrap_angle(prev_yaw - self.edges[chosen].yaw);
            }

            let new_edge = &self.edges[next_edge_idx];
            let lane = Self::lane_pos(new_edge, next_s);
            let car = &mut self.cars[i];
            car.edge = next_edge_idx;
            car.s = next_s;
            car.braking = travel < 0.001;
            car.speed = travel / dt;
            car.at = (
                lane.0 + car.shove.0 + car.turn_offset.0,
                lane.1 + car.shove.1 + car.turn_offset.1,
            );
            car.yaw = wrap_angle(new_edge.yaw + car.spin);

            if car.class == VehicleClass::Snowplow {
                let now = self.time;
                while car
                    .trail
                    .front()
                    .is_some_and(|&(_, t)| now - t > SNOWPLOW_TRAIL_TTL)
                {
                    car.trail.pop_front();
                }
                let need_push = car
                    .trail
                    .back()
                    .is_none_or(|&(p, _)| distance(p, car.at) >= 2.5);
                if need_push {
                    car.trail.push_back((car.at, now));
                    if car.trail.len() > SNOWPLOW_TRAIL_MAX {
                        car.trail.pop_front();
                    }
                }
            }

            if car.pinned > PINNED_CLEAR_SECONDS {
                pinned_indices.push(i);
            }
        }

        if !pinned_indices.is_empty() {
            let open_edges: Vec<usize> = (0..self.edges.len())
                .filter(|&e| !self.edges[e].roadwork_blocked && self.edges[e].length > 8.0)
                .collect();
            if !open_edges.is_empty() {
                for idx in pinned_indices {
                    let car_id = self.cars[idx].id;
                    if let Some((edge_idx, s, pos, yaw)) =
                        self.find_clear_spot(&open_edges, car_id, obstacles)
                    {
                        let car = &mut self.cars[idx];
                        car.edge = edge_idx;
                        car.s = s;
                        car.at = pos;
                        car.old = pos;
                        car.yaw = yaw;
                        car.shove = (0.0, 0.0);
                        car.turn_offset = (0.0, 0.0);
                        car.spin = 0.0;
                        car.stall = 0.0;
                        car.pinned = 0.0;
                    }
                }
            }
        }
    }

    fn choose_next_edge(&mut self, edge_idx: usize) -> usize {
        let edge = &self.edges[edge_idx];
        let node = edge.to;
        let from_node = edge.from;
        let dir = edge.dir;

        let mut straight = None;
        let mut turns = Vec::with_capacity(2);
        let mut u_turn = None;

        for &cand in &self.outgoing[node] {
            let ce = &self.edges[cand];
            if ce.roadwork_blocked {
                continue;
            }
            if ce.to == from_node {
                u_turn = Some(cand);
                continue;
            }
            let dot = ce.dir.0 * dir.0 + ce.dir.1 * dir.1;
            if dot > 0.85 {
                straight = Some(cand);
            } else {
                turns.push(cand);
            }
        }

        match (straight, turns.is_empty()) {
            (Some(s), false) => {
                if self.rng.random_bool(0.6) {
                    s
                } else {
                    turns[self.rng.random_range(0..turns.len())]
                }
            }
            (Some(s), true) => s,
            (None, false) => turns[self.rng.random_range(0..turns.len())],
            (None, true) => u_turn.unwrap_or(edge_idx),
        }
    }

    fn tick_crowds(
        &mut self,
        dt: f32,
        map: &CityMap,
        sirens: &[(f32, f32)],
        smokes: &[(f32, f32)],
        impacts: &[(u32, f32, f32)],
        alarm_spot: Option<(f32, f32)>,
        actors: &[LifeActorInput],
    ) {
        for c in &mut self.commotions {
            c.age += dt;
        }
        self.commotions.retain(|c| c.age < COMMOTION_TTL);

        let mut fresh_impacts: Vec<(f32, f32)> = Vec::new();
        let mut max_id = self.max_seen_impact_id;
        for &(id, x, z) in impacts {
            if id > self.max_seen_impact_id {
                fresh_impacts.push((x, z));
                max_id = max_id.max(id);
            }
        }
        self.max_seen_impact_id = max_id;

        if self.crowds.is_empty() {
            return;
        }

        let now = self.time;
        for idx in 0..self.crowds.len() {
            self.crowds[idx].commotion_cooldown =
                (self.crowds[idx].commotion_cooldown - dt).max(0.0);
            let pos = self.crowds[idx].at;

            // Check panic triggers: siren (<11m), active alarm (<24m), smoke (<10m), fresh impact (<16m).
            let mut threat: Option<((f32, f32), f32)> = None;
            let mut consider = |src: (f32, f32), radius: f32| {
                let d = distance(pos, src);
                if d < radius && threat.is_none_or(|(_, best_d)| d < best_d) {
                    threat = Some((src, d));
                }
            };
            for &s in sirens {
                consider(s, 11.0);
            }
            if let Some(bank) = alarm_spot {
                consider(bank, 24.0);
            }
            for &sm in smokes {
                consider(sm, 10.0);
            }
            for &imp in &fresh_impacts {
                consider(imp, 16.0);
            }

            if let Some((src, _)) = threat {
                let dx = pos.0 - src.0;
                let dz = pos.1 - src.1;
                let len = dx.hypot(dz);
                let flee_dir = if len > 0.05 {
                    (dx / len, dz / len)
                } else {
                    let a = self.crowds[idx].yaw;
                    (a.sin(), a.cos())
                };
                self.crowds[idx].panicked_until = now + PANIC_SECONDS;
                self.crowds[idx].flee_dir = flee_dir;

                if self.crowds[idx].commotion_cooldown <= 0.0 {
                    self.crowds[idx].commotion_cooldown = 1.5;
                    let dup = self
                        .commotions
                        .iter()
                        .any(|c| distance(c.at, pos) < COMMOTION_DEDUP_DIST);
                    if !dup && self.commotions.len() < COMMOTION_MAX {
                        self.commotions.push(Commotion { at: pos, age: 0.0 });
                    }
                }
            }

            // Witness trigger: alarm active + carrying robber within 12m with clear sight.
            if alarm_spot.is_some() {
                for a in actors {
                    if a.carrying_robber
                        && distance(pos, a.at) <= WITNESS_RANGE
                        && !map.sight_blocked(pos, a.at)
                    {
                        self.crowds[idx].witness_until = now + WITNESS_SECONDS;
                        let dir_len = a.dir.0.hypot(a.dir.1);
                        if dir_len > 0.01 {
                            self.crowds[idx].witness_yaw = a.dir.0.atan2(a.dir.1);
                        }
                        break;
                    }
                }
            }

            // Movement step.
            let panicked = self.crowds[idx].panicked_until > now;
            if panicked {
                let base = self.crowds[idx].flee_dir;
                let base_yaw = base.0.atan2(base.1);
                let mut moved = false;
                for turn in [0.0_f32, 0.55, -0.55, 1.15, -1.15, 2.0, -2.0] {
                    let ang = base_yaw + turn;
                    let dir = (ang.sin(), ang.cos());
                    let next = (
                        pos.0 + dir.0 * CROWD_FLEE_SPEED * dt,
                        pos.1 + dir.1 * CROWD_FLEE_SPEED * dt,
                    );
                    if map.walkable(next)
                        && map.room_at(next).is_none()
                        && !map.body_blocked(pos, next)
                        && !self.blocks_body(map, next)
                    {
                        self.crowds[idx].at = next;
                        self.crowds[idx].yaw = ang;
                        moved = true;
                        break;
                    }
                }
                if !moved {
                    self.crowds[idx].goal = self.pick_waypoint(map, pos);
                }
            } else {
                if distance(pos, self.crowds[idx].goal) < 1.1 {
                    self.crowds[idx].goal = self.pick_waypoint(map, pos);
                }
                let goal = self.crowds[idx].goal;
                let dx = goal.0 - pos.0;
                let dz = goal.1 - pos.1;
                let d = dx.hypot(dz);
                if d > 0.05 {
                    let dir = (dx / d, dz / d);
                    let next = (
                        pos.0 + dir.0 * CROWD_WALK_SPEED * dt,
                        pos.1 + dir.1 * CROWD_WALK_SPEED * dt,
                    );
                    if map.walkable(next)
                        && map.room_at(next).is_none()
                        && !map.body_blocked(pos, next)
                        && !self.blocks_body(map, next)
                    {
                        self.crowds[idx].at = next;
                        let target_yaw = dir.0.atan2(dir.1);
                        let diff = wrap_angle(target_yaw - self.crowds[idx].yaw);
                        self.crowds[idx].yaw = wrap_angle(
                            self.crowds[idx].yaw + diff * (1.0 - (-8.0 * dt).exp()),
                        );
                    } else {
                        self.crowds[idx].goal = self.pick_waypoint(map, pos);
                    }
                }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn traffic_cars_len(&self) -> usize {
        self.cars.len()
    }

    #[cfg(test)]
    pub(crate) fn crowds_len(&self) -> usize {
        self.crowds.len()
    }

    #[cfg(test)]
    pub(crate) fn test_car_by_class(&self, class: VehicleClass) -> Option<(u16, (f32, f32), f32)> {
        self.cars
            .iter()
            .find(|c| c.class == class && !c.parked)
            .map(|c| (c.id, c.at, c.yaw))
    }

    #[cfg(test)]
    pub(crate) fn test_place_car(&mut self, id: u16, at: (f32, f32), yaw: f32, edge: usize) {
        if let Some(c) = self.cars.iter_mut().find(|c| c.id == id) {
            c.at = at;
            c.old = at;
            c.yaw = yaw;
            c.edge = edge.min(self.edges.len().saturating_sub(1));
            c.s = (self.edges[c.edge].length * 0.5).max(1.0);
        }
    }

    #[cfg(test)]
    pub(crate) fn test_place_crowds_calm(&mut self, spots: &[(f32, f32)]) {
        for (i, &spot) in spots.iter().enumerate() {
            if let Some(c) = self.crowds.get_mut(i) {
                c.at = spot;
                c.goal = spot;
                c.panicked_until = -1.0;
                c.witness_until = -1.0;
            }
        }
    }
}

impl Streets for CityLife {
    fn blocked(&mut self, from: (f32, f32), to: (f32, f32), yaw: Option<f32>) -> bool {
        if ![from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite()) {
            return true;
        }
        let Some(yaw) = yaw else {
            return self.cars.iter().any(|car| {
                if car.parked || car.speed <= 0.01 {
                    return false;
                }
                let hl = car.class.half_length();
                let d = (car.yaw.sin() * hl, car.yaw.cos() * hl);
                let start = (car.old.0 - from.0 - d.0, car.old.1 - from.1 - d.1);
                let end = (car.at.0 - to.0 + d.0, car.at.1 - to.1 + d.1);
                segment_distance((0.0, 0.0), start, end) < 1.1
            });
        };
        if !yaw.is_finite() {
            return true;
        }
        let patrol_axis = (yaw.sin() * 0.9, yaw.cos() * 0.9);
        self.cars.iter().any(|car| {
            if car.parked {
                return false;
            }
            let hl = car.class.half_length();
            let relative_from = (from.0 - car.old.0, from.1 - car.old.1);
            let relative_to = (to.0 - car.at.0, to.1 - car.at.1);
            if segment_distance((0.0, 0.0), relative_from, relative_to) > hl + 0.9 + 2.2 {
                return false;
            }
            let traffic_axis = (car.yaw.sin() * hl, car.yaw.cos() * hl);
            let initial = swept_capsule_distance(relative_from, relative_from, patrol_axis, traffic_axis);
            if initial < 2.2 {
                let final_distance =
                    swept_capsule_distance(relative_to, relative_to, patrol_axis, traffic_axis);
                let motion = (
                    relative_to.0 - relative_from.0,
                    relative_to.1 - relative_from.1,
                );
                let center_squared = relative_from.0.powi(2) + relative_from.1.powi(2);
                let opening = if center_squared < 1e-6 {
                    motion.0.powi(2) + motion.1.powi(2) > 1e-6
                } else {
                    relative_from.0 * motion.0 + relative_from.1 * motion.1 > 1e-6
                };
                return !opening || final_distance + 1e-5 < initial;
            }
            swept_capsule_distance(relative_from, relative_to, patrol_axis, traffic_axis) < 2.2
        })
    }

    fn crossing_wait(&mut self, from: (f32, f32), to: (f32, f32)) -> bool {
        // Only hold AI pedestrians at the curb when a moving car is approaching `to`.
        let on_road_approx = self.edges.iter().any(|e| {
            segment_distance(from, e.from_pos, e.to_pos) < e.road_width * 0.5
        });
        if on_road_approx {
            return false;
        }
        let stepping_on_road = self.edges.iter().any(|e| {
            segment_distance(to, e.from_pos, e.to_pos) < e.road_width * 0.5 + 0.55
        });
        if !stepping_on_road {
            return false;
        }
        self.cars.iter().any(|car| {
            if car.parked || car.speed < 0.5 {
                return false;
            }
            let fwd = (car.yaw.sin(), car.yaw.cos());
            let rel = (to.0 - car.at.0, to.1 - car.at.1);
            let along = rel.0 * fwd.0 + rel.1 * fwd.1;
            let across = (rel.0 * fwd.1 - rel.1 * fwd.0).abs();
            along > -1.0 && along < 9.5 && across < 2.4
        })
    }

    fn shove(&mut self, from: (f32, f32), to: (f32, f32), yaw: f32, speed: f32) -> u8 {
        if ![from.0, from.1, to.0, to.1, yaw, speed]
            .iter()
            .all(|v| v.is_finite())
        {
            return 0;
        }
        let patrol_axis = (yaw.sin() * 0.9, yaw.cos() * 0.9);
        let right = (yaw.cos(), -yaw.sin());
        let mut shoved = 0;
        for car in &mut self.cars {
            if car.parked {
                continue;
            }
            let hl = car.class.half_length();
            let relative_from = (from.0 - car.old.0, from.1 - car.old.1);
            let relative_to = (to.0 - car.at.0, to.1 - car.at.1);
            if segment_distance((0.0, 0.0), relative_from, relative_to) > hl + 0.9 + 2.6 {
                continue;
            }
            let traffic_axis = (car.yaw.sin() * hl, car.yaw.cos() * hl);
            if swept_capsule_distance(relative_from, relative_to, patrol_axis, traffic_axis) >= 2.5
            {
                continue;
            }
            let lateral = (car.at.0 - to.0) * right.0 + (car.at.1 - to.1) * right.1;
            let side = if lateral < 0.0 { -1.0 } else { 1.0 };
            let room = (3.2 - car.shove.0.hypot(car.shove.1)).max(0.0);
            let push = (2.9 - lateral.abs()).clamp(0.6, 3.0).min(room);
            if push <= 0.0 {
                continue;
            }
            let delta = (right.0 * side * push, right.1 * side * push);
            car.shove = (car.shove.0 + delta.0, car.shove.1 + delta.1);
            car.at = (car.at.0 + delta.0, car.at.1 + delta.1);
            car.old = car.at;
            car.stall = 1.6;
            car.spin = side * (0.25 + speed * 0.03).min(0.7);
            car.yaw = wrap_angle(car.yaw + car.spin);
            car.speed = 0.0;
            car.braking = true;
            shoved += 1;
        }
        shoved
    }

    fn nudge(&mut self, from: (f32, f32), to: (f32, f32), yaw: f32, dt: f32) -> u8 {
        if ![from.0, from.1, to.0, to.1, yaw, dt]
            .iter()
            .all(|v| v.is_finite())
        {
            return 0;
        }
        let patrol_axis = (yaw.sin() * 0.9, yaw.cos() * 0.9);
        let mut nudged = 0;
        for car in &mut self.cars {
            if car.parked {
                continue;
            }
            let hl = car.class.half_length();
            let relative_from = (from.0 - car.old.0, from.1 - car.old.1);
            let relative_to = (to.0 - car.at.0, to.1 - car.at.1);
            let traffic_axis = (car.yaw.sin() * hl, car.yaw.cos() * hl);
            if swept_capsule_distance(relative_from, relative_to, patrol_axis, traffic_axis) >= 2.3
            {
                continue;
            }
            let away = (car.at.0 - from.0, car.at.1 - from.1);
            let length = away.0.hypot(away.1).max(0.001);
            let step = 3.2 * dt;
            let delta = (away.0 / length * step, away.1 / length * step);
            car.shove = (car.shove.0 + delta.0, car.shove.1 + delta.1);
            car.at = (car.at.0 + delta.0, car.at.1 + delta.1);
            car.old = car.at;
            car.stall = car.stall.max(0.8);
            car.speed = 0.0;
            car.braking = true;
            car.pinned += dt;
            nudged += 1;
        }
        nudged
    }

    fn clear_for_car(&mut self, at: (f32, f32), yaw: f32) -> bool {
        !self.blocked(at, at, Some(yaw))
            && !self.roadwork_rects.iter().any(|r| r.contains(at, CAR))
    }
}

fn intersection_green(time: f32, ix: usize, iz: usize, axis_x: bool) -> bool {
    let phase = (time + (ix * 3 + iz * 5) as f32).rem_euclid(SIGNAL_PERIOD);
    if axis_x {
        phase < SIGNAL_GREEN
    } else {
        (8.0..14.5).contains(&phase)
    }
}

fn district_weight(district: District) -> usize {
    match district {
        District::Market | District::Downtown => 4,
        District::Park => 2,
        District::Industrial => 1,
    }
}

fn road_width_at(map: &CityMap, mid: (f32, f32), axis_x: bool) -> f32 {
    map.roads
        .iter()
        .filter(|seg| {
            let seg_x = (seg.a[1] - seg.b[1]).abs() < 1e-3;
            seg_x == axis_x
                && segment_distance(mid, (seg.a[0], seg.a[1]), (seg.b[0], seg.b[1])) < 1.0
        })
        .map(|seg| seg.width)
        .fold(5.4_f32, f32::max)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    (a + PI).rem_euclid(TAU) - PI
}

fn segment_distance(point: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let t = (((point.0 - a.0) * dx + (point.1 - a.1) * dz) / (dx * dx + dz * dz).max(1e-6))
        .clamp(0.0, 1.0);
    (point.0 - a.0 - dx * t).hypot(point.1 - a.1 - dz * t)
}

fn segment_pair_distance(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> f32 {
    let cross = |u: (f32, f32), v: (f32, f32)| u.0 * v.1 - u.1 * v.0;
    let ab = (b.0 - a.0, b.1 - a.1);
    let cd = (d.0 - c.0, d.1 - c.1);
    let ac = (c.0 - a.0, c.1 - a.1);
    let denominator = cross(ab, cd);
    if denominator.abs() > 1e-6 {
        let t = cross(ac, cd) / denominator;
        let u = cross(ac, ab) / denominator;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            return 0.0;
        }
    }
    segment_distance(a, c, d)
        .min(segment_distance(b, c, d))
        .min(segment_distance(c, a, b))
        .min(segment_distance(d, a, b))
}

fn swept_capsule_distance(from: (f32, f32), to: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let hull = [
        (a.0 + b.0, a.1 + b.1),
        (-a.0 + b.0, -a.1 + b.1),
        (-a.0 - b.0, -a.1 - b.1),
        (a.0 - b.0, a.1 - b.1),
    ];
    let area = (a.0 * b.1 - a.1 * b.0).abs();
    let inside = |point: (f32, f32)| {
        if area < 1e-6 {
            return false;
        }
        let mut positive = false;
        let mut negative = false;
        for i in 0..4 {
            let p = hull[i];
            let q = hull[(i + 1) % 4];
            let cross = (q.0 - p.0) * (point.1 - p.1) - (q.1 - p.1) * (point.0 - p.0);
            positive |= cross > 1e-6;
            negative |= cross < -1e-6;
        }
        !(positive && negative)
    };
    if inside(from) || inside(to) {
        return 0.0;
    }
    (0..4)
        .map(|i| segment_pair_distance(from, to, hull[i], hull[(i + 1) % 4]))
        .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bout::Stick;
    use crate::city_heist::{CityConfig, CityGame};

    fn point_near_any_road(map: &CityMap, p: (f32, f32)) -> f32 {
        map.roads
            .iter()
            .map(|r| segment_distance(p, (r.a[0], r.a[1]), (r.b[0], r.b[1])))
            .fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn graph_traffic_moves_turns_yields_to_sirens_and_blocks_los() {
        let std_map = CityMap::generate(101, MapSize::Standard);
        let mut std_life = CityLife::new(&std_map, std_map.seed);
        assert_eq!(std_life.traffic_cars_len(), 52);

        let large_map = CityMap::generate(202, MapSize::Large);
        let large_life = CityLife::new(&large_map, large_map.seed);
        assert_eq!(large_life.traffic_cars_len(), 76);

        let std_views = std_life.traffic_views();
        let plows = std_views
            .iter()
            .filter(|v| v.class == VehicleClass::Snowplow)
            .count();
        let deliveries = std_views
            .iter()
            .filter(|v| v.class == VehicleClass::Delivery)
            .count();
        assert!(plows >= 2, "expected >=2 snowplows, got {plows}");
        assert!(deliveries >= 6, "expected >=6 deliveries, got {deliveries}");

        let initial: Vec<(u16, (f32, f32), f32)> =
            std_views.iter().map(|v| (v.id, (v.x, v.z), v.yaw)).collect();
        for _ in 0..(60 * 20) {
            std_life.tick(1.0 / 60.0, &std_map, &[], &[], &[], &[], None, &[]);
        }
        let after = std_life.traffic_views();
        let mut moved = 0usize;
        let mut turned = 0usize;
        for (id, p0, y0) in initial {
            let cur = after.iter().find(|v| v.id == id).unwrap();
            let d = distance(p0, (cur.x, cur.z));
            if d > 3.0 {
                moved += 1;
            }
            if wrap_angle(cur.yaw - y0).abs() > 0.5 {
                turned += 1;
            }
            let road_dist = point_near_any_road(&std_map, (cur.x, cur.z));
            assert!(
                road_dist < 4.5,
                "car {id} left roads: dist={road_dist} at ({}, {})",
                cur.x,
                cur.z
            );
        }
        assert!(moved >= 30, "expected >=30 moving cars, got {moved}");
        assert!(turned >= 5, "expected >=5 cars turning across intersections, got {turned}");

        // Snowplow trail clears snow around its path.
        let (_, plow_pos, _) = std_life
            .test_car_by_class(VehicleClass::Snowplow)
            .expect("snowplow");
        assert!(std_life.snow_cleared(plow_pos));
        assert!(std_life.snow_cleared((plow_pos.0 + 2.5, plow_pos.1)));

        // Siren yielding pulls car toward right curb and stops it.
        let (target_id, before_pos, yaw) = std_life
            .test_car_by_class(VehicleClass::Sedan)
            .expect("sedan");
        let right = (-yaw.cos(), yaw.sin());
        for _ in 0..45 {
            std_life.tick(1.0 / 60.0, &std_map, &[], &[before_pos], &[], &[], None, &[]);
        }
        let after_siren = std_life
            .traffic_views()
            .into_iter()
            .find(|v| v.id == target_id)
            .unwrap();
        let lateral = ((after_siren.x - before_pos.0) * right.0
            + (after_siren.z - before_pos.1) * right.1)
            .abs();
        assert_eq!(after_siren.speed, 0.0);
        assert!(
            lateral > 0.3 && lateral <= 1.3,
            "siren yield should pull over toward curb, lateral={lateral}"
        );

        // Delivery trucks block sight across them, while ignoring endpoints inside them.
        let (del_id, _, _) = std_life
            .test_car_by_class(VehicleClass::Delivery)
            .expect("delivery");
        std_life.test_place_car(del_id, (0.0, 0.0), 0.0, 0);
        assert!(std_life.sight_blocked_by_vehicle((-5.0, 0.0), (5.0, 0.0)));
        assert!(!std_life.sight_blocked_by_vehicle((0.0, 0.0), (5.0, 0.0)));
        assert!(!std_life.sight_blocked_by_vehicle((-5.0, 5.0), (5.0, 5.0)));

        // Classic map remains untouched (no CityLife).
        let classic = CityGame::seeded(
            &[(0, false), (1, true)],
            CityConfig {
                map_size: MapSize::Classic,
                ..Default::default()
            },
            false,
            1,
        );
        assert!(classic.life.is_none());
    }

    #[test]
    fn crowds_blend_scatter_and_gate_witness_tips_by_los() {
        let std_map = CityMap::generate(303, MapSize::Standard);
        let std_life = CityLife::new(&std_map, std_map.seed);
        assert_eq!(std_life.crowds_len(), 36);
        for c in std_life.crowd_views() {
            let p = (c.x, c.z);
            assert!(
                std_map.walkable(p) && std_map.room_at(p).is_none() && !std_map.on_road(p),
                "civilian spawned at invalid spot {p:?}"
            );
        }

        let large_map = CityMap::generate(404, MapSize::Large);
        let large_life = CityLife::new(&large_map, large_map.seed);
        assert_eq!(large_life.crowds_len(), 56);

        // Find an open straight street stretch of >=18m for LOS & crowd blend test.
        let seats = [(0, false), (1, false), (2, false)];
        let mut g = CityGame::seeded(
            &seats,
            CityConfig {
                police: 2,
                map_size: MapSize::Standard,
                map_seed: Some(303),
                ..Default::default()
            },
            false,
            303,
        );
        g.ready(0);
        g.ready(1);
        g.ready(2);
        g.tick(1.0 / 60.0, &[], &[0, 1, 2], |_, _| false);
        g.time = 3.5;

        let sees_seat = |g: &CityGame, viewer: u8, target: u8| {
            g.view_for(Some(viewer))
                .actors
                .iter()
                .find(|a| a.seat == target)
                .unwrap()
                .x
                .is_some()
        };

        let road_z = g.map.streets_z[g.map.streets_z.len() / 2];
        let cop0_at = (g.map.streets_x[1], road_z);
        let robber_at = (cop0_at.0 + 16.0, road_z);
        assert!(!g.map.sight_blocked(cop0_at, robber_at));
        g.qa_place_on_foot(0, cop0_at, 0.0, None);
        g.qa_place_on_foot(2, robber_at, 0.0, None);
        if let Some(life) = g.life.as_mut() {
            life.set_traffic_level(0);
        }
        assert!(sees_seat(&g, 0, 2));
        if let Some(life) = g.life.as_mut() {
            life.test_place_crowds_calm(&[
                (robber_at.0 + 1.0, robber_at.1 + 1.0),
                (robber_at.0 - 1.0, robber_at.1 - 1.0),
            ]);
            assert!(life.crowd_blended(robber_at, 0.0, false));
            assert!(!life.crowd_blended(robber_at, 5.0, false));
            assert!(!life.crowd_blended(robber_at, 0.0, true));
        }
        // Calm robber in crowd narrows police sight range to 13m -> hidden at 16m!
        assert!(!sees_seat(&g, 0, 2));
        // Moving officer to 11m sees the blended robber.
        g.qa_place_on_foot(0, (robber_at.0 - 11.0, robber_at.1), 0.0, None);
        assert!(sees_seat(&g, 0, 2));

        // Witness tip: alarm active + carrying robber passing within 12m with LOS.
        g.set_alarm(true);
        let witness_spot = (robber_at.0 + 1.0, robber_at.1 + 1.0);
        g.qa_place_on_foot(0, (witness_spot.0 - 8.0, witness_spot.1), 0.0, None); // cop with LOS
        // Blind cop far away (>25m) or across map.
        g.qa_place_on_foot(1, (-80.0, -80.0), 0.0, None);
        g.qa_carry(2);
        // Move robber slightly in +X so velocity/heading is well-defined.
        g.tick(1.0 / 60.0, &[(2, Stick { x: 1.0, z: 0.0 }, FRAC_PI_2)], &[0, 1, 2], |_, _| false);

        let cop_with_los_view = g.view_for(Some(0));
        let blind_cop_view = g.view_for(Some(1));
        let robber_view = g.view_for(Some(2));
        let spec_view = g.view_for(None);

        let has_tip = |v: &crate::city_heist::CityView| {
            v.crowd.iter().any(|c| c.witness_yaw.is_some())
        };
        assert!(has_tip(&cop_with_los_view), "officer with LOS must see witness_yaw");
        assert!(!has_tip(&blind_cop_view), "blind officer must not see witness_yaw");
        assert!(!has_tip(&robber_view), "robber must never see witness_yaw");
        assert!(!has_tip(&spec_view), "spectator must not see witness_yaw");

        // Impact triggers panic & commotions.
        g.qa_impact("ram", witness_spot, None, 10.0);
        g.tick(1.0 / 60.0, &[], &[0, 1, 2], |_, _| false);
        let after_impact = g.view_for(Some(0));
        assert!(
            after_impact.crowd.iter().any(|c| c.panicked),
            "impact should panic nearby civilians"
        );
        assert!(
            !after_impact.commotions.is_empty() && after_impact.commotions.len() <= 12,
            "impact should create bounded commotions"
        );
    }

    #[test]
    fn dynamic_events_roadworks_brownout_crossings_and_alley_lights() {
        // Find one CanalBridges seed and one RailCorridor seed.
        let mut canal_seed = None;
        let mut rail_seed = None;
        for s in 0..16u64 {
            let m = CityMap::generate(s, MapSize::Standard);
            match m.feature {
                MacroFeature::CanalBridges if canal_seed.is_none() => canal_seed = Some(s),
                MacroFeature::RailCorridor if rail_seed.is_none() => rail_seed = Some(s),
                _ => {}
            }
        }
        let canal_seed = canal_seed.expect("canal seed");
        let rail_seed = rail_seed.expect("rail seed");

        // 1. Roadworks: 1 on Standard, 2 on Large, >18m from landmarks, car-only.
        let std_map = CityMap::generate(canal_seed, MapSize::Standard);
        let mut std_life = CityLife::new(&std_map, canal_seed);
        assert_eq!(std_life.roadworks.len(), 1);

        let large_map = CityMap::generate(canal_seed, MapSize::Large);
        let large_life = CityLife::new(&large_map, canal_seed);
        assert_eq!(large_life.roadworks.len(), 2);

        for rw in &std_life.roadworks {
            let mid = (rw.x, rw.z);
            for t in &std_map.targets {
                assert!(distance(mid, t.vault) > 18.0);
                assert!(distance(mid, t.power) > 18.0);
            }
            assert!(distance(mid, std_map.jail) > 18.0);
            for g in &std_map.garages {
                assert!(distance(mid, g.kerb) > 18.0);
            }
            assert!(std_life.blocks_car(&std_map, mid));
            assert!(!std_life.blocks_body(&std_map, mid));
        }

        // Roadwork blocks driving A* across it while walking A* ignores it.
        let rw = &std_life.roadworks[0];
        let car_rects = std_life.blocked_car_rects(&std_map);
        let foot_rects = std_life.blocked_foot_rects(&std_map);
        assert_eq!(car_rects.len(), 1);
        assert!(foot_rects.is_empty());
        let rw_center = (rw.x, rw.z);
        assert!(car_rects[0].contains(rw_center, CAR));

        // 2. Timed crossings (CanalBridges & RailCorridor).
        for _ in 0..(60 * 31) {
            std_life.tick(1.0 / 60.0, &std_map, &[], &[], &[], &[], None, &[]);
        }
        assert!(std_life.crossing_warning);
        assert!(!std_life.crossing_closed);
        assert_eq!(
            std_life.active_event(&std_map, None),
            Some("BRIDGE LIFTING")
        );

        for _ in 0..(60 * 5) {
            std_life.tick(1.0 / 60.0, &std_map, &[], &[], &[], &[], None, &[]);
        }
        assert!(!std_life.crossing_warning);
        assert!(std_life.crossing_closed);
        assert_eq!(
            std_life.active_event(&std_map, None),
            Some("BRIDGE LIFTING")
        );
        let crossing_pt = std_map.crossings[0].area.center();
        assert!(std_life.blocks_car(&std_map, crossing_pt));
        assert!(std_life.blocks_body(&std_map, crossing_pt));

        let rail_map = CityMap::generate(rail_seed, MapSize::Standard);
        let mut rail_life = CityLife::new(&rail_map, rail_seed);
        for _ in 0..(60 * 31) {
            rail_life.tick(1.0 / 60.0, &rail_map, &[], &[], &[], &[], None, &[]);
        }
        assert_eq!(
            rail_life.active_event(&rail_map, None),
            Some("TRAIN CROSSING")
        );

        // 3. District brownout narrows unlit officer sight to 16m inside target district.
        let mut g = CityGame::seeded(
            &[(0, false), (1, false)],
            CityConfig {
                police: 1,
                blackout: false,
                map_size: MapSize::Standard,
                map_seed: Some(canal_seed),
                ..Default::default()
            },
            false,
            canal_seed,
        );
        g.ready(0);
        g.ready(1);
        g.tick(1.0 / 60.0, &[], &[0, 1], |_, _| false);
        g.time = 3.5;
        g.qa_vault_job(); // cuts power (`power = 600.0`)
        let target_dist = g.target().district;
        let v = g.view_for(Some(0));
        assert_eq!(v.brownout_district, Some(target_dist));
        assert_eq!(v.active_event, Some("DISTRICT BROWNOUT"));

        // Find two open points >=20m apart inside target_dist (or along a street in target_dist).
        let mut found_pair = None;
        'outer: for ix in 0..g.map.streets_x.len() {
            let x = g.map.streets_x[ix];
            for z0 in (-80..=60).step_by(4) {
                let a = (x, z0 as f32);
                let b_far = (x, z0 as f32 + 20.0);
                let b_near = (x, z0 as f32 + 14.0);
                if g.map.in_bounds(a)
                    && g.map.in_bounds(b_far)
                    && g.map.district_at(b_far) == target_dist
                    && g.map.district_at(b_near) == target_dist
                    && !g.map.sight_blocked(a, b_far)
                {
                    found_pair = Some((a, b_near, b_far));
                    break 'outer;
                }
            }
        }
        if let Some((eye, near, far)) = found_pair {
            if let Some(life) = g.life.as_mut() {
                life.set_traffic_level(0);
            }
            g.qa_place_on_foot(0, eye, 0.0, None);
            g.qa_place_on_foot(1, near, 0.0, None);
            assert!(
                g.view_for(Some(0)).actors.iter().find(|a| a.seat == 1).unwrap().x.is_some(),
                "14m visible in brownout"
            );
            g.qa_place_on_foot(1, far, 0.0, None);
            assert!(
                g.view_for(Some(0)).actors.iter().find(|a| a.seat == 1).unwrap().x.is_none(),
                "20m hidden in brownout (16m cap)"
            );
        }

        // 4. Alley floodlight triggers on fast movement and filters by 50m viewer range.
        if let Some(light) = g.map.alley_lights.first().copied() {
            g.qa_place_on_foot(1, light.at, 0.0, None);
            if let Some(life) = g.life.as_mut() {
                life.tick(
                    1.0 / 60.0,
                    &g.map,
                    &[],
                    &[],
                    &[],
                    &[],
                    None,
                    &[LifeActorInput {
                        at: light.at,
                        speed: 5.5,
                        in_car: false,
                        carrying_robber: false,
                        dir: (0.0, 1.0),
                    }],
                );
            }
            // Place cop within 50m -> sees flash; place cop >60m away -> filtered out.
            let near_cop = (
                (light.at.0 + 10.0).clamp(-90.0, 90.0),
                light.at.1,
            );
            g.qa_place_on_foot(0, near_cop, 0.0, None);
            assert!(!g.view_for(Some(0)).alley_flashes.is_empty());
            assert!(!g.view_for(None).alley_flashes.is_empty());

            let far_cop = if light.at.0 > 0.0 {
                (-90.0, -90.0)
            } else {
                (90.0, 90.0)
            };
            g.qa_place_on_foot(0, far_cop, 0.0, None);
            assert!(g.view_for(Some(0)).alley_flashes.is_empty());
        }
    }
}
