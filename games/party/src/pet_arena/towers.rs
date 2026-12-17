//! Towers: protection order, targeting, the warning and the shots.
use super::*;

/// A structure with no enemy pet this near takes `BACKDOOR_SHARE` of a hit.
pub const BACKDOOR_RANGE: f32 = 8.0;
pub const BACKDOOR_SHARE: f32 = 0.2;
const TOWER_SHOT_SPEED: f32 = 27.0;

impl PetArena {
    pub(super) fn tower_open(&self, index: usize) -> bool {
        let tower = &self.towers[index];
        if let Some(lane) = tower.lane {
            if tower.tier == 0 {
                return true;
            }
            // A lane tower opens once every standing tower in the same lane that sits
            // further forward (lower tier, or same tier & closer to the enemy) has fallen.
            let layout = self.layout();
            let my_prog = {
                let p = layout.lane_progress(lane, (tower.x, tower.z));
                if tower.team == 0 { p } else { 1.0 - p }
            };
            !self.towers.iter().enumerate().any(|(oi, other)| {
                oi != index
                    && other.team == tower.team
                    && other.lane == Some(lane)
                    && other.hp > 0.0
                    && (other.tier < tower.tier
                        || (other.tier == tower.tier && {
                            let op = layout.lane_progress(lane, (other.x, other.z));
                            let op = if other.team == 0 { op } else { 1.0 - op };
                            op > my_prog + 0.01
                        }))
            })
        } else {
            // One fully pushed lane opens the base: the last tower can be attacked
            // as soon as any lane has all of its lane towers down.
            let mut present = 0u32;
            let mut alive = 0u32;
            for other in &self.towers {
                if other.team == tower.team {
                    if let Some(lane) = other.lane {
                        if lane < 32 {
                            let bit = 1u32 << lane;
                            present |= bit;
                            if other.hp > 0.0 {
                                alive |= bit;
                            }
                        }
                    }
                }
            }
            (present & !alive) != 0
        }
    }
    pub(super) fn tower_backdoor(&self, index: usize) -> bool {
        let tower = &self.towers[index];
        !self.minions.iter().any(|m| m.team == 1 - tower.team && m.hp > 0.0
            && (m.x - tower.x).hypot(m.z - tower.z) < BACKDOOR_RANGE)
    }
    /// Whether a hit on this tower lands in full now.
    pub(super) fn tower_takes_hits_in_full(&self, index: usize) -> bool {
        if self.is_crown_train() {
            return self.train_sieging_tower(index);
        }
        !self.tower_backdoor(index) || self.short && self.tuning.short_backdoor >= 1.0
    }
    pub(super) fn tower_fell(&mut self, index: usize) {
        let tower = &self.towers[index];
        self.tower_kills.push(TowerKill { at: self.time - DRAFT, team: tower.team,
            tier: tower.tier, lane: tower.lane });
    }
    /// A tower shoots what its team sees with nothing between the two. A
    /// champion it is already on that hides in a snow pile is kept until
    /// the tower loses track, as a pet's is.
    fn tower_can_shoot(&self, index: usize, target: TowerTarget) -> bool {
        let tower = &self.towers[index];
        let from = (tower.x, tower.z);
        let range_sq = TOWER_RANGE * TOWER_RANGE;
        let layout = self.layout();
        match target {
            TowerTarget::Champion(seat) => self.players.iter().enumerate().any(|(champion, p)| {
                if p.seat != seat || p.team == tower.team || !p.selected || p.respawn > 0.0
                    || p.busy || p.effects.untouchable()
                {
                    return false;
                }
                let dx = p.runner.x - tower.x;
                let dz = p.runner.z - tower.z;
                dx * dx + dz * dz < range_sq
                    && layout.sight_clear(from, (p.runner.x, p.runner.z))
                    && (!self.hidden_from_team(tower.team, champion)
                        || tower.target == Some(target) && p.unseen < PET_LOSE_TRACK)
            }),
            TowerTarget::Minion(id) => self.minions.iter().any(|m| {
                if m.id != id || m.team == tower.team || m.hp <= 0.0 {
                    return false;
                }
                let dx = m.x - tower.x;
                let dz = m.z - tower.z;
                dx * dx + dz * dz < range_sq && layout.sight_clear(from, (m.x, m.z))
            }),
        }
    }
    /// What a tower with no target takes: the nearest plow, then the nearest
    /// guard, then the nearest lantern, and only then the nearest champion.
    pub(super) fn tower_pick(&self, index: usize) -> Option<TowerTarget> {
        let tower = &self.towers[index];
        let from = (tower.x, tower.z);
        let range_sq = TOWER_RANGE * TOWER_RANGE;
        let layout = self.layout();
        // Single O(N) pass across minions tracking the nearest in-range target for each priority tier!
        let mut best_minion: [Option<(u32, f32)>; 3] = [None; 3];
        for m in &self.minions {
            if m.team == tower.team || m.hp <= 0.0 {
                continue;
            }
            let tier = match m.kind {
                PetKind::Plow => 0,
                PetKind::Guard => 1,
                PetKind::Lantern => 2,
                _ => continue,
            };
            let dx = m.x - tower.x;
            let dz = m.z - tower.z;
            let d2 = dx * dx + dz * dz;
            if d2 >= range_sq {
                continue;
            }
            if best_minion[tier].is_some_and(|(_, cur)| d2 >= cur) {
                continue;
            }
            if layout.sight_clear(from, (m.x, m.z)) {
                best_minion[tier] = Some((m.id, d2));
            }
        }
        for slot in best_minion {
            if let Some((id, _)) = slot {
                return Some(TowerTarget::Minion(id));
            }
        }
        let mut best_champ: Option<(u8, f32)> = None;
        for (champion, p) in self.players.iter().enumerate() {
            if p.team == tower.team || !p.selected || p.respawn > 0.0 || p.busy || p.effects.untouchable() {
                continue;
            }
            let dx = p.runner.x - tower.x;
            let dz = p.runner.z - tower.z;
            let d2 = dx * dx + dz * dz;
            if d2 >= range_sq || best_champ.is_some_and(|(_, cur)| d2 >= cur) {
                continue;
            }
            if layout.sight_clear(from, (p.runner.x, p.runner.z))
                && (!self.hidden_from_team(tower.team, champion)
                    || tower.target == Some(TowerTarget::Champion(p.seat)) && p.unseen < PET_LOSE_TRACK)
            {
                best_champ = Some((p.seat, d2));
            }
        }
        best_champ.map(|(seat, _)| TowerTarget::Champion(seat))
    }
    /// The damage of the tower's next shot at the champion it is on, before
    /// Armor.
    pub(super) fn tower_next_shot(&self, index: usize) -> f32 {
        let tower = &self.towers[index];
        let shots = if self.time - tower.last_champion_shot > TOWER_RAMP_RESET { 0 }
            else { tower.champion_shots };
        tower_shot_damage((self.time - DRAFT) / 60.0, shots)
    }
    pub(super) fn step_tower_projectiles(&mut self, dt: f32, events: &mut Vec<Value>) {
        let mut active = Vec::new();
        for mut shot in std::mem::take(&mut self.tower_projectiles) {
            let target = match shot.target {
                TowerTarget::Champion(seat) => self.players.iter()
                    .find(|p| p.seat == seat && p.respawn <= 0.0 && p.selected && !p.busy)
                    .map(|p| (p.runner.x, 1.0, p.runner.z)),
                TowerTarget::Minion(id) => self.minions.iter()
                    .find(|m| m.id == id && m.hp > 0.0)
                    .map(|m| (m.x, 0.8, m.z)),
            };
            let Some((tx, ty, tz)) = target else { continue };
            let (dx, dy, dz) = (tx-shot.x, ty-shot.y, tz-shot.z);
            let distance = (dx*dx + dy*dy + dz*dz).sqrt();
            let travel = TOWER_SHOT_SPEED * dt;
            if distance > travel + 0.15 {
                let fraction = travel / distance;
                shot.x += dx * fraction;
                shot.y += dy * fraction;
                shot.z += dz * fraction;
                active.push(shot);
                continue;
            }
            let team = self.towers[shot.tower].team;
            match shot.target {
                TowerTarget::Minion(id) => {
                    if let Some(minion) = self.minions.iter_mut().find(|m| m.id == id && m.hp > 0.0) {
                        let damage = Self::wear_pet(minion, shot.damage);
                        events.push(json!({"kind":"pet_minion_hit","x":minion.x,
                            "z":minion.z,"damage":damage,"tower":true}));
                        events.push(json!({"kind":"crownfall_tower_impact","x":minion.x,
                            "z":minion.z,"team":team,"damage":damage,"minion":true}));
                    }
                }
                TowerTarget::Champion(seat) => {
                    if let Some(index) = self.players.iter().position(|p| p.seat == seat
                        && p.respawn <= 0.0 && p.selected && !p.busy) {
                        let (x, z) = (self.players[index].runner.x, self.players[index].runner.z);
                        let landed = self.deal_damage(index, Hit::new(shot.damage,
                            DamageType::Physical, Origin::Tower(shot.tower), CAST_BASIC), events);
                        events.push(json!({"kind":"crownfall_tower_impact","x":x,"z":z,
                            "team":team,"target_seat":seat,"blocked":landed.blocked,
                            "health_damage":landed.health,"shield_damage":landed.shield}));
                    }
                }
            }
        }
        self.tower_projectiles = active;
    }
    pub(super) fn step_towers(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 || self.time < DRAFT { return; }
        self.step_tower_projectiles(dt, events);
        for index in 0..self.towers.len() {
            if self.towers[index].hp <= 0.0 { continue; }
            let (team, x, z, tier) = { let t=&self.towers[index]; (t.team,t.x,t.z,t.tier) };
            self.towers[index].shot = (self.towers[index].shot - dt).max(0.0);
            self.towers[index].warning = (self.towers[index].warning - dt).max(0.0);
            // An enemy champion who hurt a defender inside the tower's range
            // is shot before anything else, and the tower turns at once.
            let called = self.towers[index].called
                .filter(|(_, until)| *until > self.time)
                .map(|(seat, _)| TowerTarget::Champion(seat))
                .filter(|target| self.tower_can_shoot(index, *target));
            if self.towers[index].called.is_some_and(|(_, until)| until <= self.time) {
                self.towers[index].called = None;
            }
            let before = self.towers[index].target;
            let current = before.filter(|target| self.tower_can_shoot(index, *target));
            let ready = self.towers[index].shot <= 0.0;
            let on_champion = current.filter(|target| matches!(target, TowerTarget::Champion(_)));
            let next = on_champion.or(called).or(current)
                .or_else(|| if ready { self.tower_pick(index) } else { None });
            if next != before {
                let tower = &mut self.towers[index];
                tower.target = next;
                tower.champion_shots = 0;
                if let Some(TowerTarget::Champion(seat)) = next {
                    tower.warning = TOWER_WARNING;
                    let p = self.players.iter().find(|p| p.seat == seat).unwrap();
                    events.push(json!({"kind":"crownfall_tower_lock","x":x,"z":z,"team":team,
                        "tier":tier,"target_seat":seat,"seconds":TOWER_WARNING,
                        "target_x":p.runner.x,"target_z":p.runner.z}));
                }
            }
            if !ready { continue; }
            let height = if tier == 2 { 6.4 } else { 5.3 };
            match next {
                Some(TowerTarget::Minion(id)) => {
                    let minion = self.minions.iter().find(|m| m.id == id).unwrap();
                    let damage = minion.max_hp * minion.kind.stats().tower_shot;
                    let (target_x, target_z) = (minion.x, minion.z);
                    self.tower_projectiles.push(TowerProjectile {
                        tower:index, target:TowerTarget::Minion(id), damage, x, y:height, z });
                    self.towers[index].shot = tower_reload(tier);
                    events.push(json!({"kind":"crownfall_tower_shot","x":x,"z":z,
                        "target_x":target_x,"target_z":target_z,
                        "team":team,"tier":tier,"target_minion":id}));
                }
                Some(TowerTarget::Champion(seat)) => {
                    if self.towers[index].warning > 0.0 { continue; }
                    let champ = self.players.iter().find(|p| p.seat == seat).unwrap();
                    let (target_x, target_z) = (champ.runner.x, champ.runner.z);
                    let damage = self.tower_next_shot(index);
                    let tower = &mut self.towers[index];
                    if self.time - tower.last_champion_shot > TOWER_RAMP_RESET {
                        tower.champion_shots = 0;
                    }
                    tower.champion_shots = tower.champion_shots.saturating_add(1)
                        .min(TOWER_RAMP_SHOTS);
                    tower.last_champion_shot = self.time;
                    tower.shot = tower_reload(tier);
                    self.tower_projectiles.push(TowerProjectile {
                        tower:index, target:TowerTarget::Champion(seat), damage, x, y:height, z });
                    events.push(json!({"kind":"crownfall_tower_shot","x":x,"z":z,
                        "target_x":target_x,"target_z":target_z,
                        "target_seat":seat,"team":team,"tier":tier}));
                }
                None => {}
            }
        }
    }
}
