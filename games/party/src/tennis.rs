//! Arcade Tennis: authentic 1-bounce stadium rallies for 1v1 singles up to 5v5
//! teams, with crisp forehand/backhand drives, jumping overhead smashes, lunging
//! corner-saving lobs, exact bounce landing prediction, and smart court-covering bots.

use std::cmp::Ordering;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "tennis";
pub const LIMIT: f32 = 210.0;
pub const HALF_X: f32 = 13.0;
pub const HALF_Z: f32 = 6.8;
pub const NET_HEIGHT: f32 = 1.05;
pub const BALL_RADIUS: f32 = 0.28;

const PLAYER_RADIUS: f32 = 0.46;
const NET_MARGIN: f32 = 0.50;
const GRAVITY: f32 = 12.5;
const BOUNCE_RESTITUTION: f32 = 0.72;
const MIN_BOUNCE_VY: f32 = 2.8;

const MAX_SPEED: f32 = 7.0;
const ACCEL: f32 = 31.0;
const DRAG: f32 = 6.2;
const PLAYER_GRAVITY: f32 = 19.0;
const JUMP_VY: f32 = 7.6;

const CELEBRATE_SECS: f32 = 1.3;
const DRIVE_REACH: f32 = 2.35;
const LUNGE_REACH: f32 = 3.0;
const AUTO_REACH: f32 = 1.15;
const LUNGE_DURATION: f32 = 0.30;
const LUNGE_COOLDOWN: f32 = 1.05;
const LUNGE_SPEED: f32 = 11.6;

#[derive(Clone, Debug)]
pub struct TennisBall {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub land_x: f32,
    pub land_z: f32,
    pub last_team: Option<u8>,
    last_seat: Option<u8>,
    hit_grace: f32,
    last_was_smash: bool,
    bounce_side: Option<u8>,
}

impl TennisBall {
    fn new() -> Self {
        Self {
            x: 0.0,
            y: 2.0,
            z: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            land_x: 0.0,
            land_z: 0.0,
            last_team: None,
            last_seat: None,
            hit_grace: 0.0,
            last_was_smash: false,
            bounce_side: None,
        }
    }

    /// Computes exact predicted next floor bounce `(land_x, land_z)` via quadratic
    /// flight time with single boundary reflection.
    fn predict_landing(&mut self) {
        let h = (self.y - BALL_RADIUS).max(0.0);
        let disc = (self.vy * self.vy + 2.0 * GRAVITY * h).max(0.0);
        let t = ((self.vy + disc.sqrt()) / GRAVITY).max(0.0);

        let max_x = HALF_X - BALL_RADIUS;
        let max_z = HALF_Z - BALL_RADIUS;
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
pub struct TennisPlayer {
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
    pub stat_a: u32, // overhead smashes
    pub stat_b: u32, // lunging saves / lobs
    pub swing: f32,
    pub dash: f32,
    pub body_width: f32,
    dash_cd: f32,
    hit_cd: f32,
    bot_react: f32,
    skill: f32,
    bot_bias: f32,
}

pub struct ArcadeTennis {
    pub players: Vec<TennisPlayer>,
    pub ball: TennisBall,
    pub scores: [u32; 2],
    pub banner: Option<String>,
    pub banner_team: Option<u8>,
    pub celebrate: f32,
    pub rally: u32,
    pub bounces: u32,
    pub time: f32,
    pub limit: f32,
    serve_team: u8,
    team_counts: [usize; 2],
    rng: StdRng,
    result: Option<Vec<Vec<u8>>>,
}

fn net_dir(team: u8) -> f32 {
    if team == 0 { 1.0 } else { -1.0 }
}

fn court_slot(team: u8, slot: usize, count: usize) -> (f32, f32) {
    let side = if team == 0 { -1.0 } else { 1.0 };
    let (ax, az) = if count <= 1 {
        (8.2, 0.0)
    } else {
        match slot {
            0 => (6.4, -3.1),
            1 => (9.6, 3.1),
            2 => (6.0, 3.1),
            3 => (9.6, -3.1),
            _ => (11.2, 0.0),
        }
    };
    (side * ax, az)
}

fn clamp_player_side(p: &mut TennisPlayer, radius: f32) {
    if p.team == 0 {
        p.x = p.x.clamp(-HALF_X + radius, -NET_MARGIN);
    } else {
        p.x = p.x.clamp(NET_MARGIN, HALF_X - radius);
    }
    p.z = p.z.clamp(-HALF_Z + radius, HALF_Z - radius);
}

impl ArcadeTennis {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let has_zero = contestants.iter().any(|c| c.team % 2 == 0);
        let has_one = contestants.iter().any(|c| c.team % 2 == 1);
        let respect_team = has_zero && has_one;

        let mut team_counts = [0usize; 2];
        let mut teams = Vec::with_capacity(contestants.len());
        for (i, c) in contestants.iter().enumerate() {
            let t = if respect_team {
                c.team % 2
            } else {
                (i % 2) as u8
            };
            teams.push((t, team_counts[t as usize]));
            team_counts[t as usize] += 1;
        }

        let players = contestants
            .iter()
            .zip(teams)
            .map(|(c, (team, slot))| {
                let (x, z) = court_slot(team, slot, team_counts[team as usize]);
                TennisPlayer {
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
                    swing: 0.0,
                    dash: 0.0,
                    body_width: BodyProfile::new(c.body_width).width,
                    dash_cd: 0.0,
                    hit_cd: 0.0,
                    bot_react: 0.0,
                    skill: c.skill.clamp(0.0, 1.0),
                    bot_bias: rng.random_range(-1.0..1.0),
                }
            })
            .collect();

        let serve_team = rng.random_range(0..2) as u8;
        let mut game = Self {
            players,
            ball: TennisBall::new(),
            scores: [0, 0],
            banner: None,
            banner_team: None,
            celebrate: 0.0,
            rally: 0,
            bounces: 0,
            time: 0.0,
            limit: LIMIT,
            serve_team,
            team_counts,
            rng,
            result: None,
        };
        game.launch_serve();
        game
    }

    fn score_cap(&self) -> u32 {
        if self.limit <= 30.0 { 5 } else { 7 }
    }

    fn launch_serve(&mut self) {
        let from_side = if self.serve_team == 0 { -1.0 } else { 1.0 };
        let to_side = -from_side;
        let sx = from_side * 9.5;
        let sy = 2.3;
        let sz = self.rng.random_range(-2.2..2.2);

        let tx = to_side * self.rng.random_range(5.2..9.4);
        let tz = self.rng.random_range(-4.2..4.2);
        let flight_t = self.rng.random_range(0.92..1.08);

        self.ball.x = sx;
        self.ball.y = sy;
        self.ball.z = sz;
        self.aim_ball(tx, tz, flight_t, 0.38);
        self.ball.last_team = Some(self.serve_team);
        self.ball.last_seat = self
            .players
            .iter()
            .find(|p| p.team == self.serve_team)
            .map(|p| p.seat);
        self.ball.hit_grace = 0.25;
        self.ball.last_was_smash = false;
        self.ball.bounce_side = None;
        self.rally = 0;
        self.bounces = 0;
    }

    fn reset_serve(&mut self) {
        for p in &mut self.players {
            let (x, z) = court_slot(p.team, p.slot, self.team_counts[p.team as usize]);
            p.x = x;
            p.y = 0.0;
            p.z = z;
            p.vx = 0.0;
            p.vy = 0.0;
            p.vz = 0.0;
            p.fx = net_dir(p.team);
            p.fz = 0.0;
            p.swing = 0.0;
            p.dash = 0.0;
            p.dash_cd = 0.0;
            p.hit_cd = 0.0;
            p.bot_react = 0.0;
        }
        self.banner = None;
        self.banner_team = None;
        self.launch_serve();
    }

    /// Computes exact ballistic velocity to land at `(tx, tz)` while cleanly clearing the net.
    fn aim_ball(&mut self, tx: f32, tz: f32, flight_t: f32, min_net_clearance: f32) {
        let sx = self.ball.x;
        let sy = self.ball.y.max(0.55);
        let sz = self.ball.z;
        let vx = (tx - sx) / flight_t;
        let vz = (tz - sz) / flight_t;
        let mut vy = (BALL_RADIUS - sy + 0.5 * GRAVITY * flight_t * flight_t) / flight_t;

        if vx.abs() > 0.01 {
            let t_net = -sx / vx;
            if t_net > 0.0 && t_net < flight_t {
                let y_at_net = sy + vy * t_net - 0.5 * GRAVITY * t_net * t_net;
                let need_y = NET_HEIGHT + BALL_RADIUS + min_net_clearance;
                if y_at_net < need_y {
                    vy += (need_y - y_at_net) / t_net;
                }
            }
        }

        self.ball.vx = vx;
        self.ball.vy = vy;
        self.ball.vz = vz;
        self.ball.predict_landing();
    }

    fn award_point(&mut self, scoring_team: u8, events: &mut Vec<Value>) {
        self.scores[scoring_team as usize] += 1;
        // Alternate serve to the scoring team for lively momentum.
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

        let banner_text = if self.rally == 0 && self.ball.last_team == Some(scoring_team) {
            "ACE!"
        } else if self.ball.last_was_smash && self.ball.last_team == Some(scoring_team) {
            "SMASH POINT!"
        } else if self.rally >= 4 {
            "WINNER!"
        } else if scoring_team == 0 {
            "BLUE POINT!"
        } else {
            "ORANGE POINT!"
        };

        self.banner = Some(banner_text.to_string());
        self.banner_team = Some(scoring_team);
        self.celebrate = CELEBRATE_SECS;

        events.push(json!({
            "kind": "tennis_point",
            "team": scoring_team,
            "seat": scorer_seat,
            "x": self.ball.x,
            "z": self.ball.z,
            "rally": self.rally,
            "banner": banner_text,
        }));

        if self.scores[scoring_team as usize] >= self.score_cap() {
            self.finish();
        }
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
                // Break tie cleanly by team smash/save performance if equal on scoreboard.
                let blue_pts: u32 = self
                    .players
                    .iter()
                    .filter(|p| p.team == 0)
                    .map(|p| p.score + p.stat_a + p.stat_b)
                    .sum();
                let orange_pts: u32 = self
                    .players
                    .iter()
                    .filter(|p| p.team == 1)
                    .map(|p| p.score + p.stat_a + p.stat_b)
                    .sum();
                match blue_pts.cmp(&orange_pts) {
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
                }
            }
        };
        self.result = Some(places);
    }
}

impl Bout for ArcadeTennis {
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

        if self.celebrate > 0.0 {
            self.celebrate -= dt;
            self.ball.vx *= (-3.8 * dt).exp();
            self.ball.vz *= (-3.8 * dt).exp();
            self.ball.x = (self.ball.x + self.ball.vx * dt)
                .clamp(-HALF_X + BALL_RADIUS, HALF_X - BALL_RADIUS);
            self.ball.z = (self.ball.z + self.ball.vz * dt)
                .clamp(-HALF_Z + BALL_RADIUS, HALF_Z - BALL_RADIUS);
            self.ball.y = BALL_RADIUS;
            self.ball.predict_landing();
            for p in &mut self.players {
                p.swing = (p.swing - dt).max(0.0);
                p.dash = (p.dash - dt).max(0.0);
                if p.y > 0.0 || p.vy > 0.0 {
                    p.y = (p.y + p.vy * dt).max(0.0);
                    p.vy -= PLAYER_GRAVITY * dt;
                    if p.y <= 0.0 {
                        p.vy = 0.0;
                    }
                }
            }
            if self.celebrate <= 0.0 {
                self.reset_serve();
            }
            if self.time >= self.limit && self.result.is_none() {
                self.finish();
            }
            return;
        }

        self.ball.hit_grace = (self.ball.hit_grace - dt).max(0.0);

        let mut player_inputs: Vec<(Stick, bool, bool, bool)> =
            Vec::with_capacity(self.players.len());

        // 1. Update players (fixed stadium camera: stick.x = +X, stick.z = +Z).
        for idx in 0..self.players.len() {
            let seat = self.players[idx].seat;
            let input = inputs
                .iter()
                .find(|(s, _)| *s == seat)
                .map(|(_, inp)| *inp)
                .unwrap_or_default();
            let stick = input.stick.clamped();
            player_inputs.push((stick, input.fire, input.jump, input.crouch));

            let p = &mut self.players[idx];
            let body = BodyProfile::new(p.body_width);

            p.swing = (p.swing - dt).max(0.0);
            p.dash = (p.dash - dt).max(0.0);
            p.dash_cd = (p.dash_cd - dt).max(0.0);
            p.hit_cd = (p.hit_cd - dt).max(0.0);
            p.bot_react = (p.bot_react - dt).max(0.0);

            let slen = stick.x.hypot(stick.z);
            if slen > 0.12 {
                p.fx = stick.x / slen;
                p.fz = stick.z / slen;
            }

            // Jump (for overhead smashes!).
            if input.jump && p.y <= 0.01 && p.dash <= 0.0 {
                p.vy = JUMP_VY;
            }

            // Lunging Dive / High Lob burst (`crouch`)!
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
                p.dash = LUNGE_DURATION;
                p.dash_cd = LUNGE_COOLDOWN;
                p.vx = dx * LUNGE_SPEED * body.speed;
                p.vz = dz * LUNGE_SPEED * body.speed;
            }

            if p.dash <= 0.0 {
                let drag = (-DRAG * dt).exp();
                p.vx = (p.vx + stick.x * ACCEL * body.acceleration * dt) * drag;
                p.vz = (p.vz + stick.z * ACCEL * body.acceleration * dt) * drag;
                let cap = MAX_SPEED * body.speed;
                let sp = p.vx.hypot(p.vz);
                if sp > cap {
                    p.vx *= cap / sp;
                    p.vz *= cap / sp;
                }
            } else {
                let drag = (-2.4 * dt).exp();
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
            clamp_player_side(p, PLAYER_RADIUS * body.radius);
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
                let ba = BodyProfile::new(p.body_width);
                let bb = BodyProfile::new(q.body_width);
                let dx = q.x - p.x;
                let dz = q.z - p.z;
                let d = dx.hypot(dz);
                let min_d = PLAYER_RADIUS * (ba.radius + bb.radius);
                if d < min_d && d > 0.0001 {
                    let nx = dx / d;
                    let nz = dz / d;
                    let ov = (min_d - d) * 0.5;
                    p.x -= nx * ov;
                    p.z -= nz * ov;
                    q.x += nx * ov;
                    q.z += nz * ov;
                    clamp_player_side(p, PLAYER_RADIUS * ba.radius);
                    clamp_player_side(q, PLAYER_RADIUS * bb.radius);
                }
            }
        }

        // 2. Ball integration, net collision, and stadium wall boundaries.
        let prev_x = self.ball.x;
        self.ball.x += self.ball.vx * dt;
        self.ball.z += self.ball.vz * dt;
        self.ball.y += self.ball.vy * dt;
        self.ball.vy -= GRAVITY * dt;

        // Net check at x = 0.0.
        if (prev_x < 0.0 && self.ball.x >= 0.0) || (prev_x > 0.0 && self.ball.x <= 0.0) {
            if self.ball.y < NET_HEIGHT + BALL_RADIUS * 0.6 {
                events.push(json!({
                    "kind": "tennis_net",
                    "x": 0.0,
                    "y": self.ball.y.max(0.0),
                    "z": self.ball.z,
                }));
                if self.ball.y >= NET_HEIGHT - 0.14 {
                    // Net-cord clip dribbles over!
                    self.ball.vx *= 0.62;
                    self.ball.vy = self.ball.vy.max(2.0);
                } else {
                    self.ball.x = if prev_x < 0.0 {
                        -BALL_RADIUS
                    } else {
                        BALL_RADIUS
                    };
                    self.ball.vx = -self.ball.vx * 0.42;
                }
            }
        }

        // Stadium backstop & sideline fences: before bounce 1 keep lively; after bounce 1
        // the fence catches/kills momentum like a real tennis backstop so winners aren't
        // handed back to the defender!
        if self.ball.x.abs() > HALF_X - BALL_RADIUS {
            self.ball.x = self.ball.x.signum() * (HALF_X - BALL_RADIUS);
            if self.bounces >= 1 {
                self.ball.vx = -self.ball.vx * 0.12;
                self.ball.vy = self.ball.vy.min(0.6);
            } else {
                self.ball.vx = -self.ball.vx * 0.55;
            }
        }
        if self.ball.z.abs() > HALF_Z - BALL_RADIUS {
            self.ball.z = self.ball.z.signum() * (HALF_Z - BALL_RADIUS);
            if self.bounces >= 1 {
                self.ball.vz = -self.ball.vz * 0.18;
                self.ball.vy = self.ball.vy.min(1.0);
            } else {
                self.ball.vz = -self.ball.vz * 0.60;
            }
        }

        // 3. Racquet contact: Drive (`fire`), Overhead Smash (`jump+fire` or high ball `y >= 1.55`),
        //    or Lunging Save / High Lob (`crouch` / active dash extends reach to 3.0m)!
        if self.ball.hit_grace <= 0.0 {
            #[derive(Clone, Copy)]
            enum ShotKind {
                Drive,
                Smash,
                Lob,
            }
            let mut candidate: Option<(usize, ShotKind, f32)> = None;

            for (i, p) in self.players.iter().enumerate() {
                if p.hit_cd > 0.0 {
                    continue;
                }
                let on_my_side = (p.team == 0 && self.ball.x <= 0.45)
                    || (p.team == 1 && self.ball.x >= -0.45);
                if !on_my_side {
                    continue;
                }
                // Don't double-hit your own shot before it crosses over!
                if self.ball.last_team == Some(p.team) && self.bounces == 0 {
                    continue;
                }
                let (_, fire, jump, crouch) = player_inputs[i];
                let body = BodyProfile::new(p.body_width);
                let hd = (p.x - self.ball.x).hypot(p.z - self.ball.z);
                let is_lunging = p.dash > 0.0 || crouch;

                let ball_horiz_speed = self.ball.vx.hypot(self.ball.vz);
                let smash_ok = fire
                    && (jump || p.y > 0.35 || self.ball.y >= 1.55)
                    && hd <= DRIVE_REACH * body.reach
                    && self.ball.y >= 1.25
                    && self.ball.y <= p.y + 2.65;

                let drive_ok = fire && hd <= DRIVE_REACH * body.reach && self.ball.y <= p.y + 2.05;
                let lunge_ok =
                    is_lunging && hd <= LUNGE_REACH * body.reach && self.ball.y <= p.y + 1.95;
                // Passive body auto-return only works on slower shots, not blazing smashes.
                let auto_ok = ball_horiz_speed < 21.0
                    && hd <= AUTO_REACH * body.reach
                    && self.ball.y <= p.y + 1.50;

                let shot = if smash_ok {
                    Some(ShotKind::Smash)
                } else if drive_ok {
                    Some(ShotKind::Drive)
                } else if lunge_ok {
                    Some(ShotKind::Lob)
                } else if auto_ok {
                    Some(ShotKind::Drive)
                } else {
                    None
                };

                if let Some(kind) = shot {
                    if candidate.is_none_or(|(_, _, bd)| hd < bd) {
                        candidate = Some((i, kind, hd));
                    }
                }
            }

            if let Some((idx, kind, _)) = candidate {
                let (stick, _, _, _) = player_inputs[idx];
                let p_team = self.players[idx].team;
                let p_seat = self.players[idx].seat;
                let p_z = self.players[idx].z;
                let opp_sign = net_dir(p_team);

                // Aim deep/short with stick.x and crosscourt/down-the-line with stick.z!
                let base_depth = match kind {
                    ShotKind::Smash => 7.4,
                    ShotKind::Drive => 8.2,
                    ShotKind::Lob => 9.8,
                };
                let depth_shift = stick.x * opp_sign * 4.4;
                let tx = (opp_sign * (base_depth + depth_shift)).clamp(
                    if opp_sign > 0.0 {
                        2.1
                    } else {
                        -(HALF_X - 0.8)
                    },
                    if opp_sign > 0.0 {
                        HALF_X - 0.8
                    } else {
                        -2.1
                    },
                );
                let tz = (p_z * 0.15 + stick.z * 5.8).clamp(-HALF_Z + 0.55, HALF_Z - 0.55);

                // Rally tempo tightens as rallies build so fast angled drives & smashes win points!
                let tempo_trim = (self.rally.min(10) as f32) * 0.035;
                let (flight_t, clearance, is_smash, is_lob) = match kind {
                    ShotKind::Smash => (
                        (self.rng.random_range(0.42..0.52) - tempo_trim * 0.45).max(0.32),
                        0.14,
                        true,
                        false,
                    ),
                    ShotKind::Drive => (
                        (self.rng.random_range(0.66..0.80) - tempo_trim).max(0.40),
                        0.22,
                        false,
                        false,
                    ),
                    ShotKind::Lob => (self.rng.random_range(1.04..1.20), 1.25, false, true),
                };

                self.aim_ball(tx, tz, flight_t, clearance);
                self.rally += 1;
                self.bounces = 0;
                self.ball.bounce_side = None;
                self.ball.last_team = Some(p_team);
                self.ball.last_seat = Some(p_seat);
                self.ball.hit_grace = 0.16;
                self.ball.last_was_smash = is_smash;

                // Defenders take a realistic reaction beat to read a fresh shot (longer on smashes / deep rallies).
                let extra_pressure = if is_smash { 0.22 } else { 0.0 }
                    + (self.rally.saturating_sub(2) as f32 * 0.045).min(0.28);
                for def in &mut self.players {
                    if def.team != p_team {
                        let base_react = 0.14 + (1.0 - def.skill) * 0.28 + extra_pressure;
                        def.bot_react = base_react * self.rng.random_range(0.80..1.25);
                    }
                }

                let p = &mut self.players[idx];
                p.hit_cd = 0.26;
                p.swing = if is_smash { 0.32 } else { 0.24 };
                p.fx = opp_sign;
                p.fz = stick.z * 0.5;

                if is_smash {
                    p.stat_a += 1;
                    p.score += 1;
                    events.push(json!({
                        "kind": "tennis_smash",
                        "seat": p_seat,
                        "team": p_team,
                        "x": self.ball.x,
                        "y": self.ball.y,
                        "z": self.ball.z,
                        "rally": self.rally,
                    }));
                } else {
                    if is_lob {
                        p.stat_b += 1;
                        p.score += 1;
                    }
                    events.push(json!({
                        "kind": "tennis_hit",
                        "seat": p_seat,
                        "team": p_team,
                        "lob": is_lob,
                        "x": self.ball.x,
                        "y": self.ball.y,
                        "z": self.ball.z,
                        "rally": self.rally,
                    }));
                }
            }
        }

        // 4. Authentic 1-bounce floor contact!
        if self.ball.y <= BALL_RADIUS {
            self.ball.y = BALL_RADIUS;
            let side_team: u8 = if self.ball.x < 0.0 { 0 } else { 1 };
            let other_team: u8 = 1 - side_team;

            // If a shot fell short into the net and bounced on the hitter's own side -> point!
            if self.ball.last_team == Some(side_team) && self.bounces == 0 {
                self.bounces = 2;
                events.push(json!({
                    "kind": "tennis_bounce",
                    "x": self.ball.x,
                    "z": self.ball.z,
                    "bounces": self.bounces,
                }));
                self.award_point(other_team, events);
                if self.time >= self.limit && self.result.is_none() {
                    self.finish();
                }
                return;
            }

            if self.ball.bounce_side == Some(side_team) {
                self.bounces += 1;
            } else {
                self.ball.bounce_side = Some(side_team);
                self.bounces = 1;
            }

            events.push(json!({
                "kind": "tennis_bounce",
                "x": self.ball.x,
                "z": self.ball.z,
                "bounces": self.bounces,
            }));

            if self.bounces >= 2 {
                self.award_point(other_team, events);
                if self.time >= self.limit && self.result.is_none() {
                    self.finish();
                }
                return;
            } else {
                // Crisp lively tennis bounce!
                self.ball.vy = (-self.ball.vy * BOUNCE_RESTITUTION).max(MIN_BOUNCE_VY);
                self.ball.vx *= 0.86;
                self.ball.vz *= 0.86;
            }
        }

        self.ball.predict_landing();

        if self.time >= self.limit && self.result.is_none() {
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

        let side = if me.team == 0 { -1.0 } else { 1.0 };
        let opp_sign = -side;
        // Fast rallies and smashes pressure defenders so 2v2/4v4/5v5 rallies resolve decisively!
        let rally_pressure = (self.rally.saturating_sub(2) as f32 * 0.06).min(0.34);
        let pace = (0.64 + me.skill * 0.28 - rally_pressure).clamp(0.36, 0.94);

        let coming_to_me = (me.team == 0 && (self.ball.land_x < 0.0 || self.ball.x < 0.0))
            || (me.team == 1 && (self.ball.land_x >= 0.0 || self.ball.x >= 0.0));
        let read_ready = me.bot_react <= 0.0;

        // Pick the most open corner/drop-shot target farthest from ALL opponents!
        let candidates = [
            (opp_sign * 12.1, -6.2),
            (opp_sign * 12.1, 6.2),
            (opp_sign * 2.4, -6.1),
            (opp_sign * 2.4, 6.1),
            (opp_sign * 12.1, 0.0),
            (opp_sign * 2.6, 0.0),
        ];
        let mut best_target = candidates[0];
        let mut best_gap = -1.0f32;
        for &(cx, cz) in &candidates {
            let min_opp_d = self
                .players
                .iter()
                .filter(|p| p.team != me.team)
                .map(|p| (p.x - cx).hypot(p.z - cz))
                .fold(f32::INFINITY, f32::min);
            if min_opp_d > best_gap {
                best_gap = min_opp_d;
                best_target = (cx, cz);
            }
        }

        if coming_to_me && read_ready && self.ball.last_team != Some(me.team) {
            // Target the ball's bounce spot (or live ball after first bounce).
            let (tx, tz) = if self.bounces == 0 {
                (self.ball.land_x, self.ball.land_z)
            } else {
                (
                    (self.ball.x + self.ball.vx * 0.14).clamp(
                        if me.team == 0 { -HALF_X + 0.6 } else { 0.6 },
                        if me.team == 0 { -0.6 } else { HALF_X - 0.6 },
                    ),
                    (self.ball.z + self.ball.vz * 0.14).clamp(-HALF_Z + 0.6, HALF_Z - 0.6),
                )
            };

            let my_dist = (me.x - tx).hypot(me.z - tz);
            let is_primary = self
                .players
                .iter()
                .filter(|p| p.team == me.team && p.seat != me.seat)
                .all(|tm| (tm.x - tx).hypot(tm.z - tz) >= my_dist - 0.15);

            if is_primary {
                let dist_ball = (me.x - self.ball.x).hypot(me.z - self.ball.z);
                let aim_x = ((best_target.0 * opp_sign - 8.2) / 4.4 * opp_sign).clamp(-1.0, 1.0);
                let aim_z = ((best_target.1 - me.z * 0.15) / 5.8).clamp(-1.0, 1.0);

                // Wait for the bounce on deep balls unless close enough for a clean volley!
                let can_swing_now = self.bounces >= 1
                    || dist_ball <= 1.35
                    || (me.x.abs() < 5.0 && self.ball.y <= 1.95);
                let bot_strike_reach = if self.ball.last_was_smash {
                    1.35 + me.skill * 0.55
                } else {
                    (DRIVE_REACH * 0.90 - rally_pressure * 1.4).max(1.35)
                };
                if can_swing_now && dist_ball <= bot_strike_reach && self.ball.y <= 2.25 {
                    let want_smash = self.ball.y >= 1.55 || (me.x.abs() < 5.5 && self.ball.y >= 1.25);
                    return Input {
                        stick: Stick { x: aim_x, z: aim_z },
                        fire: true,
                        jump: want_smash,
                        ..Default::default()
                    };
                }

                // Lunging corner save if ball is dropping on bounce 1 and just outside drive reach!
                let need_lunge = self.bounces >= 1
                    && !self.ball.last_was_smash
                    && self.ball.vy < 0.0
                    && self.ball.y < 1.20
                    && dist_ball > DRIVE_REACH * 0.94
                    && dist_ball < 3.4
                    && me.dash_cd <= 0.0;

                let dx = tx - me.x;
                let dz = tz - me.z;
                let d = dx.hypot(dz).max(0.001);
                return Input {
                    stick: Stick {
                        x: dx / d * pace,
                        z: dz / d * pace,
                    },
                    crouch: need_lunge,
                    fire: dist_ball <= LUNGE_REACH && need_lunge,
                    ..Default::default()
                };
            }
        }

        // Recover toward home court formation!
        let (hx, hz) = court_slot(me.team, me.slot, self.team_counts[me.team as usize]);
        let dx = hx - me.x;
        let dz = hz + me.bot_bias * 0.45 - me.z;
        let d = dx.hypot(dz);
        if d > 0.35 {
            Input::from_stick(Stick {
                x: dx / d * (pace * 0.78),
                z: dz / d * (pace * 0.78),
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
            "half_x": HALF_X,
            "half_z": HALF_Z,
            "rally": self.rally,
            "bounces": self.bounces,
            "ball": {
                "x": self.ball.x,
                "y": self.ball.y,
                "z": self.ball.z,
                "vx": self.ball.vx,
                "vy": self.ball.vy,
                "vz": self.ball.vz,
                "land_x": self.ball.land_x,
                "land_z": self.ball.land_z,
                "last_team": self.ball.last_team,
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
                "swing": p.swing.max(0.0),
                "dash": p.dash.max(0.0),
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

    fn run_bots(game: &mut ArcadeTennis, max_secs: f32) -> Vec<Value> {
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
            assert!(
                game.ball.x.is_finite()
                    && game.ball.y.is_finite()
                    && game.ball.z.is_finite()
                    && game.ball.land_x.is_finite()
                    && game.ball.land_z.is_finite()
            );
            for p in &game.players {
                assert!(p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
                if p.team == 0 {
                    assert!(p.x >= -HALF_X - 0.01 && p.x <= -NET_MARGIN + 0.01);
                } else {
                    assert!(p.x >= NET_MARGIN - 0.01 && p.x <= HALF_X + 0.01);
                }
            }
        }
        events
    }

    #[test]
    fn tennis_one_bounce_rule_and_overhead_smash_scoring() {
        let mut game = ArcadeTennis::new(&[Contestant::person(0), Contestant::person(1)], 5);
        game.players[0].x = -4.0;
        game.players[0].z = 0.0;
        game.players[1].x = 12.0;
        game.players[1].z = 6.0;
        game.ball.x = -3.4;
        game.ball.y = 1.9;
        game.ball.z = 0.0;
        game.ball.vx = -2.0;
        game.ball.vy = -0.3;
        game.ball.vz = 0.0;
        game.ball.last_team = Some(1);
        game.ball.hit_grace = 0.0;
        game.bounces = 1;

        let mut events = Vec::new();
        game.step(
            &[(
                0,
                Input {
                    stick: Stick { x: 1.0, z: -0.9 },
                    fire: true,
                    jump: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        assert!(events.iter().any(|e| e["kind"] == "tennis_smash"));
        assert_eq!(game.rally, 1);
        assert_eq!(game.bounces, 0);

        let pred_x = game.ball.land_x;
        let pred_z = game.ball.land_z;
        let mut saw_first_bounce = false;
        for _ in 0..180 {
            game.step(&[], TICK_DT, &mut events);
            if !saw_first_bounce && game.bounces == 1 {
                saw_first_bounce = true;
                assert!(
                    (game.ball.x - pred_x).abs() < 0.8 && (game.ball.z - pred_z).abs() < 0.8,
                    "bounce prediction mismatch: pred=({pred_x},{pred_z}) actual=({},{})",
                    game.ball.x,
                    game.ball.z
                );
                assert_eq!(game.scores[0], 0, "first bounce must NOT end point yet");
            }
            if game.scores[0] > 0 {
                break;
            }
        }
        assert!(saw_first_bounce);
        assert_eq!(game.scores[0], 1, "second bounce must award point to Blue");
        assert!(events.iter().any(|e| e["kind"] == "tennis_bounce"));
        assert!(events.iter().any(|e| e["kind"] == "tennis_point"));
        assert_eq!(game.banner.as_deref(), Some("SMASH POINT!"));
    }

    #[test]
    fn tennis_2p_4p_8p_10p_bots_score_and_finish_cleanly() {
        for count in [2u8, 4, 8, 10] {
            let players: Vec<Contestant> = (0..count)
                .map(|s| Contestant::bot(s, 0.55 + (s % 2) as f32 * 0.2))
                .collect();
            let mut game = ArcadeTennis::new(&players, 300 + count as u64);
            game.configure(&json!({"seconds": 20.0}));
            let snap = game.snapshot();
            assert_eq!(snap["game"], json!("tennis"));
            assert_eq!(snap["limit"], json!(20.0));
            let events = run_bots(&mut game, 21.0);
            let places = game.placements().expect("tennis match must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(
                game.scores[0] + game.scores[1] > 0,
                "expected scoring in {count}p tennis"
            );
            assert!(events.iter().any(|e| e["kind"] == "tennis_point"));
        }
    }

    #[test]
    fn tennis_1v1_duels_decisive_across_10_seeds() {
        let mut decisive = 0;
        for seed in 1..=10u64 {
            let players = [Contestant::bot(0, 0.7), Contestant::bot(1, 0.7)];
            let mut game = ArcadeTennis::new(&players, seed);
            game.configure(&json!({"seconds": 26.0}));
            run_bots(&mut game, 27.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), 2);
            if places.len() == 2 {
                decisive += 1;
            }
        }
        assert!(
            decisive >= 8,
            "expected >=8/10 decisive 1v1 tennis duels, got {decisive}"
        );
    }
}
