//! Arcade Volleyball: floaty high-arc rallies over the net with exact landing
//! prediction, stick-aimed volleys, jump-powered net spikes, diving saves, and
//! smart court-covering bots.

use std::cmp::Ordering;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "volleyball";
pub const LIMIT: f32 = 210.0;
pub const HALF_X: f32 = 11.0;
pub const HALF_Z: f32 = 7.0;
pub const NET_HEIGHT: f32 = 2.35;
pub const BALL_RADIUS: f32 = 0.48;

const PLAYER_RADIUS: f32 = 0.46;
const NET_MARGIN: f32 = 0.55;
const MAX_SPEED: f32 = 7.4;
const ACCEL: f32 = 34.0;
const DRAG: f32 = 5.8;
const GRAVITY: f32 = 14.5;
const PLAYER_GRAVITY: f32 = 18.5;
const JUMP_VY: f32 = 8.4;
const CELEBRATE_SECS: f32 = 0.85;
const DIVE_DURATION: f32 = 0.30;
const DIVE_COOLDOWN: f32 = 1.10;
const DIVE_SPEED: f32 = 12.6;

#[derive(Clone, Debug)]
pub struct VolleyBall {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub last_team: Option<u8>,
    pub last_seat: Option<u8>,
    pub land_x: f32,
    pub land_z: f32,
    hit_grace: f32,
    last_was_spike: bool,
}

impl VolleyBall {
    fn new() -> Self {
        Self {
            x: 0.0,
            y: 3.4,
            z: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            last_team: None,
            last_seat: None,
            land_x: 0.0,
            land_z: 0.0,
            hit_grace: 0.0,
            last_was_spike: false,
        }
    }

    /// Exact quadratic floor landing prediction (with single wall-bounce fold).
    fn predict_landing(&mut self, half_x: f32, half_z: f32) {
        let h = (self.y - BALL_RADIUS).max(0.0);
        let disc = (self.vy * self.vy + 2.0 * GRAVITY * h).max(0.0);
        let t = ((self.vy + disc.sqrt()) / GRAVITY).max(0.0);

        let max_x = half_x - BALL_RADIUS;
        let max_z = half_z - BALL_RADIUS;
        let mut lx = self.x + self.vx * t;
        let mut lz = self.z + self.vz * t;

        if lx > max_x {
            lx = max_x - (lx - max_x) * 0.65;
        } else if lx < -max_x {
            lx = -max_x + (-max_x - lx) * 0.65;
        }
        if lz > max_z {
            lz = max_z - (lz - max_z) * 0.65;
        } else if lz < -max_z {
            lz = -max_z + (-max_z - lz) * 0.65;
        }
        self.land_x = lx.clamp(-max_x, max_x);
        self.land_z = lz.clamp(-max_z, max_z);
    }
}

#[derive(Clone, Debug)]
pub struct VolleyPlayer {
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
    pub stat_a: u32, // spikes
    pub stat_b: u32, // diving saves
    pub stun: f32,
    pub dash: f32,
    dash_cd: f32,
    hit_cd: f32,
    pub action: u32,
    pub body_width: f32,
    skill: f32,
    bot_bias: f32,
}

pub struct ArcadeVolleyball {
    pub players: Vec<VolleyPlayer>,
    pub ball: VolleyBall,
    pub scores: [u32; 2],
    pub rally: u32,
    pub time: f32,
    pub limit: f32,
    pub half_x: f32,
    pub half_z: f32,
    pub banner: Option<String>,
    pub banner_team: Option<u8>,
    pub celebrate: f32,
    serve_team: u8,
    team_counts: [usize; 2],
    rng: StdRng,
    result: Option<Vec<Vec<u8>>>,
}

fn court_dims(max_team: usize) -> (f32, f32) {
    match max_team {
        0 | 1 => (8.2, 5.2),
        2 => (9.5, 6.0),
        _ => (HALF_X, HALF_Z),
    }
}

fn net_dir(team: u8) -> f32 {
    if team == 0 { 1.0 } else { -1.0 }
}

fn court_slot(team: u8, slot: usize, count: usize, half_x: f32, half_z: f32) -> (f32, f32) {
    let side = if team == 0 { -1.0 } else { 1.0 };
    let (ax, az) = if count <= 1 {
        (half_x * 0.48, 0.0)
    } else {
        match slot {
            0 => (half_x * 0.31, -half_z * 0.36),
            1 => (half_x * 0.62, half_z * 0.34),
            2 => (half_x * 0.31, half_z * 0.36),
            3 => (half_x * 0.62, -half_z * 0.34),
            _ => (half_x * 0.76, 0.0),
        }
    };
    (side * ax, az)
}

fn clamp_player_side(p: &mut VolleyPlayer, radius: f32, half_x: f32, half_z: f32) {
    if p.team == 0 {
        p.x = p.x.clamp(-half_x + radius, -NET_MARGIN);
    } else {
        p.x = p.x.clamp(NET_MARGIN, half_x - radius);
    }
    p.z = p.z.clamp(-half_z + radius, half_z - radius);
}

impl ArcadeVolleyball {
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

        let max_team = team_counts[0].max(team_counts[1]);
        let (half_x, half_z) = court_dims(max_team);

        let players = contestants
            .iter()
            .zip(teams)
            .map(|(c, (team, slot))| {
                let (x, z) = court_slot(team, slot, team_counts[team as usize], half_x, half_z);
                VolleyPlayer {
                    seat: c.seat,
                    team,
                    slot,
                    x,
                    y: 0.0,
                    z,
                    vx: 0.0,
                    vy: 0.0,
                    vz: 0.0,
                    fx: net_dir(team),
                    fz: 0.0,
                    score: 0,
                    stat_a: 0,
                    stat_b: 0,
                    stun: 0.0,
                    dash: 0.0,
                    dash_cd: 0.0,
                    hit_cd: 0.0,
                    action: 0,
                    body_width: BodyProfile::new(c.body_width).width,
                    skill: c.skill.clamp(0.0, 1.0),
                    bot_bias: rng.random_range(-1.0..1.0),
                }
            })
            .collect();

        let serve_team = rng.random_range(0..2) as u8;
        let mut game = Self {
            players,
            ball: VolleyBall::new(),
            scores: [0, 0],
            rally: 0,
            time: 0.0,
            limit: LIMIT,
            half_x,
            half_z,
            banner: None,
            banner_team: None,
            celebrate: 0.0,
            serve_team,
            team_counts,
            rng,
            result: None,
        };
        game.launch_serve();
        game
    }

    fn max_team(&self) -> usize {
        self.team_counts[0].max(self.team_counts[1])
    }

    fn solo_speed_mult(&self) -> f32 {
        match self.max_team() {
            0 | 1 => 1.15,
            2 => 1.06,
            _ => 1.0,
        }
    }

    fn score_cap(&self) -> u32 {
        if self.limit <= 30.0 { 3 } else { 7 }
    }

    fn launch_serve(&mut self) {
        let from_side = if self.serve_team == 0 { -1.0 } else { 1.0 };
        let to_side = -from_side;
        let sx = from_side * (self.half_x * 0.24);
        let sy = 3.2;
        let sz = self.rng.random_range(-(self.half_z * 0.24)..(self.half_z * 0.24));

        let tx = to_side * self.rng.random_range((self.half_x * 0.36)..(self.half_x * 0.68));
        let tz = self.rng.random_range(-(self.half_z * 0.50)..(self.half_z * 0.50));
        let flight_t = if self.max_team() <= 1 { 1.32 } else { 1.18 };

        self.ball.x = sx;
        self.ball.y = sy;
        self.ball.z = sz;
        self.ball.vx = (tx - sx) / flight_t;
        self.ball.vz = (tz - sz) / flight_t;
        self.ball.vy = (BALL_RADIUS - sy + 0.5 * GRAVITY * flight_t * flight_t) / flight_t;
        self.ball.last_team = Some(self.serve_team);
        self.ball.last_seat = self
            .players
            .iter()
            .find(|p| p.team == self.serve_team)
            .map(|p| p.seat);
        self.ball.hit_grace = 0.25;
        self.ball.last_was_spike = false;
        self.ball.predict_landing(self.half_x, self.half_z);
        self.rally = 0;
    }

    fn reset_serve(&mut self) {
        for p in &mut self.players {
            let (x, z) = court_slot(
                p.team,
                p.slot,
                self.team_counts[p.team as usize],
                self.half_x,
                self.half_z,
            );
            p.x = x;
            p.y = 0.0;
            p.z = z;
            p.vx = 0.0;
            p.vy = 0.0;
            p.vz = 0.0;
            p.fx = net_dir(p.team);
            p.fz = 0.0;
            p.stun = 0.0;
            p.dash = 0.0;
            p.dash_cd = 0.0;
            p.hit_cd = 0.0;
        }
        self.banner = None;
        self.banner_team = None;
        self.launch_serve();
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

    fn score_point(&mut self, scoring_team: u8, events: &mut Vec<Value>) {
        self.scores[scoring_team as usize] += 1;
        self.serve_team = scoring_team;
        let scorer_seat = self
            .ball
            .last_seat
            .filter(|&s| {
                self.players
                    .iter()
                    .any(|p| p.seat == s && p.team == scoring_team)
            })
            .or_else(|| {
                self.players
                    .iter()
                    .find(|p| p.team == scoring_team)
                    .map(|p| p.seat)
            });

        if let Some(seat) = scorer_seat
            && let Some(p) = self.players.iter_mut().find(|p| p.seat == seat)
        {
            p.score += 2;
        }

        let spike_pt = self.ball.last_was_spike && self.ball.last_team == Some(scoring_team);
        self.banner = Some(if spike_pt {
            "SPIKE POINT!".to_string()
        } else {
            "POINT!".to_string()
        });
        self.banner_team = Some(scoring_team);
        self.celebrate = CELEBRATE_SECS;
        events.push(json!({
            "kind": "vball_point",
            "team": scoring_team,
            "seat": scorer_seat,
            "x": self.ball.x,
            "z": self.ball.z,
            "rally": self.rally,
        }));

        if self.scores[scoring_team as usize] >= self.score_cap() {
            self.finish();
        }
    }

    /// Computes exact ballistic velocity to send ball to `(tx, tz)` clearing the net.
    fn aim_shot(&mut self, tx: f32, tz: f32, flight_t: f32, min_net_clearance: f32) {
        let sx = self.ball.x;
        let sy = self.ball.y.max(0.8);
        let sz = self.ball.z;
        let mut t = flight_t.max(0.32);

        // If crossing the net (x = 0), ensure flight time T gives enough arc height at x = 0
        // while still landing EXACTLY at (tx, BALL_RADIUS, tz)!
        if sx * tx < 0.0 {
            let f = (-sx / (tx - sx)).clamp(0.05, 0.95);
            let linear_y = sy * (1.0 - f) + BALL_RADIUS * f;
            let need_y = NET_HEIGHT + BALL_RADIUS * 0.55 + min_net_clearance;
            if linear_y < need_y {
                let denom = (0.5 * GRAVITY * f * (1.0 - f)).max(0.05);
                let t_min = ((need_y - linear_y) / denom).sqrt();
                t = t.max(t_min);
            }
        }

        let vx = (tx - sx) / t;
        let vz = (tz - sz) / t;
        let vy = (BALL_RADIUS - sy + 0.5 * GRAVITY * t * t) / t;

        self.ball.vx = vx;
        self.ball.vy = vy;
        self.ball.vz = vz;
        self.ball.predict_landing(self.half_x, self.half_z);
    }
}

impl Bout for ArcadeVolleyball {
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
            "half_x": self.half_x,
            "half_z": self.half_z,
            "net_height": NET_HEIGHT,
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
        let half_x = self.half_x;
        let half_z = self.half_z;
        let speed_mult = self.solo_speed_mult();

        if self.celebrate > 0.0 {
            self.celebrate -= dt;
            self.ball.vx *= (-4.0 * dt).exp();
            self.ball.vz *= (-4.0 * dt).exp();
            self.ball.x = (self.ball.x + self.ball.vx * dt).clamp(-half_x + BALL_RADIUS, half_x - BALL_RADIUS);
            self.ball.z = (self.ball.z + self.ball.vz * dt).clamp(-half_z + BALL_RADIUS, half_z - BALL_RADIUS);
            self.ball.y = BALL_RADIUS;
            for p in &mut self.players {
                if p.y > 0.0 || p.vy > 0.0 {
                    p.y = (p.y + p.vy * dt).max(0.0);
                    p.vy -= PLAYER_GRAVITY * dt;
                }
            }
            if self.celebrate <= 0.0 {
                self.reset_serve();
            }
            if self.time >= self.limit {
                self.finish();
            }
            return;
        }

        self.ball.hit_grace = (self.ball.hit_grace - dt).max(0.0);

        let mut player_inputs: Vec<(Stick, bool, bool)> = Vec::with_capacity(self.players.len());

        // 1. Update players.
        for idx in 0..self.players.len() {
            let seat = self.players[idx].seat;
            let input = inputs
                .iter()
                .find(|(s, _)| *s == seat)
                .map(|(_, inp)| *inp)
                .unwrap_or_default();
            let stick = input.stick.clamped();
            player_inputs.push((stick, input.fire, input.jump));

            let p = &mut self.players[idx];
            let body = BodyProfile::new(p.body_width);

            p.stun = (p.stun - dt).max(0.0);
            p.dash = (p.dash - dt).max(0.0);
            p.dash_cd = (p.dash_cd - dt).max(0.0);
            p.hit_cd = (p.hit_cd - dt).max(0.0);

            let slen = stick.x.hypot(stick.z);
            if slen > 0.12 {
                p.fx = stick.x / slen;
                p.fz = stick.z / slen;
            }

            // Jump (for power spikes!).
            if input.jump && p.y <= 0.01 && p.dash <= 0.0 {
                p.vy = JUMP_VY;
            }

            // Diving save burst (`crouch`)!
            if input.crouch && p.dash_cd <= 0.0 && p.y <= 0.15 {
                let (dx, dz) = if slen > 0.12 {
                    (stick.x / slen, stick.z / slen)
                } else {
                    let rx = self.ball.land_x - p.x;
                    let rz = self.ball.land_z - p.z;
                    let d = rx.hypot(rz).max(0.001);
                    (rx / d, rz / d)
                };
                p.fx = dx;
                p.fz = dz;
                p.dash = DIVE_DURATION;
                p.dash_cd = DIVE_COOLDOWN;
                p.vx = dx * DIVE_SPEED * speed_mult * body.speed;
                p.vz = dz * DIVE_SPEED * speed_mult * body.speed;
                p.action = p.action.wrapping_add(1);
                events.push(json!({
                    "kind": "vball_dive",
                    "seat": p.seat,
                    "x": p.x,
                    "z": p.z,
                }));
            }

            if p.dash <= 0.0 {
                let drag = (-DRAG * dt).exp();
                p.vx = (p.vx + stick.x * ACCEL * speed_mult * body.acceleration * dt) * drag;
                p.vz = (p.vz + stick.z * ACCEL * speed_mult * body.acceleration * dt) * drag;
                let cap = MAX_SPEED * speed_mult * body.speed;
                let sp = p.vx.hypot(p.vz);
                if sp > cap {
                    p.vx *= cap / sp;
                    p.vz *= cap / sp;
                }
            } else {
                let drag = (-2.2 * dt).exp();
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
            clamp_player_side(p, PLAYER_RADIUS * body.radius, half_x, half_z);
        }

        // Teammate separation on same side.
        for a in 0..self.players.len() {
            for b in a + 1..self.players.len() {
                if self.players[a].team != self.players[b].team {
                    continue;
                }
                let (left, right) = self.players.split_at_mut(b);
                let p = &mut left[a];
                let q = &mut right[0];
                let pa = BodyProfile::new(p.body_width);
                let pb = BodyProfile::new(q.body_width);
                let dx = q.x - p.x;
                let dz = q.z - p.z;
                let d = dx.hypot(dz);
                let min_d = PLAYER_RADIUS * (pa.radius + pb.radius);
                if d < min_d && d > 0.0001 {
                    let nx = dx / d;
                    let nz = dz / d;
                    let ov = (min_d - d) * 0.5;
                    p.x -= nx * ov;
                    p.z -= nz * ov;
                    q.x += nx * ov;
                    q.z += nz * ov;
                    clamp_player_side(p, PLAYER_RADIUS * pa.radius, half_x, half_z);
                    clamp_player_side(q, PLAYER_RADIUS * pb.radius, half_x, half_z);
                }
            }
        }

        // 2. Ball integration, net & wall bounces.
        let prev_x = self.ball.x;
        self.ball.x += self.ball.vx * dt;
        self.ball.z += self.ball.vz * dt;
        self.ball.y += self.ball.vy * dt;
        self.ball.vy -= GRAVITY * dt;

        // Net collision at x = 0.0.
        if (prev_x < 0.0 && self.ball.x >= 0.0) || (prev_x > 0.0 && self.ball.x <= 0.0) {
            if self.ball.y < NET_HEIGHT + BALL_RADIUS * 0.5 {
                if self.ball.y >= NET_HEIGHT - 0.18 {
                    // Net-cord clip!
                    self.ball.vx *= 0.65;
                    self.ball.vy = self.ball.vy.max(1.8);
                } else {
                    self.ball.x = if prev_x < 0.0 { -BALL_RADIUS } else { BALL_RADIUS };
                    self.ball.vx = -self.ball.vx * 0.45;
                }
            }
        }

        // Court walls.
        if self.ball.x.abs() > half_x - BALL_RADIUS {
            self.ball.x = self.ball.x.signum() * (half_x - BALL_RADIUS);
            self.ball.vx = -self.ball.vx * 0.65;
        }
        if self.ball.z.abs() > half_z - BALL_RADIUS {
            self.ball.z = self.ball.z.signum() * (half_z - BALL_RADIUS);
            self.ball.vz = -self.ball.vz * 0.65;
        }

        // 3. Player volley / spike / diving-save contact check!
        if self.ball.hit_grace <= 0.0 {
            let mut hit_candidate: Option<(usize, bool, f32)> = None;
            let spike_zone_x = (half_x * 0.42).max(3.4);
            for (i, p) in self.players.iter().enumerate() {
                if p.hit_cd > 0.0 {
                    continue;
                }
                // Only hit ball when it is on or near your side of the net.
                let on_my_side = (p.team == 0 && self.ball.x <= 0.4)
                    || (p.team == 1 && self.ball.x >= -0.4);
                if !on_my_side {
                    continue;
                }
                let (_, fire, jump) = player_inputs[i];
                let body = BodyProfile::new(p.body_width);
                let hd = (p.x - self.ball.x).hypot(p.z - self.ball.z);

                let can_spike = (fire && (p.y > 0.45 || jump))
                    && p.x.abs() < spike_zone_x
                    && hd <= 2.25 * body.reach
                    && self.ball.y >= 1.15
                    && self.ball.y <= p.y + 2.5;

                let active_volley = fire && hd <= 1.75 * body.reach && self.ball.y <= p.y + 2.25;
                let diving_save = p.dash > 0.0 && hd <= 2.05 * body.reach && self.ball.y <= 2.10;
                let auto_touch = hd <= 0.92 * body.reach && self.ball.y <= 1.70;

                if can_spike || active_volley || diving_save || auto_touch {
                    if hit_candidate.is_none_or(|(_, _, bd)| hd < bd) {
                        hit_candidate = Some((i, can_spike, hd));
                    }
                }
            }

            if let Some((idx, is_spike, _)) = hit_candidate {
                let (stick, _, _) = player_inputs[idx];
                let p_team = self.players[idx].team;
                let p_seat = self.players[idx].seat;
                let p_z = self.players[idx].z;
                let was_dive = self.players[idx].dash > 0.0;
                let opp_sign = net_dir(p_team);
                let solo_mode = self.max_team() <= 1;

                let base_depth = half_x * 0.52;
                let depth_span = half_x * 0.40;
                let near_x = (half_x * 0.16).max(1.3);
                let tx = (opp_sign * base_depth + stick.x * depth_span)
                    .clamp(
                        if opp_sign > 0.0 { near_x } else { -(half_x - 0.8) },
                        if opp_sign > 0.0 { half_x - 0.8 } else { -near_x },
                    );
                let tz = (p_z * 0.2 + stick.z * (half_z * 0.82)).clamp(-half_z + 0.75, half_z - 0.75);

                let rally_ramp = if solo_mode { 0.08 } else { 0.06 };
                let rally_scale = (1.0 - (self.rally as f32 * rally_ramp).min(0.46)).max(0.54);
                let (flight_t, clear) = if is_spike {
                    // Punchy downward spike that wins rallies when placed well, while still dive-diggable!
                    let base = if solo_mode {
                        self.rng.random_range(0.52..0.64)
                    } else {
                        self.rng.random_range(0.56..0.70)
                    };
                    ((base * rally_scale).max(0.42), 0.12)
                } else {
                    // Readable arcade volley early in the rally, heating up cleanly on longer exchanges!
                    let base = if solo_mode {
                        self.rng.random_range(0.84..0.98)
                    } else {
                        self.rng.random_range(0.84..1.02)
                    };
                    ((base * rally_scale).max(0.50), 0.24)
                };

                self.aim_shot(tx, tz, flight_t, clear);
                self.rally += 1;
                self.ball.last_team = Some(p_team);
                self.ball.last_seat = Some(p_seat);
                self.ball.hit_grace = 0.16;
                self.ball.last_was_spike = is_spike;

                let p = &mut self.players[idx];
                p.hit_cd = 0.28;
                p.action = p.action.wrapping_add(1);
                if is_spike {
                    p.stat_a += 1;
                    p.score += 1;
                    events.push(json!({
                        "kind": "vball_spike",
                        "seat": p_seat,
                        "team": p_team,
                        "x": self.ball.x,
                        "y": self.ball.y,
                        "z": self.ball.z,
                        "rally": self.rally,
                    }));
                } else {
                    if was_dive {
                        p.stat_b += 1;
                        p.score += 1;
                    }
                    events.push(json!({
                        "kind": "vball_hit",
                        "seat": p_seat,
                        "team": p_team,
                        "x": self.ball.x,
                        "y": self.ball.y,
                        "z": self.ball.z,
                        "rally": self.rally,
                    }));
                }
            }
        }

        // 4. Floor touch -> Point!
        if self.ball.y <= BALL_RADIUS {
            self.ball.y = BALL_RADIUS;
            let scoring_team = if self.ball.x < 0.0 { 1 } else { 0 };
            self.score_point(scoring_team, events);
            if self.time >= self.limit && self.result.is_none() {
                self.finish();
            }
            return;
        }

        self.ball.predict_landing(half_x, half_z);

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

        let half_x = self.half_x;
        let half_z = self.half_z;
        let side = if me.team == 0 { -1.0 } else { 1.0 };
        let opp_sign = -side;
        let pace = if self.max_team() <= 1 {
            0.40 + me.skill * 0.18
        } else {
            0.56 + me.skill * 0.22
        };

        let landing_on_my_side = (me.team == 0 && self.ball.land_x < 0.0)
            || (me.team == 1 && self.ball.land_x >= 0.0);

        // Realistic bot read-error: spikes and fast deep rallies are harder to read!
        let err_mag = (1.0 - me.skill)
            * (0.58 + self.rally as f32 * 0.62 + if self.ball.last_was_spike { 1.65 } else { 0.0 });
        let hash_ang = ((self.rally as f32 * 2.399) + me.seat as f32 * 1.7 + me.bot_bias * 3.1).sin();
        let hash_ang2 = ((self.rally as f32 * 1.618) + me.seat as f32 * 2.9 - me.bot_bias * 2.7).cos();
        let read_x = (self.ball.land_x + hash_ang * err_mag)
            .clamp(if me.team == 0 { -half_x + 0.6 } else { NET_MARGIN }, if me.team == 0 { -NET_MARGIN } else { half_x - 0.6 });
        let read_z = (self.ball.land_z + hash_ang2 * err_mag).clamp(-half_z + 0.6, half_z - 0.6);

        // Pick an open target on the opponent's side (scaled to court size, with natural imperfection).
        let near_c = half_x * 0.24;
        let far_c = half_x * 0.80;
        let wide_c = half_z * 0.74;
        let corners = [
            (opp_sign * near_c, -wide_c),
            (opp_sign * near_c, wide_c),
            (opp_sign * far_c, -wide_c),
            (opp_sign * far_c, wide_c),
            (opp_sign * (half_x * 0.52), 0.0),
        ];
        let (raw_tx, raw_tz) = corners
            .into_iter()
            .max_by(|&(ax, az), &(bx, bz)| {
                let da = self
                    .players
                    .iter()
                    .filter(|p| p.team != me.team)
                    .map(|p| (p.x - ax).hypot(p.z - az))
                    .fold(f32::INFINITY, f32::min);
                let db = self
                    .players
                    .iter()
                    .filter(|p| p.team != me.team)
                    .map(|p| (p.x - bx).hypot(p.z - bz))
                    .fold(f32::INFINITY, f32::min);
                da.total_cmp(&db)
            })
            .unwrap_or((opp_sign * far_c, wide_c));
        let aim_soften = (1.0 - me.skill) * 0.20;
        let target_x = raw_tx * (1.0 - aim_soften) + opp_sign * (half_x * 0.50) * aim_soften;
        let target_z = raw_tz * (1.0 - aim_soften);

        if landing_on_my_side {
            // Am I the closest teammate to the landing spot?
            let my_dist = (me.x - self.ball.land_x).hypot(me.z - self.ball.land_z);
            let is_primary = self
                .players
                .iter()
                .filter(|p| p.team == me.team && p.seat != me.seat)
                .all(|tm| (tm.x - self.ball.land_x).hypot(tm.z - self.ball.land_z) >= my_dist - 0.15);

            if is_primary {
                let near_net = self.ball.land_x.abs() < (half_x * 0.40).max(3.2);
                let dist_ball_2d = (me.x - self.ball.x).hypot(me.z - self.ball.z);

                // If right at the landing spot and ball is coming down, aim at the open zone!
                if dist_ball_2d < 1.95 && self.ball.y < 3.1 {
                    let aim_x = ((target_x - opp_sign * (half_x * 0.52)) / (half_x * 0.40)).clamp(-1.0, 1.0);
                    let aim_z = ((target_z - me.z * 0.2) / (half_z * 0.82)).clamp(-1.0, 1.0);
                    let want_spike = near_net && self.ball.y > 1.35 && self.ball.vy < 1.5;
                    return Input {
                        stick: Stick { x: aim_x, z: aim_z },
                        fire: true,
                        jump: want_spike,
                        ..Default::default()
                    };
                }

                // Sprint toward perceived landing spot; dive if far and ball is dropping low!
                let dx = read_x - me.x;
                let dz = read_z - me.z;
                let d = dx.hypot(dz).max(0.001);
                let need_dive = self.ball.vy < 0.0
                    && self.ball.y < 1.6
                    && d > 2.0
                    && d < 3.6
                    && me.dash_cd <= 0.0;
                return Input {
                    stick: Stick {
                        x: dx / d * pace,
                        z: dz / d * pace,
                    },
                    crouch: need_dive,
                    ..Default::default()
                };
            }
        }

        // Otherwise hold home formation spot ready for the next shot!
        let (hx, hz) = court_slot(me.team, me.slot, self.team_counts[me.team as usize], half_x, half_z);
        let dx = hx - me.x;
        let dz = hz + me.bot_bias * 0.4 - me.z;
        let d = dx.hypot(dz);
        if d > 0.35 {
            Input::from_stick(Stick {
                x: dx / d * (pace * 0.75),
                z: dz / d * (pace * 0.75),
            })
        } else {
            Input::default()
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
            "half_x": self.half_x,
            "half_z": self.half_z,
            "rally": self.rally,
            "ball": {
                "x": self.ball.x,
                "y": self.ball.y,
                "z": self.ball.z,
                "vx": self.ball.vx,
                "vy": self.ball.vy,
                "vz": self.ball.vz,
                "carrier": Option::<u8>::None,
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
                "carrying": false,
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

    fn run_bots(game: &mut ArcadeVolleyball, max_secs: f32) {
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
            assert!(game.ball.land_x.is_finite() && game.ball.land_z.is_finite());
            for p in &game.players {
                assert!(p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
                if p.team == 0 {
                    assert!(p.x >= -HALF_X - 0.01 && p.x <= -NET_MARGIN + 0.01);
                } else {
                    assert!(p.x >= NET_MARGIN - 0.01 && p.x <= HALF_X + 0.01);
                }
            }
        }
    }

    #[test]
    fn volleyball_landing_prediction_and_spike_scoring() {
        let mut game = ArcadeVolleyball::new(&[Contestant::person(0), Contestant::person(1)], 6);
        game.players[0].x = -2.0;
        game.players[0].y = 1.1;
        game.players[0].z = 0.0;
        game.players[1].x = 9.5;
        game.players[1].z = 6.0;
        game.ball.x = -1.6;
        game.ball.y = 2.6;
        game.ball.z = 0.0;
        game.ball.vx = 0.0;
        game.ball.vy = -0.5;
        game.ball.vz = 0.0;
        game.ball.hit_grace = 0.0;

        let mut events = Vec::new();
        game.step(
            &[(
                0,
                Input {
                    stick: Stick { x: 1.0, z: -0.5 },
                    fire: true,
                    jump: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        assert!(events.iter().any(|e| e["kind"] == "vball_spike"));
        assert_eq!(game.rally, 1);

        let pred_x = game.ball.land_x;
        let pred_z = game.ball.land_z;
        for _ in 0..90 {
            game.step(&[], TICK_DT, &mut events);
            if game.scores[0] > 0 {
                break;
            }
        }
        assert_eq!(game.scores[0], 1);
        assert!((game.ball.x - pred_x).abs() < 0.7, "landing x pred={pred_x} actual={}", game.ball.x);
        assert!((game.ball.z - pred_z).abs() < 0.7, "landing z pred={pred_z} actual={}", game.ball.z);
        assert!(events.iter().any(|e| e["kind"] == "vball_point"));
    }

    #[test]
    fn volleyball_1v1_duels_decisive_across_12_seeds() {
        let mut decisive = 0;
        for seed in 1..=12u64 {
            let players = [Contestant::bot(0, 0.7), Contestant::bot(1, 0.7)];
            let mut game = ArcadeVolleyball::new(&players, seed);
            game.configure(&json!({"seconds": 20.0}));
            assert_eq!(game.snapshot()["limit"], json!(20.0));
            run_bots(&mut game, 21.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), 2);
            if game.scores[0] != game.scores[1] {
                decisive += 1;
            }
        }
        assert!(decisive >= 10, "expected >=10/12 decisive 1v1 volleyball duels, got {decisive}");
    }

    #[test]
    fn volleyball_4v4_and_5v5_bots_play_cleanly() {
        for count in [8u8, 10u8] {
            let players: Vec<Contestant> = (0..count).map(|s| Contestant::bot(s, 0.65)).collect();
            let mut game = ArcadeVolleyball::new(&players, 400 + count as u64);
            game.configure(&json!({"seconds": 25.0}));
            run_bots(&mut game, 26.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(game.scores[0] + game.scores[1] > 0, "expected scoring in {count}p volleyball");
        }
    }
}
