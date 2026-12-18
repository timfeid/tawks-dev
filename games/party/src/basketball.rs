//! Street Basketball: fast arcade hoops with automatic bouncing dribbles,
//! rim-rattling slam dunks, true parabolic 2- and 3-pointers, live backboard
//! rebounds, aerial jump blocks, crossovers, and steals.

use std::cmp::Ordering;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "basketball";
pub const LIMIT: f32 = 210.0;
pub const HALF_X: f32 = 13.0;
pub const HALF_Z: f32 = 8.0;
pub const HOOP_X: f32 = 11.4;
pub const HOOP_Y: f32 = 3.25;
pub const THREE_PT_RADIUS: f32 = 6.2;
pub const DUNK_RADIUS: f32 = 2.6;
pub const BALL_RADIUS: f32 = 0.26;

const PLAYER_RADIUS: f32 = 0.46;
const MAX_SPEED: f32 = 7.0;
const CARRY_SPEED_MULT: f32 = 0.98;
const ACCEL: f32 = 28.0;
const DRAG: f32 = 5.6;
const GRAVITY: f32 = 15.0;
const PLAYER_GRAVITY: f32 = 18.0;
const JUMP_VY: f32 = 8.1;
const CELEBRATE_SECS: f32 = 1.25;
const DASH_DURATION: f32 = 0.24;
const DASH_COOLDOWN: f32 = 1.45;
const PUSH_RADIUS: f32 = 3.25;
const PUSH_FORCE: f32 = 11.5;
const PUSH_STUN: f32 = 0.42;
const PUSH_COOLDOWN: f32 = 1.90;
const PASS_SPEED: f32 = 16.5;
const STEAL_STUN: f32 = 0.45;
const STEAL_GRACE: f32 = 0.92;
const DUNK_DURATION: f32 = 0.28;

#[derive(Clone, Debug)]
pub struct BasketBall {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub carrier: Option<u8>,
    pub last_team: Option<u8>,
    pub last_seat: Option<u8>,
    pub land_x: f32,
    pub land_z: f32,
    dribble_phase: f32,
    steal_grace: f32,
    shot_active: bool,
    shot_team: u8,
    shot_seat: u8,
    shot_points: u32,
    shot_swish: bool,
    shot_target_x: f32,
    pass_active: bool,
    pass_team: u8,
    pass_target: Option<u8>,
}

impl BasketBall {
    fn tipoff() -> Self {
        Self {
            x: 0.0,
            y: 3.1,
            z: 0.0,
            vx: 0.0,
            vy: 1.5,
            vz: 0.0,
            carrier: None,
            last_team: None,
            last_seat: None,
            land_x: 0.0,
            land_z: 0.0,
            dribble_phase: 0.0,
            steal_grace: 0.0,
            shot_active: false,
            shot_team: 0,
            shot_seat: 0,
            shot_points: 2,
            shot_swish: false,
            shot_target_x: HOOP_X,
            pass_active: false,
            pass_team: 0,
            pass_target: None,
        }
    }

    fn update_landing(&mut self) {
        if self.carrier.is_some() {
            self.land_x = self.x;
            self.land_z = self.z;
            return;
        }
        if self.shot_active {
            self.land_x = self.shot_target_x;
            self.land_z = 0.0;
            return;
        }
        let h = (self.y - BALL_RADIUS).max(0.0);
        let disc = (self.vy * self.vy + 2.0 * GRAVITY * h).max(0.0);
        let t = ((self.vy + disc.sqrt()) / GRAVITY).max(0.0);
        self.land_x = (self.x + self.vx * t).clamp(-HALF_X + 0.5, HALF_X - 0.5);
        self.land_z = (self.z + self.vz * t).clamp(-HALF_Z + 0.5, HALF_Z - 0.5);
    }
}

#[derive(Clone, Debug)]
pub struct Hooper {
    pub seat: u8,
    pub team: u8,
    slot: usize,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub fx: f32,
    pub fz: f32,
    pub score: u32,
    pub stat_a: u32, // dunks + 3-pointers made
    pub stat_b: u32, // steals + blocks
    pub stun: f32,
    pub dash: f32,
    dash_cd: f32,
    pickup_cd: f32,
    shoot_lock: f32,
    dunk_t: f32,
    dunk_start_x: f32,
    dunk_start_z: f32,
    pub action: u32,
    pub body_width: f32,
    skill: f32,
    bot_bias: f32,
}

pub struct StreetBasketball {
    pub players: Vec<Hooper>,
    pub ball: BasketBall,
    pub scores: [u32; 2],
    pub time: f32,
    pub limit: f32,
    pub banner: Option<String>,
    pub banner_team: Option<u8>,
    pub celebrate: f32,
    team_counts: [usize; 2],
    last_scored_team: Option<u8>,
    rng: StdRng,
    result: Option<Vec<Vec<u8>>>,
}

fn attack_dir(team: u8) -> f32 {
    if team == 0 { 1.0 } else { -1.0 }
}

fn target_hoop_x(team: u8) -> f32 {
    attack_dir(team) * HOOP_X
}

fn court_slot(team: u8, slot: usize, count: usize) -> (f32, f32) {
    let dir = attack_dir(team);
    let (ax, az) = if count <= 1 {
        (-2.6, 0.0)
    } else {
        match slot {
            0 => (-2.4, 0.0),
            1 => (-6.5, 0.0),
            2 => (-4.5, -3.6),
            3 => (-4.5, 3.6),
            _ => (-8.0, if slot % 2 == 0 { -2.2 } else { 2.2 }),
        }
    };
    (ax * dir, az)
}

impl StreetBasketball {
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
                let (x, z) = court_slot(team, slot, team_counts[team as usize]);
                Hooper {
                    seat: c.seat,
                    team,
                    slot,
                    x,
                    y: 0.0,
                    z,
                    vx: 0.0,
                    vy: 0.0,
                    vz: 0.0,
                    fx: attack_dir(team),
                    fz: 0.0,
                    score: 0,
                    stat_a: 0,
                    stat_b: 0,
                    stun: 0.0,
                    dash: 0.0,
                    dash_cd: 0.0,
                    pickup_cd: 0.0,
                    shoot_lock: 0.0,
                    dunk_t: 0.0,
                    dunk_start_x: x,
                    dunk_start_z: z,
                    action: 0,
                    body_width: BodyProfile::new(c.body_width).width,
                    skill: c.skill.clamp(0.0, 1.0),
                    bot_bias: rng.random_range(-0.9..0.9),
                }
            })
            .collect();

        let mut game = Self {
            players,
            ball: BasketBall::tipoff(),
            scores: [0, 0],
            time: 0.0,
            limit: LIMIT,
            banner: None,
            banner_team: None,
            celebrate: 0.0,
            team_counts,
            last_scored_team: None,
            rng,
            result: None,
        };
        game.nudge_tipoff();
        game
    }

    fn score_cap(&self) -> u32 {
        if self.limit <= 30.0 { 9 } else { 21 }
    }

    fn nudge_tipoff(&mut self) {
        self.ball.x = self.rng.random_range(-0.6..0.6);
        self.ball.z = self.rng.random_range(-0.7..0.7);
        self.ball.vx = self.rng.random_range(-1.2..1.2);
        self.ball.vz = self.rng.random_range(-1.2..1.2);
        self.ball.update_landing();
    }

    fn reset_possession(&mut self) {
        self.ball = BasketBall::tipoff();
        for p in &mut self.players {
            let (x, z) = court_slot(p.team, p.slot, self.team_counts[p.team as usize]);
            p.x = x;
            p.y = 0.0;
            p.z = z;
            p.vx = 0.0;
            p.vy = 0.0;
            p.vz = 0.0;
            p.fx = attack_dir(p.team);
            p.fz = 0.0;
            p.stun = 0.0;
            p.dash = 0.0;
            p.dash_cd = 0.0;
            p.pickup_cd = 0.0;
            p.dunk_t = 0.0;
        }
        // Inbound to conceding team's point guard for snappy authentic streetball flow!
        if let Some(scored) = self.last_scored_team {
            let inbound_team = 1 - scored;
            if let Some(pg) = self
                .players
                .iter()
                .find(|p| p.team == inbound_team && p.slot == 0)
            {
                self.ball.carrier = Some(pg.seat);
                self.ball.last_team = Some(inbound_team);
                self.ball.last_seat = Some(pg.seat);
                self.ball.x = pg.x;
                self.ball.y = 0.8;
                self.ball.z = pg.z;
            }
        } else {
            self.nudge_tipoff();
        }
        self.banner = None;
        self.banner_team = None;
        self.ball.update_landing();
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

    fn award_bucket(
        &mut self,
        team: u8,
        seat: u8,
        points: u32,
        is_dunk: bool,
        swish: bool,
        events: &mut Vec<Value>,
    ) {
        self.scores[team as usize] += points;
        self.last_scored_team = Some(team);
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            p.score += points;
            if is_dunk || points == 3 {
                p.stat_a += 1;
            }
        }
        let hx = target_hoop_x(team);
        self.ball.carrier = None;
        self.ball.shot_active = false;
        self.ball.pass_active = false;
        self.ball.pass_target = None;
        self.ball.x = hx;
        self.ball.y = HOOP_Y - 0.25;
        self.ball.z = 0.0;
        self.ball.vx = 0.0;
        self.ball.vy = -3.2;
        self.ball.vz = 0.0;

        self.banner = Some(if is_dunk {
            "SLAM DUNK! +2".to_string()
        } else if points == 3 {
            "3-POINTER! +3".to_string()
        } else {
            "BUCKET! +2".to_string()
        });
        self.banner_team = Some(team);
        self.celebrate = CELEBRATE_SECS;

        if is_dunk {
            events.push(json!({
                "kind": "bball_dunk",
                "team": team,
                "seat": seat,
                "x": hx,
                "z": 0.0,
            }));
        }
        events.push(json!({
            "kind": "bball_score",
            "team": team,
            "seat": seat,
            "points": points,
            "swish": swish,
            "x": hx,
            "z": 0.0,
        }));

        if self.scores[team as usize] >= self.score_cap() {
            self.finish();
        }
    }
}

impl Bout for StreetBasketball {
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
            "hoop_x": HOOP_X,
            "hoop_y": HOOP_Y,
            "three_pt_radius": THREE_PT_RADIUS,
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
            self.ball.y = (self.ball.y + self.ball.vy * dt).max(BALL_RADIUS);
            self.ball.vy -= GRAVITY * dt;
            if self.ball.y <= BALL_RADIUS {
                self.ball.vy = -self.ball.vy * 0.55;
            }
            for p in &mut self.players {
                if p.y > 0.0 || p.vy > 0.0 {
                    p.y = (p.y + p.vy * dt).max(0.0);
                    p.vy -= PLAYER_GRAVITY * dt;
                }
            }
            if self.celebrate <= 0.0 {
                self.reset_possession();
            }
            if self.time >= self.limit {
                self.finish();
            }
            return;
        }

        self.ball.steal_grace = (self.ball.steal_grace - dt).max(0.0);
        let carrier_seat = self.ball.carrier;
        let carrier_info = carrier_seat.and_then(|s| {
            self.players
                .iter()
                .find(|p| p.seat == s)
                .map(|p| (p.seat, p.team, p.x, p.z, p.dunk_t > 0.0))
        });

        let mut shoot_req: Option<usize> = None;
        let mut pass_req: Option<(usize, f32, f32)> = None;
        let mut push_req: Option<usize> = None;
        let mut completed_dunk: Option<(u8, u8)> = None;

        // 1. Update players.
        for idx in 0..self.players.len() {
            let seat = self.players[idx].seat;
            let input = inputs
                .iter()
                .find(|(s, _)| *s == seat)
                .map(|(_, inp)| *inp)
                .unwrap_or_default();
            let stick = input.stick.clamped();
            let p = &mut self.players[idx];
            let body = BodyProfile::new(p.body_width);

            p.stun = (p.stun - dt).max(0.0);
            p.dash = (p.dash - dt).max(0.0);
            p.dash_cd = (p.dash_cd - dt).max(0.0);
            p.pickup_cd = (p.pickup_cd - dt).max(0.0);
            p.shoot_lock = (p.shoot_lock - dt).max(0.0);

            let is_carrier = carrier_seat == Some(p.seat);

            // Handle in-progress slam dunk leap!
            if p.dunk_t > 0.0 {
                p.dunk_t -= dt;
                let progress = (1.0 - (p.dunk_t / DUNK_DURATION).clamp(0.0, 1.0)).clamp(0.0, 1.0);
                let hx = target_hoop_x(p.team);
                let rim_x = hx - attack_dir(p.team) * 0.55;
                p.x = p.dunk_start_x + (rim_x - p.dunk_start_x) * progress;
                p.z = p.dunk_start_z * (1.0 - progress);
                p.y = (progress * std::f32::consts::PI).sin() * 2.55;
                p.fx = attack_dir(p.team);
                p.fz = 0.0;
                if p.dunk_t <= 0.0 {
                    p.dunk_t = 0.0;
                    p.vy = -2.0;
                    completed_dunk = Some((p.team, p.seat));
                }
                continue;
            }

            if p.stun <= 0.0 {
                let slen = stick.x.hypot(stick.z);
                if slen > 0.12 {
                    p.fx = stick.x / slen;
                    p.fz = stick.z / slen;
                }

                // Space: Chest Pass to a teammate while carrying (when you have teammates),
                // or Jump for blocks & rebounds otherwise!
                if input.jump {
                    if is_carrier && self.team_counts[p.team as usize] > 1 {
                        let (ax, az) = if slen > 0.12 {
                            (stick.x / slen, stick.z / slen)
                        } else {
                            (p.fx, p.fz)
                        };
                        pass_req = Some((idx, ax, az));
                    } else if p.y <= 0.01 {
                        p.vy = JUMP_VY;
                    }
                }

                // Shoot / Dunk while carrying (locked briefly after a steal/pickup so spamming
                // left-click on defense never accidentally fires an instant 3-pointer!).
                if input.fire && is_carrier && p.shoot_lock <= 0.0 {
                    shoot_req = Some(idx);
                }

                // Right-click / Shift while carrying: Clear-Out Push-Off knocking nearby
                // defenders away! While defending: Steal Lunge.
                let fire_steal = input.fire
                    && !is_carrier
                    && carrier_info.is_some_and(|(_, ct, cx, cz, dunking)| {
                        !dunking && ct != p.team && (p.x - cx).hypot(p.z - cz) < 3.8
                    });
                if is_carrier && input.crouch && p.dash_cd <= 0.0 {
                    let (dx, dz) = if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    p.fx = dx;
                    p.fz = dz;
                    p.dash = 0.16;
                    p.dash_cd = PUSH_COOLDOWN;
                    p.vx = dx * 8.6 * body.speed;
                    p.vz = dz * 8.6 * body.speed;
                    p.action = p.action.wrapping_add(1);
                    push_req = Some(idx);
                } else if !is_carrier && (input.crouch || fire_steal) && p.dash_cd <= 0.0 {
                    let (dx, dz) = if fire_steal {
                        if let Some((_, _, cx, cz, _)) = carrier_info {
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
                    p.dash = DASH_DURATION;
                    p.dash_cd = DASH_COOLDOWN;
                    p.vx = dx * 10.8 * body.speed;
                    p.vz = dz * 10.8 * body.speed;
                    p.action = p.action.wrapping_add(1);
                }

                if p.dash <= 0.0 {
                    let drag = (-DRAG * dt).exp();
                    p.vx = (p.vx + stick.x * ACCEL * body.acceleration * dt) * drag;
                    p.vz = (p.vz + stick.z * ACCEL * body.acceleration * dt) * drag;
                    let cap = MAX_SPEED * body.speed * if is_carrier { CARRY_SPEED_MULT } else { 1.0 };
                    let sp = p.vx.hypot(p.vz);
                    if sp > cap {
                        p.vx *= cap / sp;
                        p.vz *= cap / sp;
                    }
                } else {
                    let drag = (-2.0 * dt).exp();
                    p.vx *= drag;
                    p.vz *= drag;
                }
            } else {
                let drag = (-4.5 * dt).exp();
                p.vx *= drag;
                p.vz *= drag;
            }

            p.x += p.vx * dt;
            p.z += p.vz * dt;
            if p.y > 0.0 || p.vy > 0.0 {
                p.y += p.vy * dt;
                p.vy -= PLAYER_GRAVITY * dt;
                if p.y <= 0.0 {
                    p.y = 0.0;
                    p.vy = 0.0;
                }
            }
            let pr = PLAYER_RADIUS * body.radius;
            p.x = p.x.clamp(-HALF_X + pr, HALF_X - pr);
            p.z = p.z.clamp(-HALF_Z + pr, HALF_Z - pr);
        }

        // Complete slam dunk!
        if let Some((team, seat)) = completed_dunk {
            self.award_bucket(team, seat, 2, true, true, events);
            if self.time >= self.limit && self.result.is_none() {
                self.finish();
            }
            return;
        }

        // 1b. Process carrier Clear-Out Push-Off (knocks away all nearby defenders!).
        if let Some(idx) = push_req {
            let seat = self.players[idx].seat;
            let team = self.players[idx].team;
            let px = self.players[idx].x;
            let pz = self.players[idx].z;
            let mut hits = 0u32;
            for (j, q) in self.players.iter_mut().enumerate() {
                if j == idx || q.team == team {
                    continue;
                }
                let dx = q.x - px;
                let dz = q.z - pz;
                let dist = dx.hypot(dz);
                if dist <= PUSH_RADIUS {
                    let (nx, nz) = if dist > 0.001 {
                        (dx / dist, dz / dist)
                    } else {
                        (attack_dir(team), 0.0)
                    };
                    let pb = BodyProfile::new(q.body_width);
                    let falloff = (1.0 - (dist / PUSH_RADIUS) * 0.25).clamp(0.75, 1.0);
                    let inv_mass = (1.0 / pb.mass.max(0.65)).clamp(0.7, 1.25);
                    q.vx = nx * PUSH_FORCE * falloff * inv_mass;
                    q.vz = nz * PUSH_FORCE * falloff * inv_mass;
                    q.vy = q.vy.max(2.6);
                    q.dash = 0.0;
                    q.stun = q.stun.max(PUSH_STUN * pb.stun);
                    hits += 1;
                }
            }
            self.ball.steal_grace = self.ball.steal_grace.max(0.45);
            events.push(json!({
                "kind": "bball_push",
                "seat": seat,
                "team": team,
                "x": px,
                "z": pz,
                "hits": hits,
            }));
        }

        // 2. Player collisions & steal lunges.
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
                let min_d = PLAYER_RADIUS * (pa.radius + pb.radius);
                if dist < min_d && dist > 0.0001 && p.dunk_t <= 0.0 && q.dunk_t <= 0.0 {
                    let nx = dx / dist;
                    let nz = dz / dist;
                    let overlap = min_d - dist;
                    let tm = pa.mass + pb.mass;
                    p.x -= nx * overlap * pb.mass / tm;
                    p.z -= nz * overlap * pb.mass / tm;
                    q.x += nx * overlap * pa.mass / tm;
                    q.z += nz * overlap * pa.mass / tm;
                }

                if p.team != q.team && self.ball.steal_grace <= 0.0 {
                    // Steal from opponent carrier (cannot steal mid-dunk or during pickup grace).
                    if p.dash > 0.0
                        && self.ball.carrier == Some(q.seat)
                        && q.dunk_t <= 0.0
                        && dist < 1.18 * pa.reach
                    {
                        self.ball.carrier = Some(p.seat);
                        self.ball.steal_grace = STEAL_GRACE;
                        self.ball.last_team = Some(p.team);
                        self.ball.last_seat = Some(p.seat);
                        p.shoot_lock = 0.60;
                        q.stun = STEAL_STUN * pb.stun;
                        q.pickup_cd = 0.7;
                        p.stat_b += 1;
                        p.score += 1;
                        events.push(json!({
                            "kind": "bball_steal",
                            "seat": p.seat,
                            "victim": q.seat,
                            "x": q.x,
                            "z": q.z,
                        }));
                    } else if q.dash > 0.0
                        && self.ball.carrier == Some(p.seat)
                        && p.dunk_t <= 0.0
                        && dist < 1.18 * pb.reach
                    {
                        self.ball.carrier = Some(q.seat);
                        self.ball.steal_grace = STEAL_GRACE;
                        self.ball.last_team = Some(q.team);
                        self.ball.last_seat = Some(q.seat);
                        q.shoot_lock = 0.60;
                        p.stun = STEAL_STUN * pa.stun;
                        p.pickup_cd = 0.7;
                        q.stat_b += 1;
                        q.score += 1;
                        events.push(json!({
                            "kind": "bball_steal",
                            "seat": q.seat,
                            "victim": p.seat,
                            "x": p.x,
                            "z": p.z,
                        }));
                    }
                }
            }
        }

        // 3. Process shoot / dunk OR chest pass request.
        if let Some(idx) = shoot_req {
            let seat = self.players[idx].seat;
            if self.ball.carrier == Some(seat) && self.players[idx].dunk_t <= 0.0 {
                let team = self.players[idx].team;
                let px = self.players[idx].x;
                let py = self.players[idx].y;
                let pz = self.players[idx].z;
                let hx = target_hoop_x(team);
                let dist = (px - hx).hypot(pz);

                if dist <= DUNK_RADIUS {
                    // Start slam dunk leap!
                    let p = &mut self.players[idx];
                    p.dunk_t = DUNK_DURATION;
                    p.dunk_start_x = px;
                    p.dunk_start_z = pz;
                    p.action = p.action.wrapping_add(1);
                } else {
                    // Parabolic jump shot!
                    let is_three = dist > THREE_PT_RADIUS;
                    let closest_def = self
                        .players
                        .iter()
                        .filter(|q| q.team != team)
                        .map(|q| ((q.x - px).hypot(q.z - pz), q.y > 0.45))
                        .min_by(|a, b| a.0.total_cmp(&b.0));

                    let mut miss_prob = if dist > 13.5 {
                        0.78 + ((dist - 13.5) * 0.04).min(0.16)
                    } else if dist > 10.8 {
                        0.34
                    } else if is_three {
                        0.12
                    } else {
                        0.05
                    };
                    if let Some((dd, jumping)) = closest_def
                        && dd < 2.1
                    {
                        miss_prob += (2.1 - dd) * 0.16 + if jumping { 0.20 } else { 0.0 };
                    }
                    miss_prob = miss_prob.clamp(0.03, 0.94);
                    let swish = !self.rng.random_bool(miss_prob as f64);

                    let (tx, tz) = if swish {
                        (hx, 0.0)
                    } else {
                        let ang = self.rng.random_range(0.0..std::f32::consts::TAU);
                        let off = self.rng.random_range(0.42..0.62);
                        (hx + ang.cos() * off, ang.sin() * off)
                    };

                    let sx = px;
                    let sy = py + 1.6;
                    let sz = pz;
                    let flight_t = (0.58 + dist * 0.045).clamp(0.58, 1.15);

                    self.ball.carrier = None;
                    self.ball.x = sx;
                    self.ball.y = sy;
                    self.ball.z = sz;
                    self.ball.vx = (tx - sx) / flight_t;
                    self.ball.vz = (tz - sz) / flight_t;
                    self.ball.vy = (HOOP_Y - sy + 0.5 * GRAVITY * flight_t * flight_t) / flight_t;
                    self.ball.shot_active = true;
                    self.ball.shot_team = team;
                    self.ball.shot_seat = seat;
                    self.ball.shot_points = if is_three { 3 } else { 2 };
                    self.ball.shot_swish = swish;
                    self.ball.shot_target_x = hx;
                    self.ball.last_team = Some(team);
                    self.ball.last_seat = Some(seat);

                    let p = &mut self.players[idx];
                    p.pickup_cd = 0.4;
                    if p.y <= 0.01 {
                        p.vy = 4.4;
                    }
                    p.fx = (hx - px) / dist.max(0.001);
                    p.fz = -pz / dist.max(0.001);
                    p.action = p.action.wrapping_add(1);
                }
            }
        } else if let Some((idx, ax, az)) = pass_req {
            let seat = self.players[idx].seat;
            if self.ball.carrier == Some(seat) && self.players[idx].dunk_t <= 0.0 {
                let team = self.players[idx].team;
                let px = self.players[idx].x;
                let py = self.players[idx].y;
                let pz = self.players[idx].z;
                let hx = target_hoop_x(team);

                // Pick best open teammate matching aim/movement direction.
                let mut best_tm: Option<(usize, f32)> = None;
                for (j, tm) in self.players.iter().enumerate() {
                    if tm.team != team || tm.seat == seat || tm.stun > 0.0 {
                        continue;
                    }
                    let rx = tm.x - px;
                    let rz = tm.z - pz;
                    let dist = rx.hypot(rz).max(0.001);
                    let dot = (rx / dist) * ax + (rz / dist) * az;
                    let nearest_enemy = self
                        .players
                        .iter()
                        .filter(|e| e.team != team)
                        .map(|e| (e.x - tm.x).hypot(e.z - tm.z))
                        .fold(f32::INFINITY, f32::min)
                        .min(6.0);
                    let closer_to_hoop = ((px - hx).hypot(pz) - (tm.x - hx).hypot(tm.z)) * 0.25;
                    let score = dot * 5.0 + nearest_enemy * 0.45 + closer_to_hoop - dist * 0.06;
                    if best_tm.is_none_or(|(_, bs)| score > bs) {
                        best_tm = Some((j, score));
                    }
                }

                if let Some((ti, _)) = best_tm {
                    let tm_seat = self.players[ti].seat;
                    let raw_dist = (self.players[ti].x - px).hypot(self.players[ti].z - pz).max(1.0);
                    let flight_t = (raw_dist / PASS_SPEED).clamp(0.18, 0.55);
                    let tx = (self.players[ti].x + self.players[ti].vx * flight_t * 0.55)
                        .clamp(-HALF_X + 0.8, HALF_X - 0.8);
                    let tz = (self.players[ti].z + self.players[ti].vz * flight_t * 0.55)
                        .clamp(-HALF_Z + 0.8, HALF_Z - 0.8);
                    let sy = py + 1.15;

                    self.ball.carrier = None;
                    self.ball.shot_active = false;
                    self.ball.pass_active = true;
                    self.ball.pass_team = team;
                    self.ball.pass_target = Some(tm_seat);
                    self.ball.x = px;
                    self.ball.y = sy;
                    self.ball.z = pz;
                    self.ball.vx = (tx - px) / flight_t;
                    self.ball.vz = (tz - pz) / flight_t;
                    self.ball.vy = (1.15 - sy + 0.5 * GRAVITY * flight_t * flight_t) / flight_t;
                    self.ball.last_team = Some(team);
                    self.ball.last_seat = Some(seat);

                    let d_aim = (tx - px).hypot(tz - pz).max(0.001);
                    let p = &mut self.players[idx];
                    p.pickup_cd = 0.45;
                    p.fx = (tx - px) / d_aim;
                    p.fz = (tz - pz) / d_aim;
                    p.action = p.action.wrapping_add(1);

                    events.push(json!({
                        "kind": "bball_pass",
                        "seat": seat,
                        "team": team,
                        "target": tm_seat,
                        "x": px,
                        "z": pz,
                    }));
                }
            }
        }

        // 4. Ball update (dribble vs shot flight / rebound).
        if let Some(cseat) = self.ball.carrier {
            if let Some(p) = self.players.iter().find(|p| p.seat == cseat) {
                if p.dunk_t > 0.0 {
                    // Held high above rim during dunk!
                    self.ball.x = p.x + p.fx * 0.45;
                    self.ball.y = p.y + 1.25;
                    self.ball.z = p.z;
                    self.ball.vx = p.vx;
                    self.ball.vy = 0.0;
                    self.ball.vz = p.vz;
                } else {
                    self.ball.dribble_phase += dt * 7.8;
                    let bounce_y = 0.3 + self.ball.dribble_phase.sin().abs() * 0.8;
                    self.ball.x = p.x + p.fx * 0.55 - p.fz * 0.28;
                    self.ball.z = p.z + p.fz * 0.55 + p.fx * 0.28;
                    self.ball.y = p.y + bounce_y;
                    self.ball.vx = p.vx;
                    self.ball.vy = 0.0;
                    self.ball.vz = p.vz;
                }
            } else {
                self.ball.carrier = None;
            }
        } else {
            let prev_y = self.ball.y;
            self.ball.x += self.ball.vx * dt;
            self.ball.z += self.ball.vz * dt;
            self.ball.y += self.ball.vy * dt;
            self.ball.vy -= GRAVITY * dt;

            // Jump block check by defending players!
            if self.ball.shot_active && self.ball.vy > -1.5 {
                let mut blocker: Option<usize> = None;
                for (i, p) in self.players.iter().enumerate() {
                    if p.team == self.ball.shot_team || p.y < 0.65 || p.stun > 0.0 {
                        continue;
                    }
                    let d3 = ((p.x - self.ball.x).powi(2)
                        + (p.y + 1.15 - self.ball.y).powi(2)
                        + (p.z - self.ball.z).powi(2))
                    .sqrt();
                    if d3 < 0.85 * BodyProfile::new(p.body_width).reach {
                        blocker = Some(i);
                        break;
                    }
                }
                if let Some(bi) = blocker {
                    let p = &mut self.players[bi];
                    self.ball.shot_active = false;
                    self.ball.vx = attack_dir(p.team) * 7.5;
                    self.ball.vy = 3.2;
                    self.ball.vz = self.rng.random_range(-4.0..4.0);
                    p.stat_b += 1;
                    p.score += 1;
                    p.action = p.action.wrapping_add(1);
                    events.push(json!({
                        "kind": "bball_block",
                        "seat": p.seat,
                        "x": self.ball.x,
                        "y": self.ball.y,
                        "z": self.ball.z,
                    }));
                }
            }

            // Rim check on descending shot!
            if self.ball.shot_active && self.ball.vy < 0.0 && prev_y >= HOOP_Y - 0.15 && self.ball.y <= HOOP_Y + 0.25 {
                let hx = self.ball.shot_target_x;
                let hd = (self.ball.x - hx).hypot(self.ball.z);
                if hd < 0.9 {
                    if self.ball.shot_swish || hd < 0.36 {
                        let team = self.ball.shot_team;
                        let seat = self.ball.shot_seat;
                        let pts = self.ball.shot_points;
                        let swish = self.ball.shot_swish;
                        self.award_bucket(team, seat, pts, false, swish, events);
                        if self.time >= self.limit && self.result.is_none() {
                            self.finish();
                        }
                        return;
                    } else {
                        // Clank off rim into live rebound!
                        self.ball.shot_active = false;
                        let out_dir = -hx.signum();
                        self.ball.vx = out_dir * self.rng.random_range(3.6..6.2);
                        self.ball.vy = self.rng.random_range(4.2..6.0);
                        self.ball.vz = self.rng.random_range(-4.2..4.2);
                        events.push(json!({
                            "kind": "bball_rim",
                            "x": hx,
                            "y": HOOP_Y,
                            "z": 0.0,
                        }));
                    }
                }
            }

            // Backboard bounce.
            if self.ball.x.abs() > HOOP_X + 0.42
                && self.ball.z.abs() < 1.3
                && self.ball.y > 2.6
                && self.ball.y < 4.5
            {
                self.ball.x = self.ball.x.signum() * (HOOP_X + 0.42);
                self.ball.vx = -self.ball.vx * 0.62;
                self.ball.shot_active = false;
            }

            // Floor & court boundary bounces.
            if self.ball.y <= BALL_RADIUS {
                self.ball.y = BALL_RADIUS;
                self.ball.shot_active = false;
                self.ball.pass_active = false;
                self.ball.pass_target = None;
                if self.ball.vy.abs() > 1.0 {
                    self.ball.vy = -self.ball.vy * 0.72;
                } else {
                    self.ball.vy = 0.0;
                }
                self.ball.vx *= (-1.8 * dt).exp();
                self.ball.vz *= (-1.8 * dt).exp();
            }
            if self.ball.x.abs() > HALF_X - BALL_RADIUS {
                self.ball.x = self.ball.x.signum() * (HALF_X - BALL_RADIUS);
                self.ball.vx = -self.ball.vx * 0.74;
                self.ball.shot_active = false;
            }
            if self.ball.z.abs() > HALF_Z - BALL_RADIUS {
                self.ball.z = self.ball.z.signum() * (HALF_Z - BALL_RADIUS);
                self.ball.vz = -self.ball.vz * 0.74;
            }

            // Live rebound / pass catch / loose pickup when not mid-shot.
            if !self.ball.shot_active {
                let mut best: Option<(usize, f32)> = None;
                for (i, p) in self.players.iter().enumerate() {
                    if p.stun > 0.0 || p.pickup_cd > 0.0 {
                        continue;
                    }
                    let body = BodyProfile::new(p.body_width);
                    let hd = (p.x - self.ball.x).hypot(p.z - self.ball.z);
                    let vd = (p.y + 0.95 - self.ball.y).abs();
                    let friendly_pass = self.ball.pass_active && p.team == self.ball.pass_team;
                    let reach = if friendly_pass { 1.65 } else { 1.08 } * body.reach;
                    let max_vd = if friendly_pass { 1.65 } else { 1.35 };
                    if hd <= reach && vd <= max_vd {
                        let pass_bonus = if self.ball.pass_active && self.ball.pass_target == Some(p.seat) {
                            -0.75
                        } else if friendly_pass {
                            -0.40
                        } else {
                            0.0
                        };
                        let score_d = hd + vd * 0.4 + pass_bonus;
                        if best.is_none_or(|(_, bd)| score_d < bd) {
                            best = Some((i, score_d));
                        }
                    }
                }
                if let Some((idx, _)) = best {
                    let was_friendly_pass = self.ball.pass_active
                        && self.players[idx].team == self.ball.pass_team;
                    let p = &mut self.players[idx];
                    self.ball.carrier = Some(p.seat);
                    self.ball.pass_active = false;
                    self.ball.pass_target = None;
                    self.ball.steal_grace = STEAL_GRACE;
                    self.ball.last_team = Some(p.team);
                    self.ball.last_seat = Some(p.seat);
                    p.shoot_lock = if was_friendly_pass { 0.12 } else { 0.20 };
                }
            }
        }

        self.ball.update_landing();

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
        if me.stun > 0.0 || me.dunk_t > 0.0 {
            return Input::default();
        }

        let dir = attack_dir(me.team);
        let hx = target_hoop_x(me.team);
        let pace = 0.8 + me.skill * 0.2;

        // Carrying the ball: drive for a dunk or pull up for an open 3!
        if self.ball.carrier == Some(me.seat) {
            let dist_hoop = (hx - me.x).hypot(me.z);
            let nearest_def = self
                .players
                .iter()
                .filter(|p| p.team != me.team)
                .map(|p| (p.x - me.x).hypot(p.z - me.z))
                .fold(f32::INFINITY, f32::min);

            // Slam dunk!
            if dist_hoop <= DUNK_RADIUS + 0.15 {
                return Input {
                    stick: Stick { x: dir, z: 0.0 },
                    fire: true,
                    ..Default::default()
                };
            }
            // Pull up for an open 3-pointer, mid-range jumper, or pressured shot past half-court!
            let want_three = me.bot_bias > -0.35 && dist_hoop > THREE_PT_RADIUS + 0.15 && dist_hoop < 9.2 && nearest_def > 1.3;
            let want_mid = dist_hoop < 6.8 && nearest_def > 0.9;
            let pressured_pullup = (me.x * dir) > 1.0 && dist_hoop < 9.6 && nearest_def < 2.1;
            if want_three || want_mid || pressured_pullup {
                let dx = hx - me.x;
                let dz = -me.z;
                let d = dx.hypot(dz).max(0.001);
                return Input {
                    stick: Stick { x: dx / d, z: dz / d },
                    fire: true,
                    ..Default::default()
                };
            }

            // Drive toward the paint; crossover if defender is close!
            let lane_z = if nearest_def < 2.8 {
                (me.z + if me.bot_bias >= 0.0 { 2.5 } else { -2.5 }).clamp(-HALF_Z + 1.4, HALF_Z - 1.4)
            } else {
                me.z * 0.4
            };
            let dx = hx - me.x;
            let dz = lane_z - me.z;
            let d = dx.hypot(dz).max(0.001);
            return Input {
                stick: Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                },
                crouch: nearest_def < 2.6 && me.dash_cd <= 0.0,
                ..Default::default()
            };
        }

        // Teammate carrying: space the floor around the 3-point arc.
        if let Some(cs) = self.ball.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
            && c.team == me.team
        {
            let tx = (hx - dir * 5.2).clamp(-HALF_X + 1.5, HALF_X - 1.5);
            let tz = if me.slot % 2 == 0 { -4.8 } else { 4.8 };
            let dx = tx - me.x;
            let dz = tz - me.z;
            let d = dx.hypot(dz).max(0.001);
            return Input::from_stick(Stick {
                x: dx / d * (pace * 0.8),
                z: dz / d * (pace * 0.8),
            });
        }

        // Defending enemy carrier!
        if let Some(cs) = self.ball.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
        {
            let own_hx = -dir * HOOP_X;
            let guard_x = c.x * 0.78 + own_hx * 0.22;
            let guard_z = c.z * 0.85;
            let dx = guard_x - me.x;
            let dz = guard_z - me.z;
            let d = dx.hypot(dz).max(0.001);
            let dist_c = (c.x - me.x).hypot(c.z - me.z);
            return Input {
                stick: Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                },
                crouch: dist_c < 2.5 && me.dash_cd <= 0.0,
                jump: c.dunk_t > 0.0 && dist_c < 2.2,
                ..Default::default()
            };
        }

        // Ball airborne or loose: race to landing / rebound spot and jump!
        let dx = self.ball.land_x - me.x;
        let dz = self.ball.land_z - me.z;
        let d = dx.hypot(dz).max(0.001);
        let jump_block = self.ball.shot_active
            && self.ball.shot_team != me.team
            && (self.ball.x - me.x).hypot(self.ball.z - me.z) < 2.2
            && self.ball.y > 1.6;
        let jump_rebound = !self.ball.shot_active
            && (self.ball.x - me.x).hypot(self.ball.z - me.z) < 1.8
            && self.ball.y > 1.4;
        Input {
            stick: Stick {
                x: dx / d * pace,
                z: dz / d * pace,
            },
            jump: jump_block || jump_rebound,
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
                "x": self.ball.x,
                "y": self.ball.y,
                "z": self.ball.z,
                "vx": self.ball.vx,
                "vy": self.ball.vy,
                "vz": self.ball.vz,
                "carrier": self.ball.carrier,
                "last_team": self.ball.last_team,
                "land_x": self.ball.land_x,
                "land_z": self.ball.land_z,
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
                "carrying": self.ball.carrier == Some(p.seat),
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

    fn run_bots(game: &mut StreetBasketball, max_secs: f32) {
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
            assert!(game.ball.x.is_finite() && game.ball.y.is_finite() && game.ball.z.is_finite());
            for p in &game.players {
                assert!(p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
                assert!(p.x.abs() <= HALF_X + 0.01 && p.z.abs() <= HALF_Z + 0.01);
            }
        }
    }

    #[test]
    fn basketball_slam_dunk_awards_two_and_emits_events() {
        let mut game = StreetBasketball::new(&[Contestant::person(0), Contestant::person(1)], 3);
        game.players[0].x = HOOP_X - 1.5;
        game.players[0].z = 0.0;
        game.players[1].x = -8.0;
        game.ball.carrier = Some(0);
        let mut events = Vec::new();
        game.step(
            &[(
                0,
                Input {
                    fire: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        for _ in 0..30 {
            game.step(&[], TICK_DT, &mut events);
            if game.scores[0] >= 2 {
                break;
            }
        }
        assert_eq!(game.scores[0], 2);
        assert!(events.iter().any(|e| e["kind"] == "bball_dunk"));
        assert!(events.iter().any(|e| e["kind"] == "bball_score" && e["points"] == 2));
    }

    #[test]
    fn basketball_three_pointer_awards_three() {
        let mut game = StreetBasketball::new(&[Contestant::person(0), Contestant::person(1)], 11);
        game.players[0].x = HOOP_X - 7.4;
        game.players[0].z = 0.0;
        game.players[1].x = -10.0;
        game.ball.carrier = Some(0);
        let mut events = Vec::new();
        game.step(
            &[(
                0,
                Input {
                    fire: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        // Force swish in case of tiny random miss so test is deterministic.
        game.ball.shot_swish = true;
        for _ in 0..100 {
            game.step(&[], TICK_DT, &mut events);
            if game.scores[0] > 0 {
                break;
            }
        }
        assert_eq!(game.scores[0], 3);
        assert!(events.iter().any(|e| e["kind"] == "bball_score" && e["points"] == 3));
    }

    #[test]
    fn basketball_1v1_duels_decisive_across_12_seeds() {
        let mut decisive = 0;
        for seed in 1..=12u64 {
            let players = [Contestant::bot(0, 0.72), Contestant::bot(1, 0.72)];
            let mut game = StreetBasketball::new(&players, seed);
            game.configure(&json!({"seconds": 20.0}));
            assert_eq!(game.snapshot()["limit"], json!(20.0));
            run_bots(&mut game, 21.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), 2);
            if game.scores[0] != game.scores[1] {
                decisive += 1;
            }
        }
        assert!(decisive >= 10, "expected >=10/12 decisive 1v1 basketball duels, got {decisive}");
    }

    #[test]
    fn basketball_4v4_and_5v5_bots_play_cleanly() {
        for count in [8u8, 10u8] {
            let players: Vec<Contestant> = (0..count).map(|s| Contestant::bot(s, 0.65)).collect();
            let mut game = StreetBasketball::new(&players, 200 + count as u64);
            game.configure(&json!({"seconds": 25.0}));
            run_bots(&mut game, 26.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(game.scores[0] + game.scores[1] > 0, "expected scoring in {count}p basketball");
        }
    }

    #[test]
    fn basketball_steal_spam_does_not_immediately_fire_a_three() {
        let players = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
        let mut game = StreetBasketball::new(&players, 99);
        game.players[0].x = 0.0;
        game.players[0].z = 0.0;
        game.players[1].x = 0.9;
        game.players[1].z = 0.0;
        game.ball.carrier = Some(1);
        game.ball.steal_grace = 0.0;
        let mut events = Vec::new();
        // Spam fire on defense to steal the ball, then keep spamming fire for the next 0.35 s:
        // steal must succeed AND shoot_lock must prevent immediately launching a 3-pointer!
        for _ in 0..20 {
            game.step(&[(0, Input { fire: true, ..Default::default() })], TICK_DT, &mut events);
        }
        assert!(events.iter().any(|e| e["kind"] == "bball_steal" && e["seat"] == 0), "steal succeeded");
        assert_eq!(game.ball.carrier, Some(0), "stealer keeps possession instead of immediately chucking a 3");
        assert!(!game.ball.shot_active, "no accidental instant shot during post-steal lockout");
    }

    #[test]
    fn basketball_right_click_push_knocks_nearby_defenders_away() {
        let players = [
            Contestant::person(0).on_team(0),
            Contestant::person(1).on_team(1),
            Contestant::person(2).on_team(1),
        ];
        let mut game = StreetBasketball::new(&players, 42);
        game.players[0].x = 0.0;
        game.players[0].z = 0.0;
        game.players[1].x = 1.4;
        game.players[1].z = 0.0;
        game.players[2].x = 0.0;
        game.players[2].z = -2.0;
        game.ball.carrier = Some(0);
        let mut events = Vec::new();
        game.step(
            &[(0, Input { crouch: true, ..Default::default() })],
            TICK_DT,
            &mut events,
        );
        assert!(
            events.iter().any(|e| e["kind"] == "bball_push" && e["seat"] == 0 && e["hits"] == 2),
            "push-off knocks both nearby defenders: {events:?}"
        );
        assert!(game.players[1].vx > 6.0 && game.players[1].stun > 0.2);
        assert!(game.players[2].vz < -6.0 && game.players[2].stun > 0.2);
    }

    #[test]
    fn basketball_space_passes_to_teammate_and_jumps_in_1v1() {
        // 2v2: Space while carrying passes to teammate cleanly.
        let players = [
            Contestant::person(0).on_team(0),
            Contestant::person(1).on_team(0),
            Contestant::person(2).on_team(1),
            Contestant::person(3).on_team(1),
        ];
        let mut game = StreetBasketball::new(&players, 7);
        game.players[0].x = -2.0;
        game.players[0].z = 0.0;
        game.players[1].x = 3.5;
        game.players[1].z = 0.0;
        game.players[2].x = -8.0;
        game.players[2].z = 6.0;
        game.players[3].x = -8.0;
        game.players[3].z = -6.0;
        game.ball.carrier = Some(0);
        let mut events = Vec::new();
        game.step(
            &[(0, Input { stick: Stick { x: 1.0, z: 0.0 }, jump: true, ..Default::default() })],
            TICK_DT,
            &mut events,
        );
        assert!(events.iter().any(|e| e["kind"] == "bball_pass" && e["seat"] == 0 && e["target"] == 1));
        for _ in 0..40 {
            game.step(&[], TICK_DT, &mut events);
            if game.ball.carrier == Some(1) {
                break;
            }
        }
        assert_eq!(game.ball.carrier, Some(1), "teammate catches the chest pass");

        // 1v1: Space while carrying still jumps because there are no teammates.
        let mut duel = StreetBasketball::new(&[Contestant::person(0), Contestant::person(1)], 7);
        duel.ball.carrier = Some(0);
        duel.step(&[(0, Input { jump: true, ..Default::default() })], TICK_DT, &mut events);
        assert!(duel.players[0].vy > 5.0);
        assert_eq!(duel.ball.carrier, Some(0));
    }
}
