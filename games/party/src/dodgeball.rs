//! Dodgeball: five balls on the centre line of a gym. Run one down, throw it
//! at a rival to knock them out for a few seconds, or catch one out of the air
//! to send the thrower off instead. Most hits when the whistle goes wins.

use std::collections::HashMap;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::fpmove::{self, Block, Body, EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_RADIUS};
use crate::bout::{BodyProfile, Contestant, Input, Bout, Skill, Stick};

pub const COURT_HALF_X: f32 = 12.0;
pub const COURT_HALF_Z: f32 = 16.0;
pub const BALL_RADIUS: f32 = 0.33;
pub const BALL_COUNT: usize = 5;
pub const THROW_SPEED: f32 = 22.0;
pub const LIVE_SECONDS: f32 = 2.2;
pub const PICKUP_RANGE: f32 = 1.3;
pub const CATCH_RANGE: f32 = 2.8;
pub const CATCH_WINDOW: f32 = 0.34;
pub const CATCH_COOLDOWN: f32 = 0.85;
pub const DIVE_SECONDS: f32 = 0.42;
pub const DIVE_IFRAMES: f32 = 0.28;
pub const DIVE_COOLDOWN: f32 = 1.25;
pub const DIVE_SPEED: f32 = 13.5;
pub const DIVE_HOP: f32 = 2.9;
pub const DIVE_HEIGHT: f32 = 0.78;
pub const OUT_SECONDS: f32 = 4.0;
pub const ROUND_SECONDS: f32 = 210.0;

const BALL_GRAVITY: f32 = 9.0;
const BALL_BOUNCE: f32 = 0.45;
const BALL_ROLL_DRAG: f32 = 1.8;
const THROW_COOLDOWN: f32 = 0.35;
const BOT_AIM_DELAY: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BallState {
    Idle,
    Held(u8),
    Live(u8),
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub id: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub state: BallState,
    pub live_for: f32,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub seat: u8,
    pub body: Body,
    pub body_width: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub hits: u32,
    pub outs: u32,
    pub out_for: f32,
    pub cooldown: f32,
    pub catch_for: f32,
    pub catch_cd: f32,
    catch_held: bool,
    pub dive_for: f32,
    pub dive_cd: f32,
    dive_held: bool,
    pub end: f32,
}

impl Player {
    pub fn playing(&self) -> bool {
        self.out_for <= 0.0
    }

    fn eye(&self) -> (f32, f32, f32) {
        (self.body.x, self.body.y + EYE_HEIGHT, self.body.z)
    }

    fn chest(&self) -> (f32, f32, f32) {
        (self.body.x, self.body.y + PLAYER_HEIGHT * 0.55, self.body.z)
    }
}

#[derive(Clone, Debug, Default)]
struct BotBrain {
    think_in: f32,
    aim_for: f32,
    strafe: f32,
    aim_error: f32,
}

/// Low crates to duck behind, away from the centre line.
pub fn court() -> Vec<Block> {
    let mut blocks = Vec::new();
    for (sx, sz) in [(1.0f32, 1.0f32), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        blocks.push(Block {
            x: 7.5 * sx,
            z: 7.0 * sz,
            hx: 1.4,
            hz: 1.0,
            top: 1.0,
            bottom: 0.0,
        });
    }
    blocks
}

pub struct Dodgeball {
    /// Partners, when played in pairs: a ball passes them by.
    allies: HashMap<u8, u8>,
    pub players: Vec<Player>,
    pub balls: Vec<Ball>,
    pub time: f32,
    limit: f32,
    blocks: Vec<Block>,
    rng: StdRng,
    brains: HashMap<u8, BotBrain>,
    skills: HashMap<u8, Skill>,
    placements: Option<Vec<Vec<u8>>>,
    /// How much bigger than the gym for four, for the size of the crowd.
    size: f32,
    half_x: f32,
    half_z: f32,
}

impl Dodgeball {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let size = crate::bout::crowd_scale(contestants.len());
        let (half_x, half_z) = (COURT_HALF_X * size, COURT_HALF_Z * size);
        // Each end lines up across the court, centred on the middle; two a
        // side is the layout it was built for.
        let per_end = contestants.len().div_ceil(2).max(2);
        // Halves take turns, so a pair faces off across the line.
        let players = contestants
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let end = if i % 2 == 0 { -1.0 } else { 1.0 };
                let spread = ((i / 2) as f32 - (per_end - 1) as f32 / 2.0) * 6.0 * size;
                let mut player = Player {
                    seat: c.seat,
                    body: Body::default(),
                    body_width: c.body_width,
                    yaw: if end < 0.0 { std::f32::consts::PI } else { 0.0 },
                    pitch: 0.0,
                    hits: 0,
                    outs: 0,
                    out_for: 0.0,
                    cooldown: 0.0,
                    catch_for: 0.0,
                    catch_cd: 0.0,
                    catch_held: false,
                    dive_for: 0.0,
                    dive_cd: 0.0,
                    dive_held: false,
                    end,
                };
                player.body.x = spread;
                player.body.z = end * (half_z - 2.0);
                player.body.on_ground = true;
                player
            })
            .collect();
        let brains = contestants
            .iter()
            .filter(|c| c.is_bot)
            .map(|c| {
                (
                    c.seat,
                    BotBrain {
                        think_in: 0.2,
                        ..Default::default()
                    },
                )
            })
            .collect();
        Dodgeball {
            allies: contestants.iter().filter_map(|c| c.ally.map(|ally| (c.seat, ally))).collect(),
            players,
            // More players get more balls, and the court grows to fit the line.
            balls: line_of_balls(crate::bout::crowd_count(BALL_COUNT, contestants.len())),
            time: 0.0,
            limit: ROUND_SECONDS,
            blocks: crate::shooter::stretch(court(), size),
            rng: StdRng::seed_from_u64(seed),
            brains,
            skills: contestants
                .iter()
                .map(|c| (c.seat, Skill(c.skill)))
                .collect(),
            placements: None,
            size,
            half_x,
            half_z,
        }
    }

    fn skill(&self, seat: u8) -> Skill {
        self.skills.get(&seat).copied().unwrap_or_default()
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    fn player(&self, seat: u8) -> Option<&Player> {
        self.players.iter().find(|p| p.seat == seat)
    }

    fn held_by(&self, seat: u8) -> Option<usize> {
        self.balls
            .iter()
            .position(|b| b.state == BallState::Held(seat))
    }

    fn step_balls(&mut self, dt: f32, events: &mut Vec<Value>) {
        struct Carrier {
            seat: u8,
            eye: (f32, f32, f32),
            look: (f32, f32, f32),
        }
        let carriers: Vec<Carrier> = self
            .players
            .iter()
            .map(|p| Carrier {
                seat: p.seat,
                eye: p.eye(),
                look: fpmove::look(p.yaw, p.pitch),
            })
            .collect();
        for ball in self.balls.iter_mut() {
            match ball.state {
                BallState::Held(seat) => {
                    if let Some(carrier) = carriers.iter().find(|c| c.seat == seat) {
                        let (eye, look) = (carrier.eye, carrier.look);
                        ball.x = eye.0 + look.0 * 0.55;
                        ball.y = eye.1 - 0.25 + look.1 * 0.55;
                        ball.z = eye.2 + look.2 * 0.55;
                        ball.vx = 0.0;
                        ball.vy = 0.0;
                        ball.vz = 0.0;
                    }
                }
                BallState::Idle | BallState::Live(_) => {
                    if let BallState::Live(_) = ball.state {
                        ball.live_for -= dt;
                        if ball.live_for <= 0.0 {
                            ball.state = BallState::Idle;
                        }
                    }
                    ball.vy -= BALL_GRAVITY * dt;
                    ball.x += ball.vx * dt;
                    ball.y += ball.vy * dt;
                    ball.z += ball.vz * dt;
                    if ball.y <= BALL_RADIUS {
                        ball.y = BALL_RADIUS;
                        if ball.vy < -0.5 {
                            ball.vy = -ball.vy * BALL_BOUNCE;
                            events.push(json!({ "kind": "bounce", "id": ball.id, "x": round(ball.x), "z": round(ball.z) }));
                        } else {
                            ball.vy = 0.0;
                            let keep = (-BALL_ROLL_DRAG * dt).exp();
                            ball.vx *= keep;
                            ball.vz *= keep;
                        }
                    }
                    for block in &self.blocks {
                        let min_x = block.x - block.hx;
                        let max_x = block.x + block.hx;
                        let min_y = block.bottom;
                        let max_y = block.top;
                        let min_z = block.z - block.hz;
                        let max_z = block.z + block.hz;

                        let cx = ball.x.clamp(min_x, max_x);
                        let cy = ball.y.clamp(min_y, max_y);
                        let cz = ball.z.clamp(min_z, max_z);

                        let dx = ball.x - cx;
                        let dy = ball.y - cy;
                        let dz = ball.z - cz;
                        let dist_sq = dx * dx + dy * dy + dz * dz;
                        if dist_sq >= BALL_RADIUS * BALL_RADIUS {
                            continue;
                        }
                        if dist_sq > 1e-8 {
                            let dist = dist_sq.sqrt();
                            let (nx, ny, nz) = (dx / dist, dy / dist, dz / dist);
                            let push = BALL_RADIUS - dist;
                            ball.x += nx * push;
                            ball.y += ny * push;
                            ball.z += nz * push;
                            let vn = ball.vx * nx + ball.vy * ny + ball.vz * nz;
                            if vn < 0.0 {
                                let bounce = if ny > 0.7 && vn > -0.5 { 0.0 } else { BALL_BOUNCE };
                                ball.vx -= (1.0 + bounce) * vn * nx;
                                ball.vy -= (1.0 + bounce) * vn * ny;
                                ball.vz -= (1.0 + bounce) * vn * nz;
                                if vn < -0.5 {
                                    events.push(json!({ "kind": "bounce", "id": ball.id, "x": round(ball.x), "z": round(ball.z) }));
                                }
                            }
                        } else {
                            let left = (ball.x - min_x).abs();
                            let right = (max_x - ball.x).abs();
                            let down = (ball.y - min_y).abs();
                            let up = (max_y - ball.y).abs();
                            let back = (ball.z - min_z).abs();
                            let front = (max_z - ball.z).abs();
                            let least = left.min(right).min(down).min(up).min(back).min(front);
                            if least == up {
                                ball.y = max_y + BALL_RADIUS;
                                if ball.vy < 0.0 {
                                    ball.vy = -ball.vy * BALL_BOUNCE;
                                }
                            } else if least == down {
                                ball.y = min_y - BALL_RADIUS;
                                if ball.vy > 0.0 {
                                    ball.vy = -ball.vy * BALL_BOUNCE;
                                }
                            } else if least == left {
                                ball.x = min_x - BALL_RADIUS;
                                if ball.vx > 0.0 {
                                    ball.vx = -ball.vx * BALL_BOUNCE;
                                }
                            } else if least == right {
                                ball.x = max_x + BALL_RADIUS;
                                if ball.vx < 0.0 {
                                    ball.vx = -ball.vx * BALL_BOUNCE;
                                }
                            } else if least == back {
                                ball.z = min_z - BALL_RADIUS;
                                if ball.vz > 0.0 {
                                    ball.vz = -ball.vz * BALL_BOUNCE;
                                }
                            } else {
                                ball.z = max_z + BALL_RADIUS;
                                if ball.vz < 0.0 {
                                    ball.vz = -ball.vz * BALL_BOUNCE;
                                }
                            }
                        }
                    }
                    let bound_x = self.half_x - BALL_RADIUS;
                    let bound_z = self.half_z - BALL_RADIUS;
                    if ball.x.abs() > bound_x {
                        ball.x = ball.x.clamp(-bound_x, bound_x);
                        ball.vx = -ball.vx * BALL_BOUNCE;
                    }
                    if ball.z.abs() > bound_z {
                        ball.z = ball.z.clamp(-bound_z, bound_z);
                        ball.vz = -ball.vz * BALL_BOUNCE;
                    }
                }
            }
        }
    }

    /// A live ball meeting someone knocks them out and dies where it lands,
    /// unless they are in dive i-frames or ducking cleanly underneath it.
    fn resolve_hits(&mut self, events: &mut Vec<Value>) {
        let mut knocked: Vec<(u8, u8, u8)> = Vec::new();
        for ball in self.balls.iter_mut() {
            let BallState::Live(thrower) = ball.state else {
                continue;
            };
            for player in self.players.iter() {
                if player.seat == thrower || !player.playing() {
                    continue;
                }
                // Brief evasion invulnerability at the start of a dodge-dive.
                if player.dive_for > DIVE_SECONDS - DIVE_IFRAMES {
                    continue;
                }
                // A partner's ball goes straight past.
                if crate::bout::allied(self.allies.get(&thrower).copied(), self.allies.get(&player.seat).copied()) {
                    continue;
                }
                let dx = ball.x - player.body.x;
                let dz = ball.z - player.body.z;
                let reach = BALL_RADIUS + PLAYER_RADIUS * BodyProfile::new(player.body_width).radius;
                let h = if player.dive_for > 0.0 { DIVE_HEIGHT } else { PLAYER_HEIGHT };
                let low = player.body.y - BALL_RADIUS;
                let high = player.body.y + h + BALL_RADIUS;
                if dx * dx + dz * dz <= reach * reach && ball.y >= low && ball.y <= high {
                    ball.state = BallState::Idle;
                    ball.vx *= 0.1;
                    ball.vz *= 0.1;
                    ball.vy = 0.0;
                    knocked.push((player.seat, thrower, ball.id));
                    break;
                }
            }
        }
        for (seat, thrower, ball) in knocked {
            self.knock_out(seat, thrower, ball, events);
        }
    }

    fn knock_out(&mut self, seat: u8, by: u8, ball: u8, events: &mut Vec<Value>) {
        // Whatever they were holding rolls free.
        if let Some(index) = self.held_by(seat) {
            let dropped = &mut self.balls[index];
            dropped.state = BallState::Idle;
            dropped.y = BALL_RADIUS;
            dropped.vx = 0.0;
            dropped.vz = 0.0;
        }
        if let Some(player) = self.players.iter_mut().find(|p| p.seat == seat) {
            player.out_for = OUT_SECONDS * BodyProfile::new(player.body_width).stun;
            player.outs += 1;
            player.body.vx = 0.0;
            player.body.vz = 0.0;
        }
        if let Some(thrower) = self.players.iter_mut().find(|p| p.seat == by) {
            thrower.hits += 1;
        }
        events.push(json!({ "kind": "out", "seat": seat, "by": by, "ball": ball }));
    }

    fn pick_up(&mut self, seat: u8, events: &mut Vec<Value>) {
        if self.held_by(seat).is_some() {
            return;
        }
        let Some(player) = self.player(seat).cloned() else {
            return;
        };
        let reach = (PICKUP_RANGE * BodyProfile::new(player.body_width).reach).powi(2);
        let found = self.balls.iter().position(|b| {
            b.state == BallState::Idle
                && (b.x - player.body.x).powi(2) + (b.z - player.body.z).powi(2) <= reach
                && b.y < player.body.y + PLAYER_HEIGHT
        });
        if let Some(index) = found {
            self.balls[index].state = BallState::Held(seat);
            events.push(json!({ "kind": "pickup", "seat": seat, "id": self.balls[index].id }));
        }
    }

    /// Checks if a player in their timed catch window can snatch an incoming live ball.
    fn try_catch(&mut self, seat: u8, events: &mut Vec<Value>) -> bool {
        if self.held_by(seat).is_some() {
            return false;
        }
        let Some(player) = self.player(seat).cloned() else {
            return false;
        };
        if !player.playing() || player.catch_for <= 0.0 {
            return false;
        }
        let catchable = self
            .balls
            .iter()
            .enumerate()
            .filter_map(|(i, ball)| match ball.state {
                BallState::Live(by) if by != seat => {
                    if crate::bout::allied(
                        self.allies.get(&by).copied(),
                        self.allies.get(&seat).copied(),
                    ) {
                        return None;
                    }
                    let dx = ball.x - player.body.x;
                    let dz = ball.z - player.body.z;
                    let distance = (dx * dx + dz * dz).sqrt();
                    let closing = ball.vx * -dx + ball.vz * -dz > 0.0 || distance < 1.35;
                    if distance <= CATCH_RANGE * BodyProfile::new(player.body_width).reach
                        && closing
                    {
                        Some((i, by, distance))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .min_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((index, thrower, _)) = catchable {
            self.balls[index].state = BallState::Held(seat);
            if let Some(catcher) = self.players.iter_mut().find(|p| p.seat == seat) {
                catcher.cooldown = THROW_COOLDOWN;
                catcher.catch_for = 0.0;
                catcher.catch_cd = 0.0;
            }
            let id = self.balls[index].id;
            events.push(json!({ "kind": "catch", "seat": seat, "off": thrower, "id": id }));
            self.knock_out(thrower, seat, id, events);
            return true;
        }
        false
    }

    /// Throw what you are holding, or open a timed catch window for incoming throws.
    fn use_ball(&mut self, seat: u8, events: &mut Vec<Value>) {
        let Some(player) = self.player(seat).cloned() else {
            return;
        };
        if let Some(index) = self.held_by(seat) {
            if player.cooldown > 0.0 {
                return;
            }
            let (ox, oy, oz) = player.eye();
            let (dx, dy, dz) = fpmove::look(player.yaw, player.pitch);
            let ball = &mut self.balls[index];
            ball.state = BallState::Live(seat);
            ball.live_for = LIVE_SECONDS;
            ball.x = ox + dx * 0.7;
            ball.y = oy + dy * 0.7;
            ball.z = oz + dz * 0.7;
            ball.vx = dx * THROW_SPEED + player.body.vx * 0.3;
            ball.vy = dy * THROW_SPEED;
            ball.vz = dz * THROW_SPEED + player.body.vz * 0.3;
            let id = ball.id;
            if let Some(thrower) = self.players.iter_mut().find(|p| p.seat == seat) {
                thrower.cooldown = THROW_COOLDOWN;
            }
            events.push(json!({ "kind": "throw", "seat": seat, "id": id }));
            return;
        }
        // Empty-handed: open a timed catch window (with a cooldown so timing matters).
        if player.catch_cd <= 0.0 && player.catch_for <= 0.0 {
            if let Some(catcher) = self.players.iter_mut().find(|p| p.seat == seat) {
                catcher.catch_for = CATCH_WINDOW;
                catcher.catch_cd = CATCH_COOLDOWN;
            }
            events.push(json!({ "kind": "catch_try", "seat": seat }));
            self.try_catch(seat, events);
        }
    }

    fn respawn(&mut self, seat: u8, events: &mut Vec<Value>) {
        if let Some(player) = self.players.iter_mut().find(|p| p.seat == seat) {
            player.body = Body {
                x: 0.0,
                y: 0.0,
                z: player.end * (self.half_z - 1.5),
                vx: 0.0,
                vy: 0.0,
                vz: 0.0,
                on_ground: true,
            };
            player.yaw = if player.end < 0.0 {
                std::f32::consts::PI
            } else {
                0.0
            };
            player.pitch = 0.0;
            player.out_for = 0.0;
        }
        events.push(json!({ "kind": "back", "seat": seat }));
    }

    /// The nearest live ball heading our way, and how far off it is.
    fn incoming(&self, seat: u8) -> Option<(f32, f32, f32)> {
        let player = self.player(seat)?;
        self.balls
            .iter()
            .filter_map(|ball| match ball.state {
                BallState::Live(by) if by != seat => {
                    let dx = player.body.x - ball.x;
                    let dz = player.body.z - ball.z;
                    let distance = (dx * dx + dz * dz).sqrt().max(0.01);
                    let closing = (ball.vx * dx + ball.vz * dz) / distance;
                    if closing > 2.0 {
                        Some((distance, ball.vx, ball.vz))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
    }

    fn settle(&mut self) {
        if self.placements.is_some() || self.time < self.limit {
            return;
        }
        let mut rows: Vec<(u32, i64, u8)> = self
            .players
            .iter()
            .map(|p| (p.hits, -(p.outs as i64), p.seat))
            .collect();
        rows.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
        let mut groups: Vec<Vec<u8>> = Vec::new();
        let mut last: Option<(u32, i64)> = None;
        for (hits, outs, seat) in rows {
            match (last, groups.last_mut()) {
                (Some(prev), Some(group)) if prev == (hits, outs) => group.push(seat),
                _ => groups.push(vec![seat]),
            }
            last = Some((hits, outs));
        }
        self.placements = Some(groups);
    }
}

fn line_of_balls(count: usize) -> Vec<Ball> {
    (0..count)
        .map(|i| {
            let spread = (i as f32 - (count as f32 - 1.0) / 2.0) * 3.4;
            Ball {
                id: i as u8,
                x: spread,
                y: BALL_RADIUS,
                z: 0.0,
                vx: 0.0,
                vy: 0.0,
                vz: 0.0,
                state: BallState::Idle,
                live_for: 0.0,
            }
        })
        .collect()
}

fn round(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut angle = a % tau;
    if angle > std::f32::consts::PI {
        angle -= tau;
    }
    if angle < -std::f32::consts::PI {
        angle += tau;
    }
    angle
}

impl Bout for Dodgeball {
    fn key(&self) -> &'static str {
        "dodgeball"
    }

    fn setup(&self) -> Value {
        json!({
            "game": "dodgeball",
            "half_x": self.half_x,
            "half_z": self.half_z,
            "eye": EYE_HEIGHT,
            "height": PLAYER_HEIGHT,
            "radius": PLAYER_RADIUS,
            "ball_radius": BALL_RADIUS,
            "blocks": self.blocks.iter().map(|b| json!({
                "x": b.x, "z": b.z, "hx": b.hx, "hz": b.hz, "top": b.top,
            })).collect::<Vec<_>>(),
        })
    }

    fn configure(&mut self, options: &Value) {
        if let Some(secs) = options["seconds"].as_f64() {
            let secs = secs as f32;
            if secs.is_finite() {
                self.limit = secs.clamp(40.0, ROUND_SECONDS);
            }
        }
    }

    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.placements.is_some() || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.1);
        self.time += dt;

        for index in 0..self.players.len() {
            let seat = self.players[index].seat;
            let input = inputs
                .iter()
                .find(|(s, _)| *s == seat)
                .map(|(_, i)| *i)
                .unwrap_or_default();
            let player = &mut self.players[index];
            player.cooldown = (player.cooldown - dt).max(0.0);
            player.catch_for = (player.catch_for - dt).max(0.0);
            player.catch_cd = (player.catch_cd - dt).max(0.0);
            player.dive_for = (player.dive_for - dt).max(0.0);
            player.dive_cd = (player.dive_cd - dt).max(0.0);
            player.yaw = input.yaw;
            player.pitch = input.pitch.clamp(-1.4, 1.4);
            if !player.playing() {
                player.out_for -= dt;
                player.catch_for = 0.0;
                player.dive_for = 0.0;
                player.catch_held = input.fire;
                player.dive_held = input.jump && input.crouch;
                if player.out_for <= 0.0 {
                    self.respawn(seat, events);
                }
                continue;
            }

            // Directional dodge-dive on fresh `jump && crouch` press (Shift/E/C/East).
            let dive_pressed = input.jump && input.crouch;
            if dive_pressed
                && !player.dive_held
                && player.dive_cd <= 0.0
                && player.body.on_ground
            {
                let stick = input.stick.clamped();
                let (sy, cy) = input.yaw.sin_cos();
                let wx = -sy * -stick.z + cy * stick.x;
                let wz = -cy * -stick.z - sy * stick.x;
                let wlen = wx.hypot(wz);
                let (dx, dz) = if wlen > 0.1 {
                    (wx / wlen, wz / wlen)
                } else {
                    (-sy, -cy)
                };
                let speed = DIVE_SPEED * BodyProfile::new(player.body_width).speed;
                player.body.vx = dx * speed;
                player.body.vz = dz * speed;
                player.body.vy = DIVE_HOP;
                player.body.on_ground = false;
                player.dive_for = DIVE_SECONDS;
                player.dive_cd = DIVE_COOLDOWN;
                events.push(json!({ "kind": "dive", "seat": seat }));
            }
            player.dive_held = dive_pressed;

            let blocks = self.blocks.clone();
            let player = &mut self.players[index];
            let mut move_input = input;
            if player.dive_for > 0.0 {
                // Keep gliding low along the dive arc without braking to crouch speed.
                move_input.crouch = false;
                move_input.jump = false;
                move_input.stick = Stick::default();
            }
            fpmove::step_body_profile(
                &mut player.body,
                move_input,
                dt,
                &blocks,
                self.half_x,
                self.half_z,
                BodyProfile::new(player.body_width),
            );
            self.pick_up(seat, events);
            let fire_pressed = input.fire;
            let was_held = self.players[index].catch_held;
            self.players[index].catch_held = fire_pressed;
            if fire_pressed && (self.held_by(seat).is_some() || !was_held) {
                self.use_ball(seat, events);
            }
        }

        self.step_balls(dt, events);
        // Active timed catch windows snatch incoming balls BEFORE hit resolution!
        let seats: Vec<u8> = self
            .players
            .iter()
            .filter(|p| p.playing() && p.catch_for > 0.0)
            .map(|p| p.seat)
            .collect();
        for seat in seats {
            self.try_catch(seat, events);
        }
        self.resolve_hits(events);
        self.settle();
    }

    fn bot_input(&mut self, seat: u8, dt: f32) -> Input {
        let Some(me) = self.player(seat).cloned() else {
            return Input::default();
        };
        let mut brain = self.brains.remove(&seat).unwrap_or_default();
        brain.think_in -= dt;
        if brain.think_in <= 0.0 {
            brain.think_in = self.rng.random_range(0.3..0.8);
            brain.strafe = [-1.0, 0.0, 1.0][self.rng.random_range(0..3)];
            let wobble = self.skill(seat).aim_error() * 0.6;
            brain.aim_error = self.rng.random_range(-wobble..wobble);
        }
        let mut input = Input {
            yaw: me.yaw,
            pitch: me.pitch,
            ..Default::default()
        };
        if !me.playing() {
            self.brains.insert(seat, brain);
            return input;
        }

        let holding = self.held_by(seat).is_some();
        let dodging = self.incoming(seat);
        let target = self
            .players
            .iter()
            .filter(|p| p.seat != seat && p.playing())
            .filter(|p| {
                fpmove::can_see(
                    me.eye(),
                    p.chest(),
                    &self.blocks,
                    self.half_x,
                    self.half_z,
                )
            })
            .min_by(|a, b| {
                let near =
                    |p: &Player| (p.body.x - me.body.x).powi(2) + (p.body.z - me.body.z).powi(2);
                near(a)
                    .partial_cmp(&near(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned();

        if holding {
            if let Some(target) = target {
                let (dx, dz) = (target.body.x - me.body.x, target.body.z - me.body.z);
                let distance = (dx * dx + dz * dz).sqrt().max(0.01);
                let want_yaw = (-dx).atan2(-dz) + brain.aim_error;
                // Lob it just enough to reach them.
                let lift = (BALL_GRAVITY * distance / (THROW_SPEED * THROW_SPEED)).clamp(-1.0, 1.0);
                let want_pitch = 0.5 * lift.asin() + (target.body.y - me.body.y) * 0.04;
                input.yaw = me.yaw + wrap_angle(want_yaw - me.yaw) * (7.0 * dt).min(1.0);
                input.pitch = me.pitch + (want_pitch - me.pitch) * (7.0 * dt).min(1.0);
                let (fx, fz) = (-input.yaw.sin(), -input.yaw.cos());
                let facing = (fx * dx + fz * dz) / distance;
                brain.aim_for = if facing > 0.99 {
                    brain.aim_for + dt
                } else {
                    0.0
                };
                let skill = self.skill(seat);
                if brain.aim_for > BOT_AIM_DELAY + skill.reaction() * 0.6 && distance < 26.0 * self.size {
                    input.fire = !self.rng.random_bool(skill.hesitation());
                    brain.aim_for = 0.0;
                }
                // Hold the line rather than charging into the throw.
                input.stick = Stick {
                    x: brain.strafe * 0.7,
                    z: if distance > 14.0 * self.size { -0.5 } else { 0.0 },
                }
                .clamped();
            }
        } else if let Some(ball) = self
            .balls
            .iter()
            .filter(|b| b.state == BallState::Idle)
            .min_by(|a, b| {
                let near =
                    |ball: &Ball| (ball.x - me.body.x).powi(2) + (ball.z - me.body.z).powi(2);
                near(a)
                    .partial_cmp(&near(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
        {
            let (dx, dz) = (ball.x - me.body.x, ball.z - me.body.z);
            let want_yaw = (-dx).atan2(-dz);
            input.yaw = me.yaw + wrap_angle(want_yaw - me.yaw) * (8.0 * dt).min(1.0);
            input.stick = Stick { x: 0.0, z: -1.0 };
        }

        // Jump aside from anything flying at us, and sometimes go for the catch.
        if let Some((distance, _, _)) = dodging
            && distance < 7.0
        {
            {
                input.stick = Stick {
                    x: if brain.strafe >= 0.0 { 1.0 } else { -1.0 },
                    z: 0.0,
                };
                // Bots either dive sideways or time a catch against incoming throws.
                let catch_odds = 0.03 + self.skill(seat).level().powi(4) as f64 * 0.14;
                if !holding
                    && distance < CATCH_RANGE * 1.15
                    && me.catch_cd <= 0.0
                    && self.rng.random_bool(catch_odds)
                {
                    input.fire = true;
                } else if distance < 5.5
                    && me.dive_cd <= 0.0
                    && me.body.on_ground
                    && self.rng.random_bool(0.06 + self.skill(seat).level() as f64 * 0.08)
                {
                    input.jump = true;
                    input.crouch = true;
                }
            }
        }
        self.brains.insert(seat, brain);
        input
    }

    fn snapshot(&self) -> Value {
        json!({
            "game": "dodgeball",
            "time": round(self.time),
            "limit": self.limit,
            "players": self.players.iter().map(|p| json!({
                "seat": p.seat,
                "x": round(p.body.x),
                "y": round(p.body.y),
                "z": round(p.body.z),
                "vx": round(p.body.vx),
                "vz": round(p.body.vz),
                "yaw": round(p.yaw),
                "pitch": round(p.pitch),
                "out": !p.playing(),
                "back_in": round(p.out_for.max(0.0)),
                "holding": self.held_by(p.seat).is_some(),
                "diving": p.dive_for > 0.0,
                "dive_cd": round(p.dive_cd),
                "catching": p.catch_for > 0.0,
                "catch_cd": round(p.catch_cd),
                "hits": p.hits,
                "outs": p.outs,
                "ground": p.body.on_ground,
            })).collect::<Vec<_>>(),
            "balls": self.balls.iter().map(|b| json!({
                "id": b.id,
                "x": round(b.x),
                "y": round(b.y),
                "z": round(b.z),
                "state": match b.state {
                    BallState::Idle => "idle",
                    BallState::Held(_) => "held",
                    BallState::Live(_) => "live",
                },
                "by": match b.state {
                    BallState::Held(seat) | BallState::Live(seat) => Some(seat),
                    BallState::Idle => None,
                },
            })).collect::<Vec<_>>(),
        })
    }

    fn placements(&self) -> Option<Vec<Vec<u8>>> {
        self.placements.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn players(count: u8) -> Vec<Contestant> {
        (0..count).map(Contestant::person).collect()
    }

    #[test]
    fn a_bigger_crowd_gets_a_bigger_gym_and_more_balls() {
        let four = Dodgeball::new(&players(4), 1);
        assert_eq!(four.setup()["half_x"], json!(COURT_HALF_X), "four play it as built");
        assert_eq!(four.balls.len(), BALL_COUNT);
        let xs: Vec<f32> = four.players.iter().map(|p| p.body.x).collect();
        assert_eq!(xs, vec![-3.0, -3.0, 3.0, 3.0]);
        assert_eq!(four.players[0].body.z, -(COURT_HALF_Z - 2.0));

        let eight = Dodgeball::new(&players(8), 1);
        let grow = eight.half_x / COURT_HALF_X;
        assert!((grow - 2f32.sqrt()).abs() < 1e-4, "eight get the room of two fours");
        assert_eq!(eight.setup()["half_z"], json!(eight.half_z), "and the client is told");
        assert_eq!(eight.balls.len(), 10, "twice the players, twice the balls");
        assert!(eight.balls.iter().all(|b| b.x.abs() < eight.half_x - BALL_RADIUS));
        assert!(eight.players.iter().all(|p| p.body.x.abs() < eight.half_x - 1.0), "everyone starts on court");
        assert!((eight.blocks[0].x / court()[0].x - grow).abs() < 1e-4, "the crates spread out");
    }

    #[test]
    fn build_changes_the_ball_hitbox_and_recovery_time() {
        let mut narrow = Contestant::person(0);
        narrow.body_width = 0.7;
        let mut broad = Contestant::person(1);
        broad.body_width = 1.4;
        let mut game = Dodgeball::new(&[narrow, broad], 3);
        game.knock_out(0, 1, 0, &mut Vec::new());
        let narrow_out = game.player(0).unwrap().out_for;
        game.knock_out(1, 0, 0, &mut Vec::new());
        let broad_out = game.player(1).unwrap().out_for;
        assert!(broad_out < narrow_out);
        assert!(BodyProfile::new(1.4).radius > BodyProfile::new(0.7).radius);
    }

    #[test]
    fn thrown_ball_bounces_off_cover_crates() {
        let mut game = Dodgeball::new(&players(2), 4);
        let crate_block = game.blocks[0];
        game.balls[0].state = BallState::Live(0);
        game.balls[0].live_for = LIVE_SECONDS;
        game.balls[0].x = crate_block.x - crate_block.hx - BALL_RADIUS - 0.1;
        game.balls[0].y = 0.5;
        game.balls[0].z = crate_block.z;
        game.balls[0].vx = THROW_SPEED;
        game.balls[0].vy = 0.0;
        game.balls[0].vz = 0.0;
        let mut events = Vec::new();
        for _ in 0..3 {
            game.step(&[], 1.0 / 60.0, &mut events);
        }
        assert!(game.balls[0].vx < 0.0, "ball should bounce off crate: vx={}", game.balls[0].vx);
        assert!(events.iter().any(|e| e["kind"] == "bounce"), "crate impact emits bounce");
    }

    #[test]
    fn timed_catch_snatches_incoming_ball_and_knocks_out_thrower() {
        let mut game = Dodgeball::new(&players(2), 5);
        game.players[0].body.x = 0.0;
        game.players[0].body.z = 6.0;
        game.players[1].body.x = 0.0;
        game.players[1].body.z = -6.0;
        // Put a live ball thrown by seat 1 flying directly toward seat 0, 3.8m away.
        game.balls[0].state = BallState::Live(1);
        game.balls[0].live_for = LIVE_SECONDS;
        game.balls[0].x = 0.0;
        game.balls[0].y = 1.0;
        game.balls[0].z = 2.2;
        game.balls[0].vx = 0.0;
        game.balls[0].vy = 0.0;
        game.balls[0].vz = THROW_SPEED;
        let mut events = Vec::new();
        // Seat 0 taps catch slightly early; the timed window stays open as the ball arrives.
        let catch_press = Input {
            fire: true,
            ..Default::default()
        };
        game.step(&[(0, catch_press)], 1.0 / 60.0, &mut events);
        for _ in 0..12 {
            game.step(&[], 1.0 / 60.0, &mut events);
        }
        assert!(events.iter().any(|e| e["kind"] == "catch_try" && e["seat"] == 0));
        assert!(events.iter().any(|e| e["kind"] == "catch" && e["seat"] == 0 && e["off"] == 1));
        assert_eq!(game.balls[0].state, BallState::Held(0));
        assert!(!game.players[1].playing(), "thrower should be knocked out by catch");
        assert!(game.players[0].playing(), "catcher should stay in play");
    }

    #[test]
    fn dodge_dive_launches_player_with_brief_evasion_and_cooldown() {
        let mut game = Dodgeball::new(&players(2), 6);
        game.players[0].body.x = 0.0;
        game.players[0].body.z = 5.0;
        game.players[0].yaw = 0.0;
        // Live ball right next to seat 0 while seat 0 dives sideways.
        game.balls[0].state = BallState::Live(1);
        game.balls[0].live_for = LIVE_SECONDS;
        game.balls[0].x = 0.0;
        game.balls[0].y = 1.0;
        game.balls[0].z = 4.6;
        game.balls[0].vx = 0.0;
        game.balls[0].vy = 0.0;
        game.balls[0].vz = THROW_SPEED;
        let dive = Input {
            stick: Stick { x: 1.0, z: 0.0 },
            jump: true,
            crouch: true,
            ..Default::default()
        };
        let mut events = Vec::new();
        game.step(&[(0, dive)], 1.0 / 60.0, &mut events);
        for _ in 0..8 {
            game.step(&[], 1.0 / 60.0, &mut events);
        }
        assert!(events.iter().any(|e| e["kind"] == "dive" && e["seat"] == 0));
        assert!(game.players[0].playing(), "dive i-frames should evade incoming throw");
        assert!(game.players[0].body.x > 0.8, "dive should carry player sideways");
        assert!(game.players[0].dive_cd > 0.0, "dive must go on cooldown");
    }
}
