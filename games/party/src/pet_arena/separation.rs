//! Units that overlap nudge one another apart.
use super::*;

/// Two units closer than the sum of their radii push apart. A pet's radius
/// is its kind's (`PetStats::radius`).
pub const CHAMPION_RADIUS: f32 = 0.5;
/// The share of an overlap that closes each second.
const PUSH_RATE: f32 = 8.0;
/// A push never moves a unit faster than this, which is slower than any
/// unit walks: a champion or a wave wades through a crowd, nothing is held.
const PUSH_SPEED: f32 = 1.5;
/// Allies in single file are pushed as if this far abreast, so a column
/// spreads into a row.
const ABREAST: f32 = 0.25;
/// An overlap this small is left alone, so units that have been pushed
/// apart come to rest.
const SETTLED: f32 = 0.01;

#[derive(Clone, Copy)]
struct Body {
    x: f32,
    z: f32,
    radius: f32,
    team: u8,
    pet: bool,
    /// A camp creature holds its ground against a champion.
    camp: bool,
    /// Decides who steps which way when two allies stand on one spot. It
    /// must rank a pair the same way on both sides of the map.
    rank: u32,
}

/// Adds in an order that depends on the values alone, with the two signs
/// summed apart, so a mirrored set gives the exact mirror of the sum.
fn steady_sum(values: &mut [f32]) -> f32 {
    values.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    let positive = values.iter().filter(|value| **value > 0.0).sum::<f32>();
    let negative = values.iter().filter(|value| **value < 0.0).sum::<f32>();
    positive + negative
}

#[derive(Default)]
struct SeparationScratch {
    bodies: Vec<Body>,
    grid: std::collections::HashMap<(i32, i32), Vec<usize>>,
    used_cells: Vec<(i32, i32)>,
    across: Vec<f32>,
    along: Vec<f32>,
    moves: Vec<(f32, f32)>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<SeparationScratch> =
        std::cell::RefCell::new(SeparationScratch::default());
}

impl PetArena {
    /// Every unit is pushed from where all of them stood at the start, so
    /// the outcome does not depend on the order they are kept in.
    pub(super) fn separate_units(&mut self, dt: f32) {
        if self.kind != 1 || self.time < DRAFT || dt <= 0.0 {
            return;
        }
        let present = |p: &Fighter| p.selected && p.respawn <= 0.0 && p.stocks > 0 && !p.busy;
        SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let SeparationScratch {
                bodies,
                grid,
                used_cells,
                across,
                along,
                moves,
            } = &mut *scratch;
            bodies.clear();
            for key in used_cells.drain(..) {
                if let Some(bucket) = grid.get_mut(&key) {
                    bucket.clear();
                }
            }
            if grid.len() > 256 {
                grid.retain(|_, v| !v.is_empty());
            }
            moves.clear();

            for p in self.players.iter().filter(|p| present(p)) {
                bodies.push(Body {
                    x: p.runner.x,
                    z: p.runner.z,
                    radius: CHAMPION_RADIUS,
                    team: p.team,
                    pet: false,
                    camp: false,
                    rank: p.slot as u32,
                });
            }
            for m in self.minions.iter().filter(|m| m.hp > 0.0) {
                bodies.push(Body { x: m.x, z: m.z, radius: m.kind.stats().radius, team: m.team, pet: true,
                    camp: m.camp.is_some(), rank: m.id });
            }
            let share = (PUSH_RATE * dt).min(1.0) * 0.5;
            let limit = PUSH_SPEED * dt;
            // 2D spatial hash grid (cell >= max combined radius 3.0m) cuts O(N^2)
            // separation in 5v5 minion waves to O(N) while preserving exact mirrored
            // determinism via `steady_sum`.
            const CELL_SIZE: f32 = 3.2;
            let cell_of = |x: f32, z: f32| -> (i32, i32) {
                ((x / CELL_SIZE).floor() as i32, (z / CELL_SIZE).floor() as i32)
            };
            for (idx, body) in bodies.iter().enumerate() {
                let key = cell_of(body.x, body.z);
                let bucket = grid.entry(key).or_default();
                if bucket.is_empty() {
                    used_cells.push(key);
                }
                bucket.push(idx);
            }
            for (index, body) in bodies.iter().enumerate() {
                across.clear();
                along.clear();
                let (cx, cz) = cell_of(body.x, body.z);
                for gx in (cx - 1)..=(cx + 1) {
                    for gz in (cz - 1)..=(cz + 1) {
                        let Some(bucket) = grid.get(&(gx, gz)) else { continue };
                        for &other_index in bucket {
                            if other_index == index {
                                continue;
                            }
                            let other = &bodies[other_index];
                            // Pets give way to a champion; a champion is moved only by
                            // another champion, so a wave can neither carry one along
                            // nor be held up by one.
                            if !body.pet && other.pet || body.camp && !other.pet {
                                continue;
                            }
                            let reach = body.radius + other.radius;
                            let (mut dx, mut dz) = (body.x - other.x, body.z - other.z);
                            if dx.abs() >= reach || dz.abs() >= reach {
                                continue;
                            }
                            let overlap = reach - dx.hypot(dz);
                            if overlap <= SETTLED {
                                continue;
                            }
                            let allies = body.team == other.team && body.pet == other.pet;
                            if allies && dz.abs() < ABREAST {
                                let side = if dz.abs() > 1.0e-4 {
                                    dz.signum()
                                } else if body.rank > other.rank {
                                    1.0
                                } else {
                                    -1.0
                                };
                                dz = side * ABREAST;
                            }
                            if dx.hypot(dz) < 1.0e-4 {
                                // Two enemies on one spot step back toward their own
                                // sides, which mirrors; a pet under a champion steps
                                // down the screen.
                                (dx, dz) = if body.team != other.team {
                                    (if body.team == 0 { -1.0 } else { 1.0 }, 0.0)
                                } else {
                                    (0.0, 1.0)
                                };
                            }
                            let distance = dx.hypot(dz);
                            let weight = if body.pet && !other.pet { 2.0 } else { 1.0 };
                            across.push(dx / distance * overlap * weight);
                            along.push(dz / distance * overlap * weight);
                        }
                    }
                }
                let (mut dx, mut dz) = (steady_sum(across) * share, steady_sum(along) * share);
                let length = dx.hypot(dz);
                if length > limit {
                    dx *= limit / length;
                    dz *= limit / length;
                }
                moves.push((dx, dz));
            }
            let paths = &self.paths;
            let layout = self.layout();
            let short = self.short;
            // A push never ends inside a wall or a structure: it slides along
            // whichever axis is open, or does nothing.
            let settle = |from: (f32, f32), push: (f32, f32), solid: bool| {
                let stopped = |point: (f32, f32)| if solid {
                    paths.blocked(point)
                } else {
                    !layout.in_bounds(point)
                        || !short && layout.in_wall(point.0, point.1, 0.45)
                };
                [(push.0, push.1), (push.0, 0.0), (0.0, push.1)]
                    .into_iter()
                    .map(|(dx, dz)| (from.0 + dx, from.1 + dz))
                    .find(|&point| !stopped(point))
                    .unwrap_or(from)
            };
            let mut move_iter = moves.iter().copied();
            for p in self.players.iter_mut().filter(|p| present(p)) {
                let push = move_iter.next().unwrap_or_default();
                if push != (0.0, 0.0) {
                    (p.runner.x, p.runner.z) = settle((p.runner.x, p.runner.z), push, true);
                }
            }
            for m in self.minions.iter_mut().filter(|m| m.hp > 0.0) {
                let push = move_iter.next().unwrap_or_default();
                if push != (0.0, 0.0) {
                    (m.x, m.z) = settle((m.x, m.z), push, false);
                }
            }
        });
    }
}
