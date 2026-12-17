//! Dynamic Kart Grand Prix: race on a procedural-by-seed 16-node asphalt circuit
//! with chevron turbo pads, live oscillating sweeper pylons, pulsing shortcut
//! booster bridges, drift-charge mini-turbos, and nitro bursts!

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "kart";
pub const LIMIT: f32 = 240.0;
pub const DEFAULT_LAPS: u32 = 3;
pub const TRACK_HALF_WIDTH: f32 = 5.8;

const NODE_COUNT: usize = 16;
const KART_RADIUS: f32 = 0.60;
const GATE_PASS_RADIUS: f32 = 7.2;

const BASE_MAX_SPEED: f32 = 17.6;
const BOOST_MAX_SPEED: f32 = 24.4;
const REVERSE_SPEED: f32 = 5.2;
const GAS_ACCEL: f32 = 23.0;
const BOOST_ACCEL: f32 = 34.0;
const BRAKE_ACCEL: f32 = 26.0;
const COAST_DRAG: f32 = 1.15;
const TURN_RATE: f32 = 2.65;
const DRIFT_TURN_MULT: f32 = 1.44;
const DRIFT_CHARGE_RATE: f32 = 0.80;
const DRIFT_MIN_RELEASE: f32 = 0.45;
const LATERAL_GRIP: f32 = 8.4;
const DRIFT_LATERAL_GRIP: f32 = 3.2;

const NITRO_DURATION: f32 = 1.45;
const NITRO_COOLDOWN: f32 = 0.50;
const NITRO_MAX: u8 = 3;
const NITRO_PICKUP_RADIUS: f32 = 1.95;
const NITRO_RESPAWN_SECS: f32 = 7.5;
const PAD_BOOST_DURATION: f32 = 1.35;
const BRIDGE_BOOST_DURATION: f32 = 1.65;
const SWEEPER_STUN_SECS: f32 = 0.60;
const SWEEPER_RADIUS: f32 = 1.12;
const BRIDGE_RADIUS: f32 = 2.15;
const PAD_RADIUS: f32 = 2.35;

fn wrap_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

#[derive(Clone, Copy, Debug)]
pub struct TrackNode {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub w: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BoostPad {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct NitroPickup {
    pub x: f32,
    pub z: f32,
    pub respawn: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HazardKind {
    Sweeper,
    Bridge,
}

impl HazardKind {
    fn as_str(self) -> &'static str {
        match self {
            HazardKind::Sweeper => "sweeper",
            HazardKind::Bridge => "bridge",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TrackHazard {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub kind: HazardKind,
    pub active: bool,
    anchor_x: f32,
    anchor_z: f32,
    right_x: f32,
    right_z: f32,
    phase: f32,
    freq: f32,
    amplitude: f32,
}

#[derive(Clone, Debug)]
pub struct KartPlayer {
    pub seat: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
    pub yaw: f32,
    pub speed: f32,
    pub drift: f32,
    pub boosting: bool,
    pub stun: f32,
    pub lap: u32,
    pub gate: u32,
    pub progress: f32,
    pub finished: bool,
    pub finish_time: Option<f32>,
    pub place: u32,
    pub score: u32,
    pub nitro: u8,
    pub body_width: f32,
    boost_timer: f32,
    nitro_cd: f32,
    pad_cd: f32,
    bridge_cd: f32,
    hit_cd: f32,
    drifting: bool,
    drift_emitted: bool,
    drift_dir: f32,
    bonus_score: u32,
    skill: f32,
    bot_line: f32,
    bot_pace: f32,
}

pub struct KartGrandPrix {
    pub players: Vec<KartPlayer>,
    pub track: Vec<TrackNode>,
    pub pads: Vec<BoostPad>,
    pub pickups: Vec<NitroPickup>,
    pub hazards: Vec<TrackHazard>,
    pub time: f32,
    pub limit: f32,
    pub laps: u32,
    first_finish_at: Option<f32>,
    result: Option<Vec<Vec<u8>>>,
}

/// Generates a guaranteed simple, smooth 16-node closed asphalt loop with sweeping
/// turns, hairpins, and straights determined cleanly by `seed`.
fn build_procedural_track(rng: &mut StdRng) -> Vec<TrackNode> {
    let base_rx = rng.random_range(134.0..150.0);
    let base_rz = rng.random_range(110.0..124.0);
    let amp2 = rng.random_range(0.14..0.22);
    let amp3 = rng.random_range(0.09..0.16);
    let amp4 = rng.random_range(0.05..0.10);
    let phase2 = rng.random_range(0.0..std::f32::consts::TAU);
    let phase3 = rng.random_range(0.0..std::f32::consts::TAU);
    let phase4 = rng.random_range(0.0..std::f32::consts::TAU);

    let mut pts: Vec<(f32, f32)> = (0..NODE_COUNT)
        .map(|i| {
            let theta = i as f32 * std::f32::consts::TAU / NODE_COUNT as f32;
            let r_mod = (1.0
                + amp2 * (2.0 * theta + phase2).sin()
                + amp3 * (3.0 * theta + phase3).sin()
                + amp4 * (4.0 * theta + phase4).sin())
            .clamp(0.58, 1.42);
            (theta.cos() * base_rx * r_mod, theta.sin() * base_rz * r_mod)
        })
        .collect();

    // One gentle smoothing pass keeps hairpins sharp yet cleanly drivable.
    let raw = pts.clone();
    for i in 0..NODE_COUNT {
        let prev = raw[(i + NODE_COUNT - 1) % NODE_COUNT];
        let curr = raw[i];
        let next = raw[(i + 1) % NODE_COUNT];
        pts[i] = (
            curr.0 * 0.72 + (prev.0 + next.0) * 0.14,
            curr.1 * 0.72 + (prev.1 + next.1) * 0.14,
        );
    }

    (0..NODE_COUNT)
        .map(|i| {
            let prev = pts[(i + NODE_COUNT - 1) % NODE_COUNT];
            let curr = pts[i];
            let next = pts[(i + 1) % NODE_COUNT];
            let yaw = (next.0 - prev.0).atan2(next.1 - prev.1);
            TrackNode {
                x: curr.0,
                z: curr.1,
                yaw,
                w: TRACK_HALF_WIDTH,
            }
        })
        .collect()
}

fn segment_frame(track: &[TrackNode], seg: usize, frac: f32) -> (f32, f32, f32, f32, f32) {
    let a = track[seg % track.len()];
    let b = track[(seg + 1) % track.len()];
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    let yaw = dx.atan2(dz);
    let rx = -yaw.cos();
    let rz = yaw.sin();
    (a.x + dx * frac, a.z + dz * frac, yaw, rx, rz)
}

fn build_pickups(track: &[TrackNode], rng: &mut StdRng) -> Vec<NitroPickup> {
    let segs = [0usize, 2, 4, 6, 8, 10, 12, 14];
    segs.iter()
        .enumerate()
        .map(|(i, &seg)| {
            let frac = if seg == 0 { 0.62 } else { rng.random_range(0.32..0.68) };
            let (cx, cz, _, rx, rz) = segment_frame(track, seg, frac);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let off = side * rng.random_range(1.4..3.1);
            NitroPickup {
                x: cx + rx * off,
                z: cz + rz * off,
                respawn: 0.0,
            }
        })
        .collect()
}

fn build_pads(track: &[TrackNode], rng: &mut StdRng) -> Vec<BoostPad> {
    let segs = [1usize, 3, 5, 7, 9, 11, 13, 15];
    segs.iter()
        .enumerate()
        .map(|(i, &seg)| {
            let (cx, cz, yaw, rx, rz) = segment_frame(track, seg, 0.5);
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let off = sign * rng.random_range(1.0..1.8);
            BoostPad {
                x: cx + rx * off,
                z: cz + rz * off,
                yaw,
            }
        })
        .collect()
}

fn build_hazards(track: &[TrackNode], rng: &mut StdRng) -> Vec<TrackHazard> {
    let mut hazards = Vec::with_capacity(5);
    // 3 oscillating sweeping bumper pylons across straights/chicanes.
    for (i, &seg) in [3usize, 9, 13].iter().enumerate() {
        let (cx, cz, _yaw, rx, rz) = segment_frame(track, seg, 0.5);
        let phase = i as f32 * 2.1 + rng.random_range(0.0..0.9);
        let freq = 1.45 + i as f32 * 0.22;
        let amp = TRACK_HALF_WIDTH - 1.45;
        let off = phase.sin() * amp;
        hazards.push(TrackHazard {
            x: cx + rx * off,
            z: cz + rz * off,
            radius: SWEEPER_RADIUS,
            kind: HazardKind::Sweeper,
            active: true,
            anchor_x: cx,
            anchor_z: cz,
            right_x: rx,
            right_z: rz,
            phase,
            freq,
            amplitude: amp,
        });
    }
    // 2 cycling turbo-shortcut booster strips pulsing on alternating waves.
    for (i, &seg) in [6usize, 12].iter().enumerate() {
        let (cx, cz, _yaw, rx, rz) = segment_frame(track, seg, 0.5);
        let side = if i == 0 { -2.2 } else { 2.2 };
        let phase = i as f32 * std::f32::consts::PI;
        let bx = cx + rx * side;
        let bz = cz + rz * side;
        hazards.push(TrackHazard {
            x: bx,
            z: bz,
            radius: BRIDGE_RADIUS,
            kind: HazardKind::Bridge,
            active: phase.sin() >= -0.15,
            anchor_x: bx,
            anchor_z: bz,
            right_x: rx,
            right_z: rz,
            phase,
            freq: 0.72,
            amplitude: 0.0,
        });
    }
    hazards
}

/// Returns closest point on the closed track centerline, its outward normal (from centerline
/// to `(x, z)`), distance from centerline, and tangent `(tx, tz)`.
fn closest_on_track(track: &[TrackNode], x: f32, z: f32) -> (f32, f32, f32, f32, f32, f32) {
    let n = track.len();
    let mut best_d2 = f32::INFINITY;
    let mut best_cx = track[0].x;
    let mut best_cz = track[0].z;
    let mut best_tx = 0.0;
    let mut best_tz = 1.0;

    for i in 0..n {
        let a = track[i];
        let b = track[(i + 1) % n];
        let sx = b.x - a.x;
        let sz = b.z - a.z;
        let len2 = (sx * sx + sz * sz).max(0.0001);
        let t = (((x - a.x) * sx + (z - a.z) * sz) / len2).clamp(0.0, 1.0);
        let cx = a.x + sx * t;
        let cz = a.z + sz * t;
        let dx = x - cx;
        let dz = z - cz;
        let d2 = dx * dx + dz * dz;
        if d2 < best_d2 {
            best_d2 = d2;
            best_cx = cx;
            best_cz = cz;
            let len = len2.sqrt();
            best_tx = sx / len;
            best_tz = sz / len;
        }
    }
    let dist = best_d2.sqrt();
    (best_cx, best_cz, dist, best_tx, best_tz, best_d2)
}

impl KartGrandPrix {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let track = build_procedural_track(&mut rng);
        let pads = build_pads(&track, &mut rng);
        let pickups = build_pickups(&track, &mut rng);
        let hazards = build_hazards(&track, &mut rng);

        let n0 = track[0];
        let n1 = track[1];
        let start_yaw = (n1.x - n0.x).atan2(n1.z - n0.z);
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
                let lateral = if col == 0 { -1.65 } else { 1.65 };
                let back = 1.4 + row as f32 * 2.0 + if col == 1 { 0.7 } else { 0.0 };
                let x = n0.x - fwd_x * back + right_x * lateral;
                let z = n0.z - fwd_z * back + right_z * lateral;
                let skill = c.skill.clamp(0.0, 1.0);
                KartPlayer {
                    seat: c.seat,
                    x,
                    y: 0.0,
                    z,
                    vx: 0.0,
                    vz: 0.0,
                    yaw: start_yaw,
                    speed: 0.0,
                    drift: 0.0,
                    boosting: false,
                    stun: 0.0,
                    lap: 0,
                    gate: 0,
                    progress: 0.0,
                    finished: false,
                    finish_time: None,
                    place: (grid_pos + 1) as u32,
                    score: 0,
                    nitro: 0,
                    body_width: BodyProfile::new(c.body_width).width,
                    boost_timer: 0.0,
                    nitro_cd: 0.0,
                    pad_cd: 0.0,
                    bridge_cd: 0.0,
                    hit_cd: 0.0,
                    drifting: false,
                    drift_emitted: false,
                    drift_dir: 0.0,
                    bonus_score: 0,
                    skill,
                    bot_line: rng.random_range(-1.6..1.6),
                    bot_pace: rng.random_range(0.90..1.05),
                }
            })
            .collect();

        let mut gp = Self {
            players,
            track,
            pads,
            pickups,
            hazards,
            time: 0.0,
            limit: LIMIT,
            laps: DEFAULT_LAPS,
            first_finish_at: None,
            result: None,
        };
        gp.update_progress_and_places();
        gp
    }

    fn grace_seconds(&self) -> f32 {
        if self.limit <= 30.0 { 3.5 } else { 6.0 }
    }

    fn target_gate_index(gate: u32) -> usize {
        ((gate as usize) + 1) % NODE_COUNT
    }

    fn update_hazards(&mut self) {
        let t = self.time;
        for h in &mut self.hazards {
            match h.kind {
                HazardKind::Sweeper => {
                    let off = (t * h.freq + h.phase).sin() * h.amplitude;
                    h.x = h.anchor_x + h.right_x * off;
                    h.z = h.anchor_z + h.right_z * off;
                    h.active = true;
                }
                HazardKind::Bridge => {
                    h.active = (t * h.freq + h.phase).sin() >= -0.15;
                }
            }
        }
    }

    fn compute_progress(&self, p: &KartPlayer) -> f32 {
        if p.finished {
            return 1.0;
        }
        let total_gates = (self.laps.max(1) as usize * NODE_COUNT) as f32;
        let prev_idx = (p.gate as usize) % NODE_COUNT;
        let next_idx = Self::target_gate_index(p.gate);
        let prev = self.track[prev_idx];
        let next = self.track[next_idx];
        let sx = next.x - prev.x;
        let sz = next.z - prev.z;
        let seg_len_sq = (sx * sx + sz * sz).max(1.0);
        let seg_frac = (((p.x - prev.x) * sx + (p.z - prev.z) * sz) / seg_len_sq).clamp(0.0, 0.98);
        let raw = p.lap as f32 * NODE_COUNT as f32 + p.gate as f32 + seg_frac;
        (raw / total_gates).clamp(0.0, 0.999)
    }

    fn update_progress_and_places(&mut self) {
        for i in 0..self.players.len() {
            let prog = self.compute_progress(&self.players[i]);
            let p = &mut self.players[i];
            p.progress = prog;
            let prog_pts = (prog * 100.0).floor() as u32;
            p.score = prog_pts + p.bonus_score + if p.finished { 25 } else { 0 };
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

impl Bout for KartGrandPrix {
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
            "track": self.track.iter().map(|n| json!({"x": n.x, "z": n.z, "yaw": n.yaw, "w": n.w})).collect::<Vec<_>>(),
            "pads": self.pads.iter().map(|p| json!({"x": p.x, "z": p.z, "yaw": p.yaw})).collect::<Vec<_>>(),
        })
    }

    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.result.is_some() {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        self.update_hazards();

        let track = &self.track;
        let pads = &self.pads;
        let pickups = &mut self.pickups;
        let hazards = &self.hazards;
        let laps = self.laps;
        let now = self.time;

        for pickup in pickups.iter_mut() {
            if pickup.respawn > 0.0 {
                pickup.respawn = (pickup.respawn - dt).max(0.0);
            }
        }

        for p in &mut self.players {
            let body = BodyProfile::new(p.body_width);
            p.boost_timer = (p.boost_timer - dt).max(0.0);
            p.nitro_cd = (p.nitro_cd - dt).max(0.0);
            p.pad_cd = (p.pad_cd - dt).max(0.0);
            p.bridge_cd = (p.bridge_cd - dt).max(0.0);
            p.hit_cd = (p.hit_cd - dt).max(0.0);
            p.stun = (p.stun - dt).max(0.0);

            if p.finished {
                let damp = (-3.2 * dt).exp();
                p.vx *= damp;
                p.vz *= damp;
                p.x += p.vx * dt;
                p.z += p.vz * dt;
                p.speed = p.vx.hypot(p.vz);
                p.boosting = false;
                p.drift = 0.0;
                continue;
            }

            let input = inputs
                .iter()
                .find(|(s, _)| *s == p.seat)
                .map(|(_, inp)| *inp)
                .unwrap_or_default();
            let stick = input.stick.clamped();

            if p.stun > 0.0 {
                // Spin-out from hitting a sweeper pylon!
                p.yaw = wrap_angle(p.yaw + 10.5 * dt);
                let damp = (-3.6 * dt).exp();
                p.vx *= damp;
                p.vz *= damp;
                p.x += p.vx * dt;
                p.z += p.vz * dt;
                p.speed = p.vx.hypot(p.vz);
                p.drift = 0.0;
                p.drifting = false;
                p.drift_emitted = false;
                p.boosting = false;
            } else {
                // Nitro Boost on Space / fire / jump: requires a collected Nitro canister!
                if (input.fire || input.jump) && p.nitro > 0 && p.nitro_cd <= 0.0 {
                    p.nitro -= 1;
                    p.boost_timer = p.boost_timer.max(NITRO_DURATION);
                    p.nitro_cd = NITRO_COOLDOWN;
                    events.push(json!({
                        "kind": "kart_boost",
                        "seat": p.seat,
                        "source": "nitro",
                        "x": p.x,
                        "z": p.z,
                    }));
                }

                // Drift mechanic: hold Shift/crouch while steering at speed -> tighter carve & charge!
                let speed_now = p.vx.hypot(p.vz);
                if input.crouch && speed_now > 5.0 && (stick.x.abs() > 0.14 || p.drifting) {
                    if !p.drifting {
                        p.drifting = true;
                        p.drift_emitted = false;
                        p.drift_dir = if stick.x.abs() > 0.14 {
                            stick.x.signum()
                        } else {
                            1.0
                        };
                    } else if stick.x.abs() > 0.25 {
                        p.drift_dir = stick.x.signum();
                    }
                    p.drift = (p.drift + DRIFT_CHARGE_RATE * dt).min(1.0);
                    if p.drift >= DRIFT_MIN_RELEASE && !p.drift_emitted {
                        p.drift_emitted = true;
                        events.push(json!({
                            "kind": "kart_drift",
                            "seat": p.seat,
                            "charge": p.drift,
                        }));
                    }
                } else {
                    if p.drifting && p.drift >= DRIFT_MIN_RELEASE {
                        // Release drift -> MINI-TURBO BOOST!
                        let mini_dur = 0.90 + p.drift * 0.65;
                        p.boost_timer = p.boost_timer.max(mini_dur);
                        p.bonus_score += 5;
                        events.push(json!({
                            "kind": "kart_boost",
                            "seat": p.seat,
                            "source": "drift",
                            "x": p.x,
                            "z": p.z,
                        }));
                    }
                    p.drifting = false;
                    p.drift_emitted = false;
                    p.drift = (p.drift - 2.6 * dt).max(0.0);
                }

                p.boosting = p.boost_timer > 0.0;

                // Steer: A (stick.x < 0) turns left (+yaw), D (stick.x > 0) turns right (-yaw).
                let steer_input = if p.drifting {
                    (stick.x * 0.72 + p.drift_dir * 0.42).clamp(-1.15, 1.15)
                } else {
                    stick.x
                };
                let speed_factor = 0.55 + (speed_now / BASE_MAX_SPEED).clamp(0.0, 1.0) * 0.45;
                let turn_mult = if p.drifting { DRIFT_TURN_MULT } else { 1.0 };
                let agility = 0.93 + (1.4 - body.width) * 0.16;
                p.yaw = wrap_angle(
                    p.yaw - steer_input * TURN_RATE * turn_mult * speed_factor * agility * dt,
                );

                let fx = p.yaw.sin();
                let fz = p.yaw.cos();
                let rx = -p.yaw.cos();
                let rz = p.yaw.sin();

                let mut v_fwd = p.vx * fx + p.vz * fz;
                let mut v_lat = p.vx * rx + p.vz * rz;

                let raw_gas = (-stick.z).clamp(-1.0, 1.0);
                let gas = if raw_gas.abs() < 0.08 && (stick.x.abs() > 0.15 || p.drifting) {
                    0.55
                } else {
                    raw_gas
                };

                let max_fwd = if p.boosting {
                    BOOST_MAX_SPEED
                } else {
                    BASE_MAX_SPEED
                } * body.speed;

                if p.boosting {
                    v_fwd += BOOST_ACCEL * body.acceleration * dt;
                } else if gas > 0.0 {
                    v_fwd += gas * GAS_ACCEL * body.acceleration * dt;
                } else if gas < 0.0 {
                    v_fwd += gas * BRAKE_ACCEL * body.acceleration * dt;
                }

                v_fwd *= (-COAST_DRAG * dt).exp();
                if v_fwd > max_fwd {
                    v_fwd = max_fwd + (v_fwd - max_fwd) * (-4.8 * dt).exp();
                } else if v_fwd < -REVERSE_SPEED {
                    v_fwd = -REVERSE_SPEED;
                }

                let grip = if p.drifting {
                    DRIFT_LATERAL_GRIP
                } else {
                    LATERAL_GRIP
                };
                v_lat *= (-grip * dt).exp();

                p.vx = fx * v_fwd + rx * v_lat;
                p.vz = fz * v_fwd + rz * v_lat;
                p.x += p.vx * dt;
                p.z += p.vz * dt;
            }

            // Gentle guardrail barrier keeping karts cleanly on the asphalt track.
            let (cx, cz, dist, tx, tz, _) = closest_on_track(track, p.x, p.z);
            let max_off = TRACK_HALF_WIDTH - KART_RADIUS * body.radius;
            if dist > max_off && dist > 0.0001 {
                let nx = (p.x - cx) / dist;
                let nz = (p.z - cz) / dist;
                p.x = cx + nx * max_off;
                p.z = cz + nz * max_off;
                let out = p.vx * nx + p.vz * nz;
                if out > 0.0 {
                    p.vx -= nx * out * 1.25;
                    p.vz -= nz * out * 1.25;
                }
                // Slightly redirect heading along track tangent so karts never wedge into guardrails.
                let track_yaw = tx.atan2(tz);
                let err = wrap_angle(track_yaw - p.yaw);
                p.yaw = wrap_angle(p.yaw + err * (3.5 * dt).min(0.35));
                p.vx *= 0.985;
                p.vz *= 0.985;
            }

            // Collectible Nitro Canister Pickups!
            if p.nitro < NITRO_MAX {
                for pickup in pickups.iter_mut() {
                    if pickup.respawn <= 0.0
                        && (p.x - pickup.x).hypot(p.z - pickup.z) < NITRO_PICKUP_RADIUS * body.reach
                    {
                        p.nitro = (p.nitro + 1).min(NITRO_MAX);
                        pickup.respawn = NITRO_RESPAWN_SECS;
                        p.bonus_score += 3;
                        events.push(json!({
                            "kind": "kart_nitro_pickup",
                            "seat": p.seat,
                            "nitro": p.nitro,
                            "x": pickup.x,
                            "z": pickup.z,
                        }));
                        break;
                    }
                }
            }

            // Chevron Turbo Boost Pads!
            if p.pad_cd <= 0.0 {
                if let Some(pad) = pads
                    .iter()
                    .find(|pad| (p.x - pad.x).hypot(p.z - pad.z) < PAD_RADIUS * body.reach)
                {
                    p.boost_timer = p.boost_timer.max(PAD_BOOST_DURATION);
                    p.boosting = true;
                    p.pad_cd = 1.1;
                    p.bonus_score += 4;
                    events.push(json!({
                        "kind": "kart_boost",
                        "seat": p.seat,
                        "source": "pad",
                        "x": pad.x,
                        "z": pad.z,
                    }));
                }
            }

            // Dynamic Track Hazards: Sweepers & Cycling Shortcut Booster Bridges!
            for h in hazards {
                if !h.active {
                    continue;
                }
                let d = (p.x - h.x).hypot(p.z - h.z);
                match h.kind {
                    HazardKind::Sweeper => {
                        if p.hit_cd <= 0.0 && d < h.radius + KART_RADIUS * body.radius {
                            p.stun = SWEEPER_STUN_SECS * body.stun;
                            p.hit_cd = 1.2;
                            p.boost_timer = 0.0;
                            p.boosting = false;
                            p.drift = 0.0;
                            p.drifting = false;
                            let push_x = if d > 0.001 { (p.x - h.x) / d } else { 1.0 };
                            let push_z = if d > 0.001 { (p.z - h.z) / d } else { 0.0 };
                            p.vx = p.vx * 0.35 + push_x * 4.5;
                            p.vz = p.vz * 0.35 + push_z * 4.5;
                            events.push(json!({
                                "kind": "kart_hit",
                                "seat": p.seat,
                                "x": h.x,
                                "z": h.z,
                            }));
                        }
                    }
                    HazardKind::Bridge => {
                        if p.bridge_cd <= 0.0 && d < h.radius * body.reach {
                            p.boost_timer = p.boost_timer.max(BRIDGE_BOOST_DURATION);
                            p.boosting = true;
                            p.bridge_cd = 1.3;
                            p.bonus_score += 6;
                            events.push(json!({
                                "kind": "kart_boost",
                                "seat": p.seat,
                                "source": "bridge",
                                "x": h.x,
                                "z": h.z,
                            }));
                        }
                    }
                }
            }

            // Sequential Track Gate & Lap Progression!
            let target_idx = Self::target_gate_index(p.gate);
            let target = track[target_idx];
            if (p.x - target.x).hypot(p.z - target.z) <= GATE_PASS_RADIUS {
                if target_idx == 0 {
                    p.lap += 1;
                    p.gate = 0;
                    events.push(json!({
                        "kind": "kart_lap",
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
                            "kind": "kart_finish",
                            "seat": p.seat,
                            "time": now,
                        }));
                    }
                } else {
                    p.gate = target_idx as u32;
                }
            }
            p.speed = p.vx.hypot(p.vz);
        }

        // Kart-to-kart bump separation.
        for a in 0..self.players.len() {
            for b in a + 1..self.players.len() {
                let (left, right) = self.players.split_at_mut(b);
                let p = &mut left[a];
                let q = &mut right[0];
                if p.finished && q.finished {
                    continue;
                }
                let ba = BodyProfile::new(p.body_width);
                let bb = BodyProfile::new(q.body_width);
                let dx = q.x - p.x;
                let dz = q.z - p.z;
                let d = dx.hypot(dz);
                let min_d = KART_RADIUS * (ba.radius + bb.radius);
                if d < min_d && d > 0.0001 {
                    let nx = dx / d;
                    let nz = dz / d;
                    let ov = min_d - d;
                    let total_m = ba.mass + bb.mass;
                    p.x -= nx * ov * bb.mass / total_m;
                    p.z -= nz * ov * bb.mass / total_m;
                    q.x += nx * ov * ba.mass / total_m;
                    q.z += nz * ov * ba.mass / total_m;
                    let rel = (p.vx - q.vx) * nx + (p.vz - q.vz) * nz;
                    if rel > 0.0 {
                        let imp = 1.35 * rel / (1.0 / ba.mass + 1.0 / bb.mass);
                        p.vx -= nx * imp / ba.mass;
                        p.vz -= nz * imp / ba.mass;
                        q.vx += nx * imp / bb.mass;
                        q.vz += nz * imp / bb.mass;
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
        let next_idx = (target_idx + 1) % NODE_COUNT;
        let g = self.track[target_idx];
        let gn = self.track[next_idx];

        let dist_g = (g.x - p.x).hypot(g.z - p.z);
        let blend = (1.0 - (dist_g / 9.0).clamp(0.0, 1.0)) * 0.48;
        let rx = -g.yaw.cos();
        let rz = g.yaw.sin();
        let line_off = p.bot_line * (1.0 - p.skill * 0.4);

        let mut tx = g.x * (1.0 - blend) + gn.x * blend + rx * line_off;
        let mut tz = g.z * (1.0 - blend) + gn.z * blend + rz * line_off;

        let fx = p.yaw.sin();
        let fz = p.yaw.cos();

        // Steer toward nearby active Nitro Canisters when not full!
        if p.nitro < 2 {
            for pk in &self.pickups {
                if pk.respawn > 0.0 {
                    continue;
                }
                let dx = pk.x - p.x;
                let dz = pk.z - p.z;
                let d = dx.hypot(dz);
                if d > 1.2 && d < 12.5 && d < dist_g + 4.0 && (dx * fx + dz * fz) / d > 0.72 {
                    tx = pk.x;
                    tz = pk.z;
                    break;
                }
            }
        }
        // Steer toward boost pads or active shortcut bridges ahead!
        for pad in &self.pads {
            let dx = pad.x - p.x;
            let dz = pad.z - p.z;
            let d = dx.hypot(dz);
            if d > 1.5 && d < 11.5 && d < dist_g + 3.0 && (dx * fx + dz * fz) / d > 0.72 {
                tx = pad.x;
                tz = pad.z;
                break;
            }
        }
        for h in &self.hazards {
            if !h.active {
                continue;
            }
            let dx = h.x - p.x;
            let dz = h.z - p.z;
            let d = dx.hypot(dz);
            if d > 1.0 && d < 10.5 && (dx * fx + dz * fz) / d > 0.70 {
                match h.kind {
                    HazardKind::Bridge => {
                        tx = h.x;
                        tz = h.z;
                    }
                    HazardKind::Sweeper => {
                        // Dodge around active sweeper pylon!
                        if p.skill > 0.35 {
                            let side_dot = dx * (-fz) + dz * fx;
                            let dodge = if side_dot >= 0.0 { -3.2 } else { 3.2 };
                            tx += h.right_x * dodge;
                            tz += h.right_z * dodge;
                        }
                    }
                }
            }
        }

        let desired_yaw = (tx - p.x).atan2(tz - p.z);
        let err = wrap_angle(desired_yaw - p.yaw);
        let steer = (-err / 0.58).clamp(-1.0, 1.0);

        // Drift through sharp corners, release once charged & straightening out!
        let hold_drift = (err.abs() > 0.44 && p.speed > 9.0 && p.drift < 0.72)
            || (p.drifting && p.drift < DRIFT_MIN_RELEASE + 0.06 && err.abs() > 0.20);
        let fire_nitro = p.nitro > 0 && p.nitro_cd <= 0.0 && !p.boosting && err.abs() < 0.28 && p.speed > 10.0;
        let throttle = if err.abs() > 1.4 {
            0.48
        } else {
            (0.84 + p.skill * 0.16) * p.bot_pace
        }
        .clamp(0.4, 1.0);

        Input {
            stick: Stick {
                x: steer,
                z: -throttle,
            },
            fire: fire_nitro,
            crouch: hold_drift,
            ..Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        json!({
            "game": KEY,
            "time": self.time.min(self.limit),
            "limit": self.limit,
            "laps": self.laps,
            "track": self.track.iter().map(|n| json!({
                "x": n.x, "z": n.z, "yaw": n.yaw, "w": n.w
            })).collect::<Vec<_>>(),
            "pads": self.pads.iter().map(|p| json!({
                "x": p.x, "z": p.z, "yaw": p.yaw
            })).collect::<Vec<_>>(),
            "pickups": self.pickups.iter().map(|pk| json!({
                "x": pk.x, "z": pk.z, "active": pk.respawn <= 0.0
            })).collect::<Vec<_>>(),
            "hazards": self.hazards.iter().map(|h| json!({
                "x": h.x,
                "z": h.z,
                "radius": h.radius,
                "kind": h.kind.as_str(),
                "active": h.active,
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
                "drift": p.drift,
                "boosting": p.boosting,
                "stun": p.stun.max(0.0),
                "lap": p.lap,
                "gate": p.gate,
                "progress": p.progress,
                "finished": p.finished,
                "finish_time": p.finish_time,
                "place": p.place,
                "score": p.score,
                "nitro": p.nitro,
                "nitro_max": NITRO_MAX,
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

    fn run_bots(game: &mut KartGrandPrix, max_secs: f32) -> Vec<Value> {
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
                        && p.drift.is_finite()
                        && p.progress.is_finite(),
                    "non-finite kart state: {p:?}"
                );
            }
        }
        events
    }

    #[test]
    fn kart_configure_and_procedural_seed_variety() {
        let players = [Contestant::person(0), Contestant::person(1)];
        let mut a = KartGrandPrix::new(&players, 11);
        let b = KartGrandPrix::new(&players, 29);
        assert_eq!(a.track.len(), 16);
        assert_eq!(a.pads.len(), 8);
        assert_eq!(a.hazards.len(), 5);
        assert_ne!((a.track[3].x - b.track[3].x).abs() < 0.01, true);

        a.configure(&json!({"seconds": 20.0}));
        assert_eq!(a.limit, 20.0);
        assert_eq!(a.laps, 1);
        let snap = a.snapshot();
        assert_eq!(snap["game"], json!("kart"));
        assert_eq!(snap["laps"], json!(1));
        assert_eq!(snap["track"].as_array().unwrap().len(), 16);
        assert_eq!(snap["pads"].as_array().unwrap().len(), 8);
        assert_eq!(snap["hazards"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn kart_drift_mini_turbo_and_sweeper_hit() {
        let players = [Contestant::person(0), Contestant::person(1)];
        let mut game = KartGrandPrix::new(&players, 42);
        let mut events = Vec::new();
        // Build speed, hold drift, then release for mini-turbo!
        for _ in 0..45 {
            game.step(
                &[(
                    0,
                    Input {
                        stick: Stick { x: 0.0, z: -1.0 },
                        ..Default::default()
                    },
                )],
                TICK_DT,
                &mut events,
            );
        }
        for _ in 0..45 {
            game.step(
                &[(
                    0,
                    Input {
                        stick: Stick { x: 0.9, z: -1.0 },
                        crouch: true,
                        ..Default::default()
                    },
                )],
                TICK_DT,
                &mut events,
            );
        }
        assert!(game.players[0].drift >= DRIFT_MIN_RELEASE);
        assert!(events.iter().any(|e| e["kind"] == "kart_drift"));
        game.step(
            &[(
                0,
                Input {
                    stick: Stick { x: 0.0, z: -1.0 },
                    crouch: false,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        assert!(game.players[0].boosting);
        assert!(events.iter().any(|e| e["kind"] == "kart_boost" && e["source"] == "drift"));

        // Sweeper collision stuns kart and emits kart_hit.
        let sweeper = game
            .hazards
            .iter()
            .find(|h| h.kind == HazardKind::Sweeper)
            .copied()
            .unwrap();
        game.players[1].x = sweeper.x;
        game.players[1].z = sweeper.z;
        game.step(&[], TICK_DT, &mut events);
        assert!(game.players[1].stun > 0.0);
        assert!(events.iter().any(|e| e["kind"] == "kart_hit" && e["seat"] == 1));
    }

    #[test]
    fn kart_2p_4p_8p_10p_bots_finish_decisively_without_nans() {
        for (count, seconds) in [(2u8, 80.0f32), (4, 90.0), (8, 215.0), (10, 230.0)] {
            let players: Vec<Contestant> = (0..count)
                .map(|s| Contestant::bot(s, 0.5 + (s % 4) as f32 * 0.14))
                .collect();
            let mut game = KartGrandPrix::new(&players, 200 + count as u64);
            game.configure(&json!({"seconds": seconds}));
            let events = run_bots(&mut game, seconds + 1.0);
            let places = game.placements().expect("kart race must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(
                game.players.iter().any(|p| p.finished),
                "expected at least one finisher in {count}p ({seconds}s) kart race"
            );
            assert!(events.iter().any(|e| e["kind"] == "kart_finish"));
            assert!(places[0].len() == 1 || places.len() >= 2, "expected decisive winner in {count}p");
        }
    }

    #[test]
    fn kart_requires_picking_up_nitro_canisters_to_boost() {
        let players = [Contestant::person(0), Contestant::person(1)];
        let mut game = KartGrandPrix::new(&players, 77);
        let mut events = Vec::new();
        assert_eq!(game.players[0].nitro, 0);
        // Pressing Space/fire at start with 0 nitro must NOT boost!
        game.step(
            &[(0, Input { fire: true, ..Default::default() })],
            TICK_DT,
            &mut events,
        );
        assert!(!game.players[0].boosting, "cannot nitro boost with 0 canisters");
        assert!(!events.iter().any(|e| e["kind"] == "kart_boost"));

        // Drive onto the first Nitro Canister -> picks up +1 nitro and puts canister on respawn timer!
        let (px, pz) = (game.pickups[0].x, game.pickups[0].z);
        game.players[0].x = px;
        game.players[0].z = pz;
        game.step(&[], TICK_DT, &mut events);
        assert_eq!(game.players[0].nitro, 1, "collecting canister grants +1 nitro");
        assert!(game.pickups[0].respawn > 0.0, "collected canister enters respawn cooldown");
        assert!(events.iter().any(|e| e["kind"] == "kart_nitro_pickup" && e["seat"] == 0));

        // Now pressing Space consumes 1 nitro and triggers nitro boost!
        game.step(
            &[(0, Input { fire: true, ..Default::default() })],
            TICK_DT,
            &mut events,
        );
        assert_eq!(game.players[0].nitro, 0, "firing nitro consumes 1 canister");
        assert!(game.players[0].boosting, "firing collected nitro activates boost");
        assert!(events.iter().any(|e| e["kind"] == "kart_boost" && e["source"] == "nitro"));
    }
}
