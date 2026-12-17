//! Arcade Soccer: crisp 2v2..5v5 (and 1v1) stadium soccer with dribbling,
//! lofted power kicks, slide tackles, aerial headers, and smart team bots.

use std::cmp::Ordering;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "soccer";
pub const LIMIT: f32 = 210.0;
pub const HALF_X: f32 = 16.0;
pub const HALF_Z: f32 = 10.0;
pub const GOAL_HALF_Z: f32 = 2.9;
pub const GOAL_HEIGHT: f32 = 2.8;
pub const BALL_RADIUS: f32 = 0.45;

const PLAYER_RADIUS: f32 = 0.48;
const MAX_SPEED: f32 = 7.5;
const CARRY_SPEED_MULT: f32 = 0.92;
const ACCEL: f32 = 29.0;
const DRAG: f32 = 5.4;
const GRAVITY: f32 = 18.0;
const JUMP_VY: f32 = 7.4;
const CELEBRATE_SECS: f32 = 1.6;
const DASH_DURATION: f32 = 0.26;
const DASH_COOLDOWN: f32 = 1.05;
const DASH_SPEED: f32 = 12.6;
const PASS_SPEED: f32 = 15.4;
const TACKLE_STUN: f32 = 0.55;

#[derive(Clone, Debug)]
pub struct SoccerBall {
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
}

impl SoccerBall {
    fn at_center() -> Self {
        Self {
            x: 0.0,
            y: BALL_RADIUS,
            z: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            carrier: None,
            last_team: None,
            last_seat: None,
            land_x: 0.0,
            land_z: 0.0,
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
        self.land_x = (self.x + self.vx * t).clamp(-HALF_X, HALF_X);
        self.land_z = (self.z + self.vz * t).clamp(-HALF_Z, HALF_Z);
    }
}

#[derive(Clone, Debug)]
pub struct SoccerPlayer {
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
    pub stat_a: u32, // goals
    pub stat_b: u32, // steals
    pub stun: f32,
    pub dash: f32,
    dash_cd: f32,
    pickup_cd: f32,
    shoot_lock: f32,
    pub action: u32,
    pub body_width: f32,
    skill: f32,
    bot_bias: f32,
}

pub struct ArcadeSoccer {
    pub players: Vec<SoccerPlayer>,
    pub ball: SoccerBall,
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

fn kickoff_slot(team: u8, slot: usize, count: usize) -> (f32, f32) {
    let dir = attack_dir(team);
    let (ax, az) = if count <= 1 {
        (-3.2, 0.0)
    } else {
        match slot {
            0 => (-3.0, 0.0),
            1 => (-12.4, 0.0),
            2 => (-6.2, -4.4),
            3 => (-6.2, 4.4),
            _ => (-9.4, if slot % 2 == 0 { -2.2 } else { 2.2 }),
        }
    };
    (ax * dir, az)
}

impl ArcadeSoccer {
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
                let (x, z) = kickoff_slot(team, slot, team_counts[team as usize]);
                SoccerPlayer {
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
                    action: 0,
                    body_width: BodyProfile::new(c.body_width).width,
                    skill: c.skill.clamp(0.0, 1.0),
                    bot_bias: rng.random_range(-0.9..0.9),
                }
            })
            .collect();

        let goalie_slot = [
            usize::from(team_counts[0] >= 2),
            usize::from(team_counts[1] >= 2),
        ];
        let mut game = Self {
            players,
            ball: SoccerBall::at_center(),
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
        game.nudge_kickoff_ball();
        game
    }

    fn score_cap(&self) -> u32 {
        if self.limit <= 30.0 { 3 } else { 5 }
    }

    fn nudge_kickoff_ball(&mut self) {
        // Subtle deterministic kickoff nudge prevents pure 1v1 mirror deadlocks.
        self.ball.x = self.rng.random_range(-0.45..0.45);
        self.ball.z = self.rng.random_range(-0.65..0.65);
        self.ball.vx = self.rng.random_range(-0.9..0.9);
        self.ball.vz = self.rng.random_range(-1.2..1.2);
        self.ball.update_landing();
    }

    fn reset_kickoff(&mut self) {
        self.ball = SoccerBall::at_center();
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
            let (x, z) = kickoff_slot(p.team, form_slot, count);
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
            p.shoot_lock = 0.0;
        }
        self.banner = None;
        self.banner_team = None;
        self.nudge_kickoff_ball();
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
                    .filter(|p| p.team == scoring_team)
                    .min_by(|a, b| {
                        let da = (a.x - self.ball.x).hypot(a.z - self.ball.z);
                        let db = (b.x - self.ball.x).hypot(b.z - self.ball.z);
                        da.total_cmp(&db)
                    })
                    .map(|p| p.seat)
            });

        if let Some(seat) = scorer_seat
            && let Some(p) = self.players.iter_mut().find(|p| p.seat == seat)
        {
            p.stat_a += 1;
            p.score += 3;
        }

        self.ball.carrier = None;
        self.banner = Some("GOAL!".to_string());
        self.banner_team = Some(scoring_team);
        self.celebrate = CELEBRATE_SECS;
        events.push(json!({
            "kind": "soccer_goal",
            "team": scoring_team,
            "seat": scorer_seat,
            "x": self.ball.x,
            "z": self.ball.z,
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

    fn is_goalie(&self, p: &SoccerPlayer) -> bool {
        let count = self.team_counts[p.team as usize];
        count >= 2 && p.slot == self.goalie_slot[p.team as usize] % count
    }

    /// Finds the best teammate to receive a driven pass from `passer_idx`.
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

impl Bout for ArcadeSoccer {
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
            "goal_half_z": GOAL_HALF_Z,
            "goal_height": GOAL_HEIGHT,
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
            // Let ball settle gently inside goal during celebration.
            self.ball.x += self.ball.vx * dt * 0.25;
            self.ball.z += self.ball.vz * dt * 0.25;
            self.ball.vx *= (-4.0 * dt).exp();
            self.ball.vz *= (-4.0 * dt).exp();
            self.ball.y = (self.ball.y + self.ball.vy * dt).max(BALL_RADIUS);
            self.ball.vy -= GRAVITY * dt;
            if self.ball.y <= BALL_RADIUS {
                self.ball.vy = -self.ball.vy * 0.4;
            }
            self.ball.x = self.ball.x.clamp(-HALF_X - 1.5, HALF_X + 1.5);
            self.ball.z = self.ball.z.clamp(-GOAL_HALF_Z + 0.3, GOAL_HALF_Z - 0.3);
            self.ball.update_landing();
            if self.celebrate <= 0.0 {
                self.reset_kickoff();
            }
            if self.time >= self.limit {
                self.finish();
            }
            return;
        }

        // Snapshot carrier info for input checks.
        let carrier_seat = self.ball.carrier;
        let carrier_info = carrier_seat.and_then(|s| {
            self.players
                .iter()
                .find(|p| p.seat == s)
                .map(|p| (p.seat, p.team, p.x, p.z))
        });

        let mut kicked: Option<(usize, f32, f32, f32)> = None;
        let mut pass_req: Option<(usize, f32, f32)> = None;

        // 1. Update players (movement, jump, tackle dash, pass/kick request).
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
            p.pickup_cd = (p.pickup_cd - dt).max(0.0);
            p.shoot_lock = (p.shoot_lock - dt).max(0.0);

            let is_carrier = carrier_seat == Some(p.seat);

            if p.stun <= 0.0 {
                let slen = stick.x.hypot(stick.z);
                if slen > 0.12 {
                    p.fx = stick.x / slen;
                    p.fz = stick.z / slen;
                }

                // Jump for aerial headers/blocks.
                if input.jump && p.y <= 0.01 {
                    p.vy = JUMP_VY;
                }

                // Kick while carrying.
                if input.fire && is_carrier && p.shoot_lock <= 0.0 {
                    let (ax, az) = if slen > 0.12 {
                        (stick.x / slen, stick.z / slen)
                    } else {
                        (p.fx, p.fz)
                    };
                    let speed_bonus = p.vx.hypot(p.vz) / MAX_SPEED;
                    kicked = Some((idx, ax, az, speed_bonus.clamp(0.0, 1.2)));
                }

                // Crisp driven ground pass (`crouch` / RMB / Shift while carrying with teammates)!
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

                // Slide tackle / sprint dash: crouch (when not passing) OR fire when not carrying near enemy carrier.
                let fire_tackle = input.fire
                    && !is_carrier
                    && carrier_info.is_some_and(|(_, ct, cx, cz)| {
                        ct != p.team && (p.x - cx).hypot(p.z - cz) < 4.5
                    });
                if ((input.crouch && !did_pass) || fire_tackle) && p.dash_cd <= 0.0 {
                    let (dx, dz) = if fire_tackle {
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
                    p.dash = DASH_DURATION;
                    p.dash_cd = DASH_COOLDOWN;
                    p.vx = dx * DASH_SPEED * body.speed;
                    p.vz = dz * DASH_SPEED * body.speed;
                    p.action = p.action.wrapping_add(1);
                }

                if p.dash <= 0.0 {
                    let drag = (-DRAG * dt).exp();
                    p.vx = (p.vx + stick.x * ACCEL * body.acceleration * dt) * drag;
                    p.vz = (p.vz + stick.z * ACCEL * body.acceleration * dt) * drag;
                    let mult = if is_carrier { CARRY_SPEED_MULT } else { 1.0 };
                    let cap = MAX_SPEED * body.speed * mult;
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
                let drag = (-4.0 * dt).exp();
                p.vx *= drag;
                p.vz *= drag;
            }

            // Integrate position & jump.
            p.x += p.vx * dt;
            p.z += p.vz * dt;
            if p.y > 0.0 || p.vy > 0.0 {
                p.y += p.vy * dt;
                p.vy -= GRAVITY * dt;
                if p.y <= 0.0 {
                    p.y = 0.0;
                    p.vy = 0.0;
                }
            }

            let pr = PLAYER_RADIUS * body.radius;
            p.x = p.x.clamp(-HALF_X + pr, HALF_X - pr);
            p.z = p.z.clamp(-HALF_Z + pr, HALF_Z - pr);
        }

        // 2. Player-player collisions & slide-tackle steals.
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

                // Check tackle steals between opponents.
                if p.team != q.team {
                    let p_tackle = p.dash > 0.0 && q.stun <= 0.0 && dist < 1.38 * pa.reach;
                    let q_tackle = q.dash > 0.0 && p.stun <= 0.0 && dist < 1.38 * pb.reach;
                    if p_tackle && !q_tackle {
                        let nx = if dist > 0.001 { dx / dist } else { p.fx };
                        let nz = if dist > 0.001 { dz / dist } else { p.fz };
                        q.stun = TACKLE_STUN * pb.stun;
                        q.vx = nx * 7.5;
                        q.vz = nz * 7.5;
                        q.pickup_cd = 0.75;
                        let stole = self.ball.carrier == Some(q.seat);
                        if stole {
                            self.ball.carrier = Some(p.seat);
                            self.ball.last_team = Some(p.team);
                            self.ball.last_seat = Some(p.seat);
                            p.shoot_lock = 0.30;
                            p.stat_b += 1;
                            p.score += 1;
                        }
                        events.push(json!({
                            "kind": "soccer_tackle",
                            "seat": p.seat,
                            "victim": q.seat,
                            "steal": stole,
                            "x": q.x,
                            "z": q.z,
                        }));
                    } else if q_tackle && !p_tackle {
                        let nx = if dist > 0.001 { -dx / dist } else { q.fx };
                        let nz = if dist > 0.001 { -dz / dist } else { q.fz };
                        p.stun = TACKLE_STUN * pa.stun;
                        p.vx = nx * 7.5;
                        p.vz = nz * 7.5;
                        p.pickup_cd = 0.75;
                        let stole = self.ball.carrier == Some(p.seat);
                        if stole {
                            self.ball.carrier = Some(q.seat);
                            self.ball.last_team = Some(q.team);
                            self.ball.last_seat = Some(q.seat);
                            q.shoot_lock = 0.30;
                            q.stat_b += 1;
                            q.score += 1;
                        }
                        events.push(json!({
                            "kind": "soccer_tackle",
                            "seat": q.seat,
                            "victim": p.seat,
                            "steal": stole,
                            "x": p.x,
                            "z": p.z,
                        }));
                    }
                }
            }
        }

        // 3a. Process crisp teammate pass if requested and still carrying.
        if let Some((idx, ax, az)) = pass_req {
            let seat = self.players[idx].seat;
            if self.ball.carrier == Some(seat)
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
                let (kx, kz) = (dx / d, dz / d);

                self.ball.carrier = None;
                self.ball.vx = kx * PASS_SPEED;
                self.ball.vz = kz * PASS_SPEED;
                self.ball.vy = 1.65;
                self.ball.last_team = Some(team);
                self.ball.last_seat = Some(seat);
                let target_seat = self.players[mate_idx].seat;
                self.players[idx].fx = kx;
                self.players[idx].fz = kz;
                self.players[idx].pickup_cd = 0.36;
                self.players[idx].action = self.players[idx].action.wrapping_add(1);
                events.push(json!({
                    "kind": "soccer_pass",
                    "seat": seat,
                    "target": target_seat,
                    "team": team,
                    "x": self.ball.x,
                    "z": self.ball.z,
                }));
            }
        }

        // 3b. Process kick if requested and still carrying.
        if let Some((idx, ax, az, speed_bonus)) = kicked {
            let seat = self.players[idx].seat;
            if self.ball.carrier == Some(seat) {
                let team = self.players[idx].team;
                let px = self.players[idx].x;
                let pz = self.players[idx].z;
                let goal_x = attack_dir(team) * HALF_X;
                let gx = goal_x - px;
                let gz = (pz * 0.35).clamp(-GOAL_HALF_Z * 0.72, GOAL_HALF_Z * 0.72) - pz;
                let gd = gx.hypot(gz).max(0.001);
                let (gnx, gnz) = (gx / gd, gz / gd);

                // Gentle auto-assist toward enemy goal if facing roughly toward it.
                let (kx, kz) = if ax * gnx + az * gnz > 0.42 {
                    let bx = ax * 0.55 + gnx * 0.45;
                    let bz = az * 0.55 + gnz * 0.45;
                    let bd = bx.hypot(bz).max(0.001);
                    (bx / bd, bz / bd)
                } else {
                    (ax, az)
                };

                let kick_speed = 19.0 + speed_bonus * 2.2;
                self.ball.carrier = None;
                self.ball.vx = kx * kick_speed;
                self.ball.vz = kz * kick_speed;
                self.ball.vy = (3.6 + speed_bonus * 1.5).clamp(3.5, 5.5);
                self.ball.last_team = Some(team);
                self.ball.last_seat = Some(seat);
                self.players[idx].pickup_cd = 0.28;
                self.players[idx].action = self.players[idx].action.wrapping_add(1);
                events.push(json!({
                    "kind": "soccer_kick",
                    "seat": seat,
                    "team": team,
                    "x": self.ball.x,
                    "z": self.ball.z,
                }));
            }
        }

        // 4. Ball update (carried tether vs free flight).
        if let Some(cseat) = self.ball.carrier {
            if let Some(p) = self.players.iter().find(|p| p.seat == cseat) {
                if p.stun > 0.0 {
                    self.ball.carrier = None;
                } else {
                    let tx = p.x + p.fx * 0.95;
                    let tz = p.z + p.fz * 0.95;
                    let alpha = 1.0 - (-22.0 * dt).exp();
                    self.ball.x += (tx - self.ball.x) * alpha;
                    self.ball.z += (tz - self.ball.z) * alpha;
                    self.ball.y = BALL_RADIUS;
                    self.ball.vx = p.vx;
                    self.ball.vy = 0.0;
                    self.ball.vz = p.vz;

                    // Check walk-in goal while dribbling!
                    if self.ball.x.abs() >= HALF_X - 0.15
                        && self.ball.z.abs() < GOAL_HALF_Z - BALL_RADIUS * 0.35
                    {
                        let scoring_team = if self.ball.x > 0.0 { 0 } else { 1 };
                        self.score_goal(scoring_team, events);
                        if self.time >= self.limit && self.result.is_none() {
                            self.finish();
                        }
                        return;
                    }
                    self.ball.x = self.ball.x.clamp(-HALF_X + BALL_RADIUS, HALF_X - BALL_RADIUS);
                    self.ball.z = self.ball.z.clamp(-HALF_Z + BALL_RADIUS, HALF_Z - BALL_RADIUS);
                }
            } else {
                self.ball.carrier = None;
            }
        }

        if self.ball.carrier.is_none() {
            let prev_x = self.ball.x;
            self.ball.x += self.ball.vx * dt;
            self.ball.z += self.ball.vz * dt;
            self.ball.y += self.ball.vy * dt;
            self.ball.vy -= GRAVITY * dt;

            if self.ball.y <= BALL_RADIUS {
                self.ball.y = BALL_RADIUS;
                if self.ball.vy.abs() > 1.2 {
                    self.ball.vy = -self.ball.vy * 0.62;
                } else {
                    self.ball.vy = 0.0;
                }
                let roll = (-1.65 * dt).exp();
                self.ball.vx *= roll;
                self.ball.vz *= roll;
            } else {
                let air = (-0.28 * dt).exp();
                self.ball.vx *= air;
                self.ball.vz *= air;
            }

            // Sidelines.
            if self.ball.z.abs() > HALF_Z - BALL_RADIUS {
                self.ball.z = self.ball.z.signum() * (HALF_Z - BALL_RADIUS);
                self.ball.vz = -self.ball.vz * 0.78;
            }

            // Goal lines, posts, crossbar, and scoring.
            if self.ball.x.abs() > HALF_X - BALL_RADIUS {
                let side_sign = self.ball.x.signum();
                let post_hit = (self.ball.z.abs() - GOAL_HALF_Z).abs() < BALL_RADIUS + 0.16
                    && self.ball.y <= GOAL_HEIGHT + 0.2;
                let bar_hit = self.ball.z.abs() <= GOAL_HALF_Z + 0.15
                    && (self.ball.y - GOAL_HEIGHT).abs() < BALL_RADIUS + 0.16;

                if post_hit || bar_hit {
                    self.ball.x = side_sign * (HALF_X - BALL_RADIUS);
                    self.ball.vx = -self.ball.vx * 0.76;
                    if post_hit {
                        self.ball.vz += if self.ball.z >= 0.0 { 2.2 } else { -2.2 };
                    }
                    if bar_hit {
                        self.ball.vy = self.ball.vy.abs().max(2.5);
                    }
                    events.push(json!({
                        "kind": "soccer_post",
                        "x": side_sign * HALF_X,
                        "y": self.ball.y,
                        "z": self.ball.z,
                    }));
                } else if self.ball.z.abs() < GOAL_HALF_Z - BALL_RADIUS * 0.3
                    && self.ball.y < GOAL_HEIGHT - BALL_RADIUS * 0.2
                {
                    if self.ball.x.abs() >= HALF_X + 0.12
                        || (prev_x.abs() <= HALF_X && self.ball.x.abs() > HALF_X)
                    {
                        let scoring_team = if side_sign > 0.0 { 0 } else { 1 };
                        self.score_goal(scoring_team, events);
                        if self.time >= self.limit && self.result.is_none() {
                            self.finish();
                        }
                        return;
                    }
                } else {
                    self.ball.x = side_sign * (HALF_X - BALL_RADIUS);
                    self.ball.vx = -self.ball.vx * 0.78;
                }
            }

            // Ball pickup or aerial header/block!
            let mut best: Option<(usize, f32)> = None;
            for (i, p) in self.players.iter().enumerate() {
                if p.stun > 0.0 || p.pickup_cd > 0.0 {
                    continue;
                }
                let body = BodyProfile::new(p.body_width);
                let d2 = (p.x - self.ball.x).hypot(p.z - self.ball.z);
                let reach = (PLAYER_RADIUS * body.radius + BALL_RADIUS + 0.34) * body.reach;
                let max_h = p.y + 1.25;
                if d2 <= reach && self.ball.y <= max_h {
                    if best.is_none_or(|(_, bd)| d2 < bd) {
                        best = Some((i, d2));
                    }
                }
            }

            if let Some((idx, _)) = best {
                let p = &mut self.players[idx];
                if p.y > 0.35 && self.ball.y > 0.85 {
                    // Aerial header / block!
                    let gx = attack_dir(p.team) * HALF_X - p.x;
                    let gz = -p.z * 0.5;
                    let gd = gx.hypot(gz).max(0.001);
                    let hx = p.fx * 0.55 + (gx / gd) * 0.45;
                    let hz = p.fz * 0.55 + (gz / gd) * 0.45;
                    let hd = hx.hypot(hz).max(0.001);
                    self.ball.vx = (hx / hd) * 16.5;
                    self.ball.vz = (hz / hd) * 16.5;
                    self.ball.vy = 3.6;
                    self.ball.last_team = Some(p.team);
                    self.ball.last_seat = Some(p.seat);
                    p.pickup_cd = 0.25;
                    p.action = p.action.wrapping_add(1);
                    events.push(json!({
                        "kind": "soccer_kick",
                        "seat": p.seat,
                        "team": p.team,
                        "header": true,
                        "x": self.ball.x,
                        "z": self.ball.z,
                    }));
                } else {
                    self.ball.carrier = Some(p.seat);
                    self.ball.last_team = Some(p.team);
                    self.ball.last_seat = Some(p.seat);
                    p.shoot_lock = 0.25;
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
        if me.stun > 0.0 {
            return Input::default();
        }

        let dir = attack_dir(me.team);
        let enemy_goal_x = dir * HALF_X;
        let own_goal_x = -dir * HALF_X;
        let pace = 0.78 + me.skill * 0.22;

        // Goalie logic (when >= 2 per team, slot 1).
        if self.is_goalie(&me) {
            if self.ball.carrier == Some(me.seat) {
                // Immediately clear downfield!
                return Input {
                    stick: Stick {
                        x: dir,
                        z: (me.bot_bias * 0.4).clamp(-0.5, 0.5),
                    },
                    fire: true,
                    ..Default::default()
                };
            }
            let ball_near_goal = (self.ball.x - own_goal_x).abs() < 5.5;
            let (tx, tz) = if ball_near_goal {
                (self.ball.x, self.ball.z)
            } else {
                (
                    own_goal_x + dir * 2.1,
                    self.ball.z.clamp(-GOAL_HALF_Z * 0.85, GOAL_HALF_Z * 0.85),
                )
            };
            let dx = tx - me.x;
            let dz = tz - me.z;
            let d = dx.hypot(dz);
            let stick = if d > 0.25 {
                Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                }
            } else {
                Stick::default()
            };
            let jump = self.ball.y > 1.35 && (self.ball.x - me.x).hypot(self.ball.z - me.z) < 2.2;
            return Input {
                stick,
                jump,
                ..Default::default()
            };
        }

        // Field player carrying the ball: drive & shoot!
        if self.ball.carrier == Some(me.seat) {
            // Find opponent goalie / closest defender in front to pick open corner.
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
            let corner_z = if opp_goalie_z >= 0.0 {
                -GOAL_HALF_Z * 0.62
            } else {
                GOAL_HALF_Z * 0.62
            };
            let aim_z = corner_z + me.bot_bias * (1.0 - me.skill * 0.6) * 0.8;
            let dist_to_goal = (enemy_goal_x - me.x).hypot(aim_z - me.z);

            // Shoot if in range and facing goal!
            let in_range = dist_to_goal < 11.2 && (enemy_goal_x - me.x) * dir > 1.5;
            if in_range {
                let dx = enemy_goal_x - me.x;
                let dz = aim_z - me.z;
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

            // Otherwise weave around nearest blocking defender toward goal.
            let mut tx = enemy_goal_x - dir * 4.5;
            let mut tz = aim_z;
            if let Some(def) = self
                .players
                .iter()
                .filter(|p| p.team != me.team && (p.x - me.x) * dir > -0.5)
                .min_by(|a, b| {
                    (a.x - me.x)
                        .hypot(a.z - me.z)
                        .total_cmp(&(b.x - me.x).hypot(b.z - me.z))
                })
            {
                let dd = (def.x - me.x).hypot(def.z - me.z);
                if dd < 3.6 {
                    let dodge = if me.z >= def.z { 3.5 } else { -3.5 };
                    tz = (me.z + dodge).clamp(-HALF_Z + 1.5, HALF_Z - 1.5);
                    tx = me.x + dir * 4.0;
                }
            }
            let dx = tx - me.x;
            let dz = tz - me.z;
            let d = dx.hypot(dz).max(0.001);
            let sprint = me.dash_cd <= 0.0 && dist_to_goal > 10.0 && (me.x * dir) > -4.0;
            return Input {
                stick: Stick {
                    x: dx / d * pace,
                    z: dz / d * pace,
                },
                crouch: sprint,
                ..Default::default()
            };
        }

        // Teammate is carrying: make an open attacking run.
        if let Some(cseat) = self.ball.carrier
            && let Some(carrier) = self.players.iter().find(|p| p.seat == cseat)
            && carrier.team == me.team
        {
            let lane_z = if me.slot % 2 == 0 { -4.5 } else { 4.5 };
            let tx = (carrier.x + dir * 5.0).clamp(-HALF_X + 2.0, HALF_X - 2.0);
            let tz = lane_z;
            let dx = tx - me.x;
            let dz = tz - me.z;
            let d = dx.hypot(dz).max(0.001);
            return Input::from_stick(Stick {
                x: dx / d * (pace * 0.85),
                z: dz / d * (pace * 0.85),
            });
        }

        // Defending enemy carrier or chasing loose ball.
        let (tx, tz, should_tackle) = if let Some(cseat) = self.ball.carrier
            && let Some(carrier) = self.players.iter().find(|p| p.seat == cseat)
        {
            let lead_x = carrier.x + carrier.vx * 0.18;
            let lead_z = carrier.z + carrier.vz * 0.18;
            let dist = (carrier.x - me.x).hypot(carrier.z - me.z);
            (lead_x, lead_z, dist < 2.9 && me.dash_cd <= 0.0)
        } else {
            let lx = self.ball.x + self.ball.vx * 0.22;
            let lz = self.ball.z + self.ball.vz * 0.22;
            (lx.clamp(-HALF_X + 0.8, HALF_X - 0.8), lz.clamp(-HALF_Z + 0.8, HALF_Z - 0.8), false)
        };

        let dx = tx - me.x;
        let dz = tz - me.z;
        let d = dx.hypot(dz).max(0.001);
        let jump = self.ball.carrier.is_none()
            && self.ball.y > 1.25
            && (self.ball.x - me.x).hypot(self.ball.z - me.z) < 2.0;

        Input {
            stick: Stick {
                x: dx / d * pace,
                z: dz / d * pace,
            },
            crouch: should_tackle,
            jump,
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

    fn run_bots(game: &mut ArcadeSoccer, max_secs: f32) {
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
    fn soccer_team_split_and_configure() {
        let players: Vec<Contestant> = (0..8).map(|s| Contestant::bot(s, 0.6)).collect();
        let mut game = ArcadeSoccer::new(&players, 1);
        game.configure(&json!({"seconds": 20.0}));
        assert_eq!(game.snapshot()["limit"], json!(20.0));
        assert_eq!(game.players.iter().filter(|p| p.team == 0).count(), 4);
        assert_eq!(game.players.iter().filter(|p| p.team == 1).count(), 4);
    }

    #[test]
    fn soccer_direct_kick_scores_goal_and_emits_event() {
        let mut game = ArcadeSoccer::new(&[Contestant::person(0), Contestant::person(1)], 7);
        game.players[0].x = 11.0;
        game.players[0].z = 0.0;
        game.players[0].fx = 1.0;
        game.players[0].fz = 0.0;
        game.players[1].x = -12.0;
        game.players[1].z = 5.0;
        game.ball.carrier = Some(0);
        game.ball.x = 11.9;
        game.ball.z = 0.0;

        let mut events = Vec::new();
        game.step(
            &[(
                0,
                Input {
                    stick: Stick { x: 1.0, z: 0.0 },
                    fire: true,
                    ..Default::default()
                },
            )],
            TICK_DT,
            &mut events,
        );
        assert!(events.iter().any(|e| e["kind"] == "soccer_kick"));
        for _ in 0..60 {
            game.step(&[], TICK_DT, &mut events);
            if game.scores[0] > 0 {
                break;
            }
        }
        assert_eq!(game.scores[0], 1);
        assert!(events.iter().any(|e| e["kind"] == "soccer_goal"));
    }

    #[test]
    fn soccer_1v1_duels_decisive_across_12_seeds() {
        let mut decisive = 0;
        for seed in 1..=12u64 {
            let players = [Contestant::bot(0, 0.7), Contestant::bot(1, 0.7)];
            let mut game = ArcadeSoccer::new(&players, seed);
            game.configure(&json!({"seconds": 20.0}));
            run_bots(&mut game, 21.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), 2);
            if game.scores[0] != game.scores[1] {
                decisive += 1;
            }
        }
        assert!(decisive >= 10, "expected >=10/12 decisive 1v1 soccer duels, got {decisive}");
    }

    #[test]
    fn soccer_4v4_and_5v5_bots_play_cleanly() {
        for count in [8u8, 10u8] {
            let players: Vec<Contestant> = (0..count).map(|s| Contestant::bot(s, 0.65)).collect();
            let mut game = ArcadeSoccer::new(&players, 42 + count as u64);
            game.configure(&json!({"seconds": 25.0}));
            run_bots(&mut game, 26.0);
            let places = game.placements().expect("must finish");
            assert_eq!(places.iter().flatten().count(), count as usize);
            assert!(game.scores[0] + game.scores[1] > 0, "expected active scoring in {count}p");
        }
    }

    #[test]
    fn soccer_nan_inputs_safe() {
        let mut game = ArcadeSoccer::new(&[Contestant::person(0), Contestant::person(1)], 9);
        let mut events = Vec::new();
        for _ in 0..120 {
            game.step(
                &[(
                    0,
                    Input {
                        stick: Stick { x: f32::NAN, z: f32::INFINITY },
                        fire: true,
                        crouch: true,
                        jump: true,
                        ..Default::default()
                    },
                )],
                TICK_DT,
                &mut events,
            );
        }
        assert!(game.players[0].x.is_finite() && game.players[0].z.is_finite());
        assert!(game.ball.x.is_finite() && game.ball.z.is_finite());
    }

    #[test]
    fn soccer_passing_and_goalie_rotation_after_goal_against() {
        let players = [
            Contestant::person(0).on_team(0),
            Contestant::person(1).on_team(0),
            Contestant::person(2).on_team(1),
            Contestant::person(3).on_team(1),
        ];
        let mut game = ArcadeSoccer::new(&players, 88);
        assert!(game.is_goalie(&game.players[1]), "slot 1 starts as blue goalie");
        assert!(game.is_goalie(&game.players[3]), "slot 1 starts as orange goalie");

        game.ball.carrier = Some(0);
        game.players[0].x = -2.0;
        game.players[0].z = 0.0;
        game.players[1].x = 4.0;
        game.players[1].z = 1.5;
        let mut events = Vec::new();
        game.step(&[(0, Input { stick: Stick { x: 1.0, z: 0.0 }, crouch: true, ..Default::default() })], TICK_DT, &mut events);
        assert!(events.iter().any(|e| e["kind"] == "soccer_pass" && e["seat"] == 0 && e["target"] == 1),
            "carrying player pressing crouch must emit soccer_pass to teammate");
        assert!(game.ball.carrier.is_none() && game.ball.vx > 8.0, "pass launches ball toward teammate");

        // Goalie rotation on conceding team after goal against!
        game.score_goal(1, &mut events);
        assert!(game.is_goalie(&game.players[0]), "conceding team (blue) rotates goalie to slot 0");
        assert!(!game.is_goalie(&game.players[1]), "former blue goalie rotates out");
        assert!(game.is_goalie(&game.players[3]), "scoring team (orange) keeps its goalie");
    }
}
