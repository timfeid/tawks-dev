//! Pet waves: spawning, marching, targeting and damage.
use super::*;

/// Where each pet of a wave stands behind the head of the wave and to the
/// side of the road: two guards abreast, two lanterns abreast behind them
/// and the plow last, each clear of the next by more than their radii.
pub const FORMATION: [(PetKind, f32, f32); 5] = [
    (PetKind::Guard, 0.0, -1.2), (PetKind::Guard, 0.0, 1.2),
    (PetKind::Lantern, 2.4, -1.0), (PetKind::Lantern, 2.4, 1.0),
    (PetKind::Plow, 5.0, 0.0),
];
/// A pet attacks a tower or the Crown from at least this far.
const PET_STRUCTURE_REACH: f32 = 4.0;
const PET_MELEE_FLIGHT: f32 = 0.12;
/// The attack timer of a pet that has marched since its last attack. Two
/// pets of a kind that meet the enemy together would otherwise strike on
/// the same tick for the whole fight, and a volley of two or three hits is
/// more than one basic attack, so there would be no moment to land a last
/// hit in. The second of each pair opens half an interval late.
const PET_RESTED: f32 = -1.0;
/// How far ahead a bot reckons the pets' fight.
const WAVE_FORESIGHT: f32 = 3.5;

impl PetArena {
    pub(super) fn wave_seconds(&self) -> f32 {
        if self.short { self.tuning.short_wave_seconds } else { self.tuning.wave_seconds }
    }
    /// A lane pet's gold or experience, scaled when a measuring run plays
    /// other payouts.
    pub(super) fn pet_pay(amount: u16, share: f32) -> u16 {
        if share == 1.0 { amount } else { (f32::from(amount) * share).round() as u16 }
    }
    /// Whether the wave with this number (from 1) brings a plow by the clock.
    pub(super) fn wave_has_plow(&self, wave: u32) -> bool {
        let pacing = self.pacing();
        if !self.short && self.time - DRAFT >= pacing.overtime { return true; }
        if self.short_overtime() && self.tuning.short_overtime_plows { return true; }
        let every = if self.short { self.tuning.short_plow_every }
            else { self.tuning.plow_every[usize::from(self.time - DRAFT >= pacing.plow_every_second_from)] };
        wave % every.max(1) == 0
    }
    /// Breach: the enemy's inner tower in this lane is down, so every wave
    /// a team sends down it brings a plow.
    pub(super) fn breached(&self, team: u8, lane: usize) -> bool {
        !self.short && self.towers.iter().any(|tower| tower.team != team
            && tower.lane == Some(lane) && tower.tier == 1 && tower.hp <= 0.0)
    }
    pub(super) fn spawn_wave(&mut self, events: &mut Vec<Value>) {
        self.wave_count += 1;
        let scheduled = self.wave_has_plow(self.wave_count);
        let minutes = (self.time - DRAFT) / 60.0;
        let layout = self.layout();
        for lane in self.lanes() {
            for team in 0..2u8 {
                let surged = self.surging(team);
                let plow = scheduled || surged || self.breached(team, lane);
                if layout.kind.is_yule_valley() {
                    let t0 = if team == 0 { 0.07 } else { 0.93 };
                    let dir = if team == 0 { 1.0_f32 } else { -1.0_f32 };
                    let lane_len = if layout.kind == MapKind::Summit {
                        if lane == 2 {
                            SUMMIT_MID_LENGTH
                        } else {
                            SUMMIT_LANE_LENGTH
                        }
                    } else {
                        YULE_LANE_LENGTH
                    };
                    for &(kind, back, side) in FORMATION.iter()
                        .filter(|(kind, _, _)| plow || *kind != PetKind::Plow) {
                        let t_spawn = (t0 - back * dir / lane_len).clamp(0.0, 1.0);
                        let center = layout.lane_point(lane, t_spawn);
                        let p0 = layout.lane_point(lane, (t_spawn - 0.005).max(0.0));
                        let p1 = layout.lane_point(lane, (t_spawn + 0.005).min(1.0));
                        let (tx, tz) = (p1.0 - p0.0, p1.1 - p0.1);
                        let len = tx.hypot(tz).max(1.0e-4);
                        let (tx, tz) = (tx / len, tz / len);
                        let max_hp = kind.max_health(minutes)
                            * if surged { self.tuning.surge_pet } else { 1.0 };
                        self.minions.push(Minion {
                            id: self.next_minion_id, kind, team, lane,
                            x: center.0 - tz * side,
                            z: center.1 + tx * side,
                            hp: max_hp, max_hp, attack: 0.0, held: 0.0, aggro: None, chase: None,
                            surged, camp: None,
                        });
                        self.next_minion_id = self.next_minion_id.wrapping_add(1);
                    }
                    continue;
                }
                if layout.kind == MapKind::CrownTrain {
                    // Pure 5v5 champion brawl: no lane minion waves in Crown Train Payload.
                    continue;
                }
                let forward = if team == 0 { 1.0 } else { -1.0 };
                let spawn_x = if self.short {
                    -(layout.crowns[0].0.abs() - 6.0) * forward
                } else {
                    -33.0 * forward
                };
                for &(kind, back, side) in FORMATION.iter()
                    .filter(|(kind, _, _)| plow || *kind != PetKind::Plow) {
                    let x = spawn_x - back * forward;
                    let max_hp = kind.max_health(minutes)
                        * if surged { self.tuning.surge_pet } else { 1.0 };
                    self.minions.push(Minion {
                        id: self.next_minion_id, kind, team, lane, x,
                        z: layout.lane_z(lane, x) + side,
                        hp: max_hp, max_hp, attack: 0.0, held: 0.0, aggro: None, chase: None,
                        surged, camp: None,
                    });
                    self.next_minion_id = self.next_minion_id.wrapping_add(1);
                }
            }
        }
        events.push(json!({"kind":"pet_minion_wave","wave":self.wave_count,"plow":scheduled}));
    }
    pub(super) fn step_minions(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 || self.time < DRAFT || self.spotlight_mode {
            return;
        }
        for projectile in &mut self.minion_projectiles {
            projectile.2 -= dt;
        }
        let mut landed = Vec::new();
        self.minion_projectiles.retain(|&(id, damage, remaining)| {
            if remaining > 0.0 { true } else {
                landed.push((id, damage));
                false
            }
        });
        for (id, damage) in landed {
            if let Some(minion) = self.minions.iter_mut().find(|m| m.id == id && m.hp > 0.0) {
                let damage = Self::wear_pet(minion, damage);
                events.push(json!({"kind":"pet_minion_hit","id":minion.id,
                    "x":minion.x,"z":minion.z,
                    "damage":damage,"minion_shot":true}));
            }
        }
        self.minion_wave -= dt;
        if self.minion_wave <= 0.0 {
            self.minion_wave += self.wave_seconds();
            self.spawn_wave(events);
        }
        let positions = self
            .minions
            .iter()
            .map(|m| (m.team, m.lane, m.x, m.z, m.hp, m.id, m.kind))
            .collect::<Vec<_>>();
        let growth = (1.0 + PET_STRUCTURE_GROWTH * ((self.time - DRAFT) / 60.0).max(0.0))
            * if self.short { self.tuning.short_pet_structure } else { self.tuning.pet_structure };
        let mut tower_damage = vec![0.0; self.towers.len()];
        let mut crown_damage = [0.0f32; 2];
        let mut champion_damage = vec![0.0; self.players.len()];
        let mut pet_strikes = Vec::new();
        let exposed_final = [0u8, 1u8].map(|team| self.towers.iter().enumerate()
            .any(|(index, tower)| tower.team == team && tower.tier == 2
                && tower.hp > 0.0 && self.tower_open(index)));
        let crown_open = [0u8, 1u8].map(|team| self.crown_open(team as usize));
        let layout = self.layout();
        let hidden = (0..self.players.len())
            .map(|champion| self.hidden_from_team(1 - self.players[champion].team, champion))
            .collect::<Vec<_>>();
        for (p, hidden) in self.players.iter_mut().zip(&hidden) {
            p.unseen = if *hidden { p.unseen + dt } else { 0.0 };
        }
        for (index, m) in self.minions.iter_mut().enumerate() {
            if m.hp <= 0.0 || m.camp.is_some() || m.kind.is_courier() {
                continue;
            }
            let stats = m.kind.stats();
            if m.attack > 0.0 { m.attack = (m.attack - dt).max(0.0); }
            if m.held > 0.0 {
                m.held = (m.held - dt).max(0.0);
                continue;
            }
            let aggro = m.aggro.filter(|(_, until, _)| *until > self.time)
                .and_then(|(seat, _, reach)| self.players.iter().position(|p|
                    p.seat == seat && p.team != m.team && p.selected
                    && p.respawn <= 0.0 && !p.busy && !p.effects.untouchable()
                    && (m.x - p.runner.x).hypot(m.z - p.runner.z) < reach
                    && layout.sight_clear((m.x, m.z), (p.runner.x, p.runner.z))));
            if let Some(champion) = aggro {
                if m.attack <= 0.0 {
                    champion_damage[champion] += stats.pet_damage * PET_CHAMPION_SHARE;
                    pet_strikes.push((m.id, champion));
                    m.attack = stats.interval;
                    events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                        "victim":self.players[champion].seat,"x":m.x,"z":m.z,
                        "target_x":self.players[champion].runner.x,
                        "target_z":self.players[champion].runner.z}));
                }
                continue;
            }
            m.aggro = None;
            // Single squared-distance pass for nearest non-plow in reach, nearest plow in reach, and pets_near!
            let range_sq = stats.range * stats.range;
            let sight_r = PET_SIGHT.max(stats.range);
            let sight_sq = sight_r * sight_r;
            let mut best_non_plow: Option<(usize, f32)> = None;
            let mut best_plow: Option<(usize, f32)> = None;
            let mut pets_near = false;
            for (j, &(team, lane, x, z, hp, _, kind)) in positions.iter().enumerate() {
                if j == index || team == m.team || lane != m.lane || hp <= 0.0 {
                    continue;
                }
                let dx = m.x - x;
                let dz = m.z - z;
                let d2 = dx * dx + dz * dz;
                if d2 < sight_sq {
                    pets_near = true;
                    if d2 < range_sq {
                        let slot = if kind == PetKind::Plow { &mut best_plow } else { &mut best_non_plow };
                        if slot.is_none_or(|(_, cur)| d2 < cur) {
                            *slot = Some((j, d2));
                        }
                    }
                }
            }
            let opponent = best_non_plow.or(best_plow).map(|(j, _)| j);
            // With no pet to fight, a pet turns on a champion standing close:
            // the one it already chases while inside the leash, else the nearest.
            // A pet turns on a champion its team sees. One already on a
            // champion that goes out of sight keeps it until it loses track.
            let gap_sq = |champion: usize| {
                let p = &self.players[champion];
                let dx = m.x - p.runner.x;
                let dz = m.z - p.runner.z;
                dx * dx + dz * dz
            };
            let within = |champion: usize, range: f32, tracked: bool| {
                let p = &self.players[champion];
                p.team != m.team && p.selected
                    && p.respawn <= 0.0 && !p.busy && !p.effects.untouchable()
                    && (!hidden[champion] || tracked && p.unseen < PET_LOSE_TRACK)
                    && gap_sq(champion) < range * range
                    && layout.sight_clear((m.x, m.z), (p.runner.x, p.runner.z))
            };
            let chased = if pets_near { None } else {
                m.chase.and_then(|seat| self.players.iter().position(|p| p.seat == seat))
                    .filter(|champion| within(*champion, PET_LEASH, true))
                    .or_else(|| (0..self.players.len())
                        .filter(|champion| within(*champion, PET_AGGRO, false))
                        .min_by(|a, b| gap_sq(*a).total_cmp(&gap_sq(*b))))
            };
            m.chase = chased.map(|champion| self.players[champion].seat);
            if let Some(champion) = chased {
                if m.attack <= 0.0 {
                    champion_damage[champion] += stats.pet_damage * PET_CHAMPION_SHARE;
                    pet_strikes.push((m.id, champion));
                    m.attack = stats.interval;
                    events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                        "victim":self.players[champion].seat,"x":m.x,"z":m.z,
                        "target_x":self.players[champion].runner.x,
                        "target_z":self.players[champion].runner.z}));
                }
                continue;
            }
            let push = if self.rift.surge[m.team as usize] > 0.0 { self.tuning.surge_pet }
                else { 1.0 };
            if let Some(other) = opponent {
                if m.attack < 0.0 && m.id % 2 == 1 {
                    m.attack = stats.interval * 0.5;
                } else if m.attack <= 0.0 {
                    let flight = if m.kind == PetKind::Guard { PET_MELEE_FLIGHT }
                        else { MINION_SHOT_FLIGHT };
                    self.minion_projectiles.push((positions[other].5,
                        stats.pet_damage * push, flight));
                    events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                        "target_id":positions[other].5,"x":m.x,"z":m.z,
                        "target_x":positions[other].2,"target_z":positions[other].3,
                        "flight":flight}));
                    m.attack = stats.interval;
                }
                continue;
            }
            let reach = stats.range.max(PET_STRUCTURE_REACH);
            // Pets leave their road for the base only once their own lane
            // is cleared of towers.
            let lane_cleared = !self.towers.iter().any(|t| t.team != m.team
                && t.lane == Some(m.lane) && t.hp > 0.0);
            let tower = self.towers.iter().enumerate().find(|(_, t)|
                t.team != m.team && (t.lane == Some(m.lane)
                    || (t.tier == 2 && exposed_final[t.team as usize] && lane_cleared))
                    && t.hp > 0.0
                && (m.x-t.x).hypot(m.z-t.z) < reach).map(|(i, _)| i);
            if let Some(tower) = tower {
                if m.attack <= 0.0 {
                    tower_damage[tower] += stats.structure_damage * growth * push;
                    m.attack = stats.interval;
                    let target = &self.towers[tower];
                    events.push(json!({"kind":"pet_minion_attack","id":m.id,
                        "team":m.team,"x":m.x,"z":m.z,
                        "target_x":target.x,"target_z":target.z,
                        "target_tower":tower}));
                }
                continue;
            }
            let enemy = (1-m.team) as usize;
            let crown = layout.crowns[enemy];
            if crown_open[m.team as usize] && (m.x-crown.0).hypot(m.z-crown.1) < reach {
                if m.attack <= 0.0 {
                    crown_damage[enemy] += stats.structure_damage * growth * push;
                    m.attack = stats.interval;
                    events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                        "x":m.x,"z":m.z,"target_x":crown.0,"target_z":crown.1}));
                }
                continue;
            }
            let speed = PET_SPEED;
            if m.attack <= 0.0 { m.attack = PET_RESTED; }
            if layout.kind.is_yule_valley() {
                let t = layout.lane_progress(m.lane, (m.x, m.z));
                let dir = if m.team == 0 { 1.0_f32 } else { -1.0_f32 };
                let in_enemy_base = (m.team == 0 && t > 0.87) || (m.team == 1 && t < 0.13);
                let base_target = ((exposed_final[enemy] || crown_open[m.team as usize])
                    && lane_cleared && in_enemy_base)
                    .then(|| {
                        if crown_open[m.team as usize] {
                            crown
                        } else {
                            self.towers.iter()
                                .find(|tower| tower.team as usize == enemy
                                    && tower.lane.is_none() && tower.hp > 0.0)
                                .map_or(crown, |tower| (tower.x, tower.z))
                        }
                    })
                    .filter(|&target| layout.line_clear((m.x, m.z), target));
                if let Some((tx, tz)) = base_target {
                    let (dx, dz) = (tx - m.x, tz - m.z);
                    let distance = dx.hypot(dz).max(0.01);
                    m.x += dx / distance * speed * dt;
                    m.z += dz / distance * speed * dt;
                } else {
                    let ahead = layout.lane_point(m.lane, (t + dir * 0.03).clamp(0.0, 1.0));
                    let (dx, dz) = (ahead.0 - m.x, ahead.1 - m.z);
                    let distance = dx.hypot(dz).max(0.01);
                    m.x += dx / distance * speed * dt;
                    m.z += dz / distance * speed * dt;
                    let closest = layout.lane_point(m.lane, t);
                    let (rx, rz) = (closest.0 - m.x, closest.1 - m.z);
                    let wide = rx.hypot(rz);
                    if wide > PET_ROAD_HALF_WIDTH {
                        let pull = (wide - PET_ROAD_HALF_WIDTH).min(PET_REGROUP_SPEED * dt);
                        m.x += rx / wide * pull;
                        m.z += rz / wide * pull;
                    }
                }
                if !layout.in_bounds((m.x, m.z)) {
                    m.hp = 0.0;
                }
            } else if layout.kind == MapKind::CrownTrain {
                let (s, _) = train_rail_closest((m.x, m.z));
                let dir = if m.team == 0 { 1.0_f32 } else { -1.0_f32 };
                let dz_ds = TRAIN_RAIL_AMP_Z * std::f32::consts::PI
                    * (s * std::f32::consts::PI).cos();
                let arc_per_s = TRAIN_RAIL_HALF_X.hypot(dz_ds).max(1.0);
                let next_s = (s + dir * (speed * dt + 2.5) / arc_per_s).clamp(-1.0, 1.0);
                let ahead = train_rail_point(next_s);
                let (dx, dz) = (ahead.0 - m.x, ahead.1 - m.z);
                let distance = dx.hypot(dz).max(0.01);
                m.x += dx / distance * speed * dt;
                m.z += dz / distance * speed * dt;
                let closest = train_rail_point(s);
                let (rx, rz) = (closest.0 - m.x, closest.1 - m.z);
                let wide = rx.hypot(rz);
                if wide > PET_ROAD_HALF_WIDTH {
                    let pull = (wide - PET_ROAD_HALF_WIDTH).min(PET_REGROUP_SPEED * dt);
                    m.x += rx / wide * pull;
                    m.z += rz / wide * pull;
                }
                if !layout.in_bounds((m.x, m.z)) {
                    m.hp = 0.0;
                }
            } else {
                if (exposed_final[enemy] || crown_open[m.team as usize]) && lane_cleared
                    && m.x * if m.team == 0 { 1.0 } else { -1.0 } > layout.base_turn_x {
                    let target_x = if crown_open[m.team as usize] { crown.0 }
                        else if m.team == 0 { layout.tower_x[2] } else { -layout.tower_x[2] };
                    let (dx, dz) = (target_x-m.x, -m.z);
                    let distance = dx.hypot(dz).max(0.01);
                    m.x += dx / distance * speed * dt;
                    m.z += dz / distance * speed * dt;
                } else {
                    let previous_x = m.x;
                    m.x += if m.team == 0 { speed * dt } else { -speed * dt };
                    m.z += layout.lane_z(m.lane, m.x) - layout.lane_z(m.lane, previous_x);
                    // A pet shoved wide of the road drifts back as it
                    // marches, so it cannot walk past a fight or a tower.
                    let wide = m.z - layout.lane_z(m.lane, m.x);
                    if wide.abs() > PET_ROAD_HALF_WIDTH {
                        m.z -= wide.signum()
                            * (wide.abs() - PET_ROAD_HALF_WIDTH).min(PET_REGROUP_SPEED * dt);
                    }
                }
                let max_x = if self.short { layout.crowns[1].0.abs() } else { 38.0 };
                if m.x.abs() > max_x { m.hp = 0.0; }
            }
        }
        if !self.walls.is_empty() {
            for m in &mut self.minions {
                if m.hp <= 0.0 || m.camp.is_some() || m.kind.is_courier() { continue; }
                let radius = m.kind.stats().radius;
                for w in &self.walls {
                    if w.team == m.team || w.left <= 0.0 { continue; }
                    let closest = closest_on_segment((w.x0, w.z0), (w.x1, w.z1), (m.x, m.z));
                    let (ox, oz) = (m.x - closest.0, m.z - closest.1);
                    let dist = ox.hypot(oz);
                    let min_dist = w.half_thick + radius;
                    if dist < min_dist {
                        let (nx, nz) = if dist > 1.0e-4 {
                            (ox / dist, oz / dist)
                        } else {
                            let (wx, wz) = (w.x1 - w.x0, w.z1 - w.z0);
                            let wlen = wx.hypot(wz).max(1.0e-4);
                            (-wz / wlen, wx / wlen)
                        };
                        m.x = closest.0 + nx * min_dist;
                        m.z = closest.1 + nz * min_dist;
                    }
                }
            }
        }
        for (index, amount) in tower_damage.into_iter().enumerate() {
            if amount > 0.0 {
                let attacking_team = 1 - self.towers[index].team;
                self.damage_tower(index, amount, events);
                self.on_train_gate_hit(attacking_team, None, events);
            }
        }
        for (team, amount) in crown_damage.into_iter().enumerate() {
            if amount > 0.0 {
                self.damage_crown(team, amount, None, events);
                self.on_train_gate_hit(1 - team as u8, None, events);
            }
        }
        // Every hit of the tick lands before any knock-out is scored, so a
        // level gained from one cannot save a champion from the same volley,
        // and which side is scored first alternates.
        let mut fallen = Vec::new();
        for (index, amount) in champion_damage.into_iter().enumerate() {
            if amount <= 0.0 { continue; }
            let hit = Hit::new(amount, DamageType::Physical, Origin::Pet, CAST_BASIC).deferred();
            if self.deal_damage(index, hit, events).killed { fallen.push(index); }
        }
        if self.turn.wrapping_add(self.seed) % 2 == 1 { fallen.reverse(); }
        for index in fallen {
            self.knock_out(index, None, "minion", events);
        }
        self.bramble_pets(&pet_strikes, events);
        let dead = self
            .minions
            .iter()
            .filter(|m| m.hp <= 0.0 && !m.kind.is_courier() && if layout.kind.is_yule_valley() || layout.kind == MapKind::CrownTrain {
                layout.in_bounds((m.x, m.z))
            } else if self.short {
                m.x.abs() <= layout.crowns[1].0.abs()
            } else {
                m.x.abs() <= 38.0
            })
            .map(|m| (m.team, m.x, m.z, m.kind))
            .collect::<Vec<_>>();
        for (team, x, z, kind) in dead {
            self.share_pet_xp(team, (x, z), Self::pet_pay(kind.stats().experience, self.tuning.pet_xp), events);
        }
        self.minions.retain(|m| m.hp > 0.0);
    }
    /// A champion that hits a lane pet from inside a snow pile gives itself
    /// away to that pet and to the pets of its side around it.
    pub(super) fn answer_from_pile(&mut self, minion: usize, by: usize) {
        let p = &self.players[by];
        if self.kind != 1 || self.pile_at(p.runner.x, p.runner.z).is_none() { return; }
        let struck = &self.minions[minion];
        let (seat, side, x, z) = (p.seat, struck.team, struck.x, struck.z);
        if side == p.team { return; }
        let until = self.time + REVEAL_ON_ACT;
        for m in self.minions.iter_mut().filter(|m| m.team == side && m.hp > 0.0
            && m.camp.is_none() && (m.x - x).hypot(m.z - z) < PILE_CALL_RANGE) {
            m.aggro = Some((seat, until, PILE_ANSWER_REACH));
        }
    }
    /// Plays the pets' fights forward with nobody else touching them and
    /// lists every hit that lands in the next `WAVE_FORESIGHT` seconds: the
    /// pet struck, seconds from now and the damage. Pets retarget as the
    /// ones they fight fall, which is what makes a wave's damage on one pet
    /// come in bursts.
    pub(super) fn forecast_wave(&mut self) {
        if self.wave_forecast.0 == self.turn { return; }
        struct Pet { id: u32, team: u8, lane: usize, kind: PetKind, x: f32, z: f32, left: f32,
            next: f32, push: f32 }
        let mut pets = self.minions.iter().filter(|m| m.hp > 0.0 && m.camp.is_none() && !m.kind.is_courier())
            .map(|m| Pet { id: m.id, team: m.team, lane: m.lane, kind: m.kind, x: m.x, z: m.z,
                left: m.hp,
                next: if m.chase.is_some() { f32::MAX }
                    else if m.attack < 0.0 && m.id % 2 == 1 { m.kind.stats().interval * 0.5 }
                    else { m.held + m.attack.max(0.0) },
                push: if self.rift.surge[usize::from(m.team)] > 0.0 { self.tuning.surge_pet }
                    else { 1.0 } })
            .collect::<Vec<_>>();
        let mut shots = self.minion_projectiles.clone();
        let mut hits = Vec::new();
        loop {
            let swing = pets.iter().enumerate().filter(|(_, pet)| pet.left > 0.0)
                .min_by(|(_, a), (_, b)| a.next.total_cmp(&b.next)).map(|(index, pet)| (index, pet.next));
            let landing = shots.iter().enumerate()
                .min_by(|(_, a), (_, b)| a.2.total_cmp(&b.2)).map(|(index, shot)| (index, shot.2));
            match (swing, landing) {
                (_, Some((index, at))) if swing.is_none_or(|(_, next)| at <= next) => {
                    if at > WAVE_FORESIGHT { break; }
                    let (id, damage, _) = shots.swap_remove(index);
                    if let Some(pet) = pets.iter_mut().find(|pet| pet.id == id && pet.left > 0.0) {
                        pet.left = pet.left - damage;
                        hits.push((id, at, damage));
                    }
                }
                (Some((index, at)), _) => {
                    if at > WAVE_FORESIGHT { break; }
                    let me = &pets[index];
                    let stats = me.kind.stats();
                    let range_sq = stats.range * stats.range;
                    let mut best_non: Option<(u32, f32)> = None;
                    let mut best_plow: Option<(u32, f32)> = None;
                    for other in &pets {
                        if other.team == me.team || other.lane != me.lane || other.left <= 0.0 {
                            continue;
                        }
                        let dx = me.x - other.x;
                        let dz = me.z - other.z;
                        let d2 = dx * dx + dz * dz;
                        if d2 >= range_sq {
                            continue;
                        }
                        let slot = if other.kind == PetKind::Plow { &mut best_plow } else { &mut best_non };
                        if slot.is_none_or(|(_, cur)| d2 < cur) {
                            *slot = Some((other.id, d2));
                        }
                    }
                    match best_non.or(best_plow).map(|(id, _)| id) {
                        Some(target) => {
                            let flight = if me.kind == PetKind::Guard { PET_MELEE_FLIGHT }
                                else { MINION_SHOT_FLIGHT };
                            shots.push((target, stats.pet_damage * me.push, at + flight));
                            pets[index].next = at + stats.interval;
                        }
                        // With nothing in reach it marches on or turns on a
                        // tower; either way it is out of this fight.
                        None => pets[index].next = f32::MAX,
                    }
                }
                _ => break,
            }
        }
        self.wave_forecast = (self.turn, hits);
    }
    /// Health the pets' fight takes off one of them in the next `seconds`,
    /// from the last forecast.
    pub(super) fn pet_wear(&self, id: u32, seconds: f32) -> f32 {
        self.wave_forecast.1.iter().filter(|(target, at, _)| *target == id && *at <= seconds)
            .map(|(_, _, damage)| damage).sum()
    }
    /// Control on a pet: a Stun, Knock or Root holds it for the full
    /// length. Pets are not slowed or silenced.
    pub(super) fn control_pet(&mut self, minion: usize, control: Option<Control>) {
        if let Some(control) = control.filter(|control| matches!(control.kind,
            EffectKind::Stun | EffectKind::Knock | EffectKind::Root)) {
            let m = &mut self.minions[minion];
            m.held = m.held.max(control.seconds);
        }
    }
    /// Enemy pets in a cone in front of a champion take `damage` from it
    /// and the control that comes with it. Returns the pets it struck that
    /// still stand.
    pub(super) fn damage_minions(
        &mut self,
        index: usize,
        damage: f32,
        control: Option<Control>,
        range: f32,
        yaw: f32,
        cone: f32,
        events: &mut Vec<Value>,
    ) -> Vec<usize> {
        let mut standing = Vec::new();
        let p = &self.players[index];
        let (dx, dz) = direction(yaw);
        let (x, z, team) = (p.runner.x, p.runner.z, p.team);
        for minion in 0..self.minions.len() {
            let m = &self.minions[minion];
            if m.team == team || m.hp <= 0.0 {
                continue;
            }
            let (mx, mz) = (m.x - x, m.z - z);
            let distance = mx.hypot(mz);
            if distance > range || (mx * dx + mz * dz) / distance.max(0.01) < cone
                || self.kind == 1 && self.time >= DRAFT
                    && !self.layout().line_clear((x, z), (m.x, m.z)) {
                continue;
            }
            if !self.damage_pet(minion, damage, Some(index), events) {
                self.control_pet(minion, control);
                standing.push(minion);
            }
        }
        self.cone_summons(index, damage, control, range, yaw, cone, events);
        standing
    }
}
