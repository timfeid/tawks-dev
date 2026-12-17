//! Crumble Run: the floor is a grid of tiles and every one you stand on starts
//! to give way. Keep moving onto fresh ground; fall through and you are out.
//! Last one still on the floor wins.

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};

use crate::bout::{Bout, Contestant, Input, Skill};
use crate::ground::{self, Runner};

pub const TILE: f32 = 2.6;
/// How many tiles out from the middle the floor runs for four players.
pub const GRID: i32 = 7;
/// How long a tile lasts once someone stands on it.
pub const CRACK_SECONDS: f32 = 2.4;
/// Running across a tile is fine; standing on it is what starts the crack.
pub const DWELL_SECONDS: f32 = 0.35;
/// A tile that has fallen leaves a hole for the rest of the round.
pub const FALL_SECONDS: f32 = 0.45;
pub const ROUND_SECONDS: f32 = 210.0;
/// Once the floor stops shrinking on its own, tiles start going by themselves.
const SPONTANEOUS_FROM: f32 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    Solid,
    Cracking,
    Falling,
    Gone,
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub col: i32,
    pub row: i32,
    pub x: f32,
    pub z: f32,
    pub state: TileState,
    pub timer: f32,
}

impl Tile {
    pub fn standable(&self) -> bool {
        matches!(self.state, TileState::Solid | TileState::Cracking)
    }
}

#[derive(Clone, Debug)]
pub struct Faller {
    pub seat: u8,
    pub run: Runner,
    pub y: f32,
    pub fell_at: Option<f32>,
    /// How long they have been on the tile they are standing on.
    pub dwell: f32,
    pub on: Option<usize>,
}

impl Faller {
    pub fn up(&self) -> bool {
        self.fell_at.is_none()
    }
}

pub struct CrumbleRun {
    pub players: Vec<Faller>,
    pub tiles: Vec<Tile>,
    pub time: f32,
    limit: f32,
    /// How many tiles out from the middle the floor runs. A bigger field gets
    /// more tiles rather than bigger ones, so each step still covers one.
    pub grid: i32,
    /// How much wider than the floor for four, for the size of the field.
    size: f32,
    rng: StdRng,
    skills: std::collections::HashMap<u8, Skill>,
    react: std::collections::HashMap<u8, f32>,
    goals: std::collections::HashMap<u8, (f32, f32)>,
    biases: std::collections::HashMap<u8, f32>,
    placements: Option<Vec<Vec<u8>>>,
    next_collapse: f32,
}

fn floor_tiles(grid: i32) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for col in -grid..=grid {
        for row in -grid..=grid {
            // Cut the corners so the floor reads as a rounded pad.
            if (col * col + row * row) as f32 > (grid as f32 + 0.6).powi(2) {
                continue;
            }
            tiles.push(Tile {
                col,
                row,
                x: col as f32 * TILE,
                z: row as f32 * TILE,
                state: TileState::Solid,
                timer: 0.0,
            });
        }
    }
    tiles
}

impl CrumbleRun {
    pub fn new(contestants: &[Contestant], seed: u64) -> Self {
        let size = crate::bout::crowd_scale(contestants.len());
        let grid = (GRID as f32 * size).round() as i32;
        let spread = ground::ring(contestants.len().max(1), grid as f32 * TILE * 0.55, 0.4);
        let players = contestants
            .iter()
            .enumerate()
            .map(|(i, c)| Faller {
                seat: c.seat,
                run: Runner::at(spread[i].0, spread[i].1).with_width(c.body_width),
                y: 0.0,
                fell_at: None,
                dwell: 0.0,
                on: None,
            })
            .collect();
        CrumbleRun {
            players,
            tiles: floor_tiles(grid),
            time: 0.0,
            limit: ROUND_SECONDS,
            grid,
            size,
            rng: StdRng::seed_from_u64(seed),
            skills: contestants
                .iter()
                .map(|c| (c.seat, Skill(c.skill)))
                .collect(),
            react: Default::default(),
            goals: Default::default(),
            biases: {
                let mut random = StdRng::seed_from_u64(seed ^ 0xC4AC);
                contestants
                    .iter()
                    .map(|c| (c.seat, random.random_range(0.0..20.0)))
                    .collect()
            },
            placements: None,
            next_collapse: SPONTANEOUS_FROM,
        }
    }

    /// How far from the middle the floor's edge is.
    pub fn radius(&self) -> f32 {
        (self.grid as f32 + 0.5) * TILE
    }

    fn tile_at(&self, x: f32, z: f32) -> Option<usize> {
        self.tiles
            .iter()
            .position(|tile| (x - tile.x).abs() <= TILE / 2.0 && (z - tile.z).abs() <= TILE / 2.0)
    }

    pub fn tile_state(&self, x: f32, z: f32) -> Option<TileState> {
        self.tile_at(x, z).map(|index| self.tiles[index].state)
    }

    fn standing_on(&self, seat: u8) -> Option<usize> {
        let player = self.players.iter().find(|p| p.seat == seat)?;
        self.tile_at(player.run.x, player.run.z)
    }

    /// The next tile to step onto: nearby, still solid, and with solid
    /// neighbours so you do not strand yourself.
    fn hop_to(&self, from: (f32, f32), bias: f32, care: f32) -> Option<(f32, f32)> {
        let current = self.tile_at(from.0, from.1);
        let score = |tile: &Tile| {
            let away = ((tile.x - from.0).powi(2) + (tile.z - from.1).powi(2)).sqrt();
            let neighbours = self
                .tiles
                .iter()
                .filter(|other| {
                    other.state == TileState::Solid
                        && (other.col - tile.col).abs() <= 1
                        && (other.row - tile.row).abs() <= 1
                })
                .count() as f32;
            away - neighbours * 2.2
                + (tile.x * 1.71 + tile.z * 2.13 + bias).sin() * 0.8
                + tile.x.hypot(tile.z) * care
        };
        let solid = || {
            self.tiles.iter().enumerate().filter(|(index, tile)| {
                tile.state == TileState::Solid
                    && Some(*index) != current
                    && (1..=12).all(|step| {
                        let t = step as f32 / 12.;
                        self.tile_state(
                            from.0 + (tile.x - from.0) * t,
                            from.1 + (tile.z - from.1) * t,
                        )
                        .is_some_and(|s| matches!(s, TileState::Solid | TileState::Cracking))
                    })
            })
        };
        let near = solid()
            .filter(|(_, tile)| {
                ((tile.x - from.0).powi(2) + (tile.z - from.1).powi(2)).sqrt() <= TILE * 1.8
            })
            .min_by(|a, b| {
                score(a.1)
                    .partial_cmp(&score(b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        near.or_else(|| {
            solid().min_by(|a, b| {
                score(a.1)
                    .partial_cmp(&score(b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        })
        .map(|(_, tile)| (tile.x, tile.z))
    }

    fn settle(&mut self) {
        if self.placements.is_some() {
            return;
        }
        let up = self.players.iter().filter(|p| p.up()).count();
        if up > 1 && self.time < self.limit {
            return;
        }
        let mut order: Vec<(f32, u8)> = self
            .players
            .iter()
            .map(|p| (p.fell_at.unwrap_or(f32::INFINITY), p.seat))
            .collect();
        order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut groups: Vec<Vec<u8>> = Vec::new();
        let mut last: Option<f32> = None;
        for (at, seat) in order {
            match (last, groups.last_mut()) {
                (Some(prev), Some(group)) if (prev - at).abs() < 1e-3 => group.push(seat),
                _ => groups.push(vec![seat]),
            }
            last = Some(at);
        }
        self.placements = Some(groups);
    }
}

impl Bout for CrumbleRun {
    fn key(&self) -> &'static str {
        "crumble"
    }

    fn setup(&self) -> Value {
        json!({
            "game": "crumble",
            "rule": "Every tile you stand on gives way. Keep moving.",
            "tile": TILE,
            "radius": self.radius(),
            "tiles": self.tiles.iter().map(|tile| json!({ "x": tile.x, "z": tile.z })).collect::<Vec<_>>(),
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

        let radius = self.radius();
        for index in 0..self.players.len() {
            let seat = self.players[index].seat;
            let stick = inputs
                .iter()
                .find(|(s, _)| *s == seat)
                .map(|(_, input)| input.stick)
                .unwrap_or_default();
            let player = &mut self.players[index];
            if !player.up() {
                player.y -= 14.0 * dt;
                continue;
            }
            ground::step_runner(&mut player.run, stick, dt, ground::RUN_SPEED);
            ground::hold_inside(&mut player.run, radius);
        }
        let mut runners: Vec<Runner> = self.players.iter().map(|p| p.run).collect();
        ground::separate(&mut runners);
        for (player, run) in self.players.iter_mut().zip(runners) {
            if player.up() {
                player.run = run;
            }
        }

        // Standing on a tile starts it cracking.
        for index in 0..self.players.len() {
            if !self.players[index].up() {
                continue;
            }
            let seat = self.players[index].seat;
            let tile_now = self.standing_on(seat);
            if self.players[index].on == tile_now {
                self.players[index].dwell += dt;
            } else {
                self.players[index].on = tile_now;
                self.players[index].dwell = 0.0;
            }
            if self.players[index].dwell < DWELL_SECONDS {
                continue;
            }
            if let Some(tile) = tile_now
                && self.tiles[tile].state == TileState::Solid
            {
                {
                    self.tiles[tile].state = TileState::Cracking;
                    self.tiles[tile].timer = CRACK_SECONDS;
                    events.push(json!({
                        "kind": "crack",
                        "seat": seat,
                        "x": self.tiles[tile].x,
                        "z": self.tiles[tile].z,
                    }));
                }
            }
        }

        // Once the round has warmed up, the floor starts going on its own.
        if self.time >= self.next_collapse {
            // A floor twice the size loses tiles twice as often, so it runs
            // out on the same clock.
            self.next_collapse =
                self.time + self.rng.random_range(1.4..2.8) / (self.size * self.size);
            let solid: Vec<usize> = self
                .tiles
                .iter()
                .enumerate()
                .filter(|(_, tile)| tile.state == TileState::Solid)
                .map(|(index, _)| index)
                .collect();
            if let Some(&pick) =
                solid.get(self.rng.random_range(0..solid.len().max(1)) % solid.len().max(1))
            {
                self.tiles[pick].state = TileState::Cracking;
                self.tiles[pick].timer = CRACK_SECONDS;
            }
        }

        for index in 0..self.tiles.len() {
            let tile = &mut self.tiles[index];
            match tile.state {
                TileState::Cracking => {
                    tile.timer -= dt;
                    if tile.timer <= 0.0 {
                        tile.state = TileState::Falling;
                        tile.timer = FALL_SECONDS;
                        let (x, z) = (tile.x, tile.z);
                        events.push(json!({ "kind": "tile_fall", "x": x, "z": z }));
                    }
                }
                TileState::Falling => {
                    tile.timer -= dt;
                    if tile.timer <= 0.0 {
                        tile.state = TileState::Gone;
                    }
                }
                _ => {}
            }
        }

        // Anyone over a hole drops through it.
        let time = self.time;
        let mut dropped: Vec<u8> = Vec::new();
        for index in 0..self.players.len() {
            if !self.players[index].up() {
                continue;
            }
            let seat = self.players[index].seat;
            let standing = self
                .standing_on(seat)
                .map(|tile| self.tiles[tile].standable())
                .unwrap_or(false);
            if !standing {
                self.players[index].fell_at = Some(time);
                self.players[index].run.vx = 0.0;
                self.players[index].run.vz = 0.0;
                dropped.push(seat);
            }
        }
        for seat in dropped {
            events.push(json!({ "kind": "drop", "seat": seat }));
        }

        self.settle();
    }

    fn bot_input(&mut self, seat: u8, dt: f32) -> Input {
        let skill = self.skills.get(&seat).copied().unwrap_or_default();
        let Some(me) = self.players.iter().find(|p| p.seat == seat) else {
            return Input::default();
        };
        if !me.up() {
            return Input::default();
        }
        let here = (me.run.x, me.run.z);
        let under_foot = self
            .tile_at(here.0, here.1)
            .map(|index| self.tiles[index].state)
            .unwrap_or(TileState::Gone);
        // Finish crossing to the tile centre before reassessing; stopping at
        // its edge let inertia carry every bot back into the same old hole.
        if let Some(&target) = self.goals.get(&seat) {
            if (here.0 - target.0).hypot(here.1 - target.1) > 0.25
                && self
                    .tile_state(target.0, target.1)
                    .is_some_and(|s| matches!(s, TileState::Solid | TileState::Cracking))
            {
                return Input {
                    stick: ground::steer(here, target),
                    ..Default::default()
                };
            }
            self.goals.remove(&seat);
        }
        // Hold your ground until it starts to go, then find the next tile.
        if under_foot == TileState::Solid {
            self.react.insert(
                seat,
                skill.reaction() * (0.75 + 0.35 * (self.time + self.biases[&seat]).sin().abs()),
            );
            return Input::default();
        }
        // A sharp player conserves safe floor instead of burning through
        // every fresh tile as fast as its reaction timer allows. Always leave
        // enough time to cross a neighbouring tile before this one drops.
        if let Some(index) = self.tile_at(here.0, here.1) {
            let tile = &self.tiles[index];
            let conserve = (skill.level() - 0.4).max(0.) * 2.3;
            if tile.state == TileState::Cracking && tile.timer > CRACK_SECONDS - conserve {
                return Input::default();
            }
        }
        // Noticing takes a moment, and a clumsy bot takes longer.
        let waited = self.react.entry(seat).or_insert(skill.reaction());
        *waited -= dt;
        if *waited > 0.0 {
            return Input::default();
        }
        // Skilled bots seek untouched outer floor before the centre gets crowded.
        let Some(target) = self.hop_to(here, self.biases[&seat], -skill.level() * 0.8) else {
            return Input::default();
        };
        self.goals.insert(seat, target);
        Input {
            stick: ground::steer(here, target),
            ..Default::default()
        }
    }

    fn snapshot(&self) -> Value {
        let round = |v: f32| (v * 100.0).round() / 100.0;
        json!({
            "game": "crumble",
            "time": round(self.time),
            "limit": self.limit,
            "players": self.players.iter().map(|p| json!({
                "seat": p.seat,
                "x": round(p.run.x),
                "z": round(p.run.z),
                "y": round(p.y),
                "vx": round(p.run.vx),
                "vz": round(p.run.vz),
                "out": !p.up(),
            })).collect::<Vec<_>>(),
            "tiles": self.tiles.iter().map(|tile| json!({
                "x": tile.x,
                "z": tile.z,
                "state": match tile.state {
                    TileState::Solid => "solid",
                    TileState::Cracking => "cracking",
                    TileState::Falling => "falling",
                    TileState::Gone => "gone",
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
    fn a_bigger_field_gets_a_wider_floor() {
        let four = CrumbleRun::new(&field(4), 1);
        assert_eq!(four.grid, GRID, "four play it as built");
        assert_eq!(four.radius(), (GRID as f32 + 0.5) * TILE);
        assert_eq!(four.tiles.len(), floor_tiles(GRID).len());
        let eight = CrumbleRun::new(&field(8), 1);
        let wider = eight.radius() / four.radius();
        assert!(
            (wider - 2f32.sqrt()).abs() < 0.05,
            "eight get the room of two fours, {wider}"
        );
        let more = eight.tiles.len() as f32 / four.tiles.len() as f32;
        assert!((1.8..2.2).contains(&more), "about twice the tiles, {more}");
        assert_eq!(
            eight.setup()["radius"],
            json!(eight.radius()),
            "and the client is told"
        );
        assert_eq!(
            eight.setup()["tiles"].as_array().map(|t| t.len()),
            Some(eight.tiles.len())
        );
    }
}
