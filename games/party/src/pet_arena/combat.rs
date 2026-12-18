//! Basic attacks: target choice, wind-up and release.
use super::*;
use crate::bout::ArenaOrder;

impl PetArena {
    pub(super) fn auto_target(&self, index: usize) -> Option<AutoTarget> {
        let p = &self.players[index];
        // A champion being previewed swings at the sparring bot only when
        // ordered to; a confirmed one attacks it on coming into range.
        let previewing = !p.selected && self.time < DRAFT
            && p.arena_target == Some(ArenaTarget::Spar);
        if self.kind != 1 || !p.selected && !previewing || p.respawn > 0.0 || p.busy
            || matches!(p.orders.current, Some(ArenaOrder::Stop)) {
            return None;
        }
        let (x, z, team) = (p.runner.x, p.runner.z, p.team);
        let range = self.attack_range(index);
        let layout = self.layout();
        if self.time < DRAFT {
            if p.is_bot { return None; }
            let spar = &self.spar[team as usize];
            return ((spar.x-x).hypot(spar.z-z) < range).then_some(AutoTarget::Spar(team as usize));
        }
        if let Some(ArenaTarget::Champion { seat }) = p.arena_target {
            return self.players.iter().enumerate().find(|(i, other)| {
                *i != index && other.seat == seat && other.team != team && other.selected
                    && other.respawn <= 0.0 && !other.busy && !other.effects.untouchable()
                    && self.same_duel_realm(*i, Some(index))
                    && !self.hidden_from(index,*i)
                    && (other.runner.x-x).hypot(other.runner.z-z) < range
                    && layout.sight_clear((x, z), (other.runner.x, other.runner.z))
            }).map(|(i,_)| AutoTarget::Champion(i));
        } else if let Some(ArenaTarget::Minion { id }) = p.arena_target {
            return self.minions.iter().enumerate().find(|(_,m)|
                m.id == id && m.team != team && m.hp > 0.0
                    && (m.x-x).hypot(m.z-z) < range
                    && layout.sight_clear((x, z), (m.x, m.z))
            ).map(|(i,_)| AutoTarget::Minion(i));
        } else if let Some(ArenaTarget::Tower { index }) = p.arena_target {
            return self.towers.get(index as usize)
                .filter(|tower| tower.team != team && tower.hp > 0.0
                    && self.tower_open(index as usize)
                    && (tower.x-x).hypot(tower.z-z) < range
                    && layout.sight_clear((x, z), (tower.x, tower.z)))
                .map(|_| AutoTarget::Tower(index as usize));
        } else if p.arena_target == Some(ArenaTarget::Crown) {
            let crown = layout.crowns[1-team as usize];
            return (self.crown_open(team as usize)
                && (crown.0-x).hypot(crown.1-z) < range
                && layout.sight_clear((x, z), crown)).then_some(AutoTarget::Crown);
        } else if let Some(ArenaTarget::Beacon { id }) = p.arena_target {
            return self.beacons.iter().find(|b| b.id == id && b.team != team
                && (b.x-x).hypot(b.z-z) < range && layout.sight_clear((x, z), (b.x, b.z))
                && self.point_visible_to_team(team, b.x, b.z))
                .map(|b| AutoTarget::Beacon(b.id));
        } else if let Some(ArenaTarget::Turret { id }) = p.arena_target {
            return self.zones.iter().find(|zone| zone.id == id && zone.is_targetable_zone()
                && self.players[zone.owner].team != team
                && (zone.x-x).hypot(zone.z-z) < range && layout.sight_clear((x, z), (zone.x, zone.z))
                && self.point_visible_to_team(team, zone.x, zone.z))
                .map(|zone| AutoTarget::Turret(zone.id));
        }
        // In Champion Spotlight Theater, actors only perform basic attacks when
        // explicitly choreographed (`stage.attack(...)` sets `arena_target`).
        // Idle enemies and allies should never passively auto-attack during demos.
        if self.spotlight_mode {
            return None;
        }
        let minion = self
            .minions
            .iter()
            .enumerate()
            .filter(|(_, m)| m.team != team && m.hp > 0.0
                // A camp is left alone until it is attacked on purpose.
                && m.camp.is_none_or(|(camp, _)|
                    self.camps[usize::from(camp)].target == Some(p.seat))
                && (m.x - x).hypot(m.z - z) < range
                && layout.sight_clear((x, z), (m.x, m.z)))
            .min_by(|(_, a), (_, b)| {
                (a.x - x)
                    .hypot(a.z - z)
                    .total_cmp(&(b.x - x).hypot(b.z - z))
            })
            .map(|(i, _)| i);
        if let Some(target) = minion {
            return Some(AutoTarget::Minion(target));
        }
        self.players
            .iter()
            .enumerate()
            .filter(|(i, other)| {
                *i != index
                    && other.team != team
                    && other.selected
                    && other.respawn <= 0.0
                    && !other.busy
                    && !other.effects.untouchable()
                    && self.same_duel_realm(*i, Some(index))
                    && !self.hidden_from(index, *i)
                    && (other.runner.x - x).hypot(other.runner.z - z) < range
                    && layout.sight_clear((x, z), (other.runner.x, other.runner.z))
            })
            .min_by(|(_, a), (_, b)| distance(p, a).total_cmp(&distance(p, b)))
            .map(|(i, _)| AutoTarget::Champion(i))
            .or_else(|| self.zones.iter().filter(|zone|
                zone.is_targetable_zone() && self.players[zone.owner].team != team
                && (zone.x - x).hypot(zone.z - z) < range
                && layout.sight_clear((x, z), (zone.x, zone.z))
                && self.point_visible_to_team(team, zone.x, zone.z))
                .min_by(|a, b| (a.x - x).hypot(a.z - z).total_cmp(&(b.x - x).hypot(b.z - z)))
                .map(|zone| AutoTarget::Turret(zone.id)))
            .or_else(|| self.towers.iter().enumerate().find(|(i, tower)|
                tower.team != team && tower.hp > 0.0 && self.tower_open(*i)
                && (tower.x-x).hypot(tower.z-z) < range
                && layout.sight_clear((x,z), (tower.x,tower.z)))
                .map(|(i, _)| AutoTarget::Tower(i)))
            .or_else(|| {
                let crown = layout.crowns[1-team as usize];
                (self.crown_open(team as usize)
                    && (crown.0-x).hypot(crown.1-z) < range
                    && layout.sight_clear((x,z), crown))
                    .then_some(AutoTarget::Crown)
            })
    }
    /// Basic attack reach, with what a readied Sun Bite or Blink adds.
    pub(super) fn attack_range(&self, index: usize) -> f32 {
        let p = &self.players[index];
        p.stats().range + if p.kit.empower <= 0.0 { 0.0 } else {
            match p.champ { 7 => SUN_BITE_REACH, 1 => BLINK_REACH, _ => 0.0 }
        }
    }
    pub(super) fn face_action(&mut self, index: usize, yaw: f32) {
        if yaw.is_finite() {
            self.players[index].action_yaw = yaw;
            self.players[index].action_facing_until = self.time + 0.55;
            self.players[index].facing = yaw;
        }
    }
    pub(super) fn face_target(&mut self, index: usize, x: f32, z: f32) {
        let p = &self.players[index];
        self.face_action(index, (x-p.runner.x).atan2(z-p.runner.z));
    }
    /// Turns a champion toward `yaw` at its turn rate; true once it faces it.
    pub(super) fn turn_toward(p: &mut Fighter, yaw: f32, dt: f32) -> bool {
        use std::f32::consts::{PI, TAU};
        if !yaw.is_finite() { return true; }
        let wrap = |angle: f32| {
            let mut a = angle % TAU;
            if a > PI { a -= TAU; }
            if a < -PI { a += TAU; }
            a
        };
        let delta = wrap(yaw - p.facing);
        let step = CHAMPION_STATS[p.champ].turn_rate * dt;
        if delta.abs() <= step {
            p.facing = yaw;
            true
        } else {
            p.facing = wrap(p.facing + step * delta.signum());
            false
        }
    }
    fn auto_target_point(&self, index: usize, target: AutoTarget) -> (f32, f32) {
        match target {
            AutoTarget::Spar(team) => (self.spar[team].x, self.spar[team].z),
            AutoTarget::Minion(i) => (self.minions[i].x, self.minions[i].z),
            AutoTarget::Champion(i) => (self.players[i].runner.x, self.players[i].runner.z),
            AutoTarget::Tower(i) => (self.towers[i].x, self.towers[i].z),
            AutoTarget::Crown => self.layout().crowns[1-self.players[index].team as usize],
            AutoTarget::Beacon(id) => self.beacons.iter().find(|b| b.id == id)
                .map_or((0.0, 0.0), |b| (b.x, b.z)),
            AutoTarget::Turret(id) => self.zones.iter()
                .find(|z| z.id == id && matches!(z.kind, ZoneKind::ClockTurret | ZoneKind::HiveTitan))
                .map_or((0.0, 0.0), |z| (z.x, z.z)),
        }
    }
    /// Ends a basic attack that has not released: nothing lands and the
    /// interval is not spent. A swing already released keeps its hit and
    /// only stops finishing.
    pub(super) fn cancel_attack(&mut self, index: usize) {
        let p = &mut self.players[index];
        if p.auto_windup > 0.0 || p.auto_windup_target.is_some() {
            p.auto_windup = 0.0;
            p.auto_windup_target = None;
            p.auto_cd = 0.0;
        }
        p.auto_backswing = 0.0;
    }
    /// An attack reset: the attack timer clears and a swing not yet released
    /// is dropped, so the next attack can start on the next tick.
    pub(super) fn reset_attack(&mut self, index: usize) {
        self.cancel_attack(index);
        let p = &mut self.players[index];
        p.auto_cd = 0.0;
        p.auto_carry = 0.0;
    }
    /// Whether a new order leaves the swing in progress alone: an attack on
    /// the target already being swung at, an attack move, or a hold.
    pub(super) fn order_keeps_swing(&self, index: usize, order: Option<ArenaOrder>) -> bool {
        match order {
            Some(ArenaOrder::Attack { target }) => {
                let lock = match target {
                    ArenaTarget::Champion { seat } => ShotLock::Champion(seat),
                    ArenaTarget::Minion { id } => ShotLock::Minion(id),
                    ArenaTarget::Tower { index } => ShotLock::Tower(usize::from(index)),
                    ArenaTarget::Crown => ShotLock::Crown,
                    ArenaTarget::Beacon { id } => ShotLock::Beacon(id),
                    ArenaTarget::Turret { id } => ShotLock::Turret(id),
                    ArenaTarget::Spar => ShotLock::Spar(usize::from(self.players[index].team)),
                };
                self.players[index].auto_windup_target == Some(lock)
            }
            Some(ArenaOrder::AttackMove { .. } | ArenaOrder::Hold) => true,
            _ => false,
        }
    }
    pub(super) fn auto_lock(&self, target: AutoTarget) -> ShotLock {
        match target {
            AutoTarget::Minion(index) => ShotLock::Minion(self.minions[index].id),
            AutoTarget::Champion(index) => ShotLock::Champion(self.players[index].seat),
            AutoTarget::Spar(team) => ShotLock::Spar(team),
            AutoTarget::Tower(index) => ShotLock::Tower(index),
            AutoTarget::Crown => ShotLock::Crown,
            AutoTarget::Beacon(id) => ShotLock::Beacon(id),
            AutoTarget::Turret(id) => ShotLock::Turret(id),
        }
    }
    pub(super) fn locked_auto_target(&self, index: usize, lock: ShotLock) -> Option<AutoTarget> {
        let p = &self.players[index];
        if !p.selected && !(self.time < DRAFT && matches!(lock, ShotLock::Spar(_)))
            || p.respawn > 0.0 || p.busy { return None; }
        let range = self.attack_range(index);
        let (x, z) = (p.runner.x, p.runner.z);
        let (target, tx, tz) = match lock {
            ShotLock::Minion(id) => {
                let (target, minion) = self.minions.iter().enumerate().find(|(_, m)|
                    m.id == id && m.team != p.team && m.hp > 0.0)?;
                (AutoTarget::Minion(target), minion.x, minion.z)
            }
            ShotLock::Champion(seat) => {
                let (target, other) = self.players.iter().enumerate().find(|(other_index, other)|
                    *other_index != index && other.seat == seat && other.team != p.team
                    && other.selected && other.respawn <= 0.0 && !other.busy
                    && !other.effects.untouchable()
                    && self.same_duel_realm(*other_index, Some(index))
                    && !self.hidden_from(index, *other_index))?;
                (AutoTarget::Champion(target), other.runner.x, other.runner.z)
            }
            ShotLock::Spar(team) if self.time < DRAFT && team == p.team as usize => {
                (AutoTarget::Spar(team), self.spar[team].x, self.spar[team].z)
            }
            ShotLock::Tower(target) => {
                let tower = self.towers.get(target).filter(|tower|
                    tower.team != p.team && tower.hp > 0.0 && self.tower_open(target))?;
                (AutoTarget::Tower(target), tower.x, tower.z)
            }
            ShotLock::Crown if self.crown_open(p.team as usize) => {
                let (tx, tz) = self.layout().crowns[1-p.team as usize];
                (AutoTarget::Crown, tx, tz)
            }
            ShotLock::Beacon(id) => {
                let beacon = self.beacons.iter().find(|b| b.id == id && b.team != p.team)?;
                (AutoTarget::Beacon(id), beacon.x, beacon.z)
            }
            ShotLock::Turret(id) => {
                let zone = self.zones.iter().find(|z| z.id == id
                    && z.is_targetable_zone()
                    && self.players[z.owner].team != p.team)?;
                (AutoTarget::Turret(id), zone.x, zone.z)
            }
            _ => return None,
        };
        ((tx-x).hypot(tz-z) < range + AUTO_RELEASE_LEASH
            && self.layout().sight_clear((x,z),(tx,tz)))
            .then_some(target)
    }
    pub(super) fn step_auto(&mut self, index: usize, moving: bool, dt: f32, events: &mut Vec<Value>) {
        let p = &mut self.players[index];
        p.auto_backswing = (p.auto_backswing - dt).max(0.0);
        if moving || matches!(p.orders.current, Some(ArenaOrder::Stop))
            || p.effects.cannot_attack() || p.kit.veiled > 0.0
            || p.kit.travel.is_some() || p.kit.spin_left > 0.0 {
            self.cancel_attack(index);
            return;
        }
        if p.auto_windup > 0.0 {
            p.auto_windup -= dt;
            let locked = p.auto_windup_target
                .and_then(|lock| self.locked_auto_target(index, lock));
            let Some(target) = locked else {
                let p = &mut self.players[index];
                p.auto_windup = 0.0;
                p.auto_windup_target = None;
                p.auto_cd = 0.0;
                return;
            };
            let (x, z) = self.auto_target_point(index, target);
            let p = &mut self.players[index];
            let yaw = (x - p.runner.x).atan2(z - p.runner.z);
            Self::turn_toward(p, yaw, dt);
            if p.auto_windup > 0.0 { return; }
            p.auto_windup = 0.0;
            p.auto_windup_target = None;
            self.release_attack(index, target, events);
            return;
        }
        if p.auto_cd > 0.0 || p.kit.casting.is_some() { return; }
        let Some(target) = self.auto_target(index) else { return; };
        let (x, z) = self.auto_target_point(index, target);
        let lock = self.auto_lock(target);
        let time = self.time;
        let p = &mut self.players[index];
        p.runner.vx = 0.0;
        p.runner.vz = 0.0;
        if !Self::turn_toward(p, (x - p.runner.x).atan2(z - p.runner.z), dt) { return; }
        let interval = p.stats().attack_interval();
        p.action_yaw = p.facing;
        p.action_facing_until = time + 0.55;
        // Sun Bite and Roll: the next attack is made at once.
        let quick = p.kit.quick > 0.0;
        p.kit.quick = 0.0;
        p.auto_windup = if quick { MIN_WIND_UP } else { attack_wind_up(p.champ, interval) };
        p.auto_windup_total = p.auto_windup;
        p.auto_windup_target = Some(lock);
        p.auto_cd = interval + p.auto_carry;
        p.auto_carry = 0.0;
        p.cast = 6;
        p.action_n = p.action_n.wrapping_add(1);
        events.push(json!({"kind":"pet_arena_auto_windup","seat":p.seat,"champ":p.champ,
            "x":p.runner.x,"z":p.runner.z,"target_x":x,"target_z":z,
            "seconds":p.auto_windup}));
    }
    /// Test shorthand: a whole attack in one call, with no turn and no
    /// wind-up.
    #[cfg(test)]
    pub(super) fn auto_attack(&mut self, index: usize, moving: bool, events: &mut Vec<Value>) {
        if self.players[index].auto_cd > 0.0 || self.players[index].effects.cannot_attack()
            || moving {
            return;
        }
        let Some(target) = self.auto_target(index) else { return; };
        self.players[index].auto_cd = self.players[index].stats().attack_interval();
        self.release_attack(index, target, events);
    }
    /// A champion's basic attack on the enemy Crown.
    pub(super) fn attack_crown(&mut self, index: usize, events: &mut Vec<Value>) {
        let target = 1 - self.players[index].team as usize;
        let amount = self.structure_hit(index, self.crown_max_hp());
        self.damage_crown(target, amount, Some(index), events);
    }
    /// The release point of a basic attack: a melee swing lands, a ranged
    /// one leaves as a shot that follows its target.
    pub(super) fn release_attack(&mut self, index: usize, target: AutoTarget, events: &mut Vec<Value>) {
        let seat = self.players[index].seat;
        let champ = self.players[index].champ;
        let stats = self.players[index].stats();
        let (target_x, target_z) = self.auto_target_point(index, target);
        self.players[index].runner.vx = 0.0;
        self.players[index].runner.vz = 0.0;
        self.face_target(index, target_x, target_z);
        self.reveal_actor(index);
        self.players[index].auto_backswing = attack_backswing(champ, stats.attack_interval());
        self.players[index].cast = 4;
        self.players[index].action_n = self.players[index].action_n.wrapping_add(1);
        let proj_speed = if champ == VESPERWING && self.players[index].kit.feral {
            None
        } else {
            CHAMPION_STATS[champ].projectile_speed
        };
        if let Some(speed) = proj_speed {
            let lock = self.auto_lock(target);
            let (from_x, from_z) = (self.players[index].runner.x, self.players[index].runner.z);
            let yaw = (target_x-from_x).atan2(target_z-from_z);
            self.launch_skillshot(index, 4, yaw, 0.0, stats.attack, None);
            let mut id = 0;
            if let Some(shot) = self.skillshots.last_mut() {
                let (dx, dz) = direction(yaw);
                shot.vx = dx * speed;
                shot.vz = dz * speed;
                shot.lock = Some(lock);
                shot.seen = (target_x, target_z);
                // Only a lost target ends a locked shot; this bounds a shot
                // that can never arrive.
                shot.remaining = 120.0;
                id = shot.id;
            }
            events.push(json!({"kind":"pet_arena_auto_launch","seat":seat,
                "champ":champ,"x":from_x,"z":from_z,"id":id}));
            return;
        }
        let marked_strike = champ == NIGHTLYNX && match target {
            AutoTarget::Champion(v) => self.players[v]
                .effects
                .find(EffectKind::Mark, Some(seat), TAG_VEIL)
                .is_some_and(|m| m.strength > 0.0),
            AutoTarget::Spar(_) => self.players[index].kit.veil_spar > 0.0
                && self.players[index].kit.veil_spar_proc,
            _ => false,
        };
        let label = match target {
          AutoTarget::Spar(team) => {
            let (bonus, _empowered) = self.basic_empower(index);
            let raven_magic = if champ == VESPERWING && self.players[index].kit.feral {
                raven_onhit_magic(self.players[index].level, &stats)
            } else {
                0.0
            };
            self.damage_spar_bot(team, stats.attack + bonus + raven_magic);
            if champ == NIGHTLYNX
                && self.players[index].kit.veil_spar > 0.0
                && self.players[index].kit.veil_spar_proc
            {
                self.players[index].kit.veil_spar_proc = false;
                let veil_dmg = veil_bonus(self.players[index].level, &stats);
                self.damage_spar_bot(team, veil_dmg);
                let (sx, sz) = (self.spar[team].x, self.spar[team].z);
                let caster = &mut self.players[index];
                caster.mana = (caster.mana + VEIL_BASIC_MANA).min(stats.mana);
                if caster.cooldown[2] > 0.0 && caster.kit.veil_reset_cd <= 0.0 {
                    caster.cooldown[2] = 0.0;
                    caster.kit.veil_reset_cd = VEIL_RESET_COOLDOWN;
                }
                caster.effects.apply(Effect::new(
                    EffectKind::Haste,
                    Some(seat),
                    CAST_BASIC,
                    VEIL_BASIC_HASTE_SECONDS,
                    VEIL_BASIC_HASTE,
                ));
                events.push(json!({"kind":"crownfall_passive","passive":"veil_resonance",
                    "seat":seat,"x":sx,"z":sz,"bonus":veil_dmg}));
            }
            if champ == IRONPAW && self.players[index].kit.anvil_pos.is_none() {
                let bonus = hammer_anvil_bonus(self.players[index].level, &stats);
                self.damage_spar_bot(team, bonus);
                self.players[index].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                    TAG_PASSIVE, HAMMER_ANVIL_FORTIFY_SECONDS, HAMMER_ANVIL_FORTIFY));
            }
            if champ == SOOTBARREL && self.players[index].kit.gordie_onetimer > 0 {
                self.players[index].kit.gordie_onetimer -= 1;
                let overtime = self.players[index].kit.gordie_powerplay > 0.0;
                self.damage_spar_bot(team, stats.attack * 0.80);
                if overtime {
                    self.stun_spar(index, 1.0, events);
                } else {
                    self.slow_spar(index, 1.5);
                }
                let (sx, sz) = (self.spar[team].x, self.spar[team].z);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                    "slot":0,"zone": if overtime { "overtime_onetimer" } else { "one_timer" },
                    "x":sx,"z":sz,"radius": if overtime { 3.4 } else { 2.8 }}));
            }
            "spar"
          }
          AutoTarget::Minion(target) => {
            self.basic_hit_pet(index, target, events);
            "minion"
          }
          AutoTarget::Champion(target) => {
            self.basic_on_champion(index, target, events);
            "champion"
          }
          AutoTarget::Tower(tower) => {
            self.attack_tower(tower, index, events);
            "tower"
          }
          AutoTarget::Crown => {
            self.attack_crown(index, events);
            "crown"
          }
          AutoTarget::Beacon(id) => {
            self.hit_beacon(id, index, events);
            "beacon"
          }
          AutoTarget::Turret(id) => {
            self.hit_turret_or_summon(id, index, events);
            "turret"
          }
        };
        events.push(json!({"kind":"pet_arena_auto","seat":seat,
            "x":target_x,"z":target_z,"target":label,"marked":marked_strike}));
        // Shadepaw Living Shadow ranged basic-attack echo: whenever Shadepaw lands an
        // auto-attack while a Living Shadow is active within SHADE_SHADOW_AUTO_RANGE of
        // the target, the shadow turns and fires a homing physical shadow bolt at it.
        if champ == 1 {
            let target_alive = match target {
                AutoTarget::Spar(_) => true,
                AutoTarget::Champion(v) => self.players.get(v).is_some_and(|p| p.in_play() && !p.effects.untouchable()),
                AutoTarget::Minion(m) => self.minions.get(m).is_some_and(|m| m.hp > 0.0),
                AutoTarget::Tower(t) => self.towers.get(t).is_some_and(|t| t.hp > 0.0),
                AutoTarget::Crown => self.crown_open(self.players[index].team as usize),
                AutoTarget::Beacon(id) => self.beacons.iter().any(|b| b.id == id),
                AutoTarget::Turret(id) => self.zones.iter().any(|z| z.id == id && z.is_targetable_zone()),
            };
            if target_alive {
                if let Some(spos) = self.zones.iter_mut()
                    .find(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow)
                    .and_then(|z| {
                        let dist = (target_x - z.x).hypot(target_z - z.z);
                        if dist <= SHADE_SHADOW_AUTO_RANGE {
                            if dist > 0.05 {
                                z.travelled = (target_x - z.x).atan2(target_z - z.z);
                            }
                            Some((z.x, z.z))
                        } else {
                            None
                        }
                    })
                {
                    let lock = self.auto_lock(target);
                    let shadow_dmg = (stats.attack * SHADE_SHADOW_AUTO_RATIO).max(12.0);
                    self.launch_homing_bolt(index, 1, spos, (target_x, target_z), lock, shadow_dmg);
                    events.push(json!({
                        "kind": "pet_arena_blast", "seat": seat, "champ": 1, "slot": 1,
                        "zone": "shadow_auto_launch",
                        "from_x": spos.0, "from_z": spos.1,
                        "x": target_x, "z": target_z, "radius": 1.0
                    }));
                }
            }
        }
    }
}
