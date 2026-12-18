//! Backyard Arcade Football: structured downs (`1ST..4TH & GOAL`), real
//! backyard play calls (`SLANT BLITZ`, `HAIL MARY`, `SWEEP`, `SCREEN PASS`),
//! pre-snap line-of-scrimmage huddle, spiral forward passes, interceptions,
//! wrap-up & dive tackling that downs the runner at the spot, and +6 touchdowns.

use std::cmp::Ordering;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "football";
pub const LIMIT: f32 = 210.0;
pub const HALF_X: f32 = 18.0;
pub const HALF_Z: f32 = 10.0;
pub const ENDZONE_X: f32 = 12.5;
pub const BALL_RADIUS: f32 = 0.30;

const PLAYER_RADIUS: f32 = 0.48;
const MAX_SPEED: f32 = 7.4;
const CARRY_SPEED_MULT: f32 = 0.93;
const ACCEL: f32 = 30.0;
const DRAG: f32 = 5.4;
const GRAVITY: f32 = 16.0;
const PLAYER_GRAVITY: f32 = 18.5;
const JUMP_VY: f32 = 7.6;
const PRESNAP_SECS: f32 = 0.32;
const PLAY_DEAD_SECS: f32 = 0.55;
const CELEBRATE_SECS: f32 = 1.25;
const JUKE_DURATION: f32 = 0.34;
const JUKE_COOLDOWN: f32 = 1.40;
const TACKLE_DURATION: f32 = 0.30;
const TACKLE_COOLDOWN: f32 = 1.35;
const TACKLE_STUN: f32 = 0.65;
const DRIVE_START_X: f32 = -3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayCall {
    SlantBlitz,
    HailMary,
    Sweep,
    ScreenPass,
}

impl PlayCall {
    const ALL: [Self; 4] = [Self::SlantBlitz, Self::HailMary, Self::Sweep, Self::ScreenPass];

    pub fn name(self) -> &'static str {
        match self {
            Self::SlantBlitz => "SLANT BLITZ",
            Self::HailMary => "HAIL MARY",
            Self::Sweep => "SWEEP",
            Self::ScreenPass => "SCREEN PASS",
        }
    }

    fn for_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PlayPhase {
    PreSnap { left: f32 },
    Live { elapsed: f32, pass_thrown: bool, intercepted: bool },
    Dead { left: f32, next_offense: u8, next_down: u8, next_scrimmage: f32 },
}

#[derive(Clone, Debug)]
pub struct FootballBall {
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
    in_flight: bool,
}

impl FootballBall {
    fn at(x: f32, z: f32, carrier: Option<u8>, team: Option<u8>) -> Self {
        Self {
            x,
            y: 0.95,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            carrier,
            last_team: team,
            last_seat: carrier,
            land_x: x,
            land_z: z,
            in_flight: false,
        }
    }

    fn update_landing(&mut self) {
        if self.carrier.is_some() || self.y <= BALL_RADIUS + 0.05 {
            self.land_x = self.x;
            self.land_z = self.z;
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
pub struct GridironPlayer {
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
    pub stat_a: u32, // touchdowns
    pub stat_b: u32, // tackles
    pub stun: f32,
    pub dash: f32,
    juke: f32,
    dash_cd: f32,
    pickup_cd: f32,
    pub action: u32,
    pub body_width: f32,
    skill: f32,
    bot_bias: f32,
}

pub struct ArcadeFootball {
    pub players: Vec<GridironPlayer>,
    pub ball: FootballBall,
    pub scores: [u32; 2],
    yards: [f32; 2],
    pub time: f32,
    pub limit: f32,
    pub banner: Option<String>,
    pub banner_team: Option<u8>,
    pub celebrate: f32,
    pub offense: u8,
    pub down: u8,
    pub scrimmage_x: f32,
    pub play_call: PlayCall,
    play_index: usize,
    phase: PlayPhase,
    team_counts: [usize; 2],
    result: Option<Vec<Vec<u8>>>,
}

fn attack_dir(team: u8) -> f32 {
    if team == 0 { 1.0 } else { -1.0 }
}

fn down_ordinal(down: u8) -> &'static str {
    match down {
        1 => "1ST",
        2 => "2ND",
        3 => "3RD",
        _ => "4TH",
    }
}

fn offense_lineup(scrimmage_x: f32, dir: f32, slot: usize, count: usize) -> (f32, f32) {
    let qb_x = (scrimmage_x - dir * if count <= 1 { 1.4 } else { 2.2 })
        .clamp(-ENDZONE_X + 1.2, ENDZONE_X - 1.2);
    let wr_x = (scrimmage_x - dir * 0.85).clamp(-ENDZONE_X + 1.2, ENDZONE_X - 1.2);
    if count <= 1 || slot == 0 {
        (qb_x, 0.0)
    } else {
        let z = match slot {
            1 => -6.8,
            2 => 6.8,
            3 => -3.4,
            _ => 3.4,
        };
        (wr_x, z)
    }
}

fn defense_lineup(scrimmage_x: f32, dir: f32, slot: usize, count: usize) -> (f32, f32) {
    let rush_x = (scrimmage_x + dir * if count <= 1 { 5.1 } else { 4.2 })
        .clamp(-ENDZONE_X + 0.8, ENDZONE_X - 0.8);
    let cb_x = (scrimmage_x + dir * 4.8).clamp(-ENDZONE_X + 0.6, ENDZONE_X - 0.6);
    let deep_x = (scrimmage_x + dir * 7.6).clamp(-ENDZONE_X + 0.4, ENDZONE_X - 0.4);
    if count <= 1 {
        (rush_x, 0.0)
    } else {
        match slot {
            0 => (rush_x, 0.0),
            1 => (cb_x, -4.6),
            2 => (cb_x, 4.6),
            3 => (deep_x, 0.0),
            _ => (cb_x, if slot % 2 == 0 { 2.2 } else { -2.2 }),
        }
    }
}

fn receiver_route_target(play: PlayCall, scrimmage_x: f32, dir: f32, slot: usize, elapsed: f32) -> (f32, f32) {
    let side = if slot % 2 == 1 { -1.0 } else { 1.0 };
    let ez_x = dir * (ENDZONE_X + 1.2);
    match play {
        PlayCall::SlantBlitz => {
            if elapsed < 0.75 {
                let tx = (scrimmage_x + dir * 4.5).clamp(-ENDZONE_X - 1.0, ENDZONE_X + 1.0);
                (tx, side * 5.2)
            } else {
                let tx = (scrimmage_x + dir * 11.5).clamp(-ENDZONE_X - 1.2, ENDZONE_X + 1.2);
                (tx, -side * 1.4)
            }
        }
        PlayCall::HailMary => {
            let lane_z = match slot {
                1 => -5.8,
                2 => 5.8,
                3 => -1.8,
                _ => 1.8,
            };
            (ez_x, lane_z)
        }
        PlayCall::Sweep => {
            let sweep_side = if (scrimmage_x.abs() as usize + slot) % 2 == 0 { 1.0 } else { -1.0 };
            if slot == 1 {
                let tx = (scrimmage_x + dir * (4.0 + elapsed * 5.0)).clamp(-ENDZONE_X - 1.2, ENDZONE_X + 1.2);
                (tx, sweep_side * 7.2)
            } else {
                let tx = (scrimmage_x + dir * 8.5).clamp(-ENDZONE_X - 1.2, ENDZONE_X + 1.2);
                (tx, -sweep_side * 3.8)
            }
        }
        PlayCall::ScreenPass => {
            if slot == 1 {
                let tx = (scrimmage_x + dir * 2.6).clamp(-ENDZONE_X + 1.0, ENDZONE_X - 1.0);
                (tx, side * 6.4)
            } else {
                (ez_x, side * 3.5)
            }
        }
    }
}

impl ArcadeFootball {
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
            .map(|(c, (team, slot))| GridironPlayer {
                seat: c.seat,
                team,
                slot,
                x: 0.0,
                y: 0.0,
                z: 0.0,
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
                juke: 0.0,
                dash_cd: 0.0,
                pickup_cd: 0.0,
                action: 0,
                body_width: BodyProfile::new(c.body_width).width,
                skill: c.skill.clamp(0.0, 1.0),
                bot_bias: rng.random_range(-1.0..1.0),
            })
            .collect();

        let first_offense = if rng.random_bool(0.5) { 0 } else { 1 };
        let start_x = DRIVE_START_X * attack_dir(first_offense);
        let mut game = Self {
            players,
            ball: FootballBall::at(start_x, 0.0, None, Some(first_offense)),
            scores: [0, 0],
            yards: [0.0, 0.0],
            time: 0.0,
            limit: LIMIT,
            banner: None,
            banner_team: None,
            celebrate: 0.0,
            offense: first_offense,
            down: 1,
            scrimmage_x: start_x,
            play_call: PlayCall::SlantBlitz,
            play_index: (seed as usize) % PlayCall::ALL.len(),
            phase: PlayPhase::PreSnap { left: PRESNAP_SECS },
            team_counts,
            result: None,
        };
        game.setup_play(first_offense, 1, start_x);
        game
    }

    fn score_cap(&self) -> u32 {
        if self.limit <= 30.0 { 18 } else { 30 }
    }

    fn qb_seat(&self) -> Option<u8> {
        self.players
            .iter()
            .find(|p| p.team == self.offense && p.slot == 0)
            .or_else(|| self.players.iter().find(|p| p.team == self.offense))
            .map(|p| p.seat)
    }

    fn setup_play(&mut self, offense: u8, down: u8, scrimmage_x: f32) {
        self.offense = offense;
        self.down = down;
        self.scrimmage_x = scrimmage_x.clamp(-ENDZONE_X + 2.2, ENDZONE_X - 2.2);
        self.play_call = PlayCall::for_index(self.play_index);
        self.play_index = self.play_index.wrapping_add(1);

        let dir = attack_dir(offense);
        let off_count = self.team_counts[offense as usize];
        let def_count = self.team_counts[(1 - offense) as usize];
        for p in &mut self.players {
            let (x, z) = if p.team == offense {
                offense_lineup(self.scrimmage_x, dir, p.slot, off_count)
            } else {
                defense_lineup(self.scrimmage_x, dir, p.slot, def_count)
            };
            p.x = x;
            p.y = 0.0;
            p.z = z;
            p.vx = 0.0;
            p.vy = 0.0;
            p.vz = 0.0;
            p.fx = if p.team == offense { dir } else { -dir };
            p.fz = 0.0;
            p.stun = 0.0;
            p.dash = 0.0;
            p.juke = 0.0;
            p.dash_cd = 0.0;
            p.pickup_cd = 0.0;
        }

        let qb = self.qb_seat();
        let (bx, bz) = qb
            .and_then(|s| self.players.iter().find(|p| p.seat == s))
            .map(|p| (p.x + p.fx * 0.45, p.z))
            .unwrap_or((self.scrimmage_x, 0.0));
        self.ball = FootballBall::at(bx, bz, qb, Some(offense));
        self.phase = PlayPhase::PreSnap { left: PRESNAP_SECS };
        self.celebrate = 0.0;
        self.banner = Some(format!("{} & GOAL  |  {}", down_ordinal(down), self.play_call.name()));
        self.banner_team = Some(offense);
    }

    fn blow_play_dead(&mut self, spot_x: f32, label: &str, banner_team: u8, turnover_now: bool, new_owner: Option<u8>) {
        let dir = attack_dir(self.offense);
        let gained = ((spot_x - self.scrimmage_x) * dir).max(0.0);
        self.yards[self.offense as usize] += gained;
        self.ball.carrier = None;
        self.ball.in_flight = false;
        self.ball.vx *= 0.25;
        self.ball.vz *= 0.25;
        self.ball.vy = self.ball.vy.max(2.2);

        let (next_offense, next_down, next_scrimmage, banner) = if let Some(owner) = new_owner {
            (
                owner,
                1,
                spot_x.clamp(-8.0, 8.0),
                format!("{label}  1ST & GOAL"),
            )
        } else if turnover_now || self.down >= 4 {
            let flipped = 1 - self.offense;
            (
                flipped,
                1,
                spot_x.clamp(-8.0, 8.0),
                "TURNOVER ON DOWNS!".to_string(),
            )
        } else {
            let next_d = self.down + 1;
            (
                self.offense,
                next_d,
                spot_x.clamp(-ENDZONE_X + 2.2, ENDZONE_X - 2.2),
                format!("{label}  {} & GOAL", down_ordinal(next_d)),
            )
        };

        self.banner = Some(banner);
        self.banner_team = Some(banner_team);
        self.celebrate = PLAY_DEAD_SECS;
        self.phase = PlayPhase::Dead {
            left: PLAY_DEAD_SECS,
            next_offense,
            next_down,
            next_scrimmage,
        };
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

        let team_pts = |team: u8| -> u32 {
            self.players
                .iter()
                .filter(|p| p.team == team)
                .map(|p| p.score)
                .sum()
        };
        if let Some(cs) = self.ball.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
        {
            let live_gain = ((c.x - self.scrimmage_x) * attack_dir(c.team)).max(0.0);
            self.yards[c.team as usize] += live_gain;
        }
        let places = match self.scores[0]
            .cmp(&self.scores[1])
            .then_with(|| team_pts(0).cmp(&team_pts(1)))
            .then_with(|| self.yards[0].total_cmp(&self.yards[1]))
        {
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

    fn score_touchdown(
        &mut self,
        team: u8,
        seat: u8,
        px: f32,
        pz: f32,
        pick_six: bool,
        events: &mut Vec<Value>,
    ) {
        self.scores[team as usize] += 6;
        self.yards[team as usize] += ((px - self.scrimmage_x) * attack_dir(team)).max(0.0);
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            p.stat_a += 1;
            p.score += 6;
        }
        self.ball.carrier = None;
        self.ball.in_flight = false;
        self.ball.vx = 0.0;
        self.ball.vy = 5.0;
        self.ball.vz = 0.0;
        self.banner = Some(if pick_six {
            "PICK-SIX! +6".to_string()
        } else {
            "TOUCHDOWN! +6".to_string()
        });
        self.banner_team = Some(team);
        self.celebrate = CELEBRATE_SECS;
        let next_off = 1 - team;
        let next_scrim = DRIVE_START_X * attack_dir(next_off);
        self.phase = PlayPhase::Dead {
            left: CELEBRATE_SECS,
            next_offense: next_off,
            next_down: 1,
            next_scrimmage: next_scrim,
        };
        events.push(json!({
            "kind": "fball_td",
            "team": team,
            "seat": seat,
            "x": px,
            "z": pz,
        }));

        if self.scores[team as usize] >= self.score_cap() {
            self.finish();
        }
    }
}

impl Bout for ArcadeFootball {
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
            "endzone_x": ENDZONE_X,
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

        // Handle whistle/celebration pause between plays.
        if let PlayPhase::Dead {
            mut left,
            next_offense,
            next_down,
            next_scrimmage,
        } = self.phase
        {
            left -= dt;
            self.celebrate = left.max(0.0);
            self.ball.x = (self.ball.x + self.ball.vx * dt).clamp(-HALF_X + BALL_RADIUS, HALF_X - BALL_RADIUS);
            self.ball.z = (self.ball.z + self.ball.vz * dt).clamp(-HALF_Z + BALL_RADIUS, HALF_Z - BALL_RADIUS);
            self.ball.y = (self.ball.y + self.ball.vy * dt).max(BALL_RADIUS);
            self.ball.vy -= GRAVITY * dt;
            if self.ball.y <= BALL_RADIUS {
                self.ball.vy = -self.ball.vy * 0.45;
            }
            if left <= 0.0 {
                self.setup_play(next_offense, next_down, next_scrimmage);
            } else {
                self.phase = PlayPhase::Dead {
                    left,
                    next_offense,
                    next_down,
                    next_scrimmage,
                };
            }
            if self.time >= self.limit {
                self.finish();
            }
            return;
        }

        // Handle brief pre-snap set at the line of scrimmage.
        if let PlayPhase::PreSnap { mut left } = self.phase {
            left -= dt;
            let qb = self.qb_seat();
            let early_hike = left <= PRESNAP_SECS - 0.25
                && qb.is_some_and(|s| {
                    inputs
                        .iter()
                        .find(|(seat, _)| *seat == s)
                        .is_some_and(|(_, inp)| inp.fire || inp.stick.x.hypot(inp.stick.z) > 0.65)
                });
            if left <= 0.0 || early_hike {
                self.phase = PlayPhase::Live {
                    elapsed: 0.0,
                    pass_thrown: false,
                    intercepted: false,
                };
                self.banner = Some("HIKE!".to_string());
                self.banner_team = Some(self.offense);
            } else {
                self.phase = PlayPhase::PreSnap { left };
                if self.time >= self.limit {
                    self.finish();
                }
                return;
            }
        }

        let (play_elapsed, pass_thrown, intercepted) = match self.phase {
            PlayPhase::Live {
                elapsed,
                pass_thrown,
                intercepted,
            } => (elapsed + dt, pass_thrown, intercepted),
            _ => (0.0, false, false),
        };
        if play_elapsed > 0.45 && self.banner.as_deref() == Some("HIKE!") {
            self.banner = None;
            self.banner_team = None;
        }
        self.phase = PlayPhase::Live {
            elapsed: play_elapsed,
            pass_thrown,
            intercepted,
        };

        let carrier_seat = self.ball.carrier;
        let carrier_info = carrier_seat.and_then(|s| {
            self.players
                .iter()
                .find(|p| p.seat == s)
                .map(|p| (p.seat, p.team, p.x, p.z))
        });

        let mut pass_req: Option<(usize, f32, f32)> = None;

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

            let was_dashing = p.dash > 0.0;
            let was_juke = p.juke > 0.0;
            p.stun = (p.stun - dt).max(0.0);
            p.dash = (p.dash - dt).max(0.0);
            p.juke = (p.juke - dt).max(0.0);
            p.dash_cd = (p.dash_cd - dt).max(0.0);
            p.pickup_cd = (p.pickup_cd - dt).max(0.0);
            // Whiffing a dive tackle leaves the defender briefly recovering so
            // well-timed jukes reward open-field separation without freezing pursuit.
            if was_dashing && !was_juke && p.dash <= 0.0 {
                p.stun = p.stun.max(0.36);
            }

            let is_carrier = carrier_seat == Some(p.seat);

            if p.stun <= 0.0 {
                let slen = stick.x.hypot(stick.z);
                if slen > 0.12 {
                    p.fx = stick.x / slen;
                    p.fz = stick.z / slen;
                }

                // Jump (hurdle tackler or high catch).
                if input.jump && p.y <= 0.01 {
                    p.vy = JUMP_VY;
                }

                // Forward pass while carrying on offense (one forward pass per play).
                if input.fire && is_carrier && !pass_thrown && !intercepted && p.team == self.offense {
                    let (ax, az) = if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    pass_req = Some((idx, ax, az));
                }

                // Juke/Spin while carrying (`crouch`).
                if input.crouch && is_carrier && p.dash_cd <= 0.0 {
                    let (dx, dz) = if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (attack_dir(p.team), if p.z > 0.0 { -0.7 } else { 0.7 })
                    };
                    let dl = dx.hypot(dz).max(0.001);
                    p.fx = dx / dl;
                    p.fz = dz / dl;
                    p.dash = JUKE_DURATION;
                    p.juke = JUKE_DURATION;
                    p.dash_cd = JUKE_COOLDOWN;
                    p.vx = p.fx * 11.0 * body.speed;
                    p.vz = p.fz * 11.0 * body.speed;
                    p.action = p.action.wrapping_add(1);
                    events.push(json!({
                        "kind": "fball_juke",
                        "seat": p.seat,
                        "x": p.x,
                        "z": p.z,
                    }));
                }

                // Dive tackle while defending (`crouch` or `fire` when not carrying).
                let fire_tackle = input.fire
                    && !is_carrier
                    && carrier_info.is_some_and(|(_, ct, cx, cz)| {
                        ct != p.team && (p.x - cx).hypot(p.z - cz) < 5.2
                    });
                if !is_carrier && (input.crouch || fire_tackle) && p.dash_cd <= 0.0 {
                    let (dx, dz) = if let Some((_, ct, cx, cz)) = carrier_info
                        && ct != p.team
                        && (p.x - cx).hypot(p.z - cz) < 5.8
                    {
                        let rx = cx - p.x;
                        let rz = cz - p.z;
                        let d = rx.hypot(rz).max(0.001);
                        (rx / d, rz / d)
                    } else if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    p.fx = dx;
                    p.fz = dz;
                    p.dash = TACKLE_DURATION;
                    p.dash_cd = TACKLE_COOLDOWN;
                    p.vx = dx * 12.4 * body.speed;
                    p.vz = dz * 12.4 * body.speed;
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
                    let drag = (-1.6 * dt).exp();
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

        // 2. Collisions & Backyard Tackles (wrap-up contact OR dive tackle downs the carrier!).
        let mut tackled: Option<(usize, usize, f32, f32)> = None;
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
                if dist < min_d && dist > 0.0001 && (p.y - q.y).abs() < 0.85 {
                    let nx = dx / dist;
                    let nz = dz / dist;
                    let overlap = min_d - dist;
                    let tm = pa.mass + pb.mass;
                    p.x -= nx * overlap * pb.mass / tm;
                    p.z -= nz * overlap * pb.mass / tm;
                    q.x += nx * overlap * pa.mass / tm;
                    q.z += nz * overlap * pa.mass / tm;
                }

                if tackled.is_none() && p.team != q.team {
                    let wrap_d = min_d * 0.94;
                    let p_tackles_q = self.ball.carrier == Some(q.seat)
                        && p.stun <= 0.0
                        && q.juke <= 0.0
                        && q.y < 0.78
                        && ((p.dash > 0.0 && dist < 1.54 * pa.reach)
                            || (play_elapsed > 0.25 && dist < wrap_d));
                    let q_tackles_p = self.ball.carrier == Some(p.seat)
                        && q.stun <= 0.0
                        && p.juke <= 0.0
                        && p.y < 0.78
                        && ((q.dash > 0.0 && dist < 1.54 * pb.reach)
                            || (play_elapsed > 0.25 && dist < wrap_d));

                    if p_tackles_q {
                        let nx = if dist > 0.001 { dx / dist } else { p.fx };
                        let nz = if dist > 0.001 { dz / dist } else { p.fz };
                        q.stun = TACKLE_STUN * pb.stun;
                        q.vx = nx * 6.5;
                        q.vz = nz * 6.5;
                        p.stat_b += 1;
                        p.score += 2;
                        tackled = Some((a, b, q.x, q.z));
                    } else if q_tackles_p {
                        let nx = if dist > 0.001 { -dx / dist } else { q.fx };
                        let nz = if dist > 0.001 { -dz / dist } else { q.fz };
                        p.stun = TACKLE_STUN * pa.stun;
                        p.vx = nx * 6.5;
                        p.vz = nz * 6.5;
                        q.stat_b += 1;
                        q.score += 2;
                        tackled = Some((b, a, p.x, p.z));
                    }
                }
            }
        }

        if let Some((tackler_idx, victim_idx, vx, vz)) = tackled {
            let tackler_seat = self.players[tackler_idx].seat;
            let tackler_team = self.players[tackler_idx].team;
            let victim_seat = self.players[victim_idx].seat;
            let victim_team = self.players[victim_idx].team;
            events.push(json!({
                "kind": "fball_tackle",
                "seat": tackler_seat,
                "victim": victim_seat,
                "x": vx,
                "z": vz,
            }));
            if intercepted {
                self.blow_play_dead(vx, "PICK RETURN!", victim_team, false, Some(victim_team));
            } else {
                let dir = attack_dir(self.offense);
                let is_sack = !pass_thrown && (vx - self.scrimmage_x) * dir < -0.5;
                let label = if is_sack { "SACKED!" } else { "TACKLED!" };
                self.blow_play_dead(vx, label, tackler_team, false, None);
            }
            if self.time >= self.limit {
                self.finish();
            }
            return;
        }

        // 3. Process Forward Pass!
        if let Some((idx, ax, az)) = pass_req {
            let seat = self.players[idx].seat;
            if self.ball.carrier == Some(seat) {
                let team = self.players[idx].team;
                let px = self.players[idx].x;
                let py = self.players[idx].y;
                let pz = self.players[idx].z;
                let dir = attack_dir(team);

                // Find best open teammate in aim/forward hemisphere.
                let mut best_target: Option<(f32, f32, f32)> = None;
                for tm in &self.players {
                    if tm.team != team || tm.seat == seat || tm.stun > 0.0 {
                        continue;
                    }
                    let rx = tm.x - px;
                    let rz = tm.z - pz;
                    let dist = rx.hypot(rz);
                    if dist < 2.0 || dist > 22.0 {
                        continue;
                    }
                    let dot = (rx / dist) * ax + (rz / dist) * az;
                    let downfield = rx * dir;
                    if dot > -0.15 || downfield > 1.2 {
                        let score = dot * 6.0 + downfield * 0.65 - dist * 0.06;
                        if best_target.is_none_or(|(_, _, bs)| score > bs) {
                            let est_t = (0.30 + dist * 0.030).clamp(0.30, 0.74);
                            let lx = (tm.x + tm.vx * est_t).clamp(-HALF_X + 1.0, HALF_X - 1.0);
                            let lz = (tm.z + tm.vz * est_t).clamp(-HALF_Z + 1.0, HALF_Z - 1.0);
                            best_target = Some((lx, lz, score));
                        }
                    }
                }

                let (tx, tz) = if let Some((lx, lz, _)) = best_target {
                    (lx, lz)
                } else {
                    (
                        (px + ax * 10.5).clamp(-HALF_X + 1.0, HALF_X - 1.0),
                        (pz + az * 10.5).clamp(-HALF_Z + 1.0, HALF_Z - 1.0),
                    )
                };

                let dist = (tx - px).hypot(tz - pz).max(1.5);
                let flight_t = (0.30 + dist * 0.030).clamp(0.30, 0.74);
                let sy = py + 1.3;

                self.ball.carrier = None;
                self.ball.in_flight = true;
                self.ball.x = px;
                self.ball.y = sy;
                self.ball.z = pz;
                self.ball.vx = (tx - px) / flight_t;
                self.ball.vz = (tz - pz) / flight_t;
                self.ball.vy = (1.1 - sy + 0.5 * GRAVITY * flight_t * flight_t) / flight_t;
                self.ball.land_x = tx;
                self.ball.land_z = tz;
                self.ball.last_team = Some(team);
                self.ball.last_seat = Some(seat);
                self.players[idx].pickup_cd = 0.45;
                self.players[idx].action = self.players[idx].action.wrapping_add(1);
                self.phase = PlayPhase::Live {
                    elapsed: play_elapsed,
                    pass_thrown: true,
                    intercepted,
                };

                events.push(json!({
                    "kind": "fball_throw",
                    "seat": seat,
                    "team": team,
                    "x": px,
                    "z": pz,
                    "land_x": tx,
                    "land_z": tz,
                }));
            }
        }

        // 4. Ball update (carried + TD check vs spiral flight / incomplete / interception).
        if let Some(cseat) = self.ball.carrier {
            if let Some(p) = self.players.iter().find(|p| p.seat == cseat).cloned() {
                self.ball.x = p.x + p.fx * 0.45;
                self.ball.y = p.y + 0.95;
                self.ball.z = p.z + p.fz * 0.45;
                self.ball.vx = p.vx;
                self.ball.vy = 0.0;
                self.ball.vz = p.vz;

                let scored = (p.team == 0 && p.x >= ENDZONE_X)
                    || (p.team == 1 && p.x <= -ENDZONE_X);
                if scored {
                    self.score_touchdown(p.team, p.seat, p.x, p.z, intercepted, events);
                    if self.time >= self.limit && self.result.is_none() {
                        self.finish();
                    }
                    return;
                }
            } else {
                self.ball.carrier = None;
            }
        } else {
            self.ball.x += self.ball.vx * dt;
            self.ball.z += self.ball.vz * dt;
            self.ball.y += self.ball.vy * dt;
            self.ball.vy -= GRAVITY * dt;

            // Check catch in the air BEFORE ground incomplete check!
            let mut best: Option<(usize, f32)> = None;
            for (i, p) in self.players.iter().enumerate() {
                if p.stun > 0.0 || p.pickup_cd > 0.0 {
                    continue;
                }
                let body = BodyProfile::new(p.body_width);
                let hd = (p.x - self.ball.x).hypot(p.z - self.ball.z);
                let vd = (p.y + 0.95 - self.ball.y).abs();
                let reach = if self.ball.in_flight {
                    if p.team == self.offense { 1.65 } else { 1.18 }
                } else {
                    1.05
                } * body.reach;
                if hd <= reach && vd <= 1.55 {
                    let team_bonus = if self.ball.in_flight && p.team == self.offense { -0.45 } else { 0.0 };
                    let score_d = hd + vd * 0.35 + team_bonus;
                    if best.is_none_or(|(_, bd)| score_d < bd) {
                        best = Some((i, score_d));
                    }
                }
            }

            if let Some((idx, _)) = best {
                let was_pass = self.ball.in_flight;
                let p = &mut self.players[idx];
                self.ball.carrier = Some(p.seat);
                self.ball.in_flight = false;
                self.ball.last_team = Some(p.team);
                self.ball.last_seat = Some(p.seat);
                let team = p.team;
                let seat = p.seat;
                let px = p.x;
                let pz = p.z;
                let picked_off = was_pass && team != self.offense;
                if was_pass {
                    p.action = p.action.wrapping_add(1);
                    // Brief catch-and-run turn so receivers can pivot upfield without being untouchable.
                    p.juke = p.juke.max(0.40);
                    p.dash = p.dash.max(0.24);
                    p.vx = attack_dir(team) * MAX_SPEED * 1.12;
                    if picked_off {
                        p.score += 2;
                    }
                    events.push(json!({
                        "kind": "fball_catch",
                        "seat": seat,
                        "team": team,
                        "x": px,
                        "z": pz,
                    }));
                }
                if picked_off {
                    self.phase = PlayPhase::Live {
                        elapsed: play_elapsed,
                        pass_thrown: true,
                        intercepted: true,
                    };
                    self.banner = Some("INTERCEPTED!".to_string());
                    self.banner_team = Some(team);
                }
                let scored = (team == 0 && px >= ENDZONE_X)
                    || (team == 1 && px <= -ENDZONE_X);
                if scored {
                    self.score_touchdown(team, seat, px, pz, picked_off, events);
                    if self.time >= self.limit && self.result.is_none() {
                        self.finish();
                    }
                    return;
                }
            } else if self.ball.y <= BALL_RADIUS
                || self.ball.x.abs() > HALF_X - BALL_RADIUS
                || self.ball.z.abs() > HALF_Z - BALL_RADIUS
            {
                // Pass hit the turf or went out of bounds -> INCOMPLETE!
                self.ball.y = self.ball.y.max(BALL_RADIUS);
                let def_team = 1 - self.offense;
                self.blow_play_dead(self.scrimmage_x, "INCOMPLETE!", def_team, false, None);
                if self.time >= self.limit {
                    self.finish();
                }
                return;
            }
        }

        self.ball.update_landing();

        if self.time >= self.limit {
            self.finish();
        }
    }

    fn bot_input(&mut self, seat: u8, _dt: f32) -> Input {
        if self.result.is_some() {
            return Input::default();
        }
        let (play_elapsed, pass_thrown, intercepted) = match self.phase {
            PlayPhase::Live {
                elapsed,
                pass_thrown,
                intercepted,
            } => (elapsed, pass_thrown, intercepted),
            _ => return Input::default(),
        };
        let Some(me) = self.players.iter().find(|p| p.seat == seat).cloned() else {
            return Input::default();
        };
        if me.stun > 0.0 {
            return Input::default();
        }

        let dir = attack_dir(me.team);
        let target_ez = dir * (ENDZONE_X + 1.5);
        let pace = 0.84 + me.skill * 0.16;

        // Carrier (QB or receiver after catch / pick-six): throw on play or sprint & juke!
        if self.ball.carrier == Some(me.seat) {
            let nearest_def = self
                .players
                .iter()
                .filter(|p| p.team != me.team && p.stun <= 0.0)
                .min_by(|a, b| {
                    (a.x - me.x)
                        .hypot(a.z - me.z)
                        .total_cmp(&(b.x - me.x).hypot(b.z - me.z))
                });

            // QB drops back in the pocket right after hike while routes develop, then throws to an open receiver!
            if !pass_thrown && !intercepted && me.team == self.offense && self.team_counts[me.team as usize] > 1 {
                let pressure = nearest_def
                    .map(|d| (d.x - me.x).hypot(d.z - me.z))
                    .unwrap_or(99.0);
                if play_elapsed > 0.35 {
                    let open_tm = self
                        .players
                        .iter()
                        .filter(|tm| tm.team == me.team && tm.seat != me.seat && tm.stun <= 0.0)
                        .filter(|tm| (tm.x - me.x) * dir > 2.2)
                        .max_by(|a, b| {
                            let sep = |tm: &&GridironPlayer| {
                                self.players
                                    .iter()
                                    .filter(|e| e.team != me.team)
                                    .map(|e| (e.x - tm.x).hypot(e.z - tm.z))
                                    .fold(f32::INFINITY, f32::min)
                                    + (tm.x - me.x) * dir * 0.25
                            };
                            sep(a).total_cmp(&sep(b))
                        });
                    if let Some(tm) = open_tm
                        && (play_elapsed > 0.72 || pressure < 3.8)
                    {
                        let dx = tm.x - me.x;
                        let dz = tm.z - me.z;
                        let d = dx.hypot(dz).max(0.001);
                        return Input {
                            stick: Stick { x: dx / d, z: dz / d },
                            fire: true,
                            ..Default::default()
                        };
                    }
                }
                if play_elapsed < 0.72 && pressure > 3.8 {
                    return Input::from_stick(Stick {
                        x: -dir * 0.45,
                        z: me.bot_bias * 0.35,
                    });
                }
            }

            let mut tz = me.z + me.bot_bias * 0.5;
            let mut juke = false;
            let mut hurdle = false;
            let mut juke_dir: Option<(f32, f32)> = None;
            if let Some(def) = nearest_def {
                let dd = (def.x - me.x).hypot(def.z - me.z);
                if dd < 6.0 && (def.x - me.x) * dir > -1.0 {
                    let away = if me.z > HALF_Z - 2.6 {
                        -6.5
                    } else if me.z < -HALF_Z + 2.6 {
                        6.5
                    } else if me.z >= def.z {
                        6.5
                    } else {
                        -6.5
                    };
                    tz = (me.z + away).clamp(-HALF_Z + 1.1, HALF_Z - 1.1);
                    if dd < 3.6 {
                        if me.dash_cd <= 0.0 {
                            juke = true;
                            juke_dir = Some((dir * 0.78, away.signum() * 0.62));
                        } else if def.dash > 0.0 && me.y <= 0.01 {
                            hurdle = true;
                        }
                    }
                }
            }

            let (sx, sz) = if let Some((jx, jz)) = juke_dir {
                (jx, jz)
            } else {
                let dx = target_ez - me.x;
                let dz = tz - me.z;
                let d = dx.hypot(dz).max(0.001);
                (dx / d * pace, dz / d * pace)
            };
            return Input {
                stick: Stick { x: sx, z: sz },
                crouch: juke,
                jump: hurdle,
                ..Default::default()
            };
        }

        // Ball in the air: race to landing spot and jump for catch / interception!
        if self.ball.in_flight {
            let dx = self.ball.land_x - me.x;
            let dz = self.ball.land_z - me.z;
            let d = dx.hypot(dz).max(0.001);
            let jump = (self.ball.x - me.x).hypot(self.ball.z - me.z) < 2.2 && self.ball.y > 1.5;
            return Input {
                stick: Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                },
                jump,
                ..Default::default()
            };
        }

        // Teammate of carrier on offense: run the called backyard play route!
        if let Some(cs) = self.ball.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
            && c.team == me.team
        {
            let (tx, tz) = if !pass_thrown && me.team == self.offense {
                receiver_route_target(self.play_call, self.scrimmage_x, dir, me.slot, play_elapsed)
            } else {
                // Lead block downfield!
                (
                    (c.x + dir * 4.5).clamp(-ENDZONE_X - 1.0, ENDZONE_X + 1.0),
                    (c.z + me.bot_bias * 2.0).clamp(-HALF_Z + 1.2, HALF_Z - 1.2),
                )
            };
            let dx = tx - me.x;
            let dz = tz - me.z;
            let d = dx.hypot(dz).max(0.001);
            return Input::from_stick(Stick {
                x: dx / d * pace,
                z: dz / d * pace,
            });
        }

        // Defending enemy carrier: rusher blitzes QB, corners cover receivers until scramble!
        if let Some(cs) = self.ball.carrier
            && let Some(c) = self.players.iter().find(|p| p.seat == cs)
        {
            let qb_still_in_pocket = !pass_thrown
                && !intercepted
                && c.team == self.offense
                && (c.x - self.scrimmage_x) * attack_dir(self.offense) < 1.2;
            if qb_still_in_pocket && me.slot > 0 {
                // Cover assigned receiver!
                if let Some(wr) = self
                    .players
                    .iter()
                    .find(|p| p.team == self.offense && p.slot == me.slot)
                {
                    let off_dir = attack_dir(self.offense);
                    let tx = (wr.x + off_dir * 4.2).clamp(-HALF_X + 1.0, HALF_X - 1.0);
                    let tz = wr.z * 0.78;
                    let dx = tx - me.x;
                    let dz = tz - me.z;
                    let d = dx.hypot(dz).max(0.001);
                    return Input::from_stick(Stick {
                        x: dx / d * pace,
                        z: dz / d * pace,
                    });
                }
            }

            let tx = c.x + c.vx * 0.24;
            let tz = c.z + c.vz * 0.24;
            let dx = tx - me.x;
            let dz = tz - me.z;
            let d = dx.hypot(dz).max(0.001);
            let dist = (c.x - me.x).hypot(c.z - me.z);
            return Input {
                stick: Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                },
                crouch: dist < 3.2 && me.dash_cd <= 0.0,
                ..Default::default()
            };
        }

        Input::default()
    }

    fn snapshot(&self) -> Value {
        let phase_str = match self.phase {
            PlayPhase::PreSnap { .. } => "presnap",
            PlayPhase::Live { .. } => "live",
            PlayPhase::Dead { .. } => "dead",
        };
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
            "offense": self.offense,
            "down": self.down,
            "scrimmage_x": self.scrimmage_x,
            "play_name": self.play_call.name(),
            "phase": phase_str,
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

    fn run_bots(game: &mut ArcadeFootball, max_secs: f32) {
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
    fn football_backyard_downs_tackles_and_touchdown() {
        let mut game = ArcadeFootball::new(&[Contestant::person(0), Contestant::person(1)], 4);
        game.setup_play(0, 1, -4.0);
        game.phase = PlayPhase::Live {
            elapsed: 0.3,
            pass_thrown: false,
            intercepted: false,
        };
        // Dive tackle downs the runner and advances from 1st down to 2nd down!
        game.players[0].x = 0.0;
        game.players[0].z = 0.0;
        game.players[1].x = 1.0;
        game.players[1].z = 0.0;
        game.ball.carrier = Some(0);
        let mut events = Vec::new();
        game.step(
            &[(
                1,
                Input {
                    stick: Stick { x: -1.0, z: 0.0 },
                    crouch: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        assert!(events.iter().any(|e| e["kind"] == "fball_tackle"));
        assert!(matches!(game.phase, PlayPhase::Dead { next_offense: 0, next_down: 2, .. }));

        // 4th down tackle forces Turnover on Downs!
        game.setup_play(0, 4, 2.0);
        game.phase = PlayPhase::Live {
            elapsed: 0.3,
            pass_thrown: false,
            intercepted: false,
        };
        game.players[0].x = 3.0;
        game.players[0].z = 0.0;
        game.players[1].x = 3.8;
        game.players[1].z = 0.0;
        game.ball.carrier = Some(0);
        game.step(&[], TICK_DT, &mut events);
        assert!(matches!(game.phase, PlayPhase::Dead { next_offense: 1, next_down: 1, .. }));

        // Endzone run scores +6!
        game.setup_play(0, 1, 8.0);
        game.phase = PlayPhase::Live {
            elapsed: 0.3,
            pass_thrown: false,
            intercepted: false,
        };
        game.players[0].x = ENDZONE_X - 0.1;
        game.players[0].z = 0.0;
        game.players[1].x = -10.0;
        game.ball.carrier = Some(0);
        for _ in 0..10 {
            game.step(
                &[(0, Input::from_stick(Stick { x: 1.0, z: 0.0 }))],
                TICK_DT,
                &mut events,
            );
            if game.scores[0] >= 6 {
                break;
            }
        }
        assert_eq!(game.scores[0], 6);
        assert!(events.iter().any(|e| e["kind"] == "fball_td"));
    }

    #[test]
    fn football_1v1_duels_decisive_across_12_seeds() {
        let mut decisive = 0;
        for seed in 1..=12u64 {
            let players = [Contestant::bot(0, 0.72), Contestant::bot(1, 0.72)];
            let mut game = ArcadeFootball::new(&players, seed);
            game.configure(&json!({"seconds": 25.0}));
            assert_eq!(game.snapshot()["limit"], json!(25.0));
            run_bots(&mut game, 26.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), 2);
            if game.scores[0] != game.scores[1] {
                decisive += 1;
            }
        }
        assert!(decisive >= 8, "expected >=8/12 decisive 1v1 football duels, got {decisive}");
    }

    #[test]
    fn football_4v4_and_5v5_bots_play_cleanly() {
        for count in [8u8, 10u8] {
            let players: Vec<Contestant> = (0..count).map(|s| Contestant::bot(s, 0.65)).collect();
            let mut game = ArcadeFootball::new(&players, 300 + count as u64);
            game.configure(&json!({"seconds": 35.0}));
            run_bots(&mut game, 36.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(game.scores[0] + game.scores[1] > 0, "expected scoring in {count}p football");
        }
    }
}
