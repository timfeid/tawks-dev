//! Ice Hockey: glossy low-drag rink skating with rounded corner boards,
//! wrap-around space behind the nets, front-only goal cages, blazing slapshots,
//! body checks, poke checks, and smart team bots.

use std::cmp::Ordering;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "hockey";
pub const LIMIT: f32 = 210.0;
pub const HALF_X: f32 = 16.0;
pub const HALF_Z: f32 = 9.0;
pub const GOAL_X: f32 = 13.8;
pub const GOAL_HALF_Z: f32 = 2.45;
pub const CORNER_R: f32 = 3.2;
pub const PUCK_RADIUS: f32 = 0.28;

const CAGE_DEPTH: f32 = 1.15;
const POST_RADIUS: f32 = 0.18;
const SKATER_RADIUS: f32 = 0.48;
const DRAG: f32 = 2.2;
const ACCEL: f32 = 23.5;
const MAX_SPEED: f32 = 9.2;
const SLAPSHOT_SPEED: f32 = 24.0;
const PASS_SPEED: f32 = 17.0;
const CELEBRATE_SECS: f32 = 1.6;
const CHECK_DURATION: f32 = 0.28;
const CHECK_COOLDOWN: f32 = 1.1;
const CHECK_SPEED: f32 = 13.0;
const CHECK_STUN: f32 = 0.65;
const POKE_COOLDOWN: f32 = 0.55;

#[derive(Clone, Debug)]
pub struct Puck {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub carrier: Option<u8>,
    pub last_team: Option<u8>,
    pub last_seat: Option<u8>,
    pub shot_speed: f32,
}

impl Puck {
    fn at_center() -> Self {
        Self {
            x: 0.0,
            y: 0.14,
            z: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            carrier: None,
            last_team: None,
            last_seat: None,
            shot_speed: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct HockeySkater {
    pub seat: u8,
    pub team: u8,
    slot: usize,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
    pub fx: f32,
    pub fz: f32,
    pub score: u32,
    pub stat_a: u32, // goals
    pub stat_b: u32, // checks
    pub stun: f32,
    pub dash: f32,
    dash_cd: f32,
    poke_cd: f32,
    pickup_cd: f32,
    shoot_lock: f32,
    pub action: u32,
    pub body_width: f32,
    skill: f32,
    bot_bias: f32,
}

pub struct IceHockey {
    pub players: Vec<HockeySkater>,
    pub puck: Puck,
    pub scores: [u32; 2],
    pub time: f32,
    pub limit: f32,
    pub banner: Option<String>,
    pub banner_team: Option<u8>,
    pub celebrate: f32,
    team_counts: [usize; 2],
    goalie_slot: [usize; 2],
    rng: StdRng,
    result: Option<Vec<Vec<u8>>>,
}

fn attack_dir(team: u8) -> f32 {
    if team == 0 { 1.0 } else { -1.0 }
}

fn faceoff_slot(team: u8, slot: usize, count: usize) -> (f32, f32) {
    let dir = attack_dir(team);
    let (ax, az) = if count <= 1 {
        (-2.8, 0.0)
    } else {
        match slot {
            0 => (-2.5, 0.0),
            1 => (-12.4, 0.0),
            2 => (-5.6, -4.0),
            3 => (-5.6, 4.0),
            _ => (-8.8, if slot % 2 == 0 { -2.2 } else { 2.2 }),
        }
    };
    (ax * dir, az)
}

/// Smoothly banks an entity off the rounded stadium rink boards.
fn clamp_rounded_rink(x: &mut f32, z: &mut f32, vx: &mut f32, vz: &mut f32, r: f32, bounce: f32) {
    let ix = HALF_X - CORNER_R;
    let iz = HALF_Z - CORNER_R;

    if x.abs() > ix && z.abs() > iz {
        let cx = x.signum() * ix;
        let cz = z.signum() * iz;
        let dx = *x - cx;
        let dz = *z - cz;
        let d = dx.hypot(dz);
        let max_r = (CORNER_R - r).max(0.1);
        if d > max_r && d > 0.0001 {
            let nx = dx / d;
            let nz = dz / d;
            *x = cx + nx * max_r;
            *z = cz + nz * max_r;
            let out = *vx * nx + *vz * nz;
            if out > 0.0 {
                *vx -= nx * out * (1.0 + bounce);
                *vz -= nz * out * (1.0 + bounce);
            }
        }
        return;
    }

    if x.abs() > HALF_X - r {
        let s = x.signum();
        *x = s * (HALF_X - r);
        if *vx * s > 0.0 {
            *vx = -*vx * bounce;
        }
    }
    if z.abs() > HALF_Z - r {
        let s = z.signum();
        *z = s * (HALF_Z - r);
        if *vz * s > 0.0 {
            *vz = -*vz * bounce;
        }
    }
}

/// Keeps a skater outside the solid goal cages (allowing wrap-around behind the net).
fn push_out_of_cage(x: &mut f32, z: &mut f32, vx: &mut f32, vz: &mut f32, r: f32) {
    for side in [-1.0_f32, 1.0_f32] {
        let min_x = if side > 0.0 { GOAL_X } else { -GOAL_X - CAGE_DEPTH };
        let max_x = if side > 0.0 { GOAL_X + CAGE_DEPTH } else { -GOAL_X };
        let min_z = -GOAL_HALF_Z;
        let max_z = GOAL_HALF_Z;

        let closest_x = x.clamp(min_x, max_x);
        let closest_z = z.clamp(min_z, max_z);
        let dx = *x - closest_x;
        let dz = *z - closest_z;
        let d = dx.hypot(dz);
        if d < r {
            if d > 0.0001 {
                let nx = dx / d;
                let nz = dz / d;
                *x = closest_x + nx * r;
                *z = closest_z + nz * r;
                let into = *vx * nx + *vz * nz;
                if into < 0.0 {
                    *vx -= nx * into * 1.25;
                    *vz -= nz * into * 1.25;
                }
            } else {
                // Inside cage AABB: push out nearest face.
                let push_x = if side > 0.0 { min_x - r } else { max_x + r };
                *x = push_x;
                *vx = 0.0;
            }
        }
    }
}

impl IceHockey {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let has_zero = contestants.iter().any(|c| c.team % 2 == 0);
        let has_one = contestants.iter().any(|c| c.team % 2 == 1);
        let respect_team = has_zero && has_one;

        let mut team_counts = [0usize; 2];
        let mut teams = Vec::with_capacity(contestants.len());
        for (i, c) in contestants.iter().enumerate() {
            let t = if respect_team { c.team % 2 } else { (i % 2) as u8 };
            teams.push((t, team_counts[t as usize]));
            team_counts[t as usize] += 1;
        }

        let players = contestants
            .iter()
            .zip(teams)
            .map(|(c, (team, slot))| {
                let (x, z) = faceoff_slot(team, slot, team_counts[team as usize]);
                HockeySkater {
                    seat: c.seat,
                    team,
                    slot,
                    x,
                    y: 0.0,
                    z,
                    vx: 0.0,
                    vz: 0.0,
                    fx: attack_dir(team),
                    fz: 0.0,
                    score: 0,
                    stat_a: 0,
                    stat_b: 0,
                    stun: 0.0,
                    dash: 0.0,
                    dash_cd: 0.0,
                    poke_cd: 0.0,
                    pickup_cd: 0.0,
                    shoot_lock: 0.0,
                    action: 0,
                    body_width: BodyProfile::new(c.body_width).width,
                    skill: c.skill.clamp(0.0, 1.0),
                    bot_bias: rng.random_range(-0.85..0.85),
                }
            })
            .collect();

        let goalie_slot = [
            usize::from(team_counts[0] >= 2),
            usize::from(team_counts[1] >= 2),
        ];
        let mut game = Self {
            players,
            puck: Puck::at_center(),
            scores: [0, 0],
            time: 0.0,
            limit: LIMIT,
            banner: None,
            banner_team: None,
            celebrate: 0.0,
            team_counts,
            goalie_slot,
            rng,
            result: None,
        };
        game.drop_faceoff_puck();
        game
    }

    fn score_cap(&self) -> u32 {
        if self.limit <= 30.0 { 3 } else { 5 }
    }

    fn drop_faceoff_puck(&mut self) {
        self.puck.x = self.rng.random_range(-0.35..0.35);
        self.puck.z = self.rng.random_range(-0.55..0.55);
        self.puck.vx = self.rng.random_range(-0.8..0.8);
        self.puck.vz = self.rng.random_range(-1.1..1.1);
    }

    fn reset_faceoff(&mut self) {
        self.puck = Puck::at_center();
        let team_counts = self.team_counts;
        let goalie_slot = self.goalie_slot;
        for p in &mut self.players {
            let count = team_counts[p.team as usize];
            let form_slot = if count < 2 {
                p.slot
            } else {
                let g = goalie_slot[p.team as usize] % count;
                if p.slot == g { 1 } else if p.slot == 1 { g } else { p.slot }
            };
            let (x, z) = faceoff_slot(p.team, form_slot, count);
            p.x = x;
            p.y = 0.0;
            p.z = z;
            p.vx = 0.0;
            p.vz = 0.0;
            p.fx = attack_dir(p.team);
            p.fz = 0.0;
            p.stun = 0.0;
            p.dash = 0.0;
            p.dash_cd = 0.0;
            p.poke_cd = 0.0;
            p.pickup_cd = 0.0;
            p.shoot_lock = 0.0;
        }
        self.banner = None;
        self.banner_team = None;
        self.drop_faceoff_puck();
    }

    fn finish(&mut self) {
        let mut by_team = [Vec::new(), Vec::new()];
        for p in &self.players {
            by_team[p.team as usize].push((p.seat, p.score, p.stat_a, p.stat_b));
        }
        for group in &mut by_team {
            group.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then(b.2.cmp(&a.2))
                    .then(b.3.cmp(&a.3))
                    .then(a.0.cmp(&b.0))
            });
        }
        let blue: Vec<u8> = by_team[0].iter().map(|t| t.0).collect();
        let orange: Vec<u8> = by_team[1].iter().map(|t| t.0).collect();

        let places = match self.scores[0].cmp(&self.scores[1]) {
            Ordering::Greater => [blue, orange]
                .into_iter()
                .filter(|g| !g.is_empty())
                .collect(),
            Ordering::Less => [orange, blue]
                .into_iter()
                .filter(|g| !g.is_empty())
                .collect(),
            Ordering::Equal => {
                let mut all: Vec<(u8, u32, u32)> = self
                    .players
                    .iter()
                    .map(|p| (p.seat, p.score, p.stat_a))
                    .collect();
                all.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
                let seats: Vec<u8> = all.into_iter().map(|t| t.0).collect();
                if seats.is_empty() {
                    Vec::new()
                } else {
                    vec![seats]
                }
            }
        };
        self.result = Some(places);
    }

    fn score_goal(&mut self, scoring_team: u8, events: &mut Vec<Value>) {
        self.scores[scoring_team as usize] += 1;
        let scorer_seat = self
            .puck
            .last_seat
            .filter(|&s| {
                self.players
                    .iter()
                    .any(|p| p.seat == s && p.team == scoring_team)
            })
            .or_else(|| {
                self.players
                    .iter()
                    .filter(|p| p.team == scoring_team)
                    .min_by(|a, b| {
                        (a.x - self.puck.x)
                            .hypot(a.z - self.puck.z)
                            .total_cmp(&(b.x - self.puck.x).hypot(b.z - self.puck.z))
                    })
                    .map(|p| p.seat)
            });

        if let Some(seat) = scorer_seat
            && let Some(p) = self.players.iter_mut().find(|p| p.seat == seat)
        {
            p.stat_a += 1;
            p.score += 3;
        }

        let slapshot = self.puck.shot_speed > 15.0;
        self.puck.carrier = None;
        self.banner = Some(if slapshot {
            "SLAPSHOT GOAL!".to_string()
        } else {
            "GOAL!".to_string()
        });
        self.banner_team = Some(scoring_team);
        self.celebrate = CELEBRATE_SECS;
        events.push(json!({
            "kind": "hockey_goal",
            "team": scoring_team,
            "seat": scorer_seat,
            "slapshot": slapshot,
            "x": self.puck.x,
            "z": self.puck.z,
        }));

        // Rotate goalie on the conceding team after a goal against!
        let conceding = 1 - scoring_team as usize;
        if self.team_counts[conceding] >= 2 {
            self.goalie_slot[conceding] =
                (self.goalie_slot[conceding] + 1) % self.team_counts[conceding];
        }

        if self.scores[scoring_team as usize] >= self.score_cap() {
            self.finish();
        }
    }

    fn is_goalie(&self, p: &HockeySkater) -> bool {
        let count = self.team_counts[p.team as usize];
        count >= 2 && p.slot == self.goalie_slot[p.team as usize] % count
    }

    /// Finds the best teammate to receive a tape-to-tape pass from `passer_idx`.
    fn best_pass_target(&self, passer_idx: usize, ax: f32, az: f32) -> Option<usize> {
        let passer = &self.players[passer_idx];
        let mut best: Option<(usize, f32)> = None;
        for (i, mate) in self.players.iter().enumerate() {
            if i == passer_idx || mate.team != passer.team || mate.stun > 0.0 {
                continue;
            }
            let dx = mate.x - passer.x;
            let dz = mate.z - passer.z;
            let d = dx.hypot(dz);
            if d < 0.8 {
                continue;
            }
            let align = (dx / d) * ax + (dz / d) * az;
            let forward_bonus = (dx * attack_dir(passer.team)) * 0.05;
            let score = align * 3.0 + forward_bonus - d * 0.08;
            if best.is_none_or(|(_, bs)| score > bs) {
                best = Some((i, score));
            }
        }
        best.map(|(i, _)| i)
    }
}

impl Bout for IceHockey {
    fn key(&self) -> &'static str {
        KEY
    }

    fn configure(&mut self, options: &Value) {
        if let Some(seconds) = options["seconds"].as_f64() {
            self.limit = (seconds as f32).max(1.0);
        }
    }

    fn setup(&self) -> Value {
        json!({
            "game": KEY,
            "half_x": HALF_X,
            "half_z": HALF_Z,
            "goal_x": GOAL_X,
            "goal_half_z": GOAL_HALF_Z,
            "corner_r": CORNER_R,
            "seconds": self.limit,
            "fixed_camera": true,
        })
    }

    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.result.is_some() {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;

        if self.celebrate > 0.0 {
            self.celebrate -= dt;
            self.puck.vx *= (-5.0 * dt).exp();
            self.puck.vz *= (-5.0 * dt).exp();
            if self.celebrate <= 0.0 {
                self.reset_faceoff();
            }
            if self.time >= self.limit {
                self.finish();
            }
            return;
        }

        let carrier_seat = self.puck.carrier;
        let carrier_info = carrier_seat.and_then(|s| {
            self.players
                .iter()
                .find(|p| p.seat == s)
                .map(|p| (p.seat, p.team, p.x, p.z))
        });

        let mut slapshot: Option<(usize, f32, f32)> = None;
        let mut pass_req: Option<(usize, f32, f32)> = None;
        let mut pokes: Vec<usize> = Vec::new();

        // 1. Update skaters.
        for idx in 0..self.players.len() {
            let seat = self.players[idx].seat;
            let input = inputs
                .iter()
                .find(|(s, _)| *s == seat)
                .map(|(_, inp)| *inp)
                .unwrap_or_default();
            let stick = input.stick.clamped();
            let team_has_mates = self.team_counts[self.players[idx].team as usize] >= 2;
            let p = &mut self.players[idx];
            let body = BodyProfile::new(p.body_width);

            p.stun = (p.stun - dt).max(0.0);
            p.dash = (p.dash - dt).max(0.0);
            p.dash_cd = (p.dash_cd - dt).max(0.0);
            p.poke_cd = (p.poke_cd - dt).max(0.0);
            p.pickup_cd = (p.pickup_cd - dt).max(0.0);
            p.shoot_lock = (p.shoot_lock - dt).max(0.0);

            let is_carrier = carrier_seat == Some(p.seat);

            if p.stun <= 0.0 {
                let slen = stick.x.hypot(stick.z);
                if slen > 0.12 {
                    p.fx = stick.x / slen;
                    p.fz = stick.z / slen;
                }

                // Slapshot (`fire` while carrying)!
                if input.fire && is_carrier && p.shoot_lock <= 0.0 {
                    let (ax, az) = if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    slapshot = Some((idx, ax, az));
                }

                // Crisp tape-to-tape pass (`crouch` / RMB / Shift while carrying with teammates)!
                let did_pass = if input.crouch && is_carrier && team_has_mates && p.shoot_lock <= 0.0 {
                    let (ax, az) = if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    pass_req = Some((idx, ax, az));
                    true
                } else {
                    false
                };

                // Poke check (`jump`)!
                if input.jump && p.poke_cd <= 0.0 && !is_carrier {
                    p.poke_cd = POKE_COOLDOWN;
                    p.action = p.action.wrapping_add(1);
                    pokes.push(idx);
                }

                // Body check dash (`crouch` when not passing, or `fire` without puck when near enemy).
                let fire_check = input.fire
                    && !is_carrier
                    && carrier_info.is_some_and(|(_, ct, cx, cz)| {
                        ct != p.team && (p.x - cx).hypot(p.z - cz) < 4.8
                    });
                if ((input.crouch && !did_pass) || fire_check) && p.dash_cd <= 0.0 {
                    let (dx, dz) = if fire_check {
                        if let Some((_, _, cx, cz)) = carrier_info {
                            let rx = cx - p.x;
                            let rz = cz - p.z;
                            let d = rx.hypot(rz).max(0.001);
                            (rx / d, rz / d)
                        } else {
                            (p.fx, p.fz)
                        }
                    } else if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    p.fx = dx;
                    p.fz = dz;
                    p.dash = CHECK_DURATION;
                    p.dash_cd = CHECK_COOLDOWN;
                    p.vx = dx * CHECK_SPEED * body.speed;
                    p.vz = dz * CHECK_SPEED * body.speed;
                    p.action = p.action.wrapping_add(1);
                }

                if p.dash <= 0.0 {
                    let drag = (-DRAG * dt).exp();
                    p.vx = (p.vx + stick.x * ACCEL * body.acceleration * dt) * drag;
                    p.vz = (p.vz + stick.z * ACCEL * body.acceleration * dt) * drag;
                    let cap = MAX_SPEED * body.speed * if is_carrier { 0.94 } else { 1.0 };
                    let sp = p.vx.hypot(p.vz);
                    if sp > cap {
                        p.vx *= cap / sp;
                        p.vz *= cap / sp;
                    }
                } else {
                    let drag = (-1.1 * dt).exp();
                    p.vx *= drag;
                    p.vz *= drag;
                }
            } else {
                let drag = (-2.6 * dt).exp();
                p.vx *= drag;
                p.vz *= drag;
            }

            p.x += p.vx * dt;
            p.z += p.vz * dt;
            let pr = SKATER_RADIUS * body.radius;
            clamp_rounded_rink(&mut p.x, &mut p.z, &mut p.vx, &mut p.vz, pr, 0.25);
            push_out_of_cage(&mut p.x, &mut p.z, &mut p.vx, &mut p.vz, pr);
        }

        // 2. Poke checks (bat loose puck or strip enemy stick).
        for idx in pokes {
            let p = self.players[idx].clone();
            let body = BodyProfile::new(p.body_width);
            let reach = 1.95 * body.reach;
            let d = (self.puck.x - p.x).hypot(self.puck.z - p.z);
            if d <= reach {
                let can_poke = match self.puck.carrier {
                    None => true,
                    Some(cs) => self
                        .players
                        .iter()
                        .find(|q| q.seat == cs)
                        .is_some_and(|q| q.team != p.team),
                };
                if can_poke {
                    if let Some(cs) = self.puck.carrier
                        && let Some(victim) = self.players.iter_mut().find(|q| q.seat == cs)
                    {
                        victim.pickup_cd = 0.5;
                    }
                    self.puck.carrier = None;
                    self.puck.vx = p.fx * 11.5;
                    self.puck.vz = p.fz * 11.5;
                    self.puck.last_team = Some(p.team);
                    self.puck.last_seat = Some(p.seat);
                }
            }
        }

        // 3. Skater collisions & heavy body checks.
        for a in 0..self.players.len() {
            for b in a + 1..self.players.len() {
                let (left, right) = self.players.split_at_mut(b);
                let p = &mut left[a];
                let q = &mut right[0];
                let pa = BodyProfile::new(p.body_width);
                let pb = BodyProfile::new(q.body_width);
                let dx = q.x - p.x;
                let dz = q.z - p.z;
                let dist = dx.hypot(dz);
                let min_d = SKATER_RADIUS * (pa.radius + pb.radius);
                if dist < min_d && dist > 0.0001 {
                    let nx = dx / dist;
                    let nz = dz / dist;
                    let overlap = min_d - dist;
                    let tm = pa.mass + pb.mass;
                    p.x -= nx * overlap * pb.mass / tm;
                    p.z -= nz * overlap * pb.mass / tm;
                    q.x += nx * overlap * pa.mass / tm;
                    q.z += nz * overlap * pa.mass / tm;
                }

                if p.team != q.team {
                    let p_check = p.dash > 0.0 && q.stun <= 0.0 && dist < 1.45 * pa.reach;
                    let q_check = q.dash > 0.0 && p.stun <= 0.0 && dist < 1.45 * pb.reach;
                    if p_check && !q_check {
                        let nx = if dist > 0.001 { dx / dist } else { p.fx };
                        let nz = if dist > 0.001 { dz / dist } else { p.fz };
                        q.stun = CHECK_STUN * pb.stun;
                        q.vx = nx * 10.5;
                        q.vz = nz * 10.5;
                        q.pickup_cd = 0.85;
                        p.stat_b += 1;
                        p.score += 1;
                        if self.puck.carrier == Some(q.seat) {
                            self.puck.carrier = None;
                            self.puck.vx = nx * 5.0 + p.fx * 4.0;
                            self.puck.vz = nz * 5.0 + p.fz * 4.0;
                        }
                        events.push(json!({
                            "kind": "hockey_check",
                            "seat": p.seat,
                            "victim": q.seat,
                            "x": q.x,
                            "z": q.z,
                        }));
                    } else if q_check && !p_check {
                        let nx = if dist > 0.001 { -dx / dist } else { q.fx };
                        let nz = if dist > 0.001 { -dz / dist } else { q.fz };
                        p.stun = CHECK_STUN * pa.stun;
                        p.vx = nx * 10.5;
                        p.vz = nz * 10.5;
                        p.pickup_cd = 0.85;
                        q.stat_b += 1;
                        q.score += 1;
                        if self.puck.carrier == Some(p.seat) {
                            self.puck.carrier = None;
                            self.puck.vx = nx * 5.0 + q.fx * 4.0;
                            self.puck.vz = nz * 5.0 + q.fz * 4.0;
                        }
                        events.push(json!({
                            "kind": "hockey_check",
                            "seat": q.seat,
                            "victim": p.seat,
                            "x": p.x,
                            "z": p.z,
                        }));
                    }
                }
            }
        }

        // 4a. Process tape-to-tape pass!
        if let Some((idx, ax, az)) = pass_req {
            let seat = self.players[idx].seat;
            if self.puck.carrier == Some(seat)
                && let Some(mate_idx) = self.best_pass_target(idx, ax, az)
            {
                let team = self.players[idx].team;
                let px = self.players[idx].x;
                let pz = self.players[idx].z;
                let mate = &self.players[mate_idx];
                let d_now = (mate.x - px).hypot(mate.z - pz);
                let lead_t = (d_now / PASS_SPEED).clamp(0.08, 0.42);
                let tx = (mate.x + mate.vx * lead_t).clamp(-HALF_X + 1.0, HALF_X - 1.0);
                let tz = (mate.z + mate.vz * lead_t).clamp(-HALF_Z + 1.0, HALF_Z - 1.0);
                let dx = tx - px;
                let dz = tz - pz;
                let d = dx.hypot(dz).max(0.001);
                let (sx, sz) = (dx / d, dz / d);

                self.puck.carrier = None;
                self.puck.vx = sx * PASS_SPEED;
                self.puck.vz = sz * PASS_SPEED;
                self.puck.shot_speed = PASS_SPEED * 0.7;
                self.puck.last_team = Some(team);
                self.puck.last_seat = Some(seat);
                let target_seat = self.players[mate_idx].seat;
                self.players[idx].fx = sx;
                self.players[idx].fz = sz;
                self.players[idx].pickup_cd = 0.36;
                self.players[idx].action = self.players[idx].action.wrapping_add(1);
                events.push(json!({
                    "kind": "hockey_pass",
                    "seat": seat,
                    "target": target_seat,
                    "team": team,
                    "x": self.puck.x,
                    "z": self.puck.z,
                }));
            }
        }

        // 4b. Process slapshot!
        if let Some((idx, ax, az)) = slapshot {
            let seat = self.players[idx].seat;
            if self.puck.carrier == Some(seat) {
                let team = self.players[idx].team;
                let px = self.players[idx].x;
                let pz = self.players[idx].z;
                let dir = attack_dir(team);
                let gx = dir * GOAL_X - px;
                let gz = (pz * 0.3).clamp(-GOAL_HALF_Z * 0.65, GOAL_HALF_Z * 0.65) - pz;
                let gd = gx.hypot(gz).max(0.001);
                let (gnx, gnz) = (gx / gd, gz / gd);

                let (sx, sz) = if (dir * px) < GOAL_X - 0.2 && ax * gnx + az * gnz > 0.45 {
                    let bx = ax * 0.55 + gnx * 0.45;
                    let bz = az * 0.55 + gnz * 0.45;
                    let bd = bx.hypot(bz).max(0.001);
                    (bx / bd, bz / bd)
                } else {
                    (ax, az)
                };

                self.puck.carrier = None;
                self.puck.vx = sx * SLAPSHOT_SPEED;
                self.puck.vz = sz * SLAPSHOT_SPEED;
                self.puck.shot_speed = SLAPSHOT_SPEED;
                self.puck.last_team = Some(team);
                self.puck.last_seat = Some(seat);
                self.players[idx].pickup_cd = 0.26;
                self.players[idx].action = self.players[idx].action.wrapping_add(1);
                events.push(json!({
                    "kind": "hockey_shot",
                    "seat": seat,
                    "team": team,
                    "x": self.puck.x,
                    "z": self.puck.z,
                }));
            }
        }

        // 5. Puck update (stick-handle tether vs free ice glide + goal cage collisions).
        let prev_x = self.puck.x;
        let prev_z = self.puck.z;

        if let Some(cseat) = self.puck.carrier {
            if let Some(p) = self.players.iter().find(|p| p.seat == cseat) {
                if p.stun > 0.0 {
                    self.puck.carrier = None;
                } else {
                    let tx = p.x + p.fx * 0.85;
                    let tz = p.z + p.fz * 0.85;
                    let alpha = 1.0 - (-24.0 * dt).exp();
                    self.puck.x += (tx - self.puck.x) * alpha;
                    self.puck.z += (tz - self.puck.z) * alpha;
                    self.puck.vx = p.vx;
                    self.puck.vz = p.vz;
                    self.puck.shot_speed = p.vx.hypot(p.vz);
                }
            } else {
                self.puck.carrier = None;
            }
        } else {
            self.puck.x += self.puck.vx * dt;
            self.puck.z += self.puck.vz * dt;
            let ice_drag = (-0.55 * dt).exp();
            self.puck.vx *= ice_drag;
            self.puck.vz *= ice_drag;
        }

        // Check front-only goal scoring BEFORE cage wall collisions!
        // Orange net (x = +GOAL_X, open facing -X): Blue scores when crossing from < GOAL_X to >= GOAL_X.
        if prev_x < GOAL_X && self.puck.x >= GOAL_X {
            let denom = (self.puck.x - prev_x).max(0.0001);
            let t = ((GOAL_X - prev_x) / denom).clamp(0.0, 1.0);
            let z_cross = prev_z + (self.puck.z - prev_z) * t;
            if z_cross.abs() < GOAL_HALF_Z - PUCK_RADIUS * 0.35 {
                self.score_goal(0, events);
                if self.time >= self.limit && self.result.is_none() {
                    self.finish();
                }
                return;
            }
        }
        // Blue net (x = -GOAL_X, open facing +X): Orange scores when crossing from > -GOAL_X to <= -GOAL_X.
        if prev_x > -GOAL_X && self.puck.x <= -GOAL_X {
            let denom = (prev_x - self.puck.x).max(0.0001);
            let t = ((prev_x - (-GOAL_X)) / denom).clamp(0.0, 1.0);
            let z_cross = prev_z + (self.puck.z - prev_z) * t;
            if z_cross.abs() < GOAL_HALF_Z - PUCK_RADIUS * 0.35 {
                self.score_goal(1, events);
                if self.time >= self.limit && self.result.is_none() {
                    self.finish();
                }
                return;
            }
        }

        // Goal posts rebound (all 4 posts).
        for &(px, pz) in &[
            (GOAL_X, GOAL_HALF_Z),
            (GOAL_X, -GOAL_HALF_Z),
            (-GOAL_X, GOAL_HALF_Z),
            (-GOAL_X, -GOAL_HALF_Z),
        ] {
            let dx = self.puck.x - px;
            let dz = self.puck.z - pz;
            let d = dx.hypot(dz);
            let min_d = PUCK_RADIUS + POST_RADIUS;
            if d < min_d && d > 0.0001 {
                let nx = dx / d;
                let nz = dz / d;
                self.puck.x = px + nx * min_d;
                self.puck.z = pz + nz * min_d;
                let vn = self.puck.vx * nx + self.puck.vz * nz;
                if vn < 0.0 {
                    self.puck.vx -= nx * vn * 1.82;
                    self.puck.vz -= nz * vn * 1.82;
                }
                self.puck.carrier = None;
                events.push(json!({
                    "kind": "hockey_post",
                    "x": px,
                    "z": pz,
                }));
            }
        }

        // Back & side walls of both goal cages (open front mouth at x = ±GOAL_X!).
        // Only collide with the 3 closed walls (back wall + top/bottom side rails)
        // so front shots glide smoothly across the goal line without bouncing out.
        for side in [-1.0_f32, 1.0_f32] {
            let min_x = if side > 0.0 { GOAL_X } else { -GOAL_X - CAGE_DEPTH };
            let max_x = if side > 0.0 { GOAL_X + CAGE_DEPTH } else { -GOAL_X };
            let back_x = if side > 0.0 { max_x } else { min_x };
            let segments: [((f32, f32), (f32, f32)); 3] = [
                // Back bar of the cage
                ((back_x, -GOAL_HALF_Z), (back_x, GOAL_HALF_Z)),
                // Top side bar
                ((min_x, GOAL_HALF_Z), (max_x, GOAL_HALF_Z)),
                // Bottom side bar
                ((min_x, -GOAL_HALF_Z), (max_x, -GOAL_HALF_Z)),
            ];
            for ((ax, az), (bx, bz)) in segments {
                let abx = bx - ax;
                let abz = bz - az;
                let len_sq = (abx * abx + abz * abz).max(0.0001);
                let t = (((self.puck.x - ax) * abx + (self.puck.z - az) * abz) / len_sq).clamp(0.0, 1.0);
                let cx = ax + abx * t;
                let cz = az + abz * t;
                let dx = self.puck.x - cx;
                let dz = self.puck.z - cz;
                let d = dx.hypot(dz);
                if d < PUCK_RADIUS {
                    self.puck.carrier = None;
                    let (nx, nz) = if d > 0.0001 {
                        (dx / d, dz / d)
                    } else if (ax - bx).abs() < 0.001 {
                        (side, 0.0)
                    } else {
                        (0.0, az.signum())
                    };
                    self.puck.x = cx + nx * PUCK_RADIUS;
                    self.puck.z = cz + nz * PUCK_RADIUS;
                    let vn = self.puck.vx * nx + self.puck.vz * nz;
                    if vn < 0.0 {
                        self.puck.vx -= nx * vn * 1.72;
                        self.puck.vz -= nz * vn * 1.72;
                    }
                }
            }
        }

        // Rounded rink boards rebound for puck.
        clamp_rounded_rink(
            &mut self.puck.x,
            &mut self.puck.z,
            &mut self.puck.vx,
            &mut self.puck.vz,
            PUCK_RADIUS,
            0.86,
        );

        // Stick-handle pickup when loose.
        if self.puck.carrier.is_none() {
            let mut best: Option<(usize, f32)> = None;
            for (i, p) in self.players.iter().enumerate() {
                if p.stun > 0.0 || p.pickup_cd > 0.0 {
                    continue;
                }
                let body = BodyProfile::new(p.body_width);
                let stick_x = p.x + p.fx * 0.55;
                let stick_z = p.z + p.fz * 0.55;
                let d = (stick_x - self.puck.x)
                    .hypot(stick_z - self.puck.z)
                    .min((p.x - self.puck.x).hypot(p.z - self.puck.z));
                let reach = (SKATER_RADIUS * body.radius + PUCK_RADIUS + 0.42) * body.reach;
                if d <= reach && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((i, d));
                }
            }
            if let Some((idx, _)) = best {
                let p = &mut self.players[idx];
                self.puck.carrier = Some(p.seat);
                self.puck.last_team = Some(p.team);
                self.puck.last_seat = Some(p.seat);
                p.shoot_lock = 0.12;
            }
        }

        if self.time >= self.limit {
            self.finish();
        }
    }

    fn bot_input(&mut self, seat: u8, _dt: f32) -> Input {
        if self.result.is_some() || self.celebrate > 0.0 {
            return Input::default();
        }
        let Some(me) = self.players.iter().find(|p| p.seat == seat).cloned() else {
            return Input::default();
        };
        if me.stun > 0.0 {
            return Input::default();
        }

        let dir = attack_dir(me.team);
        let enemy_goal_x = dir * GOAL_X;
        let own_goal_x = -dir * GOAL_X;
        let pace = 0.8 + me.skill * 0.2;

        // Goalie logic (rotates after every goal against!).
        if self.is_goalie(&me) {
            if self.puck.carrier == Some(me.seat) {
                // Pass out to an open forward teammate, or clear up ice!
                let has_forward_mate = self.players.iter().any(|q| {
                    q.team == me.team && q.seat != me.seat && (q.x - me.x) * dir > 2.0
                });
                return Input {
                    stick: Stick {
                        x: dir,
                        z: (me.bot_bias * 0.45).clamp(-0.6, 0.6),
                    },
                    crouch: has_forward_mate,
                    fire: !has_forward_mate,
                    ..Default::default()
                };
            }
            let tx = own_goal_x + dir * 1.15;
            let tz = self.puck.z.clamp(-GOAL_HALF_Z * 0.75, GOAL_HALF_Z * 0.75);
            let dx = tx - me.x - me.vx * 0.14;
            let dz = tz - me.z - me.vz * 0.14;
            let d = dx.hypot(dz);
            let stick = if d > 0.25 {
                Stick {
                    x: dx / d * (pace * 0.78),
                    z: dz / d * (pace * 0.78),
                }
            } else {
                Stick::default()
            };
            return Input::from_stick(stick);
        }

        // Carrying the puck: skate into the slot and rip a slapshot!
        if self.puck.carrier == Some(me.seat) {
            // If behind the opponent's goal line, wrap around out front first!
            if me.x * dir > GOAL_X - 0.6 {
                let wrap_z = if me.z >= 0.0 { GOAL_HALF_Z + 1.4 } else { -(GOAL_HALF_Z + 1.4) };
                let tx = enemy_goal_x - dir * 3.5;
                let dx = tx - me.x - me.vx * 0.15;
                let dz = wrap_z - me.z - me.vz * 0.15;
                let d = dx.hypot(dz).max(0.001);
                return Input::from_stick(Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                });
            }

            let opp_goalie_z = self
                .players
                .iter()
                .filter(|p| p.team != me.team)
                .min_by(|a, b| {
                    (a.x - enemy_goal_x)
                        .abs()
                        .total_cmp(&(b.x - enemy_goal_x).abs())
                })
                .map(|p| p.z)
                .unwrap_or(0.0);
            let target_z = if opp_goalie_z >= 0.0 {
                -GOAL_HALF_Z * 0.6
            } else {
                GOAL_HALF_Z * 0.6
            } + me.bot_bias * (1.0 - me.skill * 0.65) * 0.55;

            let dist = (enemy_goal_x - me.x).hypot(target_z - me.z);
            let good_angle = (enemy_goal_x - me.x) * dir > 1.2 && me.z.abs() < 5.6;
            if dist < 11.0 && good_angle {
                let dx = enemy_goal_x - me.x;
                let dz = target_z - me.z;
                let d = dx.hypot(dz).max(0.001);
                return Input {
                    stick: Stick {
                        x: dx / d,
                        z: dz / d,
                    },
                    fire: true,
                    ..Default::default()
                };
            }

            // Skate toward slot.
            let tx = enemy_goal_x - dir * 4.2;
            let tz = target_z;
            let dx = tx - me.x - me.vx * 0.16;
            let dz = tz - me.z - me.vz * 0.16;
            let d = dx.hypot(dz).max(0.001);
            return Input::from_stick(Stick {
                x: dx / d * pace,
                z: dz / d * pace,
            });
        }

        // Teammate has puck: get open on the opposite wing.
        if let Some(cs) = self.puck.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
            && c.team == me.team
        {
            let tx = (c.x + dir * 4.5).clamp(-GOAL_X + 2.0, GOAL_X - 2.0);
            let tz = if c.z >= 0.0 { -4.2 } else { 4.2 };
            let dx = tx - me.x - me.vx * 0.15;
            let dz = tz - me.z - me.vz * 0.15;
            let d = dx.hypot(dz).max(0.001);
            return Input::from_stick(Stick {
                x: dx / d * (pace * 0.85),
                z: dz / d * (pace * 0.85),
            });
        }

        // Defend enemy carrier (body check!) or chase loose puck.
        let (tx, tz, check, poke) = if let Some(cs) = self.puck.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
        {
            let d = (c.x - me.x).hypot(c.z - me.z);
            (
                c.x + c.vx * 0.16,
                c.z + c.vz * 0.16,
                d < 3.2 && me.dash_cd <= 0.0,
                d < 1.9 && me.poke_cd <= 0.0,
            )
        } else {
            (
                (self.puck.x + self.puck.vx * 0.18).clamp(-HALF_X + 1.0, HALF_X - 1.0),
                (self.puck.z + self.puck.vz * 0.18).clamp(-HALF_Z + 1.0, HALF_Z - 1.0),
                false,
                false,
            )
        };

        let dx = tx - me.x - me.vx * 0.14;
        let dz = tz - me.z - me.vz * 0.14;
        let d = dx.hypot(dz).max(0.001);
        Input {
            stick: Stick {
                x: dx / d * pace,
                z: dz / d * pace,
            },
            crouch: check,
            jump: poke,
            ..Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        json!({
            "game": KEY,
            "time": self.time.min(self.limit),
            "limit": self.limit,
            "scores": [self.scores[0], self.scores[1]],
            "banner": self.banner,
            "banner_team": self.banner_team,
            "celebrate": self.celebrate.max(0.0),
            "half_x": HALF_X,
            "half_z": HALF_Z,
            "rally": 0u32,
            "ball": {
                "x": self.puck.x,
                "y": self.puck.y,
                "z": self.puck.z,
                "vx": self.puck.vx,
                "vy": self.puck.vy,
                "vz": self.puck.vz,
                "carrier": self.puck.carrier,
                "last_team": self.puck.last_team,
                "land_x": self.puck.x,
                "land_z": self.puck.z,
            },
            "players": self.players.iter().map(|p| json!({
                "seat": p.seat,
                "team": p.team,
                "x": p.x,
                "y": p.y,
                "z": p.z,
                "vx": p.vx,
                "vz": p.vz,
                "yaw": p.fx.atan2(p.fz),
                "score": p.score,
                "stat_a": p.stat_a,
                "stat_b": p.stat_b,
                "carrying": self.puck.carrier == Some(p.seat),
                "stun": p.stun.max(0.0),
                "dash": p.dash.max(0.0),
                "action": p.action,
                "body_width": p.body_width,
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

    fn run_bots(game: &mut IceHockey, max_secs: f32) {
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
            assert!(game.puck.x.is_finite() && game.puck.z.is_finite());
            for p in &game.players {
                assert!(p.x.is_finite() && p.z.is_finite());
                assert!(p.x.abs() <= HALF_X + 0.01 && p.z.abs() <= HALF_Z + 0.01);
            }
        }
    }

    #[test]
    fn hockey_front_only_goal_blocks_back_shots() {
        let mut game = IceHockey::new(&[Contestant::person(0), Contestant::person(1)], 5);
        game.players[0].x = -5.0;
        game.players[1].x = 5.0;
        // Shoot puck into the BACK of Orange's net from behind GOAL_X!
        game.puck.carrier = None;
        game.puck.x = GOAL_X + CAGE_DEPTH + 0.6;
        game.puck.z = 0.0;
        game.puck.vx = -15.0;
        game.puck.vz = 0.0;
        let mut events = Vec::new();
        for _ in 0..30 {
            game.step(&[], TICK_DT, &mut events);
        }
        assert_eq!(game.scores[0], 0, "cannot score through back of net");

        // Now fire a slapshot straight into the FRONT mouth of Orange's net!
        game.puck.x = GOAL_X - 2.0;
        game.puck.z = 0.0;
        game.puck.vx = 24.0;
        game.puck.vz = 0.0;
        game.puck.shot_speed = 24.0;
        game.puck.last_seat = Some(0);
        for _ in 0..20 {
            game.step(&[], TICK_DT, &mut events);
            if game.scores[0] > 0 {
                break;
            }
        }
        assert_eq!(game.scores[0], 1);
        assert!(events.iter().any(|e| e["kind"] == "hockey_goal"));
    }

    #[test]
    fn hockey_configure_and_1v1_decisive_across_12_seeds() {
        let mut decisive = 0;
        for seed in 1..=12u64 {
            let players = [Contestant::bot(0, 0.72), Contestant::bot(1, 0.72)];
            let mut game = IceHockey::new(&players, seed);
            game.configure(&json!({"seconds": 20.0}));
            assert_eq!(game.snapshot()["limit"], json!(20.0));
            run_bots(&mut game, 21.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), 2);
            if game.scores[0] != game.scores[1] {
                decisive += 1;
            }
        }
        assert!(decisive >= 10, "expected >=10/12 decisive 1v1 hockey duels, got {decisive}");
    }

    #[test]
    fn hockey_4v4_and_5v5_bots_play_cleanly() {
        for count in [8u8, 10u8] {
            let players: Vec<Contestant> = (0..count).map(|s| Contestant::bot(s, 0.65)).collect();
            let mut game = IceHockey::new(&players, 100 + count as u64);
            game.configure(&json!({"seconds": 25.0}));
            run_bots(&mut game, 26.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(game.scores[0] + game.scores[1] > 0, "expected scoring in {count}p hockey");
        }
    }

    #[test]
    fn hockey_passing_and_goalie_rotation_after_goal_against() {
        let players = [
            Contestant::person(0).on_team(0),
            Contestant::person(1).on_team(0),
            Contestant::person(2).on_team(1),
            Contestant::person(3).on_team(1),
        ];
        let mut game = IceHockey::new(&players, 77);
        assert!(game.is_goalie(&game.players[1]), "slot 1 starts as blue goalie");
        assert!(game.is_goalie(&game.players[3]), "slot 1 starts as orange goalie");

        // Passing: seat 0 carries puck and presses crouch (RMB/Shift) -> passes to teammate seat 1.
        game.puck.carrier = Some(0);
        game.players[0].x = -2.0;
        game.players[0].z = 0.0;
        game.players[1].x = 4.0;
        game.players[1].z = 1.0;
        let mut events = Vec::new();
        game.step(&[(0, Input { stick: Stick { x: 1.0, z: 0.0 }, crouch: true, ..Default::default() })], TICK_DT, &mut events);
        assert!(events.iter().any(|e| e["kind"] == "hockey_pass" && e["seat"] == 0 && e["target"] == 1),
            "carrying skater pressing crouch must emit hockey_pass to teammate");
        assert!(game.puck.carrier.is_none() && game.puck.vx > 8.0, "pass launches puck toward teammate");

        // Goalie rotation: when Blue scores on Orange, Orange rotates goalie from seat 3 to seat 2!
        game.score_goal(0, &mut events);
        assert!(game.is_goalie(&game.players[2]), "conceding team (orange) rotates goalie to slot 0");
        assert!(!game.is_goalie(&game.players[3]), "former orange goalie rotates out");
        assert!(game.is_goalie(&game.players[1]), "scoring team (blue) keeps its goalie");
    }
}
