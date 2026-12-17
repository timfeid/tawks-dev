//! Powder Pop: an alpine downhill sled & snowboard race. Carve down a winding
//! mountain piste, pop off snow kickers for big-air landing boosts, hit ice
//! boost strips, hop over moguls, and cross the finish line first!
use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{BodyProfile, Bout, Contestant, Input, Stick};

pub const KEY: &str = "powder";
pub const LIMIT: f32 = 210.0;
pub const FINISH_Z: f32 = 2100.0;
pub const TRACK_HALF: f32 = 8.0;
pub const RAMP_RADIUS: f32 = 2.75;
pub const GRAVITY: f32 = 16.5;
pub const BASE_SPEED: f32 = 14.2;
pub const TUCK_SPEED: f32 = 18.2;
pub const BRAKE_SPEED: f32 = 9.0;
const BOOST_EXTRA: f32 = 6.2;
const GRACE_AFTER_FIRST: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct RampSpec {
    pub x: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BoostPad {
    pub x: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Hazard {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
}

/// Centerline X coordinate of the winding alpine piste at distance `z`.
pub fn track_center(z: f32) -> f32 {
    if z <= 4.0 {
        return 0.0;
    }
    let fade = ((z - 4.0) / 14.0).clamp(0.0, 1.0);
    fade * ((z * 0.026).sin() * 6.5 + (z * 0.056).sin() * 2.6)
}

/// Downhill elevation Y of the snow slope at distance `z`.
pub fn slope_y(z: f32) -> f32 {
    -z * 0.09
}

pub fn course_ramps() -> Vec<RampSpec> {
    let lanes = [0.0, -3.4, 3.4, -1.8, 3.8, -3.6, 0.4, 3.2, -3.0, 0.0];
    (0..44)
        .map(|i| {
            let z = 32.0 + i as f32 * 46.0;
            RampSpec {
                x: track_center(z) + lanes[i % lanes.len()],
                z,
            }
        })
        .collect()
}

pub fn course_boosts() -> Vec<BoostPad> {
    let lanes = [-3.2, 3.2, -2.5, 2.8, 0.0, -3.5, 3.4, 0.0];
    (0..36)
        .map(|i| {
            let z = 22.0 + i as f32 * 56.0;
            BoostPad {
                x: track_center(z) + lanes[i % lanes.len()],
                z,
            }
        })
        .collect()
}

pub fn course_hazards() -> Vec<Hazard> {
    let offsets = [3.6, -3.8, 1.2, -4.0, 3.4, -1.5, 4.2, -3.5, 2.2, -2.6, 3.8, -3.2];
    (0..48)
        .map(|i| {
            let z = 42.0 + i as f32 * 42.0;
            Hazard {
                x: track_center(z) + offsets[i % offsets.len()],
                z,
                radius: 1.25,
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct Rider {
    pub seat: u8,
    pub x: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
    pub height: f32,
    pub vy: f32,
    pub score: u32,
    pub combo: u8,
    pub landings: u32,
    pub crashes: u32,
    pub boost_left: f32,
    pub finished: bool,
    pub finish_time: Option<f32>,
    pub body_width: f32,
    ramp_air: bool,
    cooldown: f32,
    skill: f32,
    fire_latched: bool,
    last_ramp: Option<usize>,
    last_boost: Option<usize>,
    last_hazard: Option<usize>,
}

pub struct PowderPop {
    pub players: Vec<Rider>,
    pub ramps: Vec<RampSpec>,
    pub boosts: Vec<BoostPad>,
    pub hazards: Vec<Hazard>,
    pub time: f32,
    pub limit: f32,
    first_finish_at: Option<f32>,
    rng: StdRng,
    result: Option<Vec<Vec<u8>>>,
}

impl PowderPop {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let rng = StdRng::seed_from_u64(seed);
        let count = contestants.len().max(1);
        let players = contestants
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let slot = (i + seed as usize % count) % count;
                let spread = if count == 1 {
                    0.0
                } else {
                    (slot as f32 / (count - 1) as f32 - 0.5) * 9.5
                };
                Rider {
                    seat: c.seat,
                    x: spread,
                    z: 0.0,
                    vx: 0.0,
                    vz: 4.5,
                    height: 0.0,
                    vy: 0.0,
                    score: 0,
                    combo: 0,
                    landings: 0,
                    crashes: 0,
                    boost_left: 0.0,
                    finished: false,
                    finish_time: None,
                    body_width: BodyProfile::new(c.body_width).width,
                    ramp_air: false,
                    cooldown: 0.0,
                    skill: c.skill.clamp(0.0, 1.0),
                    fire_latched: false,
                    last_ramp: None,
                    last_boost: None,
                    last_hazard: None,
                }
            })
            .collect();
        Self {
            players,
            ramps: course_ramps(),
            boosts: course_boosts(),
            hazards: course_hazards(),
            time: 0.0,
            limit: LIMIT,
            first_finish_at: None,
            rng,
            result: None,
        }
    }

    fn finish(&mut self) {
        let mut ranked = self
            .players
            .iter()
            .map(|p| {
                (
                    p.seat,
                    p.finished,
                    p.finish_time.unwrap_or(f32::INFINITY),
                    p.z,
                    p.score,
                )
            })
            .collect::<Vec<_>>();
        ranked.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| b.3.total_cmp(&a.3))
                .then_with(|| b.4.cmp(&a.4))
        });
        let mut places: Vec<Vec<u8>> = Vec::new();
        let mut prior: Option<(bool, i32)> = None;
        for (seat, fin, ft, z, _) in ranked {
            let bucket = if fin {
                (true, (ft * 20.0).round() as i32)
            } else {
                (false, (z * 10.0).round() as i32)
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

impl Bout for PowderPop {
    fn key(&self) -> &'static str {
        KEY
    }
    fn configure(&mut self, options: &Value) {
        if let Some(seconds) = options["seconds"].as_f64() {
            self.limit = (seconds as f32).max(1.0);
        }
    }
    fn setup(&self) -> Value {
        json!({"game":KEY,"seconds":self.limit,"finish_z":FINISH_Z,"track_half":TRACK_HALF})
    }
    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.result.is_some() {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.time += dt;
        let ramps = &self.ramps;
        let boosts = &self.boosts;
        let hazards = &self.hazards;

        for p in &mut self.players {
            let body = BodyProfile::new(p.body_width);
            if p.finished {
                p.vx *= (-4.0 * dt).exp();
                p.vz *= (-3.2 * dt).exp();
                p.x += p.vx * dt;
                p.z += p.vz * dt;
                if p.height > 0.0 || p.vy > 0.0 {
                    p.vy -= GRAVITY * dt;
                    p.height = (p.height + p.vy * dt).max(0.0);
                    if p.height == 0.0 {
                        p.vy = 0.0;
                    }
                }
                continue;
            }
            let input = inputs
                .iter()
                .find(|(s, _)| *s == p.seat)
                .map(|(_, v)| *v)
                .unwrap_or_default();
            let stick = input.stick.clamped();
            let tap = (input.fire || input.jump) && !p.fire_latched;
            p.fire_latched = input.fire || input.jump;
            p.cooldown = (p.cooldown - dt).max(0.0);
            p.boost_left = (p.boost_left - dt).max(0.0);

            let air = p.height > 0.0 || p.vy > 0.0;
            // Forward downhill thrust: W/Up tucks faster, S/Down brakes for tight carves.
            // Note: standard top-down input sends stick.z < 0 for W/Up and stick.z > 0 for S/Down.
            let tuck = (-stick.z).clamp(-1.0, 1.0);
            let boost = if p.boost_left > 0.0 {
                BOOST_EXTRA + f32::from(p.combo.min(4)) * 0.65
            } else {
                0.0
            };
            let target_vz = if tuck >= 0.0 {
                BASE_SPEED + (TUCK_SPEED - BASE_SPEED) * tuck
            } else {
                BASE_SPEED + (BASE_SPEED - BRAKE_SPEED) * tuck
            } * body.speed
                + boost;
            let accel_z = if air { 1.4 } else { 7.8 * body.acceleration };
            p.vz += (target_vz - p.vz) * (accel_z * dt).min(1.0);

            // Crisp lateral carving with A/D (Left/Right).
            // Note: camera looks down +Z from behind (-Z), so pressing D (stick.x > 0) steers -X (right on screen when facing +Z)!
            // Wait: standard camera at z - 10 looking at +Z has +X to the LEFT and -X to the RIGHT!
            // Keep world +X = screen right? Let's make camera at -Z looking at +Z?
            // If camera is at (cx, y, z - 10) looking at (cx, y, z + 14), up = +Y:
            // forward = (0, 0, +1), right = forward x up = (0,0,1) x (0,1,0) = (-1, 0, 0)!
            // So moving right on screen is -X! Let's steer `-stick.x` so pressing D always goes RIGHT on screen!
            let steer = -stick.x;
            let lat_speed = (12.8 * body.speed) * if air { 0.45 } else { 1.0 };
            let target_vx = steer * lat_speed;
            let lat_grip = if air { 2.2 } else { 9.5 * body.acceleration };
            p.vx += (target_vx - p.vx) * (lat_grip * dt).min(1.0);

            p.x += p.vx * dt;
            p.z += p.vz * dt;

            // Keep riders inside the winding snowbank piste; grazing the berm softly redirects inward.
            let center = track_center(p.z);
            let limit_x = TRACK_HALF - 0.55 * body.radius;
            let offset = p.x - center;
            if offset.abs() > limit_x {
                p.x = center + offset.signum() * limit_x;
                p.vx *= -0.25;
                p.vz *= 0.94;
            }

            // Check Snow Kicker Ramps (auto-launch lightly on ride-over, BIG POP with Space!).
            if !air {
                let near_ramp = ramps
                    .iter()
                    .enumerate()
                    .find(|(idx, r)| {
                        Some(*idx) != p.last_ramp
                            && (p.x - r.x).abs() < 1.85 * body.reach
                            && (p.z - r.z).abs() < RAMP_RADIUS
                    });
                if let Some((idx, r)) = near_ramp {
                    let big_pop = tap || input.fire || input.jump;
                    p.height = 0.12;
                    p.vy = if big_pop { 9.4 } else { 6.6 }
                        * (1.08 - (body.width - 0.7) / 0.7 * 0.10);
                    p.ramp_air = true;
                    p.last_ramp = Some(idx);
                    p.cooldown = 0.45;
                    if big_pop {
                        p.vz += 2.2;
                    }
                    events.push(json!({
                        "kind": "powder_launch",
                        "seat": p.seat,
                        "big": big_pop,
                        "x": r.x,
                        "z": r.z
                    }));
                } else if tap && p.cooldown <= 0.0 {
                    // Quick bunny-hop anywhere to clear snow boulders/moguls!
                    p.height = 0.08;
                    p.vy = 6.2;
                    p.ramp_air = false;
                    p.cooldown = 0.55;
                }
            }

            // Vertical jump arc & landing boost!
            if p.height > 0.0 || p.vy > 0.0 {
                p.vy -= GRAVITY * dt;
                p.height += p.vy * dt;
                if p.height <= 0.0 {
                    p.height = 0.0;
                    p.vy = 0.0;
                    if p.ramp_air {
                        p.ramp_air = false;
                        p.combo = (p.combo + 1).min(4);
                        p.landings += 1;
                        p.boost_left = p.boost_left.max(2.1 + f32::from(p.combo) * 0.25);
                        p.vz = p.vz.max(TUCK_SPEED + BOOST_EXTRA * 0.85);
                        let gained = 5 * u32::from(p.combo);
                        p.score += gained;
                        events.push(json!({
                            "kind": "powder_land",
                            "seat": p.seat,
                            "points": gained,
                            "combo": p.combo
                        }));
                    }
                }
            }

            // Check Ice Boost Strips!
            if p.height < 0.45 {
                if let Some((idx, _)) = boosts.iter().enumerate().find(|(idx, b)| {
                    Some(*idx) != p.last_boost
                        && (p.x - b.x).abs() < 1.9
                        && (p.z - b.z).abs() < 2.3
                }) {
                    p.last_boost = Some(idx);
                    p.boost_left = p.boost_left.max(1.9);
                    p.vz = p.vz.max(TUCK_SPEED + BOOST_EXTRA * 0.75);
                    p.score += 3;
                    events.push(json!({"kind": "powder_land", "seat": p.seat, "points": 3, "combo": p.combo.max(1)}));
                }
            }

            // Check Snow Boulder / Mogul Hazards (jump over them!).
            if p.height < 0.75 {
                if let Some((idx, h)) = hazards.iter().enumerate().find(|(idx, h)| {
                    Some(*idx) != p.last_hazard
                        && (p.x - h.x).hypot(p.z - h.z) < h.radius + 0.42 * body.radius
                }) {
                    p.last_hazard = Some(idx);
                    p.vz = (p.vz * 0.56).max(6.5);
                    p.vx += (p.x - h.x).signum() * 3.2;
                    p.boost_left = 0.0;
                    p.combo = 0;
                    p.crashes += 1;
                    events.push(json!({"kind": "powder_crash", "seat": p.seat}));
                }
            }

            // Keep score synced with progress + stunt bonuses.
            let dist_pts = ((p.z / FINISH_Z).clamp(0.0, 1.0) * 100.0).floor() as u32;
            p.score = p.score.max(dist_pts);

            // Check Finish Line!
            if p.z >= FINISH_Z {
                p.finished = true;
                p.finish_time = Some(self.time);
                p.score = p.score.max(100) + 25;
                if self.first_finish_at.is_none() {
                    self.first_finish_at = Some(self.time);
                }
                events.push(json!({
                    "kind": "powder_finish",
                    "seat": p.seat,
                    "time": self.time
                }));
            }
        }

        let everyone_done = self.players.iter().all(|p| p.finished);
        let grace_done = self
            .first_finish_at
            .is_some_and(|t| self.time - t >= GRACE_AFTER_FIRST);
        if everyone_done || grace_done || self.time >= self.limit {
            self.finish();
        }
    }

    fn bot_input(&mut self, seat: u8, _dt: f32) -> Input {
        if self.result.is_some() {
            return Input::default();
        }
        let Some(i) = self.players.iter().position(|p| p.seat == seat) else {
            return Input::default();
        };
        let p = &self.players[i];
        if p.finished {
            return Input::default();
        }
        // Aim for the next ramp or boost pad ahead, avoiding hazards!
        let look_z = p.z + 11.0;
        let mut target_x = track_center(look_z);

        let next_ramp = self
            .ramps
            .iter()
            .enumerate()
            .filter(|(idx, r)| Some(*idx) != p.last_ramp && r.z > p.z - 0.5 && r.z < p.z + 24.0)
            .min_by(|a, b| a.1.z.total_cmp(&b.1.z));
        let next_boost = self
            .boosts
            .iter()
            .enumerate()
            .filter(|(idx, b)| Some(*idx) != p.last_boost && b.z > p.z - 0.5 && b.z < p.z + 20.0)
            .min_by(|a, b| a.1.z.total_cmp(&b.1.z));

        if let Some((_, r)) = next_ramp {
            if p.skill > 0.25 {
                target_x = r.x;
            }
        } else if let Some((_, b)) = next_boost {
            if p.skill > 0.35 {
                target_x = b.x;
            }
        }

        // Dodge upcoming boulders!
        let mut hop_hazard = false;
        for h in &self.hazards {
            if h.z > p.z && h.z < p.z + 10.0 && (h.x - target_x).abs() < 2.2 {
                if h.z < p.z + 3.6 && (h.x - p.x).abs() < 1.8 {
                    hop_hazard = true;
                } else {
                    let center = track_center(h.z);
                    target_x = if h.x >= center { h.x - 3.2 } else { h.x + 3.2 };
                }
            }
        }

        let wobble = (1.0 - p.skill) * 1.4 * (self.time * 2.1 + seat as f32 * 1.7).sin();
        let dx = (target_x + wobble) - p.x;
        // Remember: steer = -stick.x, so stick.x = -(desired dx)
        let stick_x = (-dx / 3.2).clamp(-1.0, 1.0);
        let tuck = -(0.55 + p.skill * 0.45);
        let on_ramp = next_ramp.is_some_and(|(_, r)| {
            (p.z - r.z).abs() < RAMP_RADIUS * 0.9 && (p.x - r.x).abs() < 1.8
        });
        let fire = (on_ramp && self.rng.random_bool((0.55 + p.skill * 0.42) as f64))
            || (hop_hazard && p.skill > 0.45);

        Input {
            stick: Stick {
                x: stick_x,
                z: tuck,
            },
            fire,
            ..Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        let mut order: Vec<(u8, bool, f32, f32)> = self
            .players
            .iter()
            .map(|p| (p.seat, p.finished, p.finish_time.unwrap_or(f32::INFINITY), p.z))
            .collect();
        order.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| b.3.total_cmp(&a.3))
        });
        let place_of = |seat: u8| {
            order
                .iter()
                .position(|(s, _, _, _)| *s == seat)
                .map_or(1, |idx| idx + 1)
        };
        json!({
            "game": KEY,
            "time": self.time.min(self.limit),
            "limit": self.limit,
            "finish_z": FINISH_Z,
            "ramps": self.ramps.iter().map(|r| json!({"x": r.x, "z": r.z})).collect::<Vec<_>>(),
            "boosts": self.boosts.iter().map(|b| json!({"x": b.x, "z": b.z})).collect::<Vec<_>>(),
            "hazards": self.hazards.iter().map(|h| json!({"x": h.x, "z": h.z, "r": h.radius})).collect::<Vec<_>>(),
            "players": self.players.iter().map(|p| json!({
                "seat": p.seat,
                "x": p.x,
                "z": p.z,
                "y": slope_y(p.z) + 0.25,
                "vx": p.vx,
                "vz": p.vz,
                "vy": p.vy,
                "yaw": p.vx.atan2(p.vz.max(0.5)),
                "height": p.height,
                "score": p.score,
                "combo": p.combo,
                "landings": p.landings,
                "crashes": p.crashes,
                "boost": p.boost_left,
                "finished": p.finished,
                "finish_time": p.finish_time,
                "place": place_of(p.seat),
                "body_width": p.body_width,
                "last_ramp": p.last_ramp,
                "cooldown": p.cooldown,
            })).collect::<Vec<_>>()
        })
    }

    fn placements(&self) -> Option<Vec<Vec<u8>>> {
        self.result.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> Vec<Contestant> {
        vec![Contestant::person(0), Contestant::person(1)]
    }

    #[test]
    fn downhill_race_advances_and_finishes() {
        let mut game = PowderPop::new(&people(), 7);
        let tuck = Input::from_stick(Stick { x: 0.0, z: -1.0 });
        for _ in 0..9000 {
            if game.placements().is_some() {
                break;
            }
            game.step(&[(0, tuck), (1, Input::default())], 1.0 / 60.0, &mut Vec::new());
        }
        assert!(game.players[0].z > game.players[1].z || game.players[0].finished);
        assert!(game.players[0].finished, "tucking racer should cross finish line");
        assert!(game.placements().is_some());
    }

    #[test]
    fn ramp_launch_and_landing_grants_speed_boost_and_combo() {
        let mut game = PowderPop::new(&people(), 3);
        let r = game.ramps[0];
        game.players[0].x = r.x;
        game.players[0].z = r.z;
        game.players[0].vz = 15.0;
        let fire = Input {
            stick: Stick { x: 0.0, z: -1.0 },
            fire: true,
            ..Default::default()
        };
        game.step(&[(0, fire)], 1.0 / 60.0, &mut Vec::new());
        assert!(game.players[0].height > 0.0, "ramp should launch rider");
        for _ in 0..180 {
            game.step(&[(0, Input::default())], 1.0 / 60.0, &mut Vec::new());
            if game.players[0].height == 0.0 {
                break;
            }
        }
        assert!(game.players[0].boost_left > 1.0, "clean ramp landing should grant speed boost");
        assert_eq!(game.players[0].combo, 1);
        assert_eq!(game.players[0].landings, 1);
    }

    #[test]
    fn bots_race_to_the_finish_line_cleanly() {
        let contestants = (0..4).map(|s| Contestant::bot(s, 0.7)).collect::<Vec<_>>();
        let mut game = PowderPop::new(&contestants, 42);
        for _ in 0..(LIMIT as usize * 60 + 2) {
            if game.placements().is_some() {
                break;
            }
            let inputs = contestants
                .iter()
                .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
                .collect::<Vec<_>>();
            game.step(&inputs, 1.0 / 60.0, &mut Vec::new());
        }
        let places = game.placements().expect("bots should finish race");
        assert_eq!(places.iter().flatten().count(), 4);
        assert!(game.players.iter().any(|p| p.finished));
    }
}
