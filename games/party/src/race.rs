//! Rocker Rally: pump a spring racer by alternating left and right, steer for
//! boost pads, dodge mud bogs and hay-bale chicanes. First over the line wins.

use std::collections::HashMap;

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Skill};

pub const TRACK_HALF: f32 = 11.0;
pub const START_Z: f32 = -38.0;
pub const FINISH_Z: f32 = 38.0;
pub const ROUND_SECONDS: f32 = 180.0;
const MIN_PUMP_GAP: f32 = 0.085;
const MAX_PUMP_GAP: f32 = 0.56;
const SWEET_MIN_GAP: f32 = 0.13;
const SWEET_MAX_GAP: f32 = 0.30;
const PUMP_SPEED: f32 = 2.15;
const MAX_SPEED: f32 = 14.5;
const COAST_DRAG: f32 = 1.85;
const MUD_DRAG: f32 = 4.6;
const SHOULDER_DRAG: f32 = 3.4;
const STEER_SPEED: f32 = 10.2;
const BUMP_COOLDOWN: f32 = 0.28;

#[derive(Clone, Debug)]
pub struct Racer {
    pub seat: u8,
    pub x: f32,
    pub z: f32,
    pub speed: f32,
    pub bounce: f32,
    pub finished_at: Option<f32>,
    pub body_width: f32,
    pump_side: i8,
    last_pump: f32,
    boost_mask: u16,
    bump_cooldown: f32,
}

#[derive(Clone, Debug, Default)]
struct BotBrain {
    side: i8,
    pump_in: f32,
    lane: f32,
    steer_in: f32,
    lane_bias: f32,
}

pub struct RockerRally {
    pub racers: Vec<Racer>,
    pub time: f32,
    pub limit: f32,
    /// How much wider than the track for four, for the size of the field.
    size: f32,
    /// Boost pads, mud bogs, and solid obstacles scaled to the track width.
    boosts: Vec<(f32, f32)>,
    mud: Vec<(f32, f32, f32)>,
    obstacles: Vec<(f32, f32, f32)>,
    brains: HashMap<u8, BotBrain>,
    rng: StdRng,
    skills: HashMap<u8, Skill>,
    placements: Option<Vec<Vec<u8>>>,
}

pub const BOOSTS: &[(f32, f32)] = &[
    (-5.5, -20.0),
    (6.0, -6.0),
    (-5.5, 7.0),
    (5.5, 19.5),
    (-4.5, 30.5),
];

const MUD: &[(f32, f32, f32)] = &[
    (-9.2, -28.0, 2.5),
    (4.8, -26.0, 2.7),
    (9.2, -16.5, 2.5),
    (-5.8, -13.0, 2.8),
    (-1.0, -5.0, 2.8),
    (-9.2, 2.5, 2.5),
    (5.2, 5.5, 2.7),
    (9.2, 14.5, 2.5),
    (-6.2, 13.5, 2.8),
    (-1.5, 21.5, 2.9),
    (-9.2, 27.5, 2.5),
    (4.5, 29.5, 2.7),
];

/// Solid rally chicanes / hay bales `(x, z, radius)` staggered across the course,
/// including edge-guard bales so racers cannot hug either wall to skip the track.
pub const OBSTACLES: &[(f32, f32, f32)] = &[
    (-1.2, -23.0, 1.35),
    (9.3, -24.5, 1.65),
    (-9.3, -17.5, 1.65),
    (1.5, -11.5, 1.4),
    (9.3, -6.5, 1.65),
    (5.8, 0.5, 1.45),
    (-9.3, 9.5, 1.65),
    (-0.8, 8.5, 1.4),
    (2.2, 14.5, 1.45),
    (9.3, 21.5, 1.65),
    (5.5, 25.0, 1.45),
    (-9.3, 32.5, 1.65),
    (-0.2, 32.0, 1.4),
];

impl RockerRally {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let count = contestants.len().max(1);
        // A bigger field races on a wider track, with pads, mud, and chicanes
        // spread out to match. Only the width grows; the course is as long as ever.
        let size = crate::bout::crowd_scale(contestants.len());
        let boosts = BOOSTS.iter().map(|&(x, z)| (x * size, z)).collect();
        let mud = MUD
            .iter()
            .map(|&(x, z, radius)| (x * size, z, radius * size))
            .collect();
        let obstacles = OBSTACLES
            .iter()
            .map(|&(x, z, radius)| (x * size, z, radius * size))
            .collect();
        let racers = contestants
            .iter()
            .enumerate()
            .map(|(index, contestant)| Racer {
                seat: contestant.seat,
                x: ((index as f32 + 0.5) / count as f32 - 0.5) * 14.0 * size,
                z: START_Z,
                speed: 0.0,
                bounce: 0.0,
                finished_at: None,
                body_width: contestant.body_width,
                pump_side: 0,
                last_pump: -10.0,
                boost_mask: 0,
                bump_cooldown: 0.0,
            })
            .collect();
        let brains = contestants
            .iter()
            .filter(|c| c.is_bot)
            .map(|c| {
                (
                    c.seat,
                    BotBrain {
                        side: -1,
                        pump_in: 0.04,
                        steer_in: 0.0,
                        lane: 0.0,
                        lane_bias: 0.0,
                    },
                )
            })
            .collect();
        RockerRally {
            racers,
            time: 0.0,
            limit: ROUND_SECONDS,
            size,
            boosts,
            mud,
            obstacles,
            brains,
            rng: StdRng::seed_from_u64(seed),
            skills: contestants
                .iter()
                .map(|c| (c.seat, Skill(c.skill)))
                .collect(),
            placements: None,
        }
    }

    /// How far either side of the middle the track runs.
    pub fn half(&self) -> f32 {
        TRACK_HALF * self.size
    }

    /// Solid track obstacles scaled to this field's track width.
    pub fn obstacles(&self) -> &[(f32, f32, f32)] {
        &self.obstacles
    }

    fn input<'a>(inputs: &'a [(u8, Input)], seat: u8) -> Input {
        inputs
            .iter()
            .find(|(s, _)| *s == seat)
            .map(|(_, input)| *input)
            .unwrap_or_default()
    }

    fn settle(&mut self) {
        if self.placements.is_some() {
            return;
        }
        if self.time < self.limit && self.racers.iter().any(|r| r.finished_at.is_none()) {
            return;
        }
        let mut ranking: Vec<(f32, u8)> = self
            .racers
            .iter()
            .map(|r| {
                // Finished racers always lead; unfinished racers rank by distance.
                (r.finished_at.map(|at| 10_000.0 - at).unwrap_or(r.z), r.seat)
            })
            .collect();
        ranking.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        self.placements = Some(ranking.into_iter().map(|(_, seat)| vec![seat]).collect());
    }

    fn choose_bot_lane(&self, racer: &Racer, skill_level: f32, lane_bias: f32) -> f32 {
        let half = self.half();
        let edge_limit = (half - 1.4).max(1.0);
        // Aim for the nearest upcoming boost pad not yet triggered.
        let target_boost = self
            .boosts
            .iter()
            .enumerate()
            .filter(|&(idx, &(_, bz))| {
                (racer.boost_mask & (1u16 << idx)) == 0 && bz > racer.z - 0.35
            })
            .min_by(|(_, a), (_, b)| {
                (a.1 - racer.z)
                    .partial_cmp(&(b.1 - racer.z))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(_, &pos)| pos);

        let mut candidates = Vec::with_capacity(17);
        for i in 0..=12 {
            let frac = i as f32 / 12.0;
            candidates.push(-edge_limit + frac * 2.0 * edge_limit);
        }
        candidates.push(racer.x.clamp(-edge_limit, edge_limit));
        if let Some((bx, _)) = target_boost {
            candidates.push(bx.clamp(-edge_limit, edge_limit));
            candidates.push((bx - 0.8).clamp(-edge_limit, edge_limit));
            candidates.push((bx + 0.8).clamp(-edge_limit, edge_limit));
        }

        let fwd_speed = racer.speed.max(6.5);
        let lookahead_t = 1.15;
        let hazard_weight = 0.55 + 0.65 * skill_level;
        let boost_weight = 0.75 + 0.65 * skill_level;
        let body = BodyProfile::new(racer.body_width);
        let racer_r = 0.65 * body.radius;

        let mut best_x = racer.x.clamp(-edge_limit, edge_limit);
        let mut best_score = f32::NEG_INFINITY;

        for cand_x in candidates {
            let mut score = 0.0f32;
            // Reward lining up with the upcoming boost pad.
            if let Some((bx, bz)) = target_boost {
                let dz = (bz - racer.z).max(1.0);
                let urgency = (22.0 / (dz + 5.0)).min(2.6);
                let dist_x = (cand_x - bx).abs();
                score -= dist_x * 1.1 * urgency * boost_weight;
                if dist_x < 1.35 * body.radius {
                    score += 6.5 * urgency * boost_weight;
                }
            } else {
                // Sprint straight toward the center of the finish line.
                score -= cand_x.abs() * 0.25;
            }

            // Sample projected motion along the path toward `cand_x` to dodge obstacles & mud.
            let mut sx = racer.x;
            let mut sz = racer.z;
            let steps = 6;
            let step_dt = lookahead_t / steps as f32;
            for step in 1..=steps {
                let steer = ((cand_x - sx) / 2.2).clamp(-1.0, 1.0);
                sx = (sx + steer * STEER_SPEED * body.speed * step_dt)
                    .clamp(-edge_limit, edge_limit);
                sz += fwd_speed * step_dt;
                let immediacy = 1.35 - (step as f32 / steps as f32) * 0.55;

                for &(ox, oz, orad) in &self.obstacles {
                    if oz < racer.z - 0.4 || oz > racer.z + 18.0 {
                        continue;
                    }
                    let safe = orad + racer_r + 1.15;
                    let dist = ((sx - ox).powi(2) + (sz - oz).powi(2)).sqrt();
                    if dist < safe {
                        let pen = (safe - dist) / safe;
                        score -= 95.0 * pen * pen * immediacy * hazard_weight;
                    }
                }
                for &(mx, mz, mrad) in &self.mud {
                    if mz < racer.z - 0.4 || mz > racer.z + 17.0 {
                        continue;
                    }
                    let safe = mrad + 0.55;
                    let dist = ((sx - mx).powi(2) + (sz - mz).powi(2)).sqrt();
                    if dist < safe {
                        let pen = (safe - dist) / safe;
                        score -= 34.0 * pen * immediacy * hazard_weight;
                    }
                }
            }

            // Slight preference for smooth lane changes and natural bias variation.
            score -= (cand_x - racer.x).abs() * 0.28;
            score -= ((cand_x - lane_bias).abs() * 0.12) * (1.0 - skill_level);

            if score > best_score {
                best_score = score;
                best_x = cand_x;
            }
        }
        best_x
    }
}

impl Bout for RockerRally {
    fn key(&self) -> &'static str {
        "race"
    }

    fn configure(&mut self, options: &Value) {
        if let Some(seconds) = options["seconds"].as_f64() {
            self.limit = (seconds as f32).max(1.0);
        }
    }

    fn setup(&self) -> Value {
        json!({
            "game": "race",
            "half": self.half(),
            "start": START_Z,
            "finish": FINISH_Z,
            "boosts": self.boosts,
            "mud": self.mud,
            "obstacles": self.obstacles,
        })
    }

    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.placements.is_some() {
            return;
        }
        self.time += dt;
        let mut finish_place = self
            .racers
            .iter()
            .filter(|r| r.finished_at.is_some())
            .count();
        let half = self.half();
        for racer in &mut self.racers {
            if racer.finished_at.is_some() {
                continue;
            }
            racer.bump_cooldown = (racer.bump_cooldown - dt).max(0.0);
            let input = Self::input(inputs, racer.seat);
            let body = BodyProfile::new(racer.body_width);
            let top_speed = MAX_SPEED * body.speed;
            // Up and down, alternated, pump the racer; left and right steer it,
            // the same way round as on screen.
            let side = if input.stick.z > 0.45 {
                1
            } else if input.stick.z < -0.45 {
                -1
            } else {
                0
            };
            let since = self.time - racer.last_pump;
            if side != 0 && side != racer.pump_side {
                // The first press establishes a side. Every following alternating
                // press within the rhythm window gives the racer a shove, with a
                // sweet-spot cadence paying the strongest drive.
                if racer.last_pump < 0.0 {
                    racer.last_pump = self.time;
                } else if since >= MIN_PUMP_GAP && since <= MAX_PUMP_GAP {
                    let rhythm_mult = if (SWEET_MIN_GAP..=SWEET_MAX_GAP).contains(&since) {
                        1.12
                    } else if since > 0.38 {
                        0.78
                    } else {
                        0.96
                    };
                    racer.speed =
                        (racer.speed + PUMP_SPEED * rhythm_mult * body.mass).min(top_speed);
                    racer.bounce = 1.0;
                    racer.last_pump = self.time;
                    events.push(json!({ "kind": "pump", "seat": racer.seat, "side": side }));
                } else if since > MAX_PUMP_GAP {
                    // Missing a beat should cost momentum, not make the
                    // racer permanently unresponsive. This press starts a
                    // fresh left/right rhythm.
                    racer.last_pump = self.time;
                }
            }
            if side != 0 {
                racer.pump_side = side;
            }
            let min_x = -half + 0.7 * body.radius;
            let max_x = half - 0.7 * body.radius;
            racer.x = (racer.x + input.stick.x.clamp(-1.0, 1.0) * STEER_SPEED * body.speed * dt)
                .clamp(min_x, max_x);
            for (index, &(x, z)) in self.boosts.iter().enumerate() {
                if racer.boost_mask & (1u16 << index) == 0
                    && (racer.z - z).abs() < 0.85
                    && (racer.x - x).abs() < 2.0 * body.radius
                {
                    racer.boost_mask |= 1u16 << index;
                    racer.speed = (racer.speed + 4.8).min(top_speed + 2.8);
                    events.push(json!({ "kind": "boost", "seat": racer.seat, "x": x, "z": z }));
                }
            }
            let muddy = self.mud.iter().any(|&(x, z, radius)| {
                (racer.x - x).powi(2) + (racer.z - z).powi(2) < radius.powi(2)
            });
            let shoulder = racer.x.abs() > half - 1.55 * self.size;
            racer.speed *= (-((COAST_DRAG * (2.0 - body.mass))
                + if muddy { MUD_DRAG } else { 0.0 }
                + if shoulder { SHOULDER_DRAG } else { 0.0 })
                * dt)
                .exp();
            racer.z += racer.speed * dt;

            // Solid hay-bale / rally chicane collisions bounce the racer laterally
            // and scrub speed, punishing straight-line mashing.
            let racer_r = 0.65 * body.radius;
            for &(ox, oz, orad) in &self.obstacles {
                let dx = racer.x - ox;
                let dz = racer.z - oz;
                let hit_r = orad + racer_r;
                let dist_sq = dx * dx + dz * dz;
                if dist_sq < hit_r * hit_r {
                    let dist = dist_sq.sqrt();
                    let (nx, nz) = if dist > 1e-4 {
                        (dx / dist, dz / dist)
                    } else {
                        let fallback = if racer.seat % 2 == 0 { 1.0 } else { -1.0 };
                        (fallback, -0.35)
                    };
                    let lateral_dir = if dx.abs() > 0.15 {
                        dx.signum()
                    } else if ox > half * 0.45 {
                        -1.0
                    } else if ox < -half * 0.45 {
                        1.0
                    } else if racer.seat % 2 == 0 {
                        1.0
                    } else {
                        -1.0
                    };
                    let push = (hit_r - dist) + 0.08;
                    racer.x = (racer.x + nx * push + lateral_dir * 0.52).clamp(min_x, max_x);
                    racer.z = (racer.z + nz.min(0.15) * push).max(START_Z);
                    if racer.bump_cooldown <= 0.0 {
                        racer.speed *= 0.42;
                        racer.bounce = 1.0;
                        racer.bump_cooldown = BUMP_COOLDOWN;
                        events.push(json!({
                            "kind": "bump",
                            "seat": racer.seat,
                            "a": racer.seat,
                            "x": ox,
                            "z": oz,
                        }));
                    }
                }
            }

            racer.bounce = (racer.bounce - dt * 4.0).max(0.0);
            if racer.z >= FINISH_Z {
                racer.z = FINISH_Z;
                racer.finished_at = Some(self.time);
                finish_place += 1;
                events.push(json!({ "kind": "finish", "seat": racer.seat, "place": finish_place }));
            }
        }
        self.settle();
    }

    fn bot_input(&mut self, seat: u8, dt: f32) -> Input {
        let skill = self.skills.get(&seat).copied().unwrap_or_default();
        let skill_level = skill.level();

        let (side, should_replan) = {
            let brain = self.brains.entry(seat).or_default();
            brain.pump_in -= dt;
            if brain.pump_in <= 0.0 {
                brain.side = if brain.side > 0 { -1 } else { 1 };
                brain.pump_in =
                    self.rng.random_range(0.115..0.165) + (1.0 - skill_level) * 0.095;
            }
            brain.steer_in -= dt;
            let replan = brain.steer_in <= 0.0;
            if replan {
                brain.steer_in = self.rng.random_range(0.08..0.14);
                let jitter = (1.0 - skill_level) * 3.5;
                brain.lane_bias = self.rng.random_range(-jitter..=jitter);
            }
            (brain.side, replan)
        };

        let racer = self.racers.iter().find(|r| r.seat == seat).cloned();
        if let Some(racer) = racer {
            let lane = if should_replan {
                let bias = self
                    .brains
                    .get(&seat)
                    .map(|b| b.lane_bias)
                    .unwrap_or(0.0);
                let chosen = self.choose_bot_lane(&racer, skill_level, bias);
                if let Some(brain) = self.brains.get_mut(&seat) {
                    brain.lane = chosen;
                }
                chosen
            } else {
                self.brains.get(&seat).map(|b| b.lane).unwrap_or(racer.x)
            };
            Input {
                stick: crate::bout::Stick {
                    x: ((lane - racer.x) / 2.2).clamp(-1.0, 1.0),
                    z: side as f32,
                },
                ..Default::default()
            }
        } else {
            Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        json!({ "game": "race", "time": self.time, "limit": self.limit, "players": self.racers.iter().map(|r| json!({ "seat": r.seat, "x": r.x, "z": r.z, "speed": r.speed, "bounce": r.bounce, "finished": r.finished_at.is_some() })).collect::<Vec<_>>() })
    }

    fn placements(&self) -> Option<Vec<Vec<u8>>> {
        self.placements.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(n: u8) -> Vec<Contestant> {
        (0..n)
            .map(|seat| Contestant {
                seat,
                is_bot: true,
                skill: crate::bout::DEFAULT_SKILL,
                team: seat % 2,
                ally: None,
                body_width: 1.0,
                pet: 4,
            })
            .collect()
    }

    #[test]
    fn a_bigger_field_races_on_a_wider_track() {
        let four = RockerRally::new(&field(4), 1);
        assert_eq!(four.half(), TRACK_HALF, "four race it as built");
        assert_eq!(four.boosts, BOOSTS.to_vec());
        let eight = RockerRally::new(&field(8), 1);
        assert!(
            (eight.half() / TRACK_HALF - 2f32.sqrt()).abs() < 1e-4,
            "eight get the room of two fours"
        );
        assert!(
            (eight.boosts[0].0 / BOOSTS[0].0 - 2f32.sqrt()).abs() < 1e-4,
            "the pads move out with it"
        );
        assert_eq!(
            eight.boosts[0].1, BOOSTS[0].1,
            "but the course is no longer"
        );
        let setup = eight.setup();
        assert_eq!(setup["half"], json!(eight.half()), "and the client is told");
        assert_eq!(setup["boosts"], json!(eight.boosts));
        assert_eq!(setup["obstacles"], json!(eight.obstacles));
    }

    #[test]
    fn hitting_an_obstacle_deflects_scrubs_speed_and_emits_bump() {
        let mut game = RockerRally::new(&field(1), 7);
        let (ox, oz, orad) = game.obstacles[0];
        let racer = &mut game.racers[0];
        racer.x = ox + 0.25;
        racer.z = oz - orad - 0.35;
        racer.speed = 10.0;

        let mut events = Vec::new();
        game.step(&[(0, Input::default())], 0.05, &mut events);

        assert!(
            events.iter().any(|e| e["kind"] == "bump" && e["seat"] == 0),
            "collision emits a bump event"
        );
        assert!(
            game.racers[0].speed < 5.0,
            "obstacle impact scrubs speed sharply (got {})",
            game.racers[0].speed
        );
        assert!(
            game.racers[0].x > ox + 0.5,
            "obstacle deflects racer laterally (got x={}, ox={})",
            game.racers[0].x,
            ox
        );
    }

    #[test]
    fn high_skill_bots_outpace_and_steer_around_hazards() {
        let mut contestants = field(4);
        contestants[0].skill = 0.95;
        contestants[1].skill = 0.95;
        contestants[2].skill = 0.1;
        contestants[3].skill = 0.1;
        let mut game = RockerRally::new(&contestants, 99);
        let mut events = Vec::new();
        let dt = 1.0 / 60.0;
        for _ in 0..1800 {
            let inputs: Vec<(u8, Input)> = (0..4)
                .map(|seat| (seat, game.bot_input(seat, dt)))
                .collect();
            game.step(&inputs, dt, &mut events);
            if game.placements().is_some() {
                break;
            }
        }
        let placements = game.placements().expect("competitive bots finish swiftly");
        let winner = placements[0][0];
        assert!(
            winner == 0 || winner == 1,
            "a high-skill bot should win (winner was seat {winner})"
        );
        assert!(
            game.time < 22.0,
            "competitive bots should complete the rally swiftly (took {:.2}s)",
            game.time
        );
    }
}
