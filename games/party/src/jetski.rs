//! Jet Ski Wave Race: carve across rolling ocean swells on a 12-buoy closed bay
//! circuit, launch off floating wave ramps for big air and turbo charge, thread
//! glowing boost rings, and blast your jet turbo across the finish line first!

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "jetski";
pub const LIMIT: f32 = 240.0;
pub const DEFAULT_LAPS: u32 = 3;

const GATE_COUNT: usize = 12;
const GATE_HALF_WIDTH: f32 = 5.2;
const GATE_PASS_RADIUS: f32 = 6.6;
const BUOY_RADIUS: f32 = 0.55;
const SKI_RADIUS: f32 = 0.62;
const ISLAND_RADIUS: f32 = 36.0;
const BAY_OUTER_RADIUS: f32 = 250.0;

const BASE_MAX_SPEED: f32 = 16.4;
const BOOST_MAX_SPEED: f32 = 23.4;
const REVERSE_SPEED: f32 = 5.5;
const FORWARD_ACCEL: f32 = 21.0;
const BOOST_ACCEL: f32 = 32.0;
const BRAKE_ACCEL: f32 = 24.0;
const TURN_RATE: f32 = 2.95;
const AIR_TURN_FACTOR: f32 = 0.42;
const LATERAL_GRIP: f32 = 5.4;
const AIR_LATERAL_GRIP: f32 = 1.2;
const WATER_DRAG: f32 = 0.72;

const GRAVITY: f32 = 13.8;
const RAMP_LAUNCH_VY: f32 = 6.2;
const BOOST_DRAIN_RATE: f32 = 0.56;
const PICKUP_BOOST_CHARGE: f32 = 0.42;
const PICKUP_RADIUS: f32 = 2.45;
const PICKUP_RESPAWN_SECS: f32 = 6.5;
const RAMP_BOOST_CHARGE: f32 = 0.40;
const RING_BOOST_CHARGE: f32 = 0.46;
const RAMP_RADIUS: f32 = 2.65;
const RING_RADIUS: f32 = 2.85;
const BUMP_COOLDOWN: f32 = 0.35;

/// Closed-loop ~820m ocean buoy circuit (~46-52s per lap, ~2.5-3 min for 3 laps):
/// long straightaway, wide north bay sweep, east S-curve, south island turn, and harbor return.
const CIRCUIT_POINTS: [(f32, f32); GATE_COUNT] = [
    (-105.0, -58.0), // 0: Start / Finish straight (heading +Z)
    (-105.0, 12.0),  // 1: Main straightaway
    (-88.0, 76.0),   // 2: Straightaway exit
    (-35.0, 120.0),  // 3: North Bay sweep entry
    (32.0, 122.0),   // 4: North Bay sweep exit
    (90.0, 84.0),    // 5: East S-curve entry
    (67.0, 20.0),    // 6: East S-curve inner apex
    (105.0, -38.0),  // 7: East S-curve outer apex
    (82.0, -99.0),   // 8: South Island turn
    (23.0, -128.0),  // 9: South backstretch
    (-44.0, -131.0), // 10: Harbor sweep
    (-93.0, -108.0), // 11: Final chicane into start
];

/// Rolling ocean wave elevation at world position `(x, z)` and elapsed `time`.
pub fn wave_y(x: f32, z: f32, time: f32) -> f32 {
    if !x.is_finite() || !z.is_finite() || !time.is_finite() {
        return 0.0;
    }
    0.24 * (x * 0.14 + time * 1.9).sin()
        + 0.18 * (z * 0.11 - time * 1.45).cos()
        + 0.10 * ((x - z) * 0.085 + time * 2.4).sin()
}

fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[derive(Clone, Copy, Debug)]
pub struct CoursePoint {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BoostPickup {
    pub x: f32,
    pub z: f32,
    pub respawn: f32,
}

#[derive(Clone, Debug)]
pub struct JetSkiPlayer {
    pub seat: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
    pub yaw: f32,
    pub speed: f32,
    pub lap: u32,
    pub gate: u32,
    pub progress: f32,
    pub boost: f32,
    pub boosting: bool,
    pub airborne: bool,
    pub finished: bool,
    pub finish_time: Option<f32>,
    pub place: u32,
    pub score: u32,
    pub body_width: f32,
    height: f32,
    vy: f32,
    stunt_score: u32,
    ring_boost: f32,
    ramp_cd: f32,
    ring_cd: f32,
    bump_cd: f32,
    skill: f32,
    bot_line: f32,
    bot_pace: f32,
}

pub struct JetSkiRace {
    pub players: Vec<JetSkiPlayer>,
    pub gates: Vec<CoursePoint>,
    pub ramps: Vec<CoursePoint>,
    pub rings: Vec<CoursePoint>,
    pub pickups: Vec<BoostPickup>,
    pub time: f32,
    pub limit: f32,
    pub laps: u32,
    first_finish_at: Option<f32>,
    result: Option<Vec<Vec<u8>>>,
}

fn build_gates() -> Vec<CoursePoint> {
    (0..GATE_COUNT)
        .map(|i| {
            let prev = CIRCUIT_POINTS[(i + GATE_COUNT - 1) % GATE_COUNT];
            let curr = CIRCUIT_POINTS[i];
            let next = CIRCUIT_POINTS[(i + 1) % GATE_COUNT];
            let dx = next.0 - prev.0;
            let dz = next.1 - prev.1;
            CoursePoint {
                x: curr.0,
                z: curr.1,
                yaw: dx.atan2(dz),
            }
        })
        .collect()
}

fn midpoint_feature(gates: &[CoursePoint], seg: usize, frac: f32, lateral: f32) -> CoursePoint {
    let a = gates[seg % gates.len()];
    let b = gates[(seg + 1) % gates.len()];
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    let yaw = dx.atan2(dz);
    // Right vector in right-handed Y-up coordinates for forward=(sin(yaw), cos(yaw)):
    let rx = -yaw.cos();
    let rz = yaw.sin();
    CoursePoint {
        x: a.x + dx * frac + rx * lateral,
        z: a.z + dz * frac + rz * lateral,
        yaw,
    }
}

fn build_ramps(gates: &[CoursePoint]) -> Vec<CoursePoint> {
    vec![
        midpoint_feature(gates, 0, 0.50, 0.0),
        midpoint_feature(gates, 2, 0.48, 0.4),
        midpoint_feature(gates, 4, 0.52, -0.4),
        midpoint_feature(gates, 6, 0.50, 0.3),
        midpoint_feature(gates, 8, 0.50, -0.3),
        midpoint_feature(gates, 10, 0.52, 0.4),
    ]
}

fn build_rings(gates: &[CoursePoint]) -> Vec<CoursePoint> {
    vec![
        midpoint_feature(gates, 1, 0.45, 0.6),
        midpoint_feature(gates, 3, 0.50, -0.6),
        midpoint_feature(gates, 5, 0.50, -0.8),
        midpoint_feature(gates, 7, 0.50, 0.7),
        midpoint_feature(gates, 9, 0.48, -0.5),
        midpoint_feature(gates, 11, 0.50, 0.5),
    ]
}

fn build_pickups(gates: &[CoursePoint]) -> Vec<BoostPickup> {
    // 16 floating hydro-boost canisters placed along the 12-gate bay circuit
    // (offset from ramps & rings so carving off-line rewards turbo charge).
    let placements: [(usize, f32, f32); 16] = [
        (0, 0.25, -2.0),
        (0, 0.78, 2.2),
        (1, 0.72, -1.9),
        (2, 0.26, 2.1),
        (3, 0.24, -2.2),
        (3, 0.76, 1.8),
        (4, 0.26, 2.0),
        (5, 0.25, 2.3),
        (6, 0.26, -2.0),
        (6, 0.78, 1.9),
        (7, 0.76, -2.2),
        (8, 0.78, 2.1),
        (9, 0.24, 2.0),
        (9, 0.76, -1.8),
        (10, 0.28, -2.1),
        (11, 0.76, -1.9),
    ];
    placements
        .into_iter()
        .map(|(seg, frac, lat)| {
            let pt = midpoint_feature(gates, seg, frac, lat);
            BoostPickup {
                x: pt.x,
                z: pt.z,
                respawn: 0.0,
            }
        })
        .collect()
}

impl JetSkiRace {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let gates = build_gates();
        let ramps = build_ramps(&gates);
        let rings = build_rings(&gates);
        let pickups = build_pickups(&gates);

        let g0 = gates[0];
        let g1 = gates[1];
        let start_yaw = (g1.x - g0.x).atan2(g1.z - g0.z);
        let fwd_x = start_yaw.sin();
        let fwd_z = start_yaw.cos();
        let right_x = -start_yaw.cos();
        let right_z = start_yaw.sin();

        let count = contestants.len().max(1);
        let mut order: Vec<usize> = (0..count).collect();
        for i in (1..order.len()).rev() {
            let j = rng.random_range(0..=i);
            order.swap(i, j);
        }

        let players = contestants
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let grid_pos = order[i];
                let row = grid_pos / 2;
                let col = grid_pos % 2;
                let lateral = if col == 0 { -1.55 } else { 1.55 };
                let back = 1.6 + row as f32 * 2.15 + if col == 1 { 0.75 } else { 0.0 };
                let x = g0.x - fwd_x * back + right_x * lateral;
                let z = g0.z - fwd_z * back + right_z * lateral;
                let y = wave_y(x, z, 0.0);
                let skill = c.skill.clamp(0.0, 1.0);
                JetSkiPlayer {
                    seat: c.seat,
                    x,
                    y,
                    z,
                    vx: 0.0,
                    vz: 0.0,
                    yaw: start_yaw,
                    speed: 0.0,
                    lap: 0,
                    gate: 0,
                    progress: 0.0,
                    boost: 0.0,
                    boosting: false,
                    airborne: false,
                    finished: false,
                    finish_time: None,
                    place: (grid_pos + 1) as u32,
                    score: 0,
                    body_width: BodyProfile::new(c.body_width).width,
                    height: 0.0,
                    vy: 0.0,
                    stunt_score: 0,
                    ring_boost: 0.0,
                    ramp_cd: 0.0,
                    ring_cd: 0.0,
                    bump_cd: 0.0,
                    skill,
                    bot_line: rng.random_range(-1.35..1.35),
                    bot_pace: rng.random_range(0.90..1.05),
                }
            })
            .collect();

        let mut race = Self {
            players,
            gates,
            ramps,
            rings,
            pickups,
            time: 0.0,
            limit: LIMIT,
            laps: DEFAULT_LAPS,
            first_finish_at: None,
            result: None,
        };
        race.update_progress_and_places();
        race
    }

    fn grace_seconds(&self) -> f32 {
        if self.limit <= 30.0 { 3.5 } else { 6.0 }
    }

    fn target_gate_index(gate_cleared: u32) -> usize {
        ((gate_cleared as usize) + 1) % GATE_COUNT
    }

    fn compute_progress(&self, p: &JetSkiPlayer) -> f32 {
        if p.finished {
            return 1.0;
        }
        let total_gates = (self.laps.max(1) as usize * GATE_COUNT) as f32;
        let prev_idx = (p.gate as usize) % GATE_COUNT;
        let next_idx = Self::target_gate_index(p.gate);
        let prev = self.gates[prev_idx];
        let next = self.gates[next_idx];
        let sx = next.x - prev.x;
        let sz = next.z - prev.z;
        let seg_len_sq = (sx * sx + sz * sz).max(1.0);
        let seg_frac = (((p.x - prev.x) * sx + (p.z - prev.z) * sz) / seg_len_sq).clamp(0.0, 0.98);
        let raw = p.lap as f32 * GATE_COUNT as f32 + p.gate as f32 + seg_frac;
        (raw / total_gates).clamp(0.0, 0.999)
    }

    fn update_progress_and_places(&mut self) {
        for i in 0..self.players.len() {
            let prog = self.compute_progress(&self.players[i]);
            let p = &mut self.players[i];
            p.progress = prog;
            let prog_pts = (prog * 100.0).floor() as u32;
            p.score = prog_pts + p.stunt_score + if p.finished { 25 } else { 0 };
        }
        let mut order: Vec<usize> = (0..self.players.len()).collect();
        order.sort_by(|&a, &b| {
            let pa = &self.players[a];
            let pb = &self.players[b];
            pb.finished
                .cmp(&pa.finished)
                .then_with(|| {
                    pa.finish_time
                        .unwrap_or(f32::INFINITY)
                        .total_cmp(&pb.finish_time.unwrap_or(f32::INFINITY))
                })
                .then_with(|| pb.progress.total_cmp(&pa.progress))
                .then_with(|| pb.score.cmp(&pa.score))
                .then_with(|| pa.seat.cmp(&pb.seat))
        });
        for (rank, idx) in order.into_iter().enumerate() {
            self.players[idx].place = (rank + 1) as u32;
        }
    }

    fn finish(&mut self) {
        self.update_progress_and_places();
        let mut ranked: Vec<(u8, bool, f32, f32, u32)> = self
            .players
            .iter()
            .map(|p| {
                (
                    p.seat,
                    p.finished,
                    p.finish_time.unwrap_or(f32::INFINITY),
                    p.progress,
                    p.score,
                )
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| b.3.total_cmp(&a.3))
                .then_with(|| b.4.cmp(&a.4))
                .then_with(|| a.0.cmp(&b.0))
        });
        let mut places: Vec<Vec<u8>> = Vec::new();
        let mut prior: Option<(bool, i32)> = None;
        for (seat, fin, ft, prog, _) in ranked {
            let bucket = if fin {
                (true, (ft * 50.0).round() as i32)
            } else {
                (false, (prog * 1000.0).round() as i32)
            };
            if prior != Some(bucket) {
                places.push(Vec::new());
            }
            places.last_mut().unwrap().push(seat);
            prior = Some(bucket);
        }
        self.result = Some(places);
    }
}

impl Bout for JetSkiRace {
    fn key(&self) -> &'static str {
        KEY
    }

    fn configure(&mut self, options: &Value) {
        if let Some(seconds) = options["seconds"].as_f64() {
            self.limit = (seconds as f32).max(1.0);
            self.laps = if self.limit <= 95.0 { 1 } else { DEFAULT_LAPS };
        }
        if let Some(laps) = options["laps"].as_u64() {
            self.laps = (laps as u32).clamp(1, 5);
        }
        self.update_progress_and_places();
    }

    fn setup(&self) -> Value {
        json!({
            "game": KEY,
            "seconds": self.limit,
            "laps": self.laps,
            "gates": self.gates.iter().map(|g| json!({"x": g.x, "z": g.z, "yaw": g.yaw})).collect::<Vec<_>>(),
            "ramps": self.ramps.iter().map(|r| json!({"x": r.x, "z": r.z, "yaw": r.yaw})).collect::<Vec<_>>(),
            "rings": self.rings.iter().map(|r| json!({"x": r.x, "z": r.z, "yaw": r.yaw})).collect::<Vec<_>>(),
            "pickups": self.pickups.iter().map(|pk| json!({
                "x": pk.x,
                "z": pk.z,
                "active": pk.respawn <= 0.0,
            })).collect::<Vec<_>>(),
        })
    }

    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.result.is_some() {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;

        let gates = &self.gates;
        let ramps = &self.ramps;
        let rings = &self.rings;
        let pickups = &mut self.pickups;
        let laps = self.laps;
        let now = self.time;

        for pk in pickups.iter_mut() {
            if pk.respawn > 0.0 {
                pk.respawn = (pk.respawn - dt).max(0.0);
            }
        }

        for p in &mut self.players {
            let body = BodyProfile::new(p.body_width);
            p.ramp_cd = (p.ramp_cd - dt).max(0.0);
            p.ring_cd = (p.ring_cd - dt).max(0.0);
            p.bump_cd = (p.bump_cd - dt).max(0.0);
            p.ring_boost = (p.ring_boost - dt).max(0.0);

            if p.finished {
                let damp = (-2.6 * dt).exp();
                p.vx *= damp;
                p.vz *= damp;
                p.x += p.vx * dt;
                p.z += p.vz * dt;
                p.speed = p.vx.hypot(p.vz);
                p.boosting = false;
                if p.height > 0.0 || p.vy > 0.0 {
                    p.vy -= GRAVITY * dt;
                    p.height = (p.height + p.vy * dt).max(0.0);
                    if p.height <= 0.0 {
                        p.vy = 0.0;
                    }
                }
                p.airborne = p.height > 0.05;
                p.y = wave_y(p.x, p.z, now) + p.height;
                continue;
            }

            let input = inputs
                .iter()
                .find(|(s, _)| *s == p.seat)
                .map(|(_, inp)| *inp)
                .unwrap_or_default();
            let stick = input.stick.clamped();

            // W (-stick.z > 0) = forward throttle, S (+stick.z > 0) = brake/reverse.
            // Auto-cruise assist when holding steer alone keeps water carving smooth.
            let raw_throttle = (-stick.z).clamp(-1.0, 1.0);
            let throttle = if raw_throttle.abs() < 0.08 && stick.x.abs() > 0.15 {
                0.62
            } else {
                raw_throttle
            };

            let want_boost = input.fire || input.crouch || input.jump;
            let was_boosting = p.boosting;
            let can_boost = want_boost && (p.boost >= 0.14 || (was_boosting && p.boost > 0.01));
            if can_boost {
                p.boosting = true;
                p.boost = (p.boost - BOOST_DRAIN_RATE * dt).max(0.0);
                if !was_boosting {
                    events.push(json!({
                        "kind": "jetski_boost",
                        "seat": p.seat,
                        "source": "turbo",
                        "x": p.x,
                        "z": p.z,
                    }));
                }
            } else {
                p.boosting = false;
            }
            let active_boost = p.boosting || p.ring_boost > 0.0;

            // Turning: A (stick.x < 0) turns left (+yaw), D (stick.x > 0) turns right (-yaw).
            let speed_now = p.vx.hypot(p.vz);
            let steer_scale = 0.58 + (speed_now / BASE_MAX_SPEED).clamp(0.0, 1.0) * 0.42;
            let turn_mult = if p.airborne { AIR_TURN_FACTOR } else { 1.0 };
            let agility = 0.92 + (1.4 - body.width) * 0.18;
            p.yaw = wrap_angle(p.yaw - stick.x * TURN_RATE * steer_scale * turn_mult * agility * dt);

            let fx = p.yaw.sin();
            let fz = p.yaw.cos();
            let rx = -p.yaw.cos();
            let rz = p.yaw.sin();

            // Decompose velocity into forward & lateral carving components.
            let mut v_fwd = p.vx * fx + p.vz * fz;
            let mut v_lat = p.vx * rx + p.vz * rz;

            let max_fwd = if active_boost {
                BOOST_MAX_SPEED
            } else {
                BASE_MAX_SPEED
            } * body.speed;

            if active_boost {
                v_fwd += BOOST_ACCEL * body.acceleration * dt;
            } else if throttle > 0.0 {
                v_fwd += throttle * FORWARD_ACCEL * body.acceleration * dt;
            } else if throttle < 0.0 {
                v_fwd += throttle * BRAKE_ACCEL * body.acceleration * dt;
            }

            // Smooth ocean drag & carving lateral grip.
            let fwd_drag = (-WATER_DRAG * dt).exp();
            v_fwd *= fwd_drag;
            if v_fwd > max_fwd {
                v_fwd = max_fwd + (v_fwd - max_fwd) * (-4.5 * dt).exp();
            } else if v_fwd < -REVERSE_SPEED {
                v_fwd = -REVERSE_SPEED;
            }

            let grip = if p.airborne {
                AIR_LATERAL_GRIP
            } else {
                LATERAL_GRIP
            };
            v_lat *= (-grip * dt).exp();

            p.vx = fx * v_fwd + rx * v_lat;
            p.vz = fz * v_fwd + rz * v_lat;
            p.x += p.vx * dt;
            p.z += p.vz * dt;
            p.speed = p.vx.hypot(p.vz);

            // Vertical jump arc over rolling ocean waves.
            if p.height > 0.0 || p.vy > 0.0 {
                p.vy -= GRAVITY * dt;
                p.height += p.vy * dt;
                if p.height <= 0.0 {
                    p.height = 0.0;
                    p.vy = 0.0;
                }
            }
            p.airborne = p.height > 0.08;
            p.y = wave_y(p.x, p.z, now) + p.height;

            // Keep inside outer bay and outside central island (smooth deflection, never stuck).
            let dist_center = p.x.hypot(p.z);
            if dist_center > BAY_OUTER_RADIUS && dist_center > 0.001 {
                let nx = p.x / dist_center;
                let nz = p.z / dist_center;
                p.x = nx * BAY_OUTER_RADIUS;
                p.z = nz * BAY_OUTER_RADIUS;
                let out = p.vx * nx + p.vz * nz;
                if out > 0.0 {
                    p.vx -= nx * out * 1.35;
                    p.vz -= nz * out * 1.35;
                }
            } else if dist_center < ISLAND_RADIUS {
                let (nx, nz) = if dist_center > 0.001 {
                    (p.x / dist_center, p.z / dist_center)
                } else {
                    (-1.0, 0.0)
                };
                p.x = nx * ISLAND_RADIUS;
                p.z = nz * ISLAND_RADIUS;
                let inward = p.vx * nx + p.vz * nz;
                if inward < 0.0 {
                    p.vx -= nx * inward * 1.4;
                    p.vz -= nz * inward * 1.4;
                }
            }

            // Gentle buoy post collision bounce (left & right buoys flanking each gate).
            for g in gates {
                let grx = -g.yaw.cos();
                let grz = g.yaw.sin();
                for side in [-1.0f32, 1.0f32] {
                    let bx = g.x + grx * GATE_HALF_WIDTH * side;
                    let bz = g.z + grz * GATE_HALF_WIDTH * side;
                    let dx = p.x - bx;
                    let dz = p.z - bz;
                    let d = dx.hypot(dz);
                    let min_d = BUOY_RADIUS + SKI_RADIUS * body.radius;
                    if d < min_d && d > 0.0001 {
                        let nx = dx / d;
                        let nz = dz / d;
                        p.x = bx + nx * (min_d + 0.02);
                        p.z = bz + nz * (min_d + 0.02);
                        let rel = p.vx * nx + p.vz * nz;
                        if rel < 0.0 {
                            p.vx -= nx * rel * 1.45;
                            p.vz -= nz * rel * 1.45;
                        }
                    }
                }
            }

            // Floating Jump Ramps!
            if !p.airborne && p.ramp_cd <= 0.0 {
                if let Some(r) = ramps
                    .iter()
                    .find(|r| (p.x - r.x).hypot(p.z - r.z) < RAMP_RADIUS * body.reach)
                {
                    p.vy = RAMP_LAUNCH_VY;
                    p.height = 0.14;
                    p.airborne = true;
                    p.boost = (p.boost + RAMP_BOOST_CHARGE).min(1.0);
                    p.ring_boost = p.ring_boost.max(0.55);
                    p.ramp_cd = 1.2;
                    p.stunt_score += 5;
                    events.push(json!({
                        "kind": "jetski_ramp",
                        "seat": p.seat,
                        "x": r.x,
                        "z": r.z,
                    }));
                }
            }

            // Glowing Floating Boost Rings!
            if p.ring_cd <= 0.0 {
                if let Some(ring) = rings
                    .iter()
                    .find(|r| (p.x - r.x).hypot(p.z - r.z) < RING_RADIUS * body.reach)
                {
                    p.boost = (p.boost + RING_BOOST_CHARGE).min(1.0);
                    p.ring_boost = p.ring_boost.max(1.35);
                    p.ring_cd = 1.3;
                    p.stunt_score += 4;
                    events.push(json!({
                        "kind": "jetski_boost",
                        "seat": p.seat,
                        "source": "ring",
                        "x": ring.x,
                        "z": ring.z,
                    }));
                }
            }

            // Collectible Floating Hydro Boost Canisters!
            for pk in pickups.iter_mut() {
                if pk.respawn > 0.0 {
                    continue;
                }
                if (p.x - pk.x).hypot(p.z - pk.z) <= PICKUP_RADIUS * body.reach {
                    pk.respawn = PICKUP_RESPAWN_SECS;
                    p.boost = (p.boost + PICKUP_BOOST_CHARGE).min(1.0);
                    p.stunt_score += 3;
                    events.push(json!({
                        "kind": "jetski_boost",
                        "seat": p.seat,
                        "source": "pickup",
                        "x": pk.x,
                        "z": pk.z,
                    }));
                }
            }

            // Sequential Gate Checkpoints & Lap Completion!
            let target_idx = Self::target_gate_index(p.gate);
            let target = gates[target_idx];
            let dist_gate = (p.x - target.x).hypot(p.z - target.z);
            if dist_gate <= GATE_PASS_RADIUS {
                if target_idx == 0 {
                    // Completed a full circuit!
                    p.lap += 1;
                    p.gate = 0;
                    events.push(json!({
                        "kind": "jetski_lap",
                        "seat": p.seat,
                        "lap": p.lap,
                        "laps": laps,
                    }));
                    if p.lap >= laps {
                        p.finished = true;
                        p.finish_time = Some(now);
                        if self.first_finish_at.is_none() {
                            self.first_finish_at = Some(now);
                        }
                        events.push(json!({
                            "kind": "jetski_finish",
                            "seat": p.seat,
                            "time": now,
                        }));
                    }
                } else {
                    p.gate = target_idx as u32;
                    events.push(json!({
                        "kind": "jetski_gate",
                        "seat": p.seat,
                        "gate": p.gate,
                        "lap": p.lap,
                    }));
                }
            }
            p.speed = p.vx.hypot(p.vz);
        }

        // Jetski-to-jetski bump!
        for a in 0..self.players.len() {
            for b in a + 1..self.players.len() {
                let (left, right) = self.players.split_at_mut(b);
                let p = &mut left[a];
                let q = &mut right[0];
                if p.finished && q.finished {
                    continue;
                }
                if (p.height - q.height).abs() > 1.3 {
                    continue;
                }
                let ba = BodyProfile::new(p.body_width);
                let bb = BodyProfile::new(q.body_width);
                let dx = q.x - p.x;
                let dz = q.z - p.z;
                let d = dx.hypot(dz);
                let min_d = SKI_RADIUS * (ba.radius + bb.radius);
                if d < min_d && d > 0.0001 {
                    let nx = dx / d;
                    let nz = dz / d;
                    let overlap = min_d - d;
                    let total_m = ba.mass + bb.mass;
                    p.x -= nx * overlap * bb.mass / total_m;
                    p.z -= nz * overlap * bb.mass / total_m;
                    q.x += nx * overlap * ba.mass / total_m;
                    q.z += nz * overlap * ba.mass / total_m;

                    let rel = (p.vx - q.vx) * nx + (p.vz - q.vz) * nz;
                    if rel > 0.0 {
                        let impulse = 1.45 * rel / (1.0 / ba.mass + 1.0 / bb.mass);
                        p.vx -= nx * impulse / ba.mass;
                        p.vz -= nz * impulse / ba.mass;
                        q.vx += nx * impulse / bb.mass;
                        q.vz += nz * impulse / bb.mass;
                        if rel > 2.2 && p.bump_cd <= 0.0 && q.bump_cd <= 0.0 {
                            p.bump_cd = BUMP_COOLDOWN;
                            q.bump_cd = BUMP_COOLDOWN;
                            events.push(json!({
                                "kind": "jetski_bump",
                                "seat": p.seat,
                                "other": q.seat,
                            }));
                        }
                    }
                }
            }
        }

        self.update_progress_and_places();

        let everyone_done = self.players.iter().all(|p| p.finished);
        let grace_done = self
            .first_finish_at
            .is_some_and(|t| self.time - t >= self.grace_seconds());
        if everyone_done || grace_done || self.time >= self.limit {
            self.finish();
        }
    }

    fn bot_input(&mut self, seat: u8, _dt: f32) -> Input {
        if self.result.is_some() {
            return Input::default();
        }
        let Some(p) = self.players.iter().find(|p| p.seat == seat) else {
            return Input::default();
        };
        if p.finished {
            return Input::default();
        }

        let target_idx = Self::target_gate_index(p.gate);
        let next_idx = (target_idx + 1) % GATE_COUNT;
        let g = self.gates[target_idx];
        let gn = self.gates[next_idx];

        let dist_g = (g.x - p.x).hypot(g.z - p.z);
        // Blend smoothly toward next gate as we approach the current one, plus subtle racing line.
        let blend = (1.0 - (dist_g / 9.5).clamp(0.0, 1.0)) * 0.42;
        let grx = -g.yaw.cos();
        let grz = g.yaw.sin();
        let line_off = p.bot_line * (1.0 - p.skill * 0.35);

        let mut tx = g.x * (1.0 - blend) + gn.x * blend + grx * line_off;
        let mut tz = g.z * (1.0 - blend) + gn.z * blend + grz * line_off;

        // Opportunistically steer toward a nearby boost ring, ramp, or active boost canister if roughly ahead!
        let fx = p.yaw.sin();
        let fz = p.yaw.cos();
        let mut steered_to_feature = false;
        if p.boost < 0.85 {
            for pk in &self.pickups {
                if pk.respawn > 0.0 {
                    continue;
                }
                let dx = pk.x - p.x;
                let dz = pk.z - p.z;
                let d = dx.hypot(dz);
                if d > 1.2 && d < 14.0 && d < dist_g + 3.0 {
                    let fwd_dot = (dx * fx + dz * fz) / d;
                    if fwd_dot > 0.72 {
                        tx = pk.x;
                        tz = pk.z;
                        steered_to_feature = true;
                        break;
                    }
                }
            }
        }
        if !steered_to_feature {
            for feat in self.rings.iter().chain(self.ramps.iter()) {
                let dx = feat.x - p.x;
                let dz = feat.z - p.z;
                let d = dx.hypot(dz);
                if d > 1.5 && d < 12.0 && d < dist_g + 2.5 {
                    let fwd_dot = (dx * fx + dz * fz) / d;
                    if fwd_dot > 0.72 {
                        tx = feat.x;
                        tz = feat.z;
                        break;
                    }
                }
            }
        }

        let desired_yaw = (tx - p.x).atan2(tz - p.z);
        let err = wrap_angle(desired_yaw - p.yaw);
        // Remember: yaw -= stick.x * TURN_RATE * dt, so positive err (+yaw = left) needs negative stick.x!
        let steer = (-err / 0.62).clamp(-1.0, 1.0);

        let throttle = if err.abs() > 1.35 {
            0.45
        } else {
            (0.84 + p.skill * 0.16) * p.bot_pace
        }
        .clamp(0.35, 1.0);

        let use_boost = (p.boost >= 0.55 || (p.boosting && p.boost > 0.12)) && err.abs() < 0.38;

        Input {
            stick: Stick {
                x: steer,
                z: -throttle,
            },
            fire: use_boost,
            ..Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        json!({
            "game": KEY,
            "time": self.time.min(self.limit),
            "limit": self.limit,
            "laps": self.laps,
            "gates": self.gates.iter().map(|g| json!({"x": g.x, "z": g.z, "yaw": g.yaw})).collect::<Vec<_>>(),
            "ramps": self.ramps.iter().map(|r| json!({"x": r.x, "z": r.z, "yaw": r.yaw})).collect::<Vec<_>>(),
            "rings": self.rings.iter().map(|r| json!({"x": r.x, "z": r.z, "yaw": r.yaw})).collect::<Vec<_>>(),
            "pickups": self.pickups.iter().map(|pk| json!({
                "x": pk.x,
                "z": pk.z,
                "active": pk.respawn <= 0.0,
            })).collect::<Vec<_>>(),
            "players": self.players.iter().map(|p| json!({
                "seat": p.seat,
                "x": p.x,
                "y": p.y,
                "z": p.z,
                "vx": p.vx,
                "vz": p.vz,
                "yaw": p.yaw,
                "speed": p.speed,
                "lap": p.lap,
                "gate": p.gate,
                "progress": p.progress,
                "boost": p.boost,
                "boosting": p.boosting || p.ring_boost > 0.0,
                "airborne": p.airborne,
                "finished": p.finished,
                "finish_time": p.finish_time,
                "place": p.place,
                "score": p.score,
            })).collect::<Vec<_>>(),
        })
    }

    fn placements(&self) -> Option<Vec<Vec<u8>>> {
        self.result.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bout::TICK_DT;

    fn run_bots(game: &mut JetSkiRace, max_secs: f32) -> Vec<Value> {
        let ticks = (max_secs * 60.0) as usize + 5;
        let seats: Vec<u8> = game.players.iter().map(|p| p.seat).collect();
        let mut events = Vec::new();
        for _ in 0..ticks {
            if game.placements().is_some() {
                break;
            }
            let inputs: Vec<(u8, Input)> = seats
                .iter()
                .map(|&s| (s, game.bot_input(s, TICK_DT)))
                .collect();
            game.step(&inputs, TICK_DT, &mut events);
            for p in &game.players {
                assert!(
                    p.x.is_finite()
                        && p.y.is_finite()
                        && p.z.is_finite()
                        && p.vx.is_finite()
                        && p.vz.is_finite()
                        && p.yaw.is_finite()
                        && p.speed.is_finite()
                        && p.progress.is_finite()
                        && p.boost.is_finite(),
                    "non-finite jetski player state: {p:?}"
                );
            }
        }
        events
    }

    #[test]
    fn jetski_configure_scales_laps_for_short_duel() {
        let players = [Contestant::bot(0, 0.7), Contestant::bot(1, 0.7)];
        let mut game = JetSkiRace::new(&players, 7);
        assert_eq!(game.laps, 3);
        game.configure(&json!({"seconds": 20.0}));
        assert_eq!(game.limit, 20.0);
        assert_eq!(game.laps, 1);
        let snap = game.snapshot();
        assert_eq!(snap["game"], json!("jetski"));
        assert_eq!(snap["laps"], json!(1));
        assert_eq!(snap["gates"].as_array().unwrap().len(), 12);
        assert_eq!(snap["ramps"].as_array().unwrap().len(), 6);
        assert_eq!(snap["rings"].as_array().unwrap().len(), 6);
        assert_eq!(snap["pickups"].as_array().unwrap().len(), 16);
    }

    #[test]
    fn jetski_boost_requires_collecting_pickups_with_no_passive_regen() {
        let players = [Contestant::person(0), Contestant::person(1)];
        let mut game = JetSkiRace::new(&players, 11);
        assert_eq!(game.players[0].boost, 0.0, "racers start with empty boost tank");
        let mut events = Vec::new();
        // Idle / coasting away from pickups does not passively regenerate boost.
        for _ in 0..120 {
            game.step(&[], TICK_DT, &mut events);
        }
        assert_eq!(game.players[0].boost, 0.0, "no passive boost regeneration in Jet Ski");
        // Pressing boost while empty does nothing.
        game.step(
            &[(0, Input { fire: true, ..Default::default() })],
            TICK_DT,
            &mut events,
        );
        assert!(!game.players[0].boosting, "cannot turbo boost on an empty tank");

        // Collecting an active water boost canister fills boost and triggers pickup respawn!
        let (px, pz) = (game.pickups[0].x, game.pickups[0].z);
        game.players[0].x = px;
        game.players[0].z = pz;
        game.step(&[], TICK_DT, &mut events);
        assert!(
            game.players[0].boost >= PICKUP_BOOST_CHARGE - 0.01,
            "collecting a hydro boost canister fills turbo gauge"
        );
        assert!(game.pickups[0].respawn > 0.0, "collected canister enters respawn cooldown");
        assert!(
            events.iter().any(|e| e["kind"] == "jetski_boost" && e["source"] == "pickup"),
            "pickup emits jetski_boost pickup event"
        );
    }

    #[test]
    fn jetski_ramp_launch_and_turbo_boost_events() {
        let players = [Contestant::person(0), Contestant::person(1)];
        let mut game = JetSkiRace::new(&players, 3);
        let r = game.ramps[0];
        game.players[0].x = r.x;
        game.players[0].z = r.z;
        game.players[0].boost = 0.3;
        let mut events = Vec::new();
        game.step(
            &[(
                0,
                Input {
                    stick: Stick { x: 0.0, z: -1.0 },
                    fire: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        assert!(game.players[0].airborne);
        assert!(events.iter().any(|e| e["kind"] == "jetski_ramp"));
        assert!(events.iter().any(|e| e["kind"] == "jetski_boost"));
    }

    #[test]
    fn jetski_2p_4p_8p_10p_bots_finish_decisively_without_nans() {
        for (count, seconds) in [(2u8, 75.0f32), (4, 85.0), (8, 210.0), (10, 225.0)] {
            let players: Vec<Contestant> = (0..count)
                .map(|s| Contestant::bot(s, 0.55 + (s % 4) as f32 * 0.12))
                .collect();
            let mut game = JetSkiRace::new(&players, 100 + count as u64);
            game.configure(&json!({"seconds": seconds}));
            let events = run_bots(&mut game, seconds + 1.0);
            let places = game.placements().expect("jetski race must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(
                game.players.iter().any(|p| p.finished),
                "expected at least one finisher in {count}p ({seconds}s) jetski race"
            );
            assert!(
                events.iter().any(|e| e["kind"] == "jetski_finish"),
                "expected finish event in {count}p jetski race"
            );
            assert!(places[0].len() == 1 || places.len() >= 2, "expected decisive winner in {count}p");
        }
    }

    #[test]
    fn jetski_malformed_input_never_produces_nan() {
        let mut game = JetSkiRace::new(&[Contestant::person(0), Contestant::person(1)], 9);
        for _ in 0..180 {
            game.step(
                &[(
                    0,
                    Input {
                        stick: Stick {
                            x: f32::NAN,
                            z: f32::INFINITY,
                        },
                        fire: true,
                        ..Default::default()
                    },
                )],
                TICK_DT,
                &mut Vec::new(),
            );
            let p = &game.players[0];
            assert!(p.x.is_finite() && p.y.is_finite() && p.z.is_finite() && p.yaw.is_finite());
        }
    }
}
