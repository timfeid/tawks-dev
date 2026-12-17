//! A circular neon arena with varied shock waves (normal, fast surge, slow
//! feint, inward implosion, and double-tap waves) plus spinning laser sweeper
//! arms. Move around the court and jump over hazards for streak & inner-ring bonuses!
use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};
use serde_json::{Value, json};
use std::f32::consts::{PI, TAU};

pub const KEY: &str = "flux_skip";
pub const LIMIT: f32 = 210.0;
pub const RADIUS: f32 = 10.0;
pub const WAVE_SPEED: f32 = 10.0;
pub const WAVE_FIRST: f32 = 2.8;
pub const WAVE_PERIOD: f32 = 3.0;
pub const BONUS_RADIUS: f32 = 4.0;
pub const SPINNER_START: f32 = 7.5;
const DOUBLE_SPINNER_AT: f32 = 38.0;
const DOUBLE_GAP: f32 = 0.82;
const SPEED: f32 = 6.2;
const LEAVE_SECONDS: f32 = 4.0;
const JUMP_COOLDOWN: f32 = 0.58;
const JUMP_VY: f32 = 5.2;
const GRAVITY: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WaveKind {
    Normal,
    Fast,
    Slow,
    Inward,
    Double,
}

impl WaveKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Fast => "fast",
            Self::Slow => "slow",
            Self::Inward => "inward",
            Self::Double => "double",
        }
    }
    fn speed(self) -> f32 {
        match self {
            Self::Normal => WAVE_SPEED,
            Self::Fast => 14.6,
            Self::Slow => 6.4,
            Self::Inward => 9.8,
            Self::Double => 10.8,
        }
    }
    fn inward(self) -> bool {
        matches!(self, Self::Inward)
    }
}

fn wave_kind_for(seed: u64, cycle: i32) -> WaveKind {
    if cycle <= 0 {
        return WaveKind::Normal;
    }
    let mix = seed
        .wrapping_add((cycle as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let pick = ((mix >> 32) % 10) as u32;
    if cycle <= 2 {
        match pick % 3 {
            0 => WaveKind::Fast,
            1 => WaveKind::Slow,
            _ => WaveKind::Inward,
        }
    } else {
        match pick {
            0..=1 => WaveKind::Normal,
            2..=3 => WaveKind::Fast,
            4..=5 => WaveKind::Slow,
            6..=7 => WaveKind::Inward,
            _ => WaveKind::Double,
        }
    }
}

fn wrap_angle(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

#[derive(Clone)]
struct Player {
    seat: u8,
    skill: f32,
    body_width: f32,
    x: f32,
    y: f32,
    z: f32,
    vx: f32,
    vy: f32,
    vz: f32,
    yaw: f32,
    score: i32,
    clears: u32,
    perfects: u32,
    streak: u32,
    hits: u32,
    last_jump: f32,
    stunned_until: f32,
    held_fire: bool,
    /// Last resolved wave sub-id (`cycle * 2 + sub_index`).
    resolved_wave: [i32; 2],
    /// Cooldown per spinner arm so a single sweep resolves once.
    spinner_cd: [f32; 2],
    missing: f32,
    left: bool,
}

pub struct FluxSkip {
    players: Vec<Player>,
    seed: u64,
    time: f32,
    limit: f32,
    wave_first: f32,
    wave_period: f32,
    spinner_angle: f32,
    spinner_speed: f32,
    placed: Option<Vec<Vec<u8>>>,
}

impl FluxSkip {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let count = contestants.len().max(1);
        let players = contestants
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let angle = TAU * i as f32 / count as f32;
                Player {
                    seat: c.seat,
                    skill: c.skill.clamp(0.0, 1.0),
                    body_width: BodyProfile::new(c.body_width).width,
                    x: angle.sin() * 5.7,
                    y: 0.0,
                    z: angle.cos() * 5.7,
                    vx: 0.0,
                    vy: 0.0,
                    vz: 0.0,
                    yaw: angle,
                    score: 0,
                    clears: 0,
                    perfects: 0,
                    streak: 0,
                    hits: 0,
                    last_jump: -10.0,
                    stunned_until: -10.0,
                    held_fire: false,
                    resolved_wave: [-1, -1],
                    spinner_cd: [0.0, 0.0],
                    missing: 0.0,
                    left: false,
                }
            })
            .collect();
        Self {
            players,
            seed,
            time: 0.0,
            limit: LIMIT,
            wave_first: WAVE_FIRST,
            wave_period: WAVE_PERIOD,
            spinner_angle: ((seed % 360) as f32).to_radians(),
            spinner_speed: 1.25,
            placed: None,
        }
    }

    fn cycle_at(&self, time: f32) -> i32 {
        ((time - self.wave_first) / self.wave_period).floor() as i32
    }

    fn wave(&self) -> (i32, f32) {
        let cycle = self.cycle_at(self.time);
        let elapsed = self.time - self.wave_first - cycle as f32 * self.wave_period;
        (cycle, elapsed)
    }

    fn active_waves(&self) -> Vec<(i32, usize, WaveKind, f32)> {
        let (cycle, elapsed) = self.wave();
        if cycle < 0 {
            return Vec::new();
        }
        let kind = wave_kind_for(self.seed, cycle);
        let speed = kind.speed();
        let mut out = Vec::new();
        let count = if kind == WaveKind::Double { 2 } else { 1 };
        for sub in 0..count {
            let sub_elapsed = elapsed - sub as f32 * DOUBLE_GAP;
            if sub_elapsed < 0.0 {
                continue;
            }
            let r = if kind.inward() {
                RADIUS - sub_elapsed * speed
            } else {
                sub_elapsed * speed
            };
            if (kind.inward() && r >= 1.75) || (!kind.inward() && r <= RADIUS) {
                out.push((cycle, sub, kind, r.clamp(0.0, RADIUS)));
            }
        }
        out
    }

    fn spinner_arms(&self) -> usize {
        if self.time < SPINNER_START {
            0
        } else if self.time >= DOUBLE_SPINNER_AT {
            2
        } else {
            1
        }
    }

    fn target_spinner_speed(&self) -> f32 {
        if self.time < SPINNER_START {
            return 0.0;
        }
        let active_t = self.time - SPINNER_START;
        let phase = (active_t / 11.0).floor() as u64;
        let dir = if (phase + self.seed) % 2 == 0 { 1.0 } else { -1.0 };
        let ramp = (1.22 + (active_t / 45.0).clamp(0.0, 1.0) * 0.55) * dir;
        // Brief reverse telegraph near direction flips.
        let into = active_t % 11.0;
        if into > 10.2 {
            ramp * 0.2
        } else {
            ramp
        }
    }

    fn contact_radius(p: &Player) -> f32 {
        p.x.hypot(p.z) - 0.45 * BodyProfile::new(p.body_width).radius
    }

    fn finish(&mut self) {
        let mut ranked: Vec<_> = self.players.iter().collect();
        ranked.sort_by(|a, b| {
            a.left
                .cmp(&b.left)
                .then_with(|| b.score.cmp(&a.score))
                .then_with(|| b.perfects.cmp(&a.perfects))
        });
        let mut groups: Vec<Vec<u8>> = Vec::new();
        for p in ranked {
            let same = groups
                .last()
                .and_then(|g| g.first())
                .and_then(|seat| self.players.iter().find(|q| q.seat == *seat))
                .is_some_and(|q| {
                    q.left == p.left && q.score == p.score && q.perfects == p.perfects
                });
            if same {
                groups.last_mut().unwrap().push(p.seat);
            } else {
                groups.push(vec![p.seat]);
            }
        }
        self.placed = Some(groups);
    }
}

impl Bout for FluxSkip {
    fn key(&self) -> &'static str {
        KEY
    }

    fn configure(&mut self, options: &Value) {
        if let Some(seconds) = options["seconds"].as_f64() {
            self.limit = (seconds as f32).max(1.0);
            if self.limit <= 30.0 {
                self.wave_first = 1.4;
                self.wave_period = 2.6;
            }
        }
    }

    fn setup(&self) -> Value {
        json!({
            "game": KEY,
            "radius": RADIUS,
            "wave_speed": WAVE_SPEED,
            "wave_first": self.wave_first,
            "period": self.wave_period,
            "limit": self.limit,
        })
    }

    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.placed.is_some() {
            return;
        }
        let dt = if dt.is_finite() {
            dt.clamp(0.0, 0.1)
        } else {
            0.0
        };
        self.time += dt;

        // Smoothly update spinning laser sweeper arm(s).
        let target_spin = self.target_spinner_speed();
        self.spinner_speed += (target_spin - self.spinner_speed) * (dt * 4.5).min(1.0);
        let prev_angle = self.spinner_angle;
        self.spinner_angle = wrap_angle(self.spinner_angle + self.spinner_speed * dt);
        let arms = self.spinner_arms();
        let waves = self.active_waves();

        for p in &mut self.players {
            if p.left {
                continue;
            }
            p.spinner_cd[0] = (p.spinner_cd[0] - dt).max(0.0);
            p.spinner_cd[1] = (p.spinner_cd[1] - dt).max(0.0);
            let input = inputs
                .iter()
                .find(|(seat, _)| *seat == p.seat)
                .map(|(_, input)| *input);
            let Some(input) = input else {
                p.missing += dt;
                p.vx = 0.0;
                p.vz = 0.0;
                if p.missing >= LEAVE_SECONDS {
                    p.left = true;
                    events.push(json!({"kind":"flux_left","seat":p.seat}));
                }
                continue;
            };
            p.missing = 0.0;
            let stick = input.stick.clamped();
            let body = BodyProfile::new(p.body_width);
            let stagger = if self.time < p.stunned_until {
                0.45
            } else {
                1.0
            };
            p.vx = stick.x * SPEED * body.speed * stagger;
            p.vz = stick.z * SPEED * body.speed * stagger;
            p.x += p.vx * dt;
            p.z += p.vz * dt;
            let distance = p.x.hypot(p.z);
            let outer = RADIUS - 0.6 * body.radius;
            let inner = 2.2 + 0.4 * (body.radius - 1.0);
            if distance > outer || distance < inner {
                let safe = distance.clamp(inner, outer);
                let scale = if distance > 0.01 {
                    safe / distance
                } else {
                    1.0
                };
                p.x *= scale;
                p.z *= scale;
            }
            if p.vx.hypot(p.vz) > 0.1 {
                p.yaw = p.vx.atan2(p.vz);
            }
            if p.y > 0.0 || p.vy > 0.0 {
                p.vy -= GRAVITY * dt;
                p.y += p.vy * dt;
                if p.y <= 0.0 {
                    p.y = 0.0;
                    p.vy = 0.0;
                }
            }
            let fire = input.fire || input.jump;
            if fire
                && !p.held_fire
                && self.time - p.last_jump >= JUMP_COOLDOWN
                && self.time >= p.stunned_until
            {
                p.last_jump = self.time;
                p.y = 0.01;
                p.vy = JUMP_VY;
                events.push(json!({"kind":"flux_jump","seat":p.seat}));
            }
            p.held_fire = fire;

            // Check wave ring contacts (outward or inward, single or double).
            let r_out = Self::contact_radius(p);
            let r_in = p.x.hypot(p.z) + 0.45 * body.radius;
            for &(cycle, sub, kind, wave_r) in &waves {
                if p.resolved_wave[sub] == cycle {
                    continue;
                }
                let hit_band = if kind.inward() {
                    wave_r <= r_in
                } else {
                    wave_r >= r_out
                };
                if hit_band {
                    p.resolved_wave[sub] = cycle;
                    let age = self.time - p.last_jump;
                    if (0.15..=0.58).contains(&age) {
                        let perfect = (0.25..=0.43).contains(&age);
                        let inner_bonus = i32::from(p.x.hypot(p.z) <= BONUS_RADIUS);
                        p.streak += 1;
                        let streak_bonus = i32::from(perfect && p.streak >= 3);
                        p.score += (if perfect { 3 } else { 2 }) + inner_bonus + streak_bonus;
                        p.clears += 1;
                        p.perfects += u32::from(perfect);
                        events.push(json!({
                            "kind": "flux_clear",
                            "seat": p.seat,
                            "perfect": perfect,
                            "bonus": inner_bonus + streak_bonus,
                            "streak": p.streak,
                        }));
                    } else {
                        p.score = (p.score - 1).max(0);
                        p.streak = 0;
                        p.hits += 1;
                        p.stunned_until = self.time + 0.55 * body.stun;
                        events.push(json!({"kind":"flux_hit","seat":p.seat}));
                    }
                }
            }

            // Check spinning laser sweeper arm contacts.
            if arms > 0 && p.x.hypot(p.z) >= 1.9 {
                let p_angle = p.x.atan2(p.z);
                for arm in 0..arms {
                    if p.spinner_cd[arm] > 0.0 {
                        continue;
                    }
                    let offset = arm as f32 * PI;
                    let a0 = wrap_angle(prev_angle + offset - p_angle);
                    let a1 = wrap_angle(self.spinner_angle + offset - p_angle);
                    let crossed = (a0 * a1 <= 0.0 && (a1 - a0).abs() < 1.2) || a1.abs() < 0.09;
                    if crossed {
                        p.spinner_cd[arm] = 0.85;
                        let age = self.time - p.last_jump;
                        if (0.08..=0.60).contains(&age) || p.y >= 0.22 {
                            let inner_bonus = i32::from(p.x.hypot(p.z) <= BONUS_RADIUS);
                            p.streak += 1;
                            p.score += 2 + inner_bonus;
                            p.clears += 1;
                            events.push(json!({
                                "kind": "flux_clear",
                                "seat": p.seat,
                                "perfect": false,
                                "bonus": inner_bonus,
                                "streak": p.streak,
                            }));
                        } else {
                            p.score = (p.score - 1).max(0);
                            p.streak = 0;
                            p.hits += 1;
                            p.stunned_until = self.time + 0.5 * body.stun;
                            events.push(json!({"kind":"flux_hit","seat":p.seat}));
                        }
                    }
                }
            }
        }
        if self.time >= self.limit || self.players.iter().all(|p| p.left) {
            self.finish();
        }
    }

    fn bot_input(&mut self, seat: u8, _dt: f32) -> Input {
        let Some(p) = self.players.iter().find(|p| p.seat == seat && !p.left) else {
            return Input::default();
        };
        let current = self.cycle_at(self.time).max(0);
        let kind_now = wave_kind_for(self.seed, current);
        let sub_count = if kind_now == WaveKind::Double { 2 } else { 1 };
        // Compute earliest upcoming hazard arrival (wave sub-ring OR spinning arm).
        let mut soonest = f32::MAX;
        let body = BodyProfile::new(p.body_width);
        let r_out = Self::contact_radius(p);
        let r_in = p.x.hypot(p.z) + 0.45 * body.radius;

        for (cyc, sub) in (0..sub_count)
            .map(|s| (current, s))
            .chain(std::iter::once((current + 1, 0)))
        {
            if cyc == current && p.resolved_wave[sub] == cyc {
                continue;
            }
            let k = wave_kind_for(self.seed, cyc);
            let launch = self.wave_first + cyc as f32 * self.wave_period + sub as f32 * DOUBLE_GAP;
            let travel = if k.inward() {
                (RADIUS - r_in).max(0.0) / k.speed()
            } else {
                r_out.max(0.0) / k.speed()
            };
            let arr = launch + travel;
            if arr >= self.time - 0.05 {
                soonest = soonest.min(arr);
            }
        }
        let arms = self.spinner_arms();
        if arms > 0 && self.spinner_speed.abs() > 0.15 {
            let p_angle = p.x.atan2(p.z);
            for arm in 0..arms {
                if p.spinner_cd[arm] > 0.0 {
                    continue;
                }
                let arm_a = wrap_angle(self.spinner_angle + arm as f32 * PI);
                let mut diff = wrap_angle(p_angle - arm_a);
                if self.spinner_speed > 0.0 && diff < 0.0 {
                    diff += TAU;
                } else if self.spinner_speed < 0.0 && diff > 0.0 {
                    diff -= TAU;
                }
                let eta = diff / self.spinner_speed;
                if eta > 0.0 && eta < 2.5 {
                    soonest = soonest.min(self.time + eta);
                }
            }
        }

        let hash = self
            .seed
            .wrapping_add(seat as u64 * 101)
            .wrapping_add((current.max(0) as u64) * 7919);
        let offset = ((hash.wrapping_mul(0x9E3779B97F4A7C15) >> 48) as f32 / 65535.0 * 2.0 - 1.0)
            * (0.24 - p.skill * 0.20);
        let desired = soonest - 0.34 + offset;
        let fire =
            self.time >= desired && self.time < desired + 0.12 && p.last_jump < desired - 0.2;

        let target = if p.skill >= 0.65 {
            3.55
        } else {
            4.8 + (1.0 - p.skill) * 1.4
        };
        let radius = p.x.hypot(p.z);
        let side = if radius > target + 0.25 {
            -1.0
        } else if radius < target - 0.25 {
            1.0
        } else {
            0.0
        };
        let tangent_dir = if seat % 2 == 0 { 1.0 } else { -1.0 };
        let orbit = 0.28 * (self.time * 0.7 + seat as f32).sin() * tangent_dir;
        let rx = p.x / radius.max(0.1);
        let rz = p.z / radius.max(0.1);
        Input {
            stick: Stick {
                x: (side * rx * 0.75 - rz * orbit).clamp(-1.0, 1.0),
                z: (side * rz * 0.75 + rx * orbit).clamp(-1.0, 1.0),
            },
            fire,
            ..Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        let (cycle, _) = self.wave();
        let waves = self.active_waves();
        let radius = waves.first().map_or(0.0, |w| w.3);
        let kind = wave_kind_for(self.seed, cycle.max(0));
        let next_kind = wave_kind_for(self.seed, (cycle + 1).max(0));
        let next = if cycle < 0 {
            self.wave_first - self.time
        } else {
            (self.wave_first + (cycle + 1) as f32 * self.wave_period - self.time).max(0.0)
        };
        json!({
            "game": KEY,
            "time": self.time,
            "limit": self.limit,
            "wave_first": self.wave_first,
            "period": self.wave_period,
            "wave_radius": radius,
            "wave_cycle": cycle,
            "wave_kind": kind.as_str(),
            "next_kind": next_kind.as_str(),
            "next_wave": next,
            "waves": waves.iter().map(|(_, sub, k, r)| json!({
                "slot": sub,
                "kind": k.as_str(),
                "inward": k.inward(),
                "speed": k.speed(),
                "radius": r,
            })).collect::<Vec<_>>(),
            "spinner_active": self.spinner_arms() > 0,
            "spinner_arms": self.spinner_arms(),
            "spinner_angle": self.spinner_angle,
            "spinner_speed": self.spinner_speed,
            "done": self.placed.is_some(),
            "players": self.players.iter().map(|p| json!({
                "seat": p.seat, "x": p.x, "y": p.y, "z": p.z, "yaw": p.yaw, "vx": p.vx, "vz": p.vz,
                "body_width": p.body_width, "run_speed": SPEED * BodyProfile::new(p.body_width).speed,
                "recovery": 0.55 * BodyProfile::new(p.body_width).stun,
                "stun_left": (p.stunned_until - self.time).max(0.0),
                "score": p.score, "clears": p.clears, "perfects": p.perfects, "streak": p.streak, "hits": p.hits,
                "jump_age": self.time - p.last_jump, "left": p.left,
            })).collect::<Vec<_>>()
        })
    }

    fn placements(&self) -> Option<Vec<Vec<u8>>> {
        self.placed.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game() -> FluxSkip {
        FluxSkip::new(&[Contestant::person(0), Contestant::person(1)], 7)
    }
    #[test]
    fn jump_timing_scores_and_misses_are_server_owned() {
        let mut g = game();
        let mut events = Vec::new();
        let arrival = WAVE_FIRST + FluxSkip::contact_radius(&g.players[0]) / WAVE_SPEED;
        while g.time < arrival - 0.35 {
            g.step(
                &[(0, Input::default()), (1, Input::default())],
                1.0 / 60.0,
                &mut events,
            );
        }
        g.step(
            &[
                (
                    0,
                    Input {
                        fire: true,
                        ..Default::default()
                    },
                ),
                (1, Input::default()),
            ],
            1.0 / 60.0,
            &mut events,
        );
        while g.time < arrival + 0.1 {
            g.step(
                &[(0, Input::default()), (1, Input::default())],
                1.0 / 60.0,
                &mut events,
            );
        }
        assert_eq!(g.players[0].score, 3);
        assert_eq!(g.players[1].score, 0);
        assert_eq!(g.players[1].hits, 1);
    }
    #[test]
    fn spinner_activates_and_varies_wave_kinds_across_cycles() {
        let mut g = game();
        let kinds: std::collections::HashSet<&'static str> =
            (0..14).map(|c| wave_kind_for(7, c).as_str()).collect();
        assert!(kinds.len() >= 4, "waves should include change-ups: {kinds:?}");
        assert_eq!(g.spinner_arms(), 0);
        g.time = SPINNER_START + 1.0;
        assert_eq!(g.spinner_arms(), 1);
        g.time = DOUBLE_SPINNER_AT + 1.0;
        assert_eq!(g.spinner_arms(), 2);
    }
    #[test]
    fn malformed_stick_and_fire_spam_cannot_escape_or_farm_jumps() {
        let mut g = game();
        let mut events = Vec::new();
        for _ in 0..240 {
            g.step(
                &[
                    (
                        0,
                        Input {
                            stick: Stick {
                                x: f32::NAN,
                                z: f32::INFINITY,
                            },
                            fire: true,
                            ..Default::default()
                        },
                    ),
                    (1, Input::default()),
                ],
                1.0 / 60.0,
                &mut events,
            );
        }
        assert!(g.players[0].x.is_finite() && g.players[0].z.is_finite());
        assert_eq!(
            events.iter().filter(|e| e["kind"] == "flux_jump").count(),
            1
        );
    }
    #[test]
    fn leavers_place_after_active_players_and_ties_group() {
        let mut g = game();
        let mut events = Vec::new();
        for _ in 0..250 {
            g.step(&[(0, Input::default())], 1.0 / 60.0, &mut events);
        }
        assert!(g.players[1].left);
        while g.placements().is_none() {
            g.step(&[(0, Input::default())], 1.0 / 60.0, &mut events);
        }
        assert_eq!(g.placements().unwrap()[1], vec![1]);
        let mut same = game();
        same.finish();
        assert_eq!(same.placements().unwrap(), vec![vec![0, 1]]);
    }
    #[test]
    fn bots_finish_with_varied_scores() {
        let contestants = (0..4)
            .map(|i| Contestant::bot(i, 0.3 + i as f32 * 0.2))
            .collect::<Vec<_>>();
        let mut g = FluxSkip::new(&contestants, 98);
        let mut events = Vec::new();
        while g.placements().is_none() {
            let inputs = contestants
                .iter()
                .map(|c| (c.seat, g.bot_input(c.seat, 1.0 / 60.0)))
                .collect::<Vec<_>>();
            g.step(&inputs, 1.0 / 60.0, &mut events);
        }
        assert_eq!(g.placements().unwrap().iter().flatten().count(), 4);
        assert!(g.players.iter().any(|p| p.clears > 0));
    }
    #[test]
    fn body_width_changes_run_speed_contact_and_recovery() {
        let mut small = Contestant::person(0);
        small.body_width = 0.7;
        let mut broad = Contestant::person(1);
        broad.body_width = 1.4;
        let mut g = FluxSkip::new(&[small, broad], 7);
        let (small_contact, broad_contact) = (
            FluxSkip::contact_radius(&g.players[0]),
            FluxSkip::contact_radius(&g.players[1]),
        );
        assert!(broad_contact < small_contact);
        assert!(
            BodyProfile::new(g.players[0].body_width).stun
                > BodyProfile::new(g.players[1].body_width).stun
        );
        let mut events = Vec::new();
        let forward = Input {
            stick: Stick { x: 0.0, z: 1.0 },
            ..Default::default()
        };
        g.step(&[(0, forward), (1, forward)], 0.1, &mut events);
        assert!(g.players[0].vz > g.players[1].vz);
        let players = g.snapshot()["players"].as_array().unwrap().clone();
        assert!((players[0]["body_width"].as_f64().unwrap() - 0.7).abs() < 0.001);
        assert!((players[1]["body_width"].as_f64().unwrap() - 1.4).abs() < 0.001);
        assert!(
            players[0]["recovery"].as_f64().unwrap() > players[1]["recovery"].as_f64().unwrap()
        );
        while g.time < WAVE_FIRST + 0.7 {
            g.step(
                &[(0, Input::default()), (1, Input::default())],
                1.0 / 60.0,
                &mut events,
            );
        }
        assert_eq!(g.players[0].hits, 1);
        assert_eq!(g.players[1].hits, 1);
        assert!(g.players[0].stunned_until > g.players[1].stunned_until);
    }
}
