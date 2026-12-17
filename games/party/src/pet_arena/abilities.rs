//! Ability casts, skillshots, traps and what they do when they land.
use super::*;

#[derive(Clone, Copy)]
enum GuardianTarget {
    Champion(usize),
    Unit(f32, f32),
}

impl PetArena {
    pub(super) fn target(&self, index: usize, yaw: f32, range: f32, cone: f32) -> Option<usize> {
        let (dx, dz) = direction(yaw);
        self.players
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                *i != index
                    && p.respawn <= 0.0
                    && (self.kind == 0 || p.selected)
                    && !p.busy
                    && (self.kind == 0 || !self.hidden_from(index, *i))
                    && p.stocks > 0
                    && (self.kind != 0 || (p.height - self.players[index].height).abs() < 1.5)
                    && (self.kind == 0 || p.team != self.players[index].team)
            })
            .filter_map(|(i, p)| {
                let ox = p.runner.x - self.players[index].runner.x;
                let oz = p.runner.z - self.players[index].runner.z;
                let d = ox.hypot(oz);
                (d <= range && (ox * dx + oz * dz) / d.max(0.01) >= cone
                    && (self.kind == 0 || self.layout().line_clear(
                        (self.players[index].runner.x, self.players[index].runner.z),
                        (p.runner.x, p.runner.z)))).then_some((i, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    /// The ally a heal or shield goes to: the one nearest the pointer and
    /// within reach of it, else the caster. With only a direction, the
    /// nearest ally that way.
    pub(super) fn pointer_ally(&self, index: usize, yaw: f32, reach: f32, range: f32) -> usize {
        let caster = &self.players[index];
        let from = (caster.runner.x, caster.runner.z);
        let (dx, dz) = direction(yaw);
        let layout = self.layout();
        let allies = self.players.iter().enumerate().filter(|(i, p)| *i != index
            && p.team == caster.team && p.in_play() && distance(caster, p) <= range
            && layout.line_clear(from, (p.runner.x, p.runner.z)));
        if reach > 0.0 {
            let point = (from.0 + dx * reach, from.1 + dz * reach);
            let gap = |p: &Fighter| (p.runner.x - point.0).hypot(p.runner.z - point.1);
            allies.filter(|(_, p)| gap(p) <= ALLY_POINTER_REACH)
                .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)))
                .map_or(index, |(ally, _)| ally)
        } else {
            allies.filter(|(_, p)| {
                    let (x, z) = (p.runner.x - from.0, p.runner.z - from.1);
                    (x * dx + z * dz) / x.hypot(z).max(0.01) >= 0.82
                })
                .min_by(|a, b| distance(caster, a.1).total_cmp(&distance(caster, b.1)))
                .map_or(index, |(ally, _)| ally)
        }
    }
    pub(super) fn targets_in_cone(&self, index: usize, yaw: f32, range: f32, cone: f32) -> Vec<usize> {
        let (dx, dz) = direction(yaw);
        let mut hits: Vec<(usize, f32)> = self
            .players
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                *i != index
                    && p.respawn <= 0.0
                    && (self.kind == 0 || p.selected)
                    && !p.busy
                    && (self.kind == 0 || !self.hidden_from(index, *i))
                    && p.stocks > 0
                    && (self.kind != 0 || (p.height - self.players[index].height).abs() < 2.1)
                    && (self.kind == 0 || p.team != self.players[index].team)
            })
            .filter_map(|(i, p)| {
                let ox = p.runner.x - self.players[index].runner.x;
                let oz = p.runner.z - self.players[index].runner.z;
                let d = ox.hypot(oz);
                (d <= range && (d < 0.25 || (ox * dx + oz * dz) / d.max(0.01) >= cone)
                    && (self.kind == 0 || self.layout().line_clear(
                        (self.players[index].runner.x, self.players[index].runner.z),
                        (p.runner.x, p.runner.z)))).then_some((i, d))
            })
            .collect();
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
        hits.into_iter().map(|(i, _)| i).collect()
    }
    pub(super) fn hit_brawl(&mut self, from: usize, to: usize, power: f32, yaw: f32, events: &mut Vec<Value>) {
        if self.players[to].invuln > 0.0 || self.players[to].respawn > 0.0 {
            return;
        }
        let attacker = self.players[from].seat;
        let striking_body = BodyProfile::new(self.players[from].width);
        let power = power * (1.0 + (striking_body.mass - 1.0) * 0.4);
        let body = BodyProfile::new(self.players[to].width);
        let target = &mut self.players[to];
        target.damage += power * 1.4;
        let launch = (power * 0.36 + target.damage * 0.115) / body.mass;
        let (dx, dz) = direction(yaw);
        target.knock_x += dx * launch;
        target.knock_z += dz * launch;
        target.vertical_speed = target.vertical_speed.max((launch * 0.26).clamp(2.0, 6.8));
        target.lock = (0.14 + (launch / 36.0).clamp(0.0, 0.36)) * body.stun;
        target.invuln = 0.20;
        target.last_hit = Some(from);
        target.action_n = target.action_n.wrapping_add(1);
        events.push(json!({"kind":"pet_ring_hit","seat":attacker,
            "victim":target.seat,"power":power,"launch":launch,"x":target.runner.x,"z":target.runner.z}));
    }
    /// An ability or a basic attack landing on a champion: the damage, then
    /// the control it carries.
    pub(super) fn strike(&mut self, from: usize, to: usize, raw: f32, kind: DamageType,
        cast: u8, control: Option<Control>, events: &mut Vec<Value>) -> Landed {
        let landed = if raw > 0.0 {
            self.deal_damage(to, Hit::new(raw, kind, Origin::Champion(from), cast), events)
        } else { Landed::default() };
        if landed.blocked { return landed; }
        if let Some(control) = control {
            self.apply_control(to, Some(from), cast, control, (0.0, 0.0), events);
        }
        landed
    }
    /// The damage of one of a champion's abilities at its current rank.
    pub(super) fn ability_damage(&self, index: usize, slot: usize) -> f32 {
        let p = &self.players[index];
        ability_spec(p.champ, slot).damage_at(slot, p.ranks[slot].max(1), &p.stats())
    }
    /// A champion goes down. The takedown belongs to the champion who landed
    /// the blow, or failing that to the enemy champion who touched the victim
    /// last within `TAKEDOWN_WINDOW`; everyone else who touched it then, or
    /// stands beside it, assists. With no such champion nobody is credited.
    pub(super) fn knock_out(&mut self, to: usize, finisher: Option<usize>, cause: &str,
        events: &mut Vec<Value>) {
        let now = self.time;
        let short = self.short;
        let share = self.respawn_share();
        let pacing = self.pacing();
        let is_train = self.is_crown_train();
        let victim_seat_pre = self.players[to].seat;
        // Release any champion held inside Miretoad's belly or Bunkercrab's crane claw
        // before resetting `victim.kit`, so victims are never soft-locked in Stasis/hoisted.
        if let Some((sv, ..)) = self.players[to].kit.swallow_victim.take() {
            if sv < self.players.len() {
                self.players[sv].kit.swallowed_by = None;
                self.players[sv]
                    .effects
                    .remove_from(EffectKind::Stasis, Some(victim_seat_pre), 3);
            }
        }
        if let Some(claw) = self.players[to].kit.crane_claw.take() {
            if let Some(vi) = claw.victim {
                if vi < self.players.len() {
                    self.players[vi].kit.crane_hoisted_by = None;
                }
            }
            self.zones.retain(|z| z.id != claw.zone_id);
        }
        let victim = &mut self.players[to];
        victim.hp = 0.0;
        victim.respawn = if is_train {
            let mins = ((now - DRAFT) / 60.0).max(0.0);
            (7.0 + mins * 0.85).min(pacing.respawn_cap)
                + if now - DRAFT >= pacing.overtime { pacing.overtime_respawn } else { 0.0 }
        } else {
            respawn_seconds_capped(victim.level, false, pacing.respawn_cap) * share
                + if !short && now - DRAFT >= pacing.overtime { pacing.overtime_respawn } else { 0.0 }
        };
        victim.cc_recap.retain(|&(at, _)| now - at <= RECAP_SECONDS);
        let carried = victim.effects.rows().to_vec();
        victim.effects.clear();
        victim.kit = KitState { pods_used: victim.kit.pods_used, pod_timer: victim.kit.pod_timer,
            ..KitState::default() };
        victim.bond_ally = None;
        victim.recall = 0.0;
        victim.deflect_left = 0.0;
        victim.element_prime = None;
        victim.auto_windup = 0.0;
        victim.auto_windup_target = None;
        victim.auto_backswing = 0.0;
        victim.orders.clear_buffer();
        victim.deaths = victim.deaths.saturating_add(1);
        let prev_deaths_in_row = victim.deaths_in_row;
        let ended = victim.streak;
        victim.streak = 0;
        victim.multi = 0;
        victim.deaths_in_row = victim.deaths_in_row.saturating_add(1);
        if cause == "tower" { self.tower_deaths += 1; }
        let (victim_seat, victim_team, victim_level) = (victim.seat, victim.team, victim.level);
        let victim_at = (victim.runner.x, victim.runner.z);
        let mut touchers = std::mem::take(&mut victim.touched);
        touchers.retain(|(_, at)| now - at <= TAKEDOWN_WINDOW);
        touchers.sort_by(|a, b| b.1.total_cmp(&a.1));
        let enemy = |seat: u8| self.players.iter()
            .position(|p| p.seat == seat && p.team != victim_team);
        let killer = finisher.or_else(|| touchers.iter().find_map(|(seat, _)| enemy(*seat)));
        let worth = match killer {
            Some(from) => self.comeback_takedown_gold(
                self.players[from].team, ended, prev_deaths_in_row),
            None => takedown_gold(ended, prev_deaths_in_row),
        };
        let mut assists = Vec::new();
        let mut helpers = Vec::new();
        let first = self.team_score == [0, 0] && self.time >= DRAFT;
        if let Some(from) = killer {
            let team = self.players[from].team;
            let assist_bonus = if self.is_trailing(team) { COMEBACK_ASSIST_BONUS } else { 0 };
            for ally in 0..self.players.len() {
                let p = &self.players[ally];
                let touched = touchers.iter().any(|(seat, _)| *seat == p.seat);
                let beside = p.respawn <= 0.0 && (p.runner.x - victim_at.0)
                    .hypot(p.runner.z - victim_at.1) < 9.0;
                if ally != from && p.team == team && p.selected && (touched || beside) {
                    assists.push(p.seat);
                    helpers.push(ally);
                }
            }
            let winner = &mut self.players[from];
            winner.score += 1;
            winner.streak = winner.streak.saturating_add(1);
            winner.multi = if now - winner.multi_at <= MULTIKILL_WINDOW && winner.multi < 4 {
                winner.multi + 1 } else { 1 };
            winner.multi_at = now;
            winner.deaths_in_row = 0;
            winner.earn(worth + if first { FIRST_TAKEDOWN_GOLD } else { 0 });
            let (winner_seat, streak, multi) = (winner.seat, winner.streak, winner.multi);
            self.gain_takedown_xp(from, takedown_xp(victim_level), events);
            self.item_on_takedown(from);
            self.forgive_death_debt(from, events);
            for &ally in &helpers {
                self.forgive_death_debt(ally, events);
            }
            // Assist gold goes to the most recent touchers first.
            helpers.sort_by(|a, b| {
                let touched = |ally: &usize| touchers.iter()
                    .find(|(seat, _)| *seat == self.players[*ally].seat)
                    .map_or(f32::MIN, |(_, at)| *at);
                touched(b).total_cmp(&touched(a))
            });
            for (place, ally) in helpers.into_iter().enumerate() {
                let helper = &mut self.players[ally];
                helper.assists = helper.assists.saturating_add(1);
                helper.deaths_in_row = 0;
                if place < ASSIST_PAID { helper.earn(ASSIST_GOLD + assist_bonus); }
                self.gain_takedown_xp(ally, assist_xp(victim_level), events);
                self.item_on_takedown(ally);
            }
            self.team_score[team as usize] += 1;
            let credited = std::iter::once(from).chain(self.players.iter().enumerate()
                .filter(|(_, p)| assists.contains(&p.seat) && p.team == team)
                .map(|(index, _)| index)).collect::<Vec<_>>();
            for &who in &credited {
                if self.players[who].has_augment(1, 1) {
                    let who_seat = self.players[who].seat;
                    let p = &mut self.players[who];
                    for slot in 0..3 {
                        p.cooldown[slot] *= 0.65;
                    }
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(who_seat),
                        TAG_PASSIVE, 2.5, 0.25));
                }
            }
            self.kits_on_takedown(&credited, victim_seat, events);
            if multi >= 2 {
                events.push(json!({"kind":"crownfall_multikill","seat":winner_seat,"team":team,
                    "count":multi,"victim":victim_seat}));
            }
            if streak >= STREAK_START {
                events.push(json!({"kind":"crownfall_streak","seat":winner_seat,"team":team,
                    "streak":streak,"start":streak == STREAK_START,
                    "bounty":takedown_gold(streak, 0)}));
            }
        }
        self.on_train_champion_ko(to, killer, events);
        if ended >= STREAK_START {
            events.push(json!({"kind":"crownfall_shutdown",
                "seat":killer.map(|from| self.players[from].seat),"victim":victim_seat,
                "team":1 - victim_team,"streak":ended,"gold":worth}));
        }
        self.tally_knock_out(to, killer, worth.saturating_sub(TAKEDOWN_GOLD));
        self.pass_buffs(&carried, killer, events);
        if self.first_knock_out.is_none() && self.time >= DRAFT {
            self.first_knock_out = Some((self.time - DRAFT, cause == "champion" || killer.is_some()));
        }
        let killer_seat = killer.map(|from| self.players[from].seat);
        events.push(json!({"kind":"pet_arena_ko","seat":killer_seat,
            "victim":victim_seat,"team":1-victim_team,"x":victim_at.0,"z":victim_at.1,
            "tower":cause == "tower","minion":cause == "minion"}));
        events.push(json!({"kind":"crownfall_ko_notice","seat":killer_seat,
            "victim":victim_seat,"team":1-victim_team,
            "cause":if killer.is_some() { "champion" } else { cause },
            "finisher":cause,"assists":assists,
            "gold":killer.map(|_| worth + if first { FIRST_TAKEDOWN_GOLD } else { 0 }),
            "first":first && killer.is_some(),
            "streak":killer.map(|from| self.players[from].streak),
            "multi":killer.map(|from| self.players[from].multi),
            "ended":ended}));
    }
    pub(super) fn brawl_action(&mut self, index: usize, input: Input, dt: f32, events: &mut Vec<Value>) {
        if self.players[index].respawn > 0.0
            || self.players[index].stocks == 0
            || self.players[index].lock > 0.0
        {
            return;
        }
        let p = &mut self.players[index];
        let hop = input.jump && !p.held_w;
        p.held_w = input.jump;
        if hop && p.cooldown[2] <= 0.0 && p.vertical_speed == 0.0 {
            p.vertical_speed = 6.6;
            p.invuln = 0.2;
            p.cooldown[2] = 2.8;
            p.action_n = p.action_n.wrapping_add(1);
            p.cast = 2;
            events.push(json!({"kind":"pet_ring_hop","seat":p.seat}));
        }
        if input.crouch {
            p.charging = true;
            p.charge = (p.charge + dt * 1.25).min(1.4);
        } else if p.charging {
            p.charging = false;
            if p.cooldown[1] <= 0.0 {
                let power = 13.0 + p.charge * 13.0;
                p.cooldown[1] = 0.95;
                p.action_n = p.action_n.wrapping_add(1);
                p.cast = 1;
                let reach = BodyProfile::new(self.players[index].width).reach;
                for to in self.targets_in_cone(index, input.yaw, 2.75 * reach, 0.30) {
                    self.hit_brawl(index, to, power, input.yaw, events);
                }
                events.push(
                    json!({"kind":"pet_ring_smash","seat":self.players[index].seat,
                    "power":power}),
                );
            }
            self.players[index].charge = 0.0;
        }
        if input.fire && self.players[index].cooldown[0] <= 0.0 && !self.players[index].charging {
            self.players[index].cooldown[0] = 0.38;
            self.players[index].action_n = self.players[index].action_n.wrapping_add(1);
            self.players[index].cast = 0;
            let reach = BodyProfile::new(self.players[index].width).reach;
            for to in self.targets_in_cone(index, input.yaw, 2.2 * reach, 0.26).into_iter().take(2) {
                self.hit_brawl(index, to, 7.0, input.yaw, events);
            }
            events.push(json!({"kind":"pet_ring_swing","seat":self.players[index].seat}));
        }
    }
    pub(super) fn launch_skillshot(&mut self, owner: usize, slot: u8, yaw: f32,
        range: f32, damage: f32, control: Option<Control>) {
        let (dx, dz) = direction(yaw);
        let p = &self.players[owner];
        let id = self.next_shot_id;
        self.next_shot_id = self.next_shot_id.wrapping_add(1);
        let spec = active_ability_spec(p.champ, p.kit.feral, usize::from(slot.min(3)));
        let (width, speed, first_champion, is_wave) = match spec.shape {
            Shape::Line { width, speed, first_champion } if slot < 4 =>
                (width, speed, first_champion, false),
            Shape::Wave { width, speed } if slot < 4 =>
                (width, speed, false, true),
            _ => (ATTACK_SHOT_RADIUS * 2.0, 25.0, false, false),
        };
        let pierce = is_wave
            || (p.champ == NIGHTLYNX && slot == 0)
            || (p.champ == VESPERWING && !p.kit.feral && slot == 0)
            || (p.champ == SOOTWHISKER && slot == 2)
            || (p.champ == SPITJET && slot == 0)
            || (p.champ == 6 && slot == 1)
            || (p.champ == SLEETJAW && slot == 1)
            || (p.champ == SNAPCLAW && slot == 0 && p.kit.claw_heat >= 3);
        let empowered = p.champ == 8 && slot == 0 && p.kit.bubble_empowers > 0.0;
        if empowered {
            self.players[owner].kit.bubble_empowers = 0.0;
        }
        let p = &self.players[owner];
        let bounces = if p.champ == SPITJET && slot == 0 && p.kit.prism_mirror_left > 0.0 {
            4
        } else if slot < 4 && !pierce
            && skillshot_has_ricochet(p.champ, slot, p.has_augment(0, 0))
        {
            1
        } else {
            0
        };
        self.skillshots.push(Skillshot {
            id, owner, slot, rank: p.ranks.get(slot as usize).copied().unwrap_or(1).max(1),
            x: p.runner.x + dx * ATTACK_MUZZLE, z: p.runner.z + dz * ATTACK_MUZZLE,
            vx: dx * speed, vz: dz * speed,
            remaining: (range - ATTACK_MUZZLE).max(0.1), damage, control,
            radius: width * 0.5, first_champion,
            lock: None,
            seen: (p.runner.x, p.runner.z),
            born: self.time,
            bobber: None,
            pierce,
            empowered,
            travelled: 0.0,
            chain_acid: false,
            chain_smoke: false,
            spell_ice_line: false,
            bounces,
            ricocheted: false,
            deflected: false,
            portal_warped: false,
            caught_by: None,
            hit_champs: Vec::new(),
            hit_pets: Vec::new(),
            hit_spar: false,
        });
    }
    /// Launch a skillshot from an arbitrary origin (e.g. Loommoth's Living Shadows mimicking Q).
    pub(super) fn launch_skillshot_from(&mut self, owner: usize, slot: u8, origin: (f32, f32), yaw: f32,
        range: f32, damage: f32, control: Option<Control>, pierce: bool) {
        let (dx, dz) = direction(yaw);
        let p = &self.players[owner];
        let id = self.next_shot_id;
        self.next_shot_id = self.next_shot_id.wrapping_add(1);
        let spec = active_ability_spec(p.champ, p.kit.feral, usize::from(slot.min(3)));
        let (width, speed, first_champion) = match spec.shape {
            Shape::Line { width, speed, first_champion } if slot < 4 => (width, speed, first_champion),
            _ => (0.95, 24.0, false),
        };
        self.skillshots.push(Skillshot {
            id, owner, slot, rank: p.ranks.get(slot as usize).copied().unwrap_or(1).max(1),
            x: origin.0 + dx * 0.45, z: origin.1 + dz * 0.45,
            vx: dx * speed, vz: dz * speed,
            remaining: (range - 0.45).max(0.5), damage, control,
            radius: width * 0.5, first_champion, lock: None,
            seen: origin, born: self.time, bobber: None, pierce, empowered: false,
            travelled: 0.0, chain_acid: false, chain_smoke: false, spell_ice_line: false,
            bounces: if slot < 4 && !pierce && skillshot_has_ricochet(p.champ, slot, p.has_augment(0, 0)) { 1 } else { 0 },
            ricocheted: false, deflected: false, portal_warped: false, caught_by: None,
            hit_champs: Vec::new(), hit_pets: Vec::new(), hit_spar: false,
        });
    }
    /// Launch a homing ability bolt (Echojay R Spirit Rush).
    pub(super) fn launch_homing_bolt(&mut self, owner: usize, slot: u8, origin: (f32, f32),
        target: (f32, f32), lock: ShotLock, damage: f32) {
        let (dx, dz) = (target.0 - origin.0, target.1 - origin.1);
        let dist = dx.hypot(dz).max(0.01);
        let speed = 22.0;
        let p = &self.players[owner];
        let id = self.next_shot_id;
        self.next_shot_id = self.next_shot_id.wrapping_add(1);
        self.skillshots.push(Skillshot {
            id, owner, slot, rank: p.ranks.get(slot as usize).copied().unwrap_or(1).max(1),
            x: origin.0, z: origin.1,
            vx: (dx / dist) * speed, vz: (dz / dist) * speed,
            remaining: 16.0, damage, control: None,
            radius: 0.48, first_champion: false, lock: Some(lock),
            seen: target, born: self.time, bobber: None, pierce: false, empowered: false,
            travelled: 0.0, chain_acid: false, chain_smoke: false, spell_ice_line: false,
            bounces: 0, ricocheted: false, deflected: false, portal_warped: false, caught_by: None,
            hit_champs: Vec::new(), hit_pets: Vec::new(), hit_spar: false,
        });
    }
    /// Begin real-time Travel for a non-Blink dash or leap: clears any stale Move order,
    /// cancels in-progress attack windup, schedules arrival effects in `travel_lands`,
    /// and emits `pet_arena_dash`.
    fn start_dash_travel(&mut self, index: usize, slot: usize, from: (f32, f32),
        landing: (f32, f32), raw: f32, target: Option<u8>, events: &mut Vec<Value>) {
        if matches!(self.players[index].orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
            self.players[index].orders.current = None;
        }
        self.cancel_attack(index);
        self.trigger_snowstep_mirage(index, events);
        let dist = (landing.0 - from.0).hypot(landing.1 - from.1);
        let seconds = (dist / 26.0).clamp(0.10, 0.42);
        let p = &mut self.players[index];
        let (seat, champ) = (p.seat, p.champ);
        p.kit.travel = Some(Travel {
            slot, from, to: landing, left: seconds, total: seconds, raw, target,
        });
        events.push(json!({"kind":"pet_arena_dash","seat":seat,"champ":champ,
            "slot":slot,"x":from.0,"z":from.1,"target_x":landing.0,"target_z":landing.1}));
    }
    /// Ignis, the Ashen Forgemaster (P: Hearth-Fire Fuel): adds Heat (`0..100`); reaching 100 Heat
    /// triggers 6s Overheat (+45% Attack Speed, bonus True Damage on hits, and 3.2-radius fire aura)!
    pub(super) fn ignis_add_heat(&mut self, owner: usize, amount: f32, events: &mut Vec<Value>) {
        if owner >= self.players.len() || self.players[owner].champ != CINDERCLAW || !self.players[owner].in_play() {
            return;
        }
        let seat = self.players[owner].seat;
        let at = (self.players[owner].runner.x, self.players[owner].runner.z);
        let p = &mut self.players[owner];
        if p.kit.overheat_left > 0.0 {
            if amount >= 100.0 {
                p.kit.overheat_left = 6.0;
                p.kit.ignis_heat = 100.0;
                p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_PASSIVE, 6.0, 0.18));
            }
            return;
        }
        p.kit.ignis_heat = (p.kit.ignis_heat + amount).min(100.0);
        if p.kit.ignis_heat >= 100.0 {
            p.kit.ignis_heat = 100.0;
            p.kit.overheat_left = 6.0;
            p.kit.overheat_pulse = 0.0;
            p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_PASSIVE, 6.0, 0.18));
            events.push(json!({"kind":"crownfall_passive","passive":"overheat",
                "seat":seat,"x":at.0,"z":at.1,"heat":100}));
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CINDERCLAW,
                "slot":1,"zone":"overheat_ignite","x":at.0,"z":at.1,"radius":3.4}));
        }
    }
    /// Applies Ignis's Smoldering Ash (4s magic burn + 20% armor shred) and generates Heat!
    pub(super) fn ignis_ignite(&mut self, owner: usize, victim: usize, heat_gain: f32, events: &mut Vec<Value>) {
        if owner >= self.players.len() || victim >= self.players.len()
            || self.players[owner].champ != CINDERCLAW || !self.players[victim].in_play() {
            return;
        }
        let seat = self.players[owner].seat;
        let level = f32::from(self.players[owner].level);
        let burn_dps = 4.5 + 1.0 * level + 0.04 * self.players[owner].stats().spell;
        let v_armor = self.players[victim].stats().armor;
        let shred = (v_armor * 0.12).max(4.0);
        let already_burning = self.players[victim].effects.find(EffectKind::Burn, Some(seat), TAG_PASSIVE).is_some();
        self.players[victim].effects.apply(Effect::new(EffectKind::Burn, Some(seat), TAG_PASSIVE, 4.0, burn_dps));
        self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat), TAG_PASSIVE, 4.0, shred));
        let bonus = if already_burning { heat_gain * 1.25 } else { heat_gain };
        self.ignis_add_heat(owner, bonus, events);
    }
    /// Barnaby R (MULTIBALL! Jackpot): fires one hyper-charged big Kinetic Sphere out of his gun
    /// along `syaw` (10 rapid shots in a row toward the mouse!), emitting gun recoil & muzzle flash.
    pub(super) fn fire_barnaby_multiball_orb(
        &mut self,
        index: usize,
        syaw: f32,
        sphere_dmg: f32,
        events: &mut Vec<Value>,
    ) {
        if !self.active_in_arena(index) || self.players[index].champ != KESTREL {
            return;
        }
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let seat = self.players[index].seat;
        self.players[index].facing = syaw;
        let q_spec = ability_spec(KESTREL, 0);
        self.launch_skillshot_from(index, 3, from, syaw, 20.0, sphere_dmg, None, false);
        if let Some(s) = self.skillshots.last_mut() {
            let (sx, sz) = direction(syaw);
            s.vx = sx * 22.0;
            s.vz = sz * 22.0;
            s.radius = q_spec.shape.radius().max(0.72);
            s.pierce = true;
            s.bounces = 2;
        }
        events.push(json!({
            "kind": "pet_arena_auto_launch",
            "seat": seat,
            "champ": KESTREL,
            "x": from.0,
            "z": from.1,
            "yaw": syaw,
        }));
    }
    /// Barnaby R (MULTIBALL! Jackpot): every Kinetic Sphere hit charges the JACKPOT meter (0 -> 5);
    /// at 5 hits, erupts in a massive 5.2-radius stunning shockwave around the impact point!
    fn barnaby_jackpot_tick(&mut self, owner: usize, at: (f32, f32), events: &mut Vec<Value>) {
        if self.players[owner].champ != KESTREL || !self.active_in_arena(owner) {
            return;
        }
        let hits = self.players[owner].kit.jackpot_hits.saturating_add(1);
        self.players[owner].kit.jackpot_hits = hits;
        let seat = self.players[owner].seat;
        if hits >= 8 {
            self.players[owner].kit.jackpot_hits = 0;
            let rank = self.players[owner].ranks[3].max(1);
            let spec = ability_spec(KESTREL, 3);
            let stats = self.players[owner].stats();
            let dmg = spec.damage_at(3, rank, &stats) * 0.55;
            self.hit_circle(
                owner, 3, at, spec.blast, dmg,
                Some(Control { kind: EffectKind::Stun, seconds: 0.65, strength: 0.0 }),
                events,
            );
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":KESTREL,
                "slot":3,"zone":"jackpot","x":at.0,"z":at.1,"radius":spec.blast}));
            events.push(json!({"kind":"crownfall_passive","passive":"jackpot",
                "seat":seat,"x":at.0,"z":at.1,"hits":5}));
        }
    }
    /// Throw a Toss projectile (Hookbill W Bobber, Gossamer E Whip Reel, Clockowl Q Pendulum Feather).
    fn throw_toss(&mut self, owner: usize, slot: u8, rank: u8, yaw: f32, damage: f32, spec: &AbilitySpec) {
        let Shape::Toss { width, speed } = spec.shape else { return };
        let (dx, dz) = direction(yaw);
        let p = &self.players[owner];
        let id = self.next_shot_id;
        self.next_shot_id = self.next_shot_id.wrapping_add(1);
        self.skillshots.push(Skillshot {
            id, owner, slot, rank, x: p.runner.x, z: p.runner.z,
            vx: dx * speed, vz: dz * speed, remaining: spec.range, damage, control: spec.control,
            radius: width * 0.5, first_champion: false, lock: None,
            seen: (p.runner.x, p.runner.z), born: self.time,
            bobber: Some(Bobber::default()),
            pierce: false,
            empowered: false,
            travelled: 0.0,
            chain_acid: false,
            chain_smoke: false,
            spell_ice_line: false,
            bounces: 0,
            ricocheted: false,
            deflected: false,
            portal_warped: false,
            caught_by: None,
            hit_champs: Vec::new(),
            hit_pets: Vec::new(),
            hit_spar: false,
        });
    }
    /// Every allied champion the float touches that this leg has not
    /// shielded yet gains Bobber Toss's shield.
    fn bobber_touch(&mut self, shot: &Skillshot, run: &mut Bobber, events: &mut Vec<Value>) {
        let owner = shot.owner;
        let team = self.players[owner].team;
        let spec = ability_spec(HOOKBILL, 1);
        let caster = self.players[owner].stats();
        for ally in 0..self.players.len() {
            let p = &self.players[ally];
            if p.team != team || !p.in_play() || run.passed & (1 << ally) != 0
                || (p.runner.x - shot.x).hypot(p.runner.z - shot.z)
                    >= shot.radius + SKILLSHOT_CHAMPION_RADIUS {
                continue;
            }
            run.passed |= 1 << ally;
            let amount = spec.shield_at(1, shot.rank, &caster, p.stats().health);
            let shielded = self.support_shield(owner, ally, amount, spec.shield_seconds, 1);
            let target = &self.players[ally];
            events.push(json!({"kind":"pet_arena_support","seat":self.players[owner].seat,
                "target":target.seat,"effect":"bobber","home":run.home,"healed":0.0,
                "shielded":shielded,"x":target.runner.x,"z":target.runner.z}));
        }
    }
    fn toss_enemy_touch(&mut self, shot: &mut Skillshot, run: &mut Bobber, events: &mut Vec<Value>) {
        let owner = shot.owner;
        let champ = self.players[owner].champ;
        if champ == HOOKBILL {
            self.bobber_touch(shot, run, events);
            return;
        }
        let team = self.players[owner].team;
        let _seat = self.players[owner].seat;
        let (ox, oz) = (self.players[owner].runner.x, self.players[owner].runner.z);
        let playing = self.time >= DRAFT;
        let dmg = if champ == CLOCKOWL && run.home { shot.damage * 0.75 } else { shot.damage };
        let ctrl = if champ == CLOCKOWL && run.home {
            Some(Control { kind: EffectKind::Taunt, seconds: 1.15, strength: 0.0 })
        } else if champ == GOSSAMER {
            None
        } else {
            shot.control
        };
        for victim in 0..self.players.len() {
            let p = &self.players[victim];
            if p.team == team || !p.in_play() || (victim < 16 && run.passed & (1 << victim) != 0)
                || (p.runner.x - shot.x).hypot(p.runner.z - shot.z)
                    >= shot.radius + SKILLSHOT_CHAMPION_RADIUS {
                continue;
            }
            if victim < 16 { run.passed |= 1 << victim; }
            let landed = self.ability_strike(owner, victim, shot.slot, dmg, ctrl, (0.0, 0.0), events);
            if champ == GOSSAMER && !landed.blocked && !landed.killed {
                self.mark(owner, victim, TAG_GLUE, 4.0, 0.0, "glue", events);
                let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                let (dx, dz) = (ox - vp.0, oz - vp.1);
                let gap = dx.hypot(dz);
                if gap > 0.6 {
                    let pull = 2.2f32.min(gap - 0.5);
                    let (px, pz) = (dx / gap, dz / gap);
                    let mut at = vp;
                    let mut slammed = false;
                    let steps = (pull / 0.2).ceil().max(1.0) as usize;
                    for step in 1..=steps {
                        let gone = pull * step as f32 / steps as f32;
                        let next = (vp.0 + px * gone, vp.1 + pz * gone);
                        let wall_hit = (playing && self.layout().in_wall(next.0, next.1, 0.45))
                            || !self.layout().in_bounds(next)
                            || self.point_in_enemy_wall(self.players[victim].team, next, 0.45)
                            || self.walls.iter().any(|w| w.owner == owner && w.left > 0.0
                                && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), next) < w.half_thick + 0.45);
                        if wall_hit {
                            slammed = true;
                            break;
                        }
                        at = if playing { self.paths.keep_out(next, at) } else { next };
                    }
                    self.players[victim].kit.travel = None;
                    self.players[victim].runner.x = at.0;
                    self.players[victim].runner.z = at.1;
                    if slammed {
                        self.apply_control(victim, Some(owner), 2, Control {
                            kind: EffectKind::Stun, seconds: 1.0, strength: 0.0,
                        }, (0.0, 0.0), events);
                    }
                }
            }
        }
        if self.time >= DRAFT {
            for minion in 0..self.minions.len() {
                let m = &self.minions[minion];
                if m.team == team || m.hp <= 0.0 || shot.hit_pets.contains(&m.id)
                    || (m.x - shot.x).hypot(m.z - shot.z) >= shot.radius + 0.55 {
                    continue;
                }
                let mid = m.id;
                if !run.home || champ == CLOCKOWL {
                    shot.hit_pets.push(mid);
                    let pet_share = if champ == CLOCKOWL { 0.78 } else { 0.5 };
                    self.damage_pet(minion, dmg * pet_share, Some(owner), events);
                }
            }
        } else if run.passed & (1 << 15) == 0 {
            let spar = &self.spar[team as usize];
            if (spar.x - shot.x).hypot(spar.z - shot.z) < shot.radius + 0.55 {
                run.passed |= 1 << 15;
                let (sx, sz) = (spar.x, spar.z);
                self.damage_spar_bot(team as usize, dmg);
                if champ == CLOCKOWL && run.home {
                    self.apply_control_spar(
                        owner,
                        Some(Control { kind: EffectKind::Taunt, seconds: 1.15, strength: 0.0 }),
                        (ox, oz),
                        events,
                    );
                }
                if champ == GOSSAMER {
                    let (dx, dz) = (ox - sx, oz - sz);
                    let gap = dx.hypot(dz);
                    let pull = 2.2f32.min((gap - 0.5).max(0.0));
                    if pull > 0.05 && gap > 0.01 {
                        let drag_secs = 0.22;
                        self.knock_spar(owner, (dx / gap) * pull / drag_secs,
                            (dz / gap) * pull / drag_secs, drag_secs);
                    }
                }
            }
        }
    }
    /// The float flies to its range, or to the first wall, then is reeled
    /// back toward wherever Hookbill stands. A wall on the way back drops
    /// it. Returns whether it is still out.
    fn step_bobber(&mut self, shot: &mut Skillshot, dt: f32, events: &mut Vec<Value>) -> bool {
        let Some(mut run) = shot.bobber else { return false };
        let owner = shot.owner;
        if !self.active_in_arena(owner) || self.time - shot.born > BOBBER_LIFETIME {
            return false;
        }
        let speed = shot.vx.hypot(shot.vz).max(0.01);
        let walls = self.time >= DRAFT;
        let mut left = speed * dt;
        self.toss_enemy_touch(shot, &mut run, events);
        while left > 1.0e-4 {
            let step = left.min(0.35);
            left -= step;
            if run.home {
                let to = (self.players[owner].runner.x, self.players[owner].runner.z);
                let (tx, tz) = (to.0 - shot.x, to.1 - shot.z);
                let gap = tx.hypot(tz);
                let moved = step.min(gap);
                let next = if gap > 1.0e-4 {
                    shot.vx = tx / gap * speed;
                    shot.vz = tz / gap * speed;
                    (shot.x + tx / gap * moved, shot.z + tz / gap * moved)
                } else { to };
                if walls && self.layout().in_wall(next.0, next.1, 0.0) {
                    events.push(json!({"kind":"pet_arena_shot_impact",
                        "seat":self.players[owner].seat,"slot":shot.slot,"id":shot.id,
                        "x":shot.x,"z":shot.z}));
                    return false;
                }
                (shot.x, shot.z) = next;
                self.toss_enemy_touch(shot, &mut run, events);
                if gap - moved <= BOBBER_CATCH {
                    events.push(json!({"kind":"crownfall_bobber_caught",
                        "seat":self.players[owner].seat,"id":shot.id,"x":shot.x,"z":shot.z}));
                    return false;
                }
            } else {
                let moved = step.min(shot.remaining);
                let next = (shot.x + shot.vx / speed * moved, shot.z + shot.vz / speed * moved);
                let blocked = walls && self.layout().in_wall(next.0, next.1, 0.0);
                if !blocked {
                    (shot.x, shot.z) = next;
                    shot.remaining -= moved;
                    self.toss_enemy_touch(shot, &mut run, events);
                }
                if blocked || shot.remaining <= 0.01 {
                    run = Bobber { home: true, passed: 0 };
                    shot.hit_pets.clear();
                    events.push(json!({"kind":"crownfall_bobber_turn",
                        "seat":self.players[owner].seat,"id":shot.id,"x":shot.x,"z":shot.z,
                        "wall":blocked}));
                    self.toss_enemy_touch(shot, &mut run, events);
                }
            }
        }
        shot.bobber = Some(run);
        true
    }
    /// Every enemy pet within `radius` of a point takes `damage` from `owner`.
    /// Shadepaw W/E shadow-swap path strike: slices every enemy champion, minion, camp creature,
    /// and draft sparring bot caught between `from` and `dest` for scaling physical damage!
    fn shadepaw_shadow_path_strike(
        &mut self,
        index: usize,
        slot: usize,
        from: (f32, f32),
        dest: (f32, f32),
        events: &mut Vec<Value>,
    ) {
        if (dest.0 - from.0).hypot(dest.1 - from.1) < 0.2 {
            return;
        }
        let team = self.players[index].team;
        let rank = self.players[index].ranks[slot].max(1);
        let stats = self.players[index].stats();
        let phys_dmg = 42.0 + 18.0 * f32::from(rank) + 0.55 * stats.attack;
        let width = 1.45;
        for vi in 0..self.players.len() {
            let p = &self.players[vi];
            if p.team != team && p.in_play()
                && gap_to_segment(from, dest, (p.runner.x, p.runner.z)) < width
            {
                self.ability_strike(index, vi, slot as u8, phys_dmg, None, (0.0, 0.0), events);
            }
        }
        if self.time < DRAFT {
            let sp = &self.spar[team as usize];
            if gap_to_segment(from, dest, (sp.x, sp.z)) < width {
                self.damage_spar_bot(team as usize, phys_dmg);
            }
        } else {
            for minion in 0..self.minions.len() {
                let m = &self.minions[minion];
                if m.team != team && m.hp > 0.0
                    && gap_to_segment(from, dest, (m.x, m.z)) < width
                {
                    let _ = self.damage_pet(minion, phys_dmg, Some(index), events);
                }
            }
        }
    }
    pub(super) fn blast_pets(&mut self, owner: usize, at: (f32, f32), radius: f32, damage: f32,
        control: Option<Control>, events: &mut Vec<Value>) {
        let team = self.players[owner].team;
        for minion in 0..self.minions.len() {
            let m = &self.minions[minion];
            if m.team != team && m.hp > 0.0 && (m.x - at.0).hypot(m.z - at.1) < radius
                && !self.damage_pet(minion, damage, Some(owner), events) {
                self.control_pet(minion, control);
            }
        }
        self.blast_summons(owner, at, radius, damage, control, events);
    }
    /// A shot of an ability reaching an enemy champion.
    fn shot_on_champion(&mut self, shot: &Skillshot, victim: usize, events: &mut Vec<Value>) {
        let owner = &self.players[shot.owner];
        let speed = shot.vx.hypot(shot.vz).max(0.01);
        let along = (shot.vx / speed, shot.vz / speed);
        if shot.spell_ice_line {
            let caster_pos = (owner.runner.x, owner.runner.z);
            let victim_pos = (self.players[victim].runner.x, self.players[victim].runner.z);
            let (ox, oz) = (caster_pos.0 - victim_pos.0, caster_pos.1 - victim_pos.1);
            let gap = ox.hypot(oz);
            let pull = 3.2f32.min((gap - 0.8).max(0.0));
            let (ux, uz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (-along.0, -along.1) };
            let push = (ux * pull / 0.35, uz * pull / 0.35);
            let seat = owner.seat;
            let champ = owner.champ;
            let landed = self.deal_damage(victim, Hit::new(shot.damage, DamageType::Magic,
                Origin::Champion(shot.owner), CAST_SPELL), events);
            if !landed.blocked && !landed.killed {
                self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                    TAG_SPELL, 2.5, 0.0));
                if pull > 0.05 {
                    self.apply_control(victim, Some(shot.owner), TAG_SPELL, Control {
                        kind: EffectKind::Knock,
                        seconds: 0.35,
                        strength: pull,
                    }, push, events);
                }
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,
                "slot":7,"zone":"ice_line","x":victim_pos.0,"z":victim_pos.1,"radius":1.0}));
            return;
        }
        let champ = owner.champ;
        let _owner_feral = owner.kit.feral;
        let owner_in_water = owner.kit.in_water;
        let already_hooked = champ == HOOKBILL
            && matches!(shot.slot, 0 | 1)
            && self.players[victim].effects.mark(TAG_HOOKED).is_some();
        let q_target_taunted = champ == HOOKBILL
            && shot.slot == 0
            && self.players[victim].effects.has(EffectKind::Taunt);
        let w_target_slowed = champ == HOOKBILL
            && shot.slot == 1
            && self.players[victim].effects.has(EffectKind::Slow);
        let mut effective_control = shot.control;
        let mut hookbill_pull_dist = 0.0f32;
        let push = match shot.control {
            Some(Control { kind: EffectKind::Knock, seconds, strength }) => {
                if champ == HOOKBILL {
                    let gap = distance(owner, &self.players[victim]);
                    if q_target_taunted {
                        // W -> Q on a Taunted target: skip the second pull and instead continue
                        // the Taunt for +1.25 s + restore +65 Mana!
                        effective_control = None;
                        (0.0, 0.0)
                    } else if matches!(shot.slot, 0 | 1) {
                        // Q & W each pull 50% of the way to Krakbeard; landing Q -> W
                        // consumes Hooked to finish the full pull right onto Krakbeard's feet!
                        let full_pull = (gap - 1.2).max(0.0);
                        let pull = if already_hooked { full_pull } else { full_pull * 0.5 };
                        let pull_secs = (pull / 9.5).clamp(0.24, 0.52);
                        hookbill_pull_dist = pull;
                        effective_control = Some(Control {
                            kind: EffectKind::Knock,
                            seconds: pull_secs,
                            strength: pull,
                        });
                        (-along.0 * pull / pull_secs, -along.1 * pull / pull_secs)
                    } else {
                        // E Sea Buoy: small tug toward Hookbill (1.6u) before dropping a rideable Sea Buoy.
                        let pull = strength.min((gap - 1.2).max(0.0));
                        (-along.0 * pull / seconds, -along.1 * pull / seconds)
                    }
                } else {
                    (along.0 * strength / seconds, along.1 * strength / seconds)
                }
            }
            _ => (0.0, 0.0),
        };
        let self_popped = champ == 8 && shot.slot == 0 && shot.empowered
            && self.players[victim].in_play() && !self.players[victim].effects.untouchable()
            && self.pop_soaked(shot.owner, shot.owner, victim, events);
        let mut dmg = if champ == SPITJET && shot.slot == 0 && owner_in_water {
            shot.damage * 1.15
        } else if champ == LOOMMOTH && shot.slot == 0 {
            shot.damage * (1.0 + 1.40 * self.shot_growth(shot))
        } else {
            shot.damage
        };
        let in_eclipse = champ == LOOMMOTH && shot.slot == 0 && {
            let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
            let rooted_or_puppeted = self.players[victim].effects.has(EffectKind::Root)
                || self.players[victim].kit.puppet_by.is_some();
            rooted_or_puppeted
                || self.zones.iter().any(|z| z.owner == shot.owner && z.kind == ZoneKind::EclipseNova
                    && (z.x - vp.0).hypot(z.z - vp.1) <= z.radius + 0.5)
        };
        if in_eclipse {
            dmg *= 1.25;
        }
        let landed = self.ability_strike(shot.owner, victim, shot.slot, dmg, effective_control,
            push, events);
        if champ == HOOKBILL && matches!(shot.slot, 0 | 1) && !landed.blocked && !landed.killed {
            // Compensate for Braced / Tenacity on Knock duration so solo Q/W always
            // pulls an exact 50% and the follow-up hook completes the full 100% pull!
            let actual_secs = self.players[victim].effects.left(EffectKind::Knock);
            if hookbill_pull_dist > 0.05 && actual_secs > 0.01 {
                let (ox, oz) = (self.players[shot.owner].runner.x, self.players[shot.owner].runner.z);
                let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                let d = (ox - vx).hypot(oz - vz).max(0.01);
                self.players[victim].effects.set_knock_push(
                    shot.slot,
                    ((ox - vx) / d * hookbill_pull_dist / actual_secs,
                     (oz - vz) / d * hookbill_pull_dist / actual_secs),
                );
            }
            let caster_seat = self.players[shot.owner].seat;
            if already_hooked {
                // Second hook completed the full pull: consume Hooked so a future cycle starts fresh.
                self.players[victim].effects.remove_from(EffectKind::Mark, Some(caster_seat), TAG_HOOKED);
            } else if shot.slot == 1 {
                // Opening with W also marks Hooked so W -> Q completes the full pull too!
                self.mark(shot.owner, victim, TAG_HOOKED, 3.0, 0.0, "hooked", events);
            }
            if shot.slot == 0 {
                // Q Cast Line slows the target for 2.5s after pull arrival (setting up W's stun).
                // If the enemy is already Taunted (e.g. from opening W -> Q!), Q skips the second pull,
                // continues the Taunt for an additional +1.25 s, and restores +65 Mana!
                let slow_secs = 2.5 + actual_secs;
                self.players[victim].effects.apply(Effect::new(
                    EffectKind::Slow,
                    Some(caster_seat),
                    shot.slot,
                    slow_secs,
                    0.35,
                ));
                if q_target_taunted {
                    let (vseat, vx, vz) = (
                        self.players[victim].seat,
                        self.players[victim].runner.x,
                        self.players[victim].runner.z,
                    );
                    let total_taunt = self.players[victim]
                        .effects
                        .extend_taunt(Some(caster_seat), shot.slot, 1.25);
                    events.push(json!({
                        "kind": "crownfall_stun",
                        "control": "taunt",
                        "seat": caster_seat,
                        "victim": vseat,
                        "seconds": total_taunt,
                        "strength": 0.0,
                        "x": vx,
                        "z": vz,
                    }));
                    let max_mana = self.players[shot.owner].stats().mana;
                    let caster = &mut self.players[shot.owner];
                    caster.mana = (caster.mana + 65.0).min(max_mana);
                }
            } else if shot.slot == 1 {
                let (vseat, vx, vz) = (
                    self.players[victim].seat,
                    self.players[victim].runner.x,
                    self.players[victim].runner.z,
                );
                if w_target_slowed {
                    // Q -> W combo: target is slowed -> Stun for 1.15s after pull arrival!
                    let base_stun = ability_spec(HOOKBILL, 1).seconds_at(1, shot.rank);
                    let stun_secs = base_stun + actual_secs;
                    self.players[victim].effects.attach_stun(Some(caster_seat), shot.slot, stun_secs);
                    events.push(json!({
                        "kind": "crownfall_stun",
                        "control": "stun",
                        "seat": caster_seat,
                        "victim": vseat,
                        "seconds": stun_secs,
                        "strength": 0.0,
                        "x": vx,
                        "z": vz,
                    }));
                } else {
                    // Opening W (W -> Q combo): applies a brief 0.60s Taunt after pull arrival —
                    // just enough time to follow up with max-range Q to extend the Taunt (+1.25s) & refill Mana!
                    let taunt_secs = 0.60 + actual_secs;
                    self.players[victim].effects.attach_taunt(Some(caster_seat), shot.slot, taunt_secs);
                    events.push(json!({
                        "kind": "crownfall_stun",
                        "control": "taunt",
                        "seat": caster_seat,
                        "victim": vseat,
                        "seconds": taunt_secs,
                        "strength": 0.0,
                        "x": vx,
                        "z": vz,
                    }));
                }
            }
        }
        if champ == HOOKBILL && shot.slot == 2 {
            let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
            self.drop_hook_buoy(shot.owner, shot.rank, vpos, events);
        }
        if champ == NIGHTLYNX && shot.slot == 0 && landed.killed {
            self.players[shot.owner].cooldown[0] = self.players[shot.owner].cooldown[0].min(1.0);
        }
        if in_eclipse && !landed.blocked {
            self.players[shot.owner].cooldown[0] *= 0.5;
        }
        if champ == KETTLESHELL && shot.slot == 0 && !landed.blocked {
            // Amumu-style Boiler Grapple: stun target in place and zip Steampango straight to them!
            let kpos = (self.players[shot.owner].runner.x, self.players[shot.owner].runner.z);
            let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
            let (ox, oz) = (vpos.0 - kpos.0, vpos.1 - kpos.1);
            let gap = ox.hypot(oz).max(0.01);
            let (ux, uz) = (ox / gap, oz / gap);
            let standoff = 1.35f32.min(gap);
            let k_raw = (vpos.0 - ux * standoff, vpos.1 - uz * standoff);
            let k_land = {
                let clamped = self.layout().clamp_bounds(k_raw);
                if self.time >= DRAFT
                    && (self.layout().in_wall(clamped.0, clamped.1, 0.45)
                        || self.point_in_enemy_wall(self.players[shot.owner].team, clamped, 0.45))
                {
                    self.dash_end_for_team(self.players[shot.owner].team, kpos, ox.atan2(oz), (gap - standoff).max(0.0), true)
                } else if self.time >= DRAFT {
                    self.paths.keep_out(clamped, kpos)
                } else {
                    clamped
                }
            };
            let owner_can_move = self.players[shot.owner].in_play()
                && !self.players[shot.owner].effects.cannot_move()
                && !self.players[shot.owner].effects.untouchable();
            self.players[shot.owner].kit.steam = (self.players[shot.owner].kit.steam + 30.0).min(100.0);
            if !landed.killed {
                self.mark(shot.owner, victim, TAG_STEAM, 4.0, 0.0, "steam", events);
            }
            if owner_can_move {
                self.start_dash_travel(shot.owner, 0, kpos, k_land, 0.0, Some(self.players[victim].seat), events);
            }
            events.push(json!({"kind":"pet_arena_blast","seat":self.players[shot.owner].seat,
                "champ":KETTLESHELL,"slot":0,"zone":"steam_grapple",
                "from_x":kpos.0,"from_z":kpos.1,"x":vpos.0,"z":vpos.1,"radius":1.8}));
        }
        if champ == VOLTRAM && shot.slot == 0 && !landed.blocked && !landed.killed {
            self.mark_volt_target(shot.owner, victim, events);
        }
        if champ == ECHOJAY && shot.slot == 3 && !landed.blocked && !landed.killed {
            self.mark(shot.owner, victim, TAG_ECHO, 4.0, 0.0, "echo", events);
        }
        if champ == SNAPJAWS && shot.slot == 1 && !landed.blocked && !landed.killed {
            let seat = self.players[shot.owner].seat;
            self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 1, 3.5, 12.0));
        }
        if champ == GLASSVEIL && shot.slot == 0 && !landed.blocked && !landed.killed {
            let gap = distance(&self.players[shot.owner], &self.players[victim]);
            let pull = 1.6f32.min((gap - 1.0).max(0.0));
            if pull > 0.05 {
                let push_v = (-along.0 * pull / 0.20, -along.1 * pull / 0.20);
                self.apply_control(victim, Some(shot.owner), 0, Control {
                    kind: EffectKind::Knock, seconds: 0.20, strength: pull,
                }, push_v, events);
            }
        }
        // Sno Q (Packed Slag): direct hit shreds 15 Armor/MR for 3.5 s!
        if champ == 6 && shot.slot == 0 && !landed.blocked && !landed.killed {
            let oseat = self.players[shot.owner].seat;
            self.players[victim].effects.apply(Effect::new(
                EffectKind::Shred, Some(oseat), 0, 3.5, 15.0,
            ));
        }
        // Velor W (Ink Trail): Blots enemies struck along the ink skillshot path (setting up E resets)!
        if champ == SLEETJAW && shot.slot == 1 && !landed.blocked && !landed.killed {
            self.mark(shot.owner, victim, TAG_RAKE, 5.0, 0.0, "blot", events);
        }
        if champ == AXLBLOOM && shot.slot == 0 && !landed.blocked {
            let heal = 23.0 + 0.16 * self.players[shot.owner].stats().spell;
            self.heal(shot.owner, heal);
        }
        if champ == SOOTWHISKER && shot.slot == 0 && !landed.blocked && !landed.killed {
            let seat = self.players[shot.owner].seat;
            let acid_dps = (shot.damage * 0.22).max(8.0);
            self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat),
                0, 3.0, 16.0));
            self.players[victim].effects.apply(Effect::new(EffectKind::Burn, Some(seat),
                0, 3.5, acid_dps));
        }
        if champ == SOOTWHISKER && shot.slot == 2 && !landed.blocked && !landed.killed {
            let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
            let owner_team = self.players[shot.owner].team;
            let in_acid = self.zones.iter().any(|z| {
                z.kind == ZoneKind::AcidPool
                    && z.left > 0.0
                    && self.players[z.owner].team == owner_team
                    && (z.x - vx).hypot(z.z - vz) <= z.radius + 0.45
            });
            let poisoned = in_acid
                || self.players[victim].effects.has(EffectKind::Burn)
                || self.players[victim].effects.has(EffectKind::Shred);
            if poisoned {
                self.apply_control(
                    victim,
                    Some(shot.owner),
                    2,
                    Control { kind: EffectKind::Stun, seconds: 1.25, strength: 0.0 },
                    (0.0, 0.0),
                    events,
                );
            }
        }
        if self_popped && !landed.blocked && !landed.killed {
            self.apply_control(victim, Some(shot.owner), 0, Control {
                kind: EffectKind::Slow, seconds: 1.5, strength: 0.30,
            }, (0.0, 0.0), events);
        }
        if champ == MIRETOAD && shot.slot == 0 && !landed.blocked && !landed.killed {
            let gap = distance(&self.players[shot.owner], &self.players[victim]);
            let pull = TONGUE_PULL.min((gap - 1.4).max(0.0));
            if pull > 0.05 {
                let pull_vel = (
                    -along.0 * pull / TONGUE_PULL_SECONDS,
                    -along.1 * pull / TONGUE_PULL_SECONDS,
                );
                self.apply_control(
                    victim,
                    Some(shot.owner),
                    0,
                    Control {
                        kind: EffectKind::Knock,
                        seconds: TONGUE_PULL_SECONDS,
                        strength: pull,
                    },
                    pull_vel,
                    events,
                );
            }
        }
    }
    /// A skillshot or basic-attack projectile reaching the Draft Practice
    /// sparring bot: deals damage and applies stuns, knocks/pulls, and marks.
    fn shot_on_spar(&mut self, shot: &Skillshot, events: &mut Vec<Value>) {
        let owner = &self.players[shot.owner];
        let team = owner.team as usize;
        let speed = shot.vx.hypot(shot.vz).max(0.01);
        let along = (shot.vx / speed, shot.vz / speed);
        if shot.spell_ice_line {
            let caster_pos = (owner.runner.x, owner.runner.z);
            let spar_pos = (self.spar[team].x, self.spar[team].z);
            let (ox, oz) = (caster_pos.0 - spar_pos.0, caster_pos.1 - spar_pos.1);
            let gap = ox.hypot(oz);
            let pull = 3.2f32.min((gap - 0.8).max(0.0));
            let (ux, uz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (-along.0, -along.1) };
            let seat = owner.seat;
            let champ = owner.champ;
            self.damage_spar_bot(team, shot.damage);
            if pull > 0.05 {
                self.knock_spar(shot.owner, ux * pull / 0.35, uz * pull / 0.35, 0.35);
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,
                "slot":7,"zone":"ice_line","x":spar_pos.0,"z":spar_pos.1,"radius":1.0}));
            return;
        }
        let champ = owner.champ;
        let damage = if shot.slot == 4 {
            owner.stats().attack
        } else if champ == LOOMMOTH && shot.slot == 0 {
            let mut d = shot.damage * (1.0 + 1.40 * self.shot_growth(shot));
            let sp = (self.spar[team].x, self.spar[team].z);
            if self.zones.iter().any(|z| z.owner == shot.owner && z.kind == ZoneKind::EclipseNova
                && (z.x - sp.0).hypot(z.z - sp.1) <= z.radius + 0.5) {
                d *= 1.25;
            }
            d
        } else {
            shot.damage
        };
        let gap = (self.spar[team].x - owner.runner.x).hypot(self.spar[team].z - owner.runner.z);
        self.damage_spar_bot(team, damage);
        self.stun_spar(shot.owner, shot.control
            .filter(|control| control.kind == EffectKind::Stun)
            .map_or(0.0, |control| control.seconds), events);
        if let Some(Control { kind: EffectKind::Root, seconds, .. }) = shot.control {
            self.root_spar(shot.owner, seconds);
        }
        if let Some(Control { kind: EffectKind::Silence, seconds, .. }) = shot.control {
            self.silence_spar(shot.owner, seconds);
        }
        if let Some(Control { kind: EffectKind::Slow, seconds, .. }) = shot.control {
            self.slow_spar(shot.owner, seconds);
        }
        if champ == KETTLESHELL && shot.slot == 0 {
            let kpos = (self.players[shot.owner].runner.x, self.players[shot.owner].runner.z);
            let spos = (self.spar[team].x, self.spar[team].z);
            let (ox, oz) = (spos.0 - kpos.0, spos.1 - kpos.1);
            let gap = ox.hypot(oz).max(0.01);
            let (ux, uz) = (ox / gap, oz / gap);
            let standoff = 1.35f32.min(gap);
            let k_land = self.layout().clamp_bounds((spos.0 - ux * standoff, spos.1 - uz * standoff));
            self.players[shot.owner].kit.steam = (self.players[shot.owner].kit.steam + 30.0).min(100.0);
            self.start_dash_travel(shot.owner, 0, kpos, k_land, 0.0, None, events);
            events.push(json!({"kind":"pet_arena_blast","seat":self.players[shot.owner].seat,
                "champ":KETTLESHELL,"slot":0,"zone":"steam_grapple",
                "from_x":kpos.0,"from_z":kpos.1,"x":spos.0,"z":spos.1,"radius":1.8}));
        }
        if shot.slot == 4 {
            if champ == DUSKQUILL {
                let empowered = self.players[shot.owner].kit.empower > 0.0;
                if empowered {
                    self.players[shot.owner].kit.empower = 0.0;
                }
                self.quill_spar(shot.owner, if empowered { 2 } else { 1 });
            } else if champ == FLINTFINCH && self.players[shot.owner].kit.empower > 0.0 {
                self.players[shot.owner].kit.empower = 0.0;
                let from = (self.players[shot.owner].runner.x, self.players[shot.owner].runner.z);
                self.apply_control_spar(shot.owner, ability_spec(FLINTFINCH, 1).control, from, events);
            }
            return;
        }
        match shot.control {
            Some(Control { kind: EffectKind::Knock, seconds, strength }) => {
                if champ == HOOKBILL {
                    if matches!(shot.slot, 0 | 1) {
                        let was_taunted = shot.slot == 0 && self.spar[team].taunt > 0.0;
                        if was_taunted {
                            // W -> Q on a Taunted sparring bot: skip the second pull,
                            // continue the Taunt for +1.25 s, slow, and restore +65 Mana!
                            self.players[shot.owner].kit.spar_hooked = 0.0;
                            self.spar[team].taunt += 1.25;
                            self.spar[team].taunter = Some(shot.owner);
                            self.slow_spar(shot.owner, 2.5);
                            let max_mana = self.players[shot.owner].stats().mana;
                            let caster = &mut self.players[shot.owner];
                            caster.mana = (caster.mana + 65.0).min(max_mana);
                        } else {
                            // First hook (Q or W) pulls 50% of the way; Q -> W finishes 100% to Krakbeard's feet!
                            let already = self.players[shot.owner].kit.spar_hooked > 0.0;
                            let full_pull = (gap - 1.2).max(0.0);
                            let pull = if already { full_pull } else { full_pull * 0.5 };
                            let pull_secs = (pull / 9.5).clamp(0.24, 0.52);
                            if pull > 0.05 {
                                self.knock_spar(
                                    shot.owner,
                                    -along.0 * pull / pull_secs,
                                    -along.1 * pull / pull_secs,
                                    pull_secs,
                                );
                                self.players[shot.owner].kit.hook_busy =
                                    self.players[shot.owner].kit.hook_busy.max(pull_secs);
                            }
                            self.players[shot.owner].kit.spar_hooked = if already { 0.0 } else { 3.5 };
                            if shot.slot == 0 {
                                self.slow_spar(shot.owner, 2.5 + pull_secs);
                            } else if shot.slot == 1 {
                                if self.spar[team].slow > 0.0 {
                                    let stun_secs = ability_spec(HOOKBILL, 1).seconds_at(1, shot.rank) + pull_secs;
                                    self.stun_spar(shot.owner, stun_secs, events);
                                } else {
                                    self.taunt_spar(shot.owner, 0.60 + pull_secs);
                                }
                            }
                        }
                    } else {
                        // E Sea Buoy: small tug toward Hookbill + drop rideable Sea Buoy!
                        let pull = strength.min((gap - 1.2).max(0.0));
                        if pull > 0.05 && seconds > 0.0 {
                            self.knock_spar(
                                shot.owner,
                                -along.0 * pull / seconds,
                                -along.1 * pull / seconds,
                                seconds,
                            );
                            self.players[shot.owner].kit.hook_busy =
                                self.players[shot.owner].kit.hook_busy.max(seconds);
                        }
                        let spos = (self.spar[team].x, self.spar[team].z);
                        self.drop_hook_buoy(shot.owner, shot.rank, spos, events);
                    }
                } else if strength > 0.0 && seconds > 0.0 {
                    self.knock_spar(
                        shot.owner,
                        along.0 * strength / seconds,
                        along.1 * strength / seconds,
                        seconds,
                    );
                }
            }
            _ => {
                if champ == MIRETOAD && shot.slot == 0 {
                    let pull = TONGUE_PULL.min((gap - 1.4).max(0.0));
                    if pull > 0.05 {
                        self.knock_spar(
                            shot.owner,
                            -along.0 * pull / TONGUE_PULL_SECONDS,
                            -along.1 * pull / TONGUE_PULL_SECONDS,
                            TONGUE_PULL_SECONDS,
                        );
                    }
                }
            }
        }
        if champ == TINKERTUSK {
            self.scrap_salvage(shot.owner);
        }
        if champ == 0 {
            self.kindle_spar(shot.owner, KINDLING_SECONDS);
            if shot.slot == 0 && shot.empowered {
                self.burn_spar(shot.owner, 2.0);
            }
        }
        if champ == PRISMINK && shot.slot == 0 {
            self.apply_paint_spar(shot.owner, 1, events);
        }
        if champ == VOLTRAM && shot.slot == 0 {
            self.players[shot.owner].kit.spar_storm_stacks = 1;
        }
        if champ == 2 && shot.slot == 1 {
            self.spar[team].rune_mark = 3.5;
        }
        if shot.slot == 0 && champ == DUSKQUILL {
            self.quill_spar(shot.owner, 1);
        }
        if shot.slot == 0 && champ == NIGHTLYNX {
            self.players[shot.owner].kit.veil_spar = VEIL_MARK_SECONDS;
            self.players[shot.owner].kit.veil_spar_proc = true;
        }
        if champ == SOOTWHISKER && shot.slot == 0 {
            self.burn_spar(shot.owner, 3.5);
        }
        if champ == SLEETJAW && shot.slot == 1 {
            self.players[shot.owner].kit.ink_blot_spar = 5.0;
        }
        if champ == SOOTWHISKER && shot.slot == 2 && self.spar[team].burn > 0.0 {
            self.stun_spar(shot.owner, 1.25, events);
        }
        self.shot_follow(shot, None, events);
    }
    pub(super) fn shot_growth(&self, shot: &Skillshot) -> f32 {
        if shot.slot == 0 && self.players[shot.owner].champ == LOOMMOTH {
            return (shot.travelled / 13.0).clamp(0.0, 1.0);
        }
        0.0
    }
    /// Secondary effects when an ability skillshot impacts (Tinkertusk Q bounce,
    /// Rumblehorn Q boulder splash, Rimebull Q glacier shatter).
    fn shot_follow(&mut self, shot: &Skillshot, primary: Option<Struck>, events: &mut Vec<Value>) {
        if shot.spell_ice_line { return; }
        let owner = shot.owner;
        let champ = self.players[owner].champ;
        let seat = self.players[owner].seat;
        let at = (shot.x, shot.z);
        let skip = primary.unwrap_or(Struck::Pet(u32::MAX));
        if champ == RIMEBULL && shot.slot == 0 {
            let team = self.players[owner].team;
            let blast = ability_spec(RIMEBULL, 0).blast;
            let splash_dmg = shot.damage * 0.65;
            for victim in self.champions_near(team, true, at, blast) {
                if primary != Some(Struck::Champion(victim)) {
                    self.ability_strike(owner, victim, 0, splash_dmg, shot.control, (0.0, 0.0), events);
                }
            }
            if self.time >= DRAFT {
                for minion in 0..self.minions.len() {
                    let m = &self.minions[minion];
                    if m.team != team && m.hp > 0.0 && primary != Some(Struck::Pet(m.id))
                        && (m.x - at.0).hypot(m.z - at.1) < blast {
                        if !self.damage_pet(minion, splash_dmg, Some(owner), events) {
                            self.control_pet(minion, shot.control);
                        }
                    }
                }
            } else {
                let spar = &self.spar[team as usize];
                if primary.is_some() && (spar.x - at.0).hypot(spar.z - at.1) < blast {
                    self.damage_spar_bot(team as usize, splash_dmg);
                    self.apply_control_spar(owner, shot.control, at, events);
                }
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RIMEBULL,"slot":0,
                "zone":"glacier_toss","x":at.0,"z":at.1,"radius":blast}));
        }
        if champ == 0 && shot.slot == 0 && shot.empowered {
            let team = self.players[owner].team;
            for victim in self.champions_near(team, true, at, 2.2) {
                if primary != Some(Struck::Champion(victim)) {
                    self.ability_strike(owner, victim, 0, shot.damage, None, (0.0, 0.0), events);
                }
            }
            if self.time >= DRAFT {
                for minion in 0..self.minions.len() {
                    let m = &self.minions[minion];
                    if m.team != team && m.hp > 0.0 && primary != Some(Struck::Pet(m.id))
                        && (m.x - at.0).hypot(m.z - at.1) < 2.2 {
                        self.damage_pet(minion, shot.damage, Some(owner), events);
                    }
                }
            } else {
                let spar = &self.spar[team as usize];
                if primary.is_some() && (spar.x - at.0).hypot(spar.z - at.1) < 2.2 {
                    self.damage_spar_bot(team as usize, shot.damage);
                }
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":0,
                "slot":0,"zone":"flare_orb","x":at.0,"z":at.1,"radius":2.2}));
        } else if champ == TINKERTUSK && shot.slot == 0 {
            for unit in self.others_near(owner, skip, at, 4.2, 2) {
                self.splash(owner, unit, shot.damage * 0.48, DamageType::Physical, events);
            }
        } else if champ == 6 && shot.slot == 0 {
            // Sno Q (Packed Slag): AoE frost+physical explosion, 35% Slow, 15 Armor shred, and drops a collectible Snow Pile!
            let team = self.players[owner].team;
            let blast = ability_spec(6, 0).blast;
            for unit in self.others_near(owner, skip, at, blast, 8) {
                self.splash(owner, unit, shot.damage * 0.65, DamageType::Magic, events);
                if let Struck::Champion(victim) = unit {
                    self.players[victim].effects.apply(Effect::new(
                        EffectKind::Slow, Some(seat), 0, 1.8, 0.35,
                    ));
                    self.players[victim].effects.apply(Effect::new(
                        EffectKind::Shred, Some(seat), 0, 3.5, 15.0,
                    ));
                }
            }
            if self.time < DRAFT && primary.is_some() {
                let spar = &self.spar[team as usize];
                if (spar.x - at.0).hypot(spar.z - at.1) < blast {
                    self.damage_spar_bot(team as usize, shot.damage * 0.65);
                }
            }
            let piles: Vec<u32> = self.zones.iter()
                .filter(|z| z.owner == owner && z.kind == ZoneKind::SnowPile)
                .map(|z| z.id)
                .collect();
            if piles.len() >= 4 {
                let oldest = piles[0];
                self.zones.retain(|z| z.id != oldest);
            }
            let drop_at = self.layout().clamp_bounds(at);
            self.add_zone(owner, ZoneKind::SnowPile, drop_at, 1.35, 0.0, 12.0, 0.0);
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":6,
                "slot":0,"zone":"packed_slag","x":at.0,"z":at.1,"radius":blast}));
        } else if champ == RUMBLEHORN && shot.slot == 1 {
            // Marrow W (Fetch!): embed detachable rib-bone in enemy champion, spar bot, or ground for 4.5 s.
            let kit = &mut self.players[owner].kit;
            kit.fetch_left = 4.5;
            kit.fetch_pos = Some(at);
            match primary {
                Some(Struck::Champion(victim)) => {
                    kit.fetch_target = Some(victim);
                    kit.fetch_spar = false;
                }
                None => {
                    kit.fetch_target = None;
                    kit.fetch_spar = true;
                }
                Some(Struck::Pet(_)) => {
                    kit.fetch_target = None;
                    kit.fetch_spar = false;
                }
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                "slot":1,"zone":"fetch_embed","x":at.0,"z":at.1,"radius":1.4}));
        } else if champ == SOOTWHISKER && shot.slot == 0 {
            self.add_active_zone(owner, ZoneKind::AcidPool, at, 2.8, 4.5, shot.damage);
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTWHISKER,
                "slot":0,"zone":"acid_pool","x":at.0,"z":at.1,"radius":2.8}));
        } else if champ == KETTLESHELL && shot.slot == 0 {
            // Amumu-style Boiler Grapple onto a minion/monster: zip straight to the struck minion!
            if let Struck::Pet(_) = skip {
                let kpos = (self.players[owner].runner.x, self.players[owner].runner.z);
                let (ox, oz) = (at.0 - kpos.0, at.1 - kpos.1);
                let gap = ox.hypot(oz).max(0.01);
                let (ux, uz) = (ox / gap, oz / gap);
                let standoff = 1.15f32.min(gap);
                let raw = (at.0 - ux * standoff, at.1 - uz * standoff);
                let clamped = self.layout().clamp_bounds(raw);
                let k_land = if self.time >= DRAFT
                    && (self.layout().in_wall(clamped.0, clamped.1, 0.45)
                        || self.point_in_enemy_wall(self.players[owner].team, clamped, 0.45))
                {
                    self.dash_end_for_team(self.players[owner].team, kpos, ox.atan2(oz), (gap - standoff).max(0.0), true)
                } else if self.time >= DRAFT {
                    self.paths.keep_out(clamped, kpos)
                } else {
                    clamped
                };
                self.players[owner].kit.steam = (self.players[owner].kit.steam + 20.0).min(100.0);
                if self.players[owner].in_play()
                    && !self.players[owner].effects.cannot_move()
                    && !self.players[owner].effects.untouchable()
                {
                    self.start_dash_travel(owner, 0, kpos, k_land, 0.0, None, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,
                    "champ":KETTLESHELL,"slot":0,"zone":"steam_grapple",
                    "from_x":kpos.0,"from_z":kpos.1,"x":at.0,"z":at.1,"radius":1.6}));
            }
        } else if champ == PEBBLEPOP && shot.slot == 0 {
            let first_killed = match primary {
                Some(Struck::Champion(victim)) => !self.players[victim].in_play(),
                Some(Struck::Pet(pet_id)) => !self.minions.iter().any(|m| m.id == pet_id && m.hp > 0.0),
                None => false,
            };
            let max_bounces: usize = if first_killed { 3 } else { 1 };
            let mut visited: Vec<Struck> = Vec::with_capacity(4);
            if let Some(p) = primary {
                visited.push(p);
            }
            let team = self.players[owner].team;
            let mut chain: Vec<(Struck, (f32, f32))> = Vec::with_capacity(max_bounces);
            let mut cur = at;
            for step in 0..max_bounces {
                let is_final_slot = step + 1 == max_bounces;
                let radius = if is_final_slot {
                    if first_killed { 6.4 } else { 5.6 }
                } else {
                    5.6
                };
                let mut champs: Vec<(Struck, (f32, f32), f32)> = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(idx, p)| {
                        p.team != team
                            && p.in_play()
                            && !visited.contains(&Struck::Champion(*idx))
                            && !self.hidden_from(owner, *idx)
                    })
                    .map(|(idx, p)| {
                        let pos = (p.runner.x, p.runner.z);
                        (Struck::Champion(idx), pos, (pos.0 - cur.0).hypot(pos.1 - cur.1))
                    })
                    .filter(|(_, _, d)| *d <= radius)
                    .collect();
                champs.sort_by(|a, b| a.2.total_cmp(&b.2));

                let mut pets: Vec<(Struck, (f32, f32), f32)> = self
                    .minions
                    .iter()
                    .filter(|m| {
                        m.team != team
                            && m.hp > 0.0
                            && !visited.contains(&Struck::Pet(m.id))
                            && m.camp
                                .is_none_or(|(camp, _)| self.camps[usize::from(camp)].target.is_some())
                    })
                    .map(|m| {
                        let pos = (m.x, m.z);
                        (Struck::Pet(m.id), pos, (pos.0 - cur.0).hypot(pos.1 - cur.1))
                    })
                    .filter(|(_, _, d)| *d <= radius)
                    .collect();
                pets.sort_by(|a, b| a.2.total_cmp(&b.2));

                // Final bounce prioritizes champions in range; intermediate bounces prefer pets when
                // a champion is also available later so the empowered final hit lands on a champion.
                let next = if is_final_slot {
                    champs.first().or_else(|| pets.first()).copied()
                } else if !pets.is_empty() && (!champs.is_empty() || pets.len() >= 2) {
                    pets.first().copied()
                } else {
                    match (champs.first(), pets.first()) {
                        (Some(c), Some(p)) => Some(if c.2 <= p.2 { *c } else { *p }),
                        (Some(c), None) => Some(*c),
                        (None, Some(p)) => Some(*p),
                        (None, None) => None,
                    }
                };
                let Some((unit, pos, _)) = next else {
                    break;
                };
                visited.push(unit);
                chain.push((unit, pos));
                cur = pos;
            }
            let mut from_pos = at;
            let total_bounces = chain.len();
            for (i, (unit, pos)) in chain.into_iter().enumerate() {
                let is_last = i + 1 == total_bounces;
                let (dmg, dmg_type, is_true) = if first_killed && is_last {
                    (shot.damage * 1.45, DamageType::True, true)
                } else if !first_killed && is_last {
                    (shot.damage * 1.15, DamageType::Physical, false)
                } else if i == 0 {
                    (shot.damage * 0.90, DamageType::Physical, false)
                } else {
                    (shot.damage * 1.05, DamageType::Physical, false)
                };
                self.splash(owner, unit, dmg, dmg_type, events);
                events.push(json!({
                    "kind": "crownfall_skip_stone",
                    "seat": seat,
                    "champ": PEBBLEPOP,
                    "slot": 0,
                    "from_x": from_pos.0,
                    "from_z": from_pos.1,
                    "x": pos.0,
                    "z": pos.1,
                    "bounce": i + 1,
                    "total_bounces": total_bounces,
                    "final_hit": is_last,
                    "true_damage": is_true,
                }));
                from_pos = pos;
            }
        } else if champ == PRISMINK && shot.slot == 0 {
            let (px, pz) = self.layout().clamp_bounds(at);
            let pid = self.add_zone(owner, ZoneKind::PaintPool, (px, pz), PAINT_POOL_RADIUS, 0.0, PAINT_POOL_SECONDS, 0.0);
            if let Some(pz_zone) = self.zones.iter_mut().find(|z| z.id == pid) {
                pz_zone.superheat_ticks = 1; // Cyan pool
            }
        } else if champ == VOLTRAM && shot.slot == 0 {
            self.spawn_arc_node(owner, at, events);
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":VOLTRAM,
                "slot":0,"zone":"forked_bolt","x":at.0,"z":at.1,"radius":1.8}));
        } else if champ == SOOTBARREL && shot.slot == 3 {
            // Gordie R Recast (Overtime One-Timer Puck): explodes in a 3.4u glacial shockwave STUNNING foes for 1.0s!
            let stun_ctrl = Some(Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 });
            self.hit_circle(owner, 3, at, 3.4, shot.damage * 0.45, stun_ctrl, events);
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                "slot":3,"zone":"overtime_onetimer","x":at.0,"z":at.1,"radius":3.4}));
        } else if champ == SOOTBARREL && shot.slot == 0 {
            // Gordie Q (Slap Shot): high-velocity ice puck impact!
            // If empowered (One-Timer / Power Play), shatters into a cone of ice shards behind impact!
            let yaw = shot.vx.atan2(shot.vz);
            if shot.empowered {
                let cone_cos = (52.0f32.to_radians() * 0.5).cos();
                let shard_dmg = shot.damage * 0.45;
                let (dx, dz) = direction(yaw);
                let team = self.players[owner].team;
                let hits: Vec<usize> = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable() && {
                        let rx = p.runner.x - at.0;
                        let rz = p.runner.z - at.1;
                        let d = rx.hypot(rz);
                        d > 0.1 && d <= 4.5 && (rx * dx + rz * dz) / d >= cone_cos
                    })
                    .map(|(i, _)| i).collect();
                for v in hits {
                    self.ability_strike(owner, v, 0, shard_dmg,
                        Some(Control { kind: EffectKind::Slow, seconds: 1.5, strength: 0.35 }),
                        (0.0, 0.0), events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                    "slot":0,"zone":"slap_shot_shatter","x":at.0,"z":at.1,"radius":4.2}));
            } else {
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                    "slot":0,"zone":"slap_shot","x":at.0,"z":at.1,"radius":2.2}));
            }
        }
    }
    /// Cast Line touching an ally: Hookbill is reeled to them and both are
    /// shielded.
    fn reel_to_ally(&mut self, shot: &Skillshot, ally: usize, events: &mut Vec<Value>) {
        let owner = shot.owner;
        let spec = ability_spec(HOOKBILL, 0);
        let caster = self.players[owner].stats();
        let from = (self.players[owner].runner.x, self.players[owner].runner.z);
        let to = (self.players[ally].runner.x, self.players[ally].runner.z);
        let gap = (to.0 - from.0).hypot(to.1 - from.1);
        if gap > 1.4 && !self.players[owner].effects.cannot_move()
            && self.players[owner].in_play() {
            let share = (gap - 1.2) / gap;
            let raw_land = (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
            let out = if self.time >= DRAFT && self.layout().in_wall(raw_land.0, raw_land.1, 0.45) {
                self.layout().walk_target(raw_land)
            } else {
                raw_land
            };
            let landing = self.paths.keep_out(out, from);
            self.cancel_attack(owner);
            let p = &mut self.players[owner];
            p.kit.travel = None;
            if matches!(p.orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                p.orders.current = None;
            }
            p.runner.x = landing.0;
            p.runner.z = landing.1;
            events.push(json!({"kind":"pet_arena_dash","seat":p.seat,"champ":HOOKBILL,
                "slot":0,"x":from.0,"z":from.1,"target_x":landing.0,"target_z":landing.1}));
        }
        for wearer in [owner, ally] {
            let amount = spec.shield_at(0, shot.rank, &caster,
                self.players[wearer].stats().health);
            self.kit_shield(owner, wearer, amount, spec.shield_seconds, 0, events);
        }
    }
    /// True while Hookbill's single physical right-arm pirate hook is out in flight,
    /// latched pulling a champion/spar/ally back, or finishing its retract snap-back.
    pub(super) fn hookbill_hook_out(&self, index: usize) -> bool {
        let p = &self.players[index];
        if p.champ != HOOKBILL {
            return false;
        }
        if p.kit.hook_busy > 0.0 {
            return true;
        }
        if self.skillshots.iter().any(|s| {
            s.owner == index && !s.spell_ice_line && matches!(s.slot, 0 | 1 | 2)
        }) {
            return true;
        }
        let seat = p.seat;
        self.players.iter().enumerate().any(|(i, other)| {
            i != index
                && other.in_play()
                && other.effects.rows().iter().any(|row| {
                    row.kind == EffectKind::Knock
                        && row.source == Some(seat)
                        && matches!(row.tag, 0 | 1 | 2)
                        && row.left > 0.0
                })
        })
    }
    /// Hookbill E (Sea Buoy): shields Hookbill and nearby allies around `at`,
    /// and drops a 4.5s rideable Sea Buoy zone (`ZoneKind::HookBuoy`) that
    /// automatically reels any ally who touches it straight back to Hookbill.
    pub(super) fn drop_hook_buoy(&mut self, owner: usize, rank: u8, at: (f32, f32), events: &mut Vec<Value>) {
        let spec = ability_spec(HOOKBILL, 2);
        let caster = self.players[owner].stats();
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let (bx, bz) = self.layout().clamp_bounds(at);
        let secs = spec.seconds_at(2, rank);
        self.zones.retain(|z| !(z.owner == owner && z.kind == ZoneKind::HookBuoy));
        let zid = self.add_active_zone(owner, ZoneKind::HookBuoy, (bx, bz), 2.2, secs, 0.0);
        if let Some(z) = self.zones.iter_mut().find(|z| z.id == zid) {
            z.rank = rank;
        }
        // Grant Sea Buoy shield to Hookbill and any allied champion near the drop.
        let mut shield_targets = vec![owner];
        for ally in 0..self.players.len() {
            if ally != owner
                && self.players[ally].team == team
                && self.players[ally].in_play()
                && (self.players[ally].runner.x - bx).hypot(self.players[ally].runner.z - bz) <= 3.2
            {
                shield_targets.push(ally);
            }
        }
        for wearer in shield_targets {
            let amount = spec.shield_at(2, rank, &caster, self.players[wearer].stats().health);
            self.kit_shield(owner, wearer, amount, spec.shield_seconds, 2, events);
        }
        events.push(json!({
            "kind": "pet_arena_blast",
            "seat": seat,
            "champ": HOOKBILL,
            "slot": 2,
            "zone": "hook_buoy",
            "x": bx,
            "z": bz,
            "radius": 2.2,
        }));
    }
    /// Hookbill E direct ally hit OR ally riding a dropped Sea Buoy: shields both
    /// Hookbill and the ally, and smoothly pulls the ally straight back to Hookbill!
    pub(super) fn reel_ally_to_hookbill(&mut self, owner: usize, ally: usize, rank: u8, events: &mut Vec<Value>) {
        let spec = ability_spec(HOOKBILL, 2);
        let caster = self.players[owner].stats();
        let from = (self.players[ally].runner.x, self.players[ally].runner.z);
        let to = (self.players[owner].runner.x, self.players[owner].runner.z);
        let gap = (to.0 - from.0).hypot(to.1 - from.1);
        for wearer in [owner, ally] {
            let amount = spec.shield_at(2, rank, &caster, self.players[wearer].stats().health);
            self.kit_shield(owner, wearer, amount, spec.shield_seconds, 2, events);
        }
        if gap > 1.4 && !self.players[ally].effects.cannot_move() && self.players[ally].in_play() {
            let share = (gap - 1.2) / gap;
            let raw_land = (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
            let out = if self.time >= DRAFT && self.layout().in_wall(raw_land.0, raw_land.1, 0.45) {
                self.layout().walk_target(raw_land)
            } else {
                raw_land
            };
            let landing = self.paths.keep_out(out, from);
            self.start_dash_travel(ally, 2, from, landing, 0.0, None, events);
            let ride_secs = self.players[ally].kit.travel.map_or(0.24, |t| t.left);
            self.players[owner].kit.hook_busy = self.players[owner].kit.hook_busy.max(ride_secs);
            let target_seat = self.players[ally].seat;
            events.push(json!({
                "kind": "pet_arena_support",
                "seat": self.players[owner].seat,
                "target": target_seat,
                "effect": "buoy_ride",
                "healed": 0.0,
                "shielded": spec.shield_at(2, rank, &caster, self.players[ally].stats().health),
                "x": landing.0,
                "z": landing.1,
            }));
        }
    }
    pub(super) fn step_skillshots(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        self.catch_deferred = true;
        let mut active = Vec::new();
        for mut shot in std::mem::take(&mut self.skillshots) {
            if let Some((crab, ox, oz)) = shot.caught_by {
                // Suspended mid-air inside Bunkercrab's Prism Shell dome: orbit gently until released.
                if crab < self.players.len()
                    && self.zones.iter().any(|z| z.owner == crab && z.kind == ZoneKind::PrismCatch)
                {
                    let angle = dt * 1.4;
                    let (c, s) = (angle.cos(), angle.sin());
                    let nox = ox * c - oz * s;
                    let noz = ox * s + oz * c;
                    shot.caught_by = Some((crab, nox, noz));
                    shot.x = self.players[crab].runner.x + nox;
                    shot.z = self.players[crab].runner.z + noz;
                    active.push(shot);
                    continue;
                } else {
                    shot.caught_by = None;
                }
            }
            let shot_dt = dt * self.enemy_time_scale_at(self.players[shot.owner].team, (shot.x, shot.z));
            if shot.bobber.is_some() {
                if self.step_bobber(&mut shot, shot_dt, events) { active.push(shot); }
                continue;
            }
            let speed = shot.vx.hypot(shot.vz);
            let distance = (speed * shot_dt).min(shot.remaining);
            let steps = (distance / 0.35).ceil().max(1.0) as usize;
            let mut hit = false;
            let mut hit_wall = false;
            for _ in 0..steps {
                if let Some(lock) = shot.lock {
                    // A locked shot follows a target it can see. One that
                    // slips out of sight is chased to where it was last
                    // seen, and the shot is lost there unless it shows again.
                    let team = self.players[shot.owner].team;
                    let target = match lock {
                        ShotLock::Champion(seat) => self.players.iter().enumerate().find(|(_, p)|
                            p.seat == seat && p.respawn <= 0.0 && p.selected && !p.busy)
                            .map(|(index, p)| ((p.runner.x,p.runner.z),
                                !self.hidden_from(shot.owner, index))),
                        ShotLock::Minion(id) => self.minions.iter().find(|m| m.id == id && m.hp > 0.0)
                            .map(|m| ((m.x,m.z), self.time < DRAFT
                                || self.point_visible_to_team(team, m.x, m.z))),
                        ShotLock::Spar(team) => Some(((self.spar[team].x,self.spar[team].z), true)),
                        ShotLock::Tower(index) => self.towers.get(index)
                            .filter(|tower| tower.hp > 0.0 && self.tower_open(index))
                            .map(|tower| ((tower.x,tower.z), true)),
                        ShotLock::Crown => self.crown_open(team as usize)
                            .then_some((self.layout().crowns[1-team as usize], true)),
                        ShotLock::Beacon(id) => self.beacons.iter().find(|b| b.id == id)
                            .map(|b| ((b.x, b.z), true)),
                        ShotLock::Turret(id) => self.zones.iter()
                            .find(|z| z.id == id && z.is_targetable_zone())
                            .map(|z| ((z.x, z.z), true)),
                    };
                    let Some((at, visible)) = target else { shot.remaining = 0.0; break };
                    if visible { shot.seen = at; }
                    let (tx,tz) = shot.seen;
                    if !visible && (tx-shot.x).hypot(tz-shot.z) < 0.4 {
                        shot.remaining = 0.0;
                        break;
                    }
                    let yaw = (tx-shot.x).atan2(tz-shot.z);
                    let (dx,dz) = direction(yaw);
                    shot.vx = dx * speed;
                    shot.vz = dz * speed;
                }
                let prev_pos = (shot.x, shot.z);
                let step_dist = distance / steps as f32;
                let cur_speed = shot.vx.hypot(shot.vz).max(0.01);
                if shot.lock.is_none() && self.weather.kind == WeatherKind::Whiteout {
                    let drift = WEATHER_WIND_SHOT_DRIFT * (step_dist / cur_speed);
                    shot.vx += self.weather.wind.0 * drift * 2.0;
                    shot.vz += self.weather.wind.1 * drift * 2.0;
                    let ns = shot.vx.hypot(shot.vz).max(0.01);
                    shot.vx = shot.vx / ns * cur_speed;
                    shot.vz = shot.vz / ns * cur_speed;
                }
                shot.x += shot.vx / cur_speed * step_dist;
                shot.z += shot.vz / cur_speed * step_dist;
                shot.remaining -= step_dist;
                shot.travelled += step_dist;
                let shot_team = self.players[shot.owner].team;
                // Bunkercrab R (Prism Shell): catch and freeze incoming enemy projectiles mid-air!
                if let Some((crab, cx, cz)) = self.zones.iter()
                    .find(|z| z.kind == ZoneKind::PrismCatch
                        && self.players[z.owner].team != shot_team
                        && (shot.x - z.x).hypot(shot.z - z.z) <= z.radius + shot.radius)
                    .map(|z| (z.owner, z.x, z.z))
                {
                    let (mut ox, mut oz) = (shot.x - cx, shot.z - cz);
                    let d = ox.hypot(oz).max(0.01);
                    let ring = d.clamp(1.2, 3.0);
                    ox = ox / d * ring;
                    oz = oz / d * ring;
                    shot.caught_by = Some((crab, ox, oz));
                    shot.lock = None;
                    shot.deflected = true;
                    shot.x = cx + ox;
                    shot.z = cz + oz;
                    events.push(json!({"kind":"crownfall_catch_shot","seat":self.players[crab].seat,
                        "x":shot.x,"z":shot.z}));
                    break;
                }
                // Quirkybill R (Wormhole Gate): warp linear projectiles through paired portals,
                // exiting along the destination portal's placed exit direction!
                if !shot.portal_warped && shot.lock.is_none() {
                    if let Some((from_p, to_p, exit_yaw, exit_rad)) = self.zones.iter()
                        .find(|z| z.kind == ZoneKind::WormholePortal
                            && (z.end.0 - z.x).hypot(z.end.1 - z.z) >= 2.0
                            && (shot.x - z.x).hypot(shot.z - z.z) <= z.radius + shot.radius)
                        .map(|z| {
                            let exit_z = self.zones.iter().find(|o| {
                                o.kind == ZoneKind::WormholePortal && o.owner == z.owner && o.id != z.id
                            });
                            let exit_yaw = exit_z.map_or(z.travelled, |o| o.travelled);
                            let exit_rad = exit_z.map_or(z.radius, |o| o.radius);
                            ((z.x, z.z), z.end, exit_yaw, exit_rad)
                        })
                    {
                        let (ex, ez) = direction(exit_yaw);
                        shot.x = to_p.0 + ex * (exit_rad * 0.5 + 0.35);
                        shot.z = to_p.1 + ez * (exit_rad * 0.5 + 0.35);
                        shot.vx = ex * cur_speed;
                        shot.vz = ez * cur_speed;
                        shot.remaining = shot.remaining.max(5.0);
                        shot.portal_warped = true;
                        shot.empowered = true;
                        events.push(json!({"kind":"crownfall_portal_warp","shot_id":shot.id,
                            "from_x":from_p.0,"from_z":from_p.1,"to_x":shot.x,"to_z":shot.z}));
                    }
                }
                // Spitjet R (Prism Mirror): bounce shots with bounces > 0 off angled crystal mirrors (+25% dmg/bounce)!
                if shot.bounces > 0 && shot.lock.is_none() {
                    if let Some((mx, mz, myaw)) = self.zones.iter()
                        .find(|z| z.kind == ZoneKind::PrismMirror
                            && (shot.x - z.x).hypot(shot.z - z.z) <= z.radius + shot.radius)
                        .map(|z| (z.x, z.z, z.travelled))
                    {
                        let (nx, nz) = direction(myaw);
                        let dot = shot.vx * nx + shot.vz * nz;
                        shot.vx -= 2.0 * dot * nx;
                        shot.vz -= 2.0 * dot * nz;
                        let ns = shot.vx.hypot(shot.vz).max(0.01);
                        shot.x = mx + shot.vx / ns * 1.4;
                        shot.z = mz + shot.vz / ns * 1.4;
                        shot.bounces -= 1;
                        shot.ricocheted = true;
                        shot.damage *= 1.25;
                        shot.remaining = shot.remaining.max(8.0);
                        shot.hit_champs.clear();
                        events.push(json!({"kind":"crownfall_ricochet","seat":self.players[shot.owner].seat,
                            "x":mx,"z":mz}));
                    }
                }
                // Barnaby (Rift Pinballer): Kinetic Spheres rebound off Spring Bumpers, Dual-Flipper
                // Barriers, terrain walls, and arena edges, gaining +20% speed & +10% damage per bounce!
                if !shot.spell_ice_line && self.players[shot.owner].champ == KESTREL
                    && matches!(shot.slot, 0 | 3) && shot.lock.is_none()
                {
                    let owner = shot.owner;
                    let oseat = self.players[owner].seat;
                    let oteam = self.players[owner].team;
                    // 1. Check Spring Bumper ricochet (supercharged speed + bounded damage + once-per-orb AoE pop!)
                    if shot.bounces > 0 {
                    if let Some((bx, bz, brad, braw, brank)) = self.zones.iter()
                        .find(|z| z.owner == owner && z.kind == ZoneKind::SpringBumper && z.left > 0.0
                            && (shot.x - z.x).hypot(shot.z - z.z) <= z.radius + shot.radius + 0.25)
                        .map(|z| (z.x, z.z, z.radius, z.raw, z.rank))
                    {
                        // Aim pinball bank shot toward nearest enemy within 10.5u if available, else radial bounce!
                        let aim_enemy = self.players.iter().enumerate()
                            .filter(|(i, p)| p.team != oteam && p.in_play() && !p.effects.untouchable()
                                && !self.hidden_from(owner, *i)
                                && (p.runner.x - bx).hypot(p.runner.z - bz) <= 10.5)
                            .min_by(|a, b| (a.1.runner.x - bx).hypot(a.1.runner.z - bz)
                                .total_cmp(&(b.1.runner.x - bx).hypot(b.1.runner.z - bz)))
                            .map(|(_, p)| (p.runner.x - bx, p.runner.z - bz))
                            .or_else(|| (self.time < DRAFT).then(|| {
                                let sp = &self.spar[oteam as usize];
                                ((sp.x - bx).hypot(sp.z - bz) <= 10.5).then_some((sp.x - bx, sp.z - bz))
                            }).flatten());
                        let (ox, oz) = aim_enemy.unwrap_or((shot.x - bx, shot.z - bz));
                        let od = ox.hypot(oz).max(0.01);
                        let (ux, uz) = (ox / od, oz / od);
                        let new_spd = (shot.vx.hypot(shot.vz) * 1.25).clamp(24.0, 34.0);
                        shot.vx = ux * new_spd;
                        shot.vz = uz * new_spd;
                        shot.x = bx + ux * (brad + shot.radius + 0.55);
                        shot.z = bz + uz * (brad + shot.radius + 0.55);
                        let first_pop = !shot.ricocheted;
                        shot.ricocheted = true;
                        shot.bounces = shot.bounces.saturating_sub(1);
                        let dmg_cap = 260.0 + 30.0 * f32::from(self.players[owner].level);
                        shot.damage = (shot.damage * 1.06).min(dmg_cap);
                        shot.remaining = shot.remaining.min(8.0);
                        shot.hit_champs.clear();
                        shot.hit_pets.clear();
                        shot.hit_spar = false;
                        // Explosive AoE burst around Bumper + Shield on Barnaby (at most once per sphere!).
                        if first_pop {
                            self.hit_circle(owner, 1, (bx, bz), 2.8, braw * 0.55, None, events);
                            let w_spec = ability_spec(KESTREL, 1);
                            let stats = self.players[owner].stats();
                            let sh = w_spec.shield_at(1, brank, &stats, stats.health) * 0.45;
                            self.support_shield(owner, owner, sh, w_spec.shield_seconds, 1);
                            events.push(json!({"kind":"pet_arena_blast","seat":oseat,"champ":KESTREL,
                                "slot":1,"zone":"bumper_pop","x":bx,"z":bz,"radius":2.8}));
                        }
                        events.push(json!({"kind":"crownfall_ricochet","seat":oseat,"champ":KESTREL,
                            "slot":shot.slot,"id":shot.id,"x":bx,"z":bz,
                            "yaw":shot.vx.atan2(shot.vz),"bumper":true}));
                    } else if shot.bounces > 0 {
                        // 2. Check Dual-Flipper Barrier (`PlayerWall`), terrain wall, or arena outer bounds!
                        let mut bounce_n: Option<(f32, f32)> = None;
                        // Any PlayerWall (including Barnaby's own Dual-Flipper Barrier!)
                        for w in &self.walls {
                            if w.left > 0.0
                                && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), (shot.x, shot.z))
                                    <= w.half_thick + shot.radius * 0.65
                            {
                                let (wx, wz) = (w.x1 - w.x0, w.z1 - w.z0);
                                let wl = wx.hypot(wz).max(0.01);
                                let (mut nx, mut nz) = (-wz / wl, wx / wl);
                                if shot.vx * nx + shot.vz * nz > 0.0 {
                                    nx = -nx;
                                    nz = -nz;
                                }
                                bounce_n = Some((nx, nz));
                                break;
                            }
                        }
                        if bounce_n.is_none() && self.time >= DRAFT {
                            if let Some(wt) = self.ray_wall_t(shot_team, prev_pos, (shot.x, shot.z)) {
                                let wx = prev_pos.0 + (shot.x - prev_pos.0) * wt;
                                let wz = prev_pos.1 + (shot.z - prev_pos.1) * wt;
                                bounce_n = Some(self.wall_bounce_normal(shot_team, prev_pos, (wx, wz)));
                            }
                        }
                        if bounce_n.is_none() && self.time < DRAFT {
                            // Also rebound cleanly off the Draft Practice ring so pinball bounces show in practice!
                            let layout = self.layout();
                            let (cx, cz, hx, hz) = if self.map.is_yule_valley() {
                                (layout.rift_pos.0, layout.rift_pos.1, 10.6, 10.6)
                            } else if self.map == MapKind::CrownTrain {
                                (if oteam == 0 { -62.0 } else { 62.0 }, 0.0, 10.6, 11.6)
                            } else if self.short {
                                (if oteam == 0 { -54.0 } else { 54.0 }, 0.0, 10.6, 9.6)
                            } else {
                                (if oteam == 0 { -36.0 } else { 36.0 }, 0.0, 8.6, 8.6)
                            };
                            if shot.x < cx - hx && shot.vx < 0.0 { bounce_n = Some((1.0, 0.0)); }
                            else if shot.x > cx + hx && shot.vx > 0.0 { bounce_n = Some((-1.0, 0.0)); }
                            else if shot.z < cz - hz && shot.vz < 0.0 { bounce_n = Some((0.0, 1.0)); }
                            else if shot.z > cz + hz && shot.vz > 0.0 { bounce_n = Some((0.0, -1.0)); }
                        }
                        if bounce_n.is_none() {
                            let layout = self.layout();
                            let clamped = layout.clamp_bounds((shot.x, shot.z));
                            let (cx, cz) = (clamped.0 - shot.x, clamped.1 - shot.z);
                            let cd = cx.hypot(cz);
                            if cd > 0.05 {
                                let (nx, nz) = (cx / cd, cz / cd);
                                if shot.vx * nx + shot.vz * nz < 0.0 {
                                    bounce_n = Some((nx, nz));
                                }
                            }
                        }
                        if let Some((nx, nz)) = bounce_n {
                            let dot = shot.vx * nx + shot.vz * nz;
                            shot.vx -= 2.0 * dot * nx;
                            shot.vz -= 2.0 * dot * nz;
                            let spd = shot.vx.hypot(shot.vz).max(0.01);
                            let boosted = (spd * 1.20).min(36.0);
                            shot.vx = shot.vx / spd * boosted;
                            shot.vz = shot.vz / spd * boosted;
                            shot.x = prev_pos.0 + nx * 0.35;
                            shot.z = prev_pos.1 + nz * 0.35;
                            shot.bounces -= 1;
                            shot.ricocheted = true;
                            let dmg_cap = 260.0 + 30.0 * f32::from(self.players[owner].level);
                            shot.damage = (shot.damage * 1.08).min(dmg_cap);
                            shot.remaining = (shot.remaining + 4.0).min(12.0);
                            shot.hit_champs.clear();
                            shot.hit_pets.clear();
                            shot.hit_spar = false;
                            events.push(json!({"kind":"crownfall_ricochet","seat":oseat,"champ":KESTREL,
                                "slot":shot.slot,"id":shot.id,"x":shot.x,"z":shot.z,
                                "yaw":shot.vx.atan2(shot.vz)}));
                        }
                    }
                    }
                }
                let ignores_walls = !shot.spell_ice_line
                    && self.players[shot.owner].champ == VESPERWING
                    && shot.slot == 0;
                let wall_t = if shot.lock.is_none()
                    && !shot.pierce
                    && !ignores_walls
                    && self.time >= DRAFT
                {
                    self.ray_wall_t(shot_team, prev_pos, (shot.x, shot.z))
                } else {
                    None
                };
                if !shot.spell_ice_line && self.players[shot.owner].champ == SNAPJAWS && shot.slot == 1 {
                    let owner = shot.owner;
                    let seat = self.players[owner].seat;
                    let mut pops = Vec::new();
                    let mut kept = Vec::with_capacity(self.zones.len());
                    for z in std::mem::take(&mut self.zones) {
                        if z.owner == owner
                            && z.kind == ZoneKind::CavitationBubble
                            && (z.x - shot.x).hypot(z.z - shot.z) <= z.radius + shot.radius + 0.45
                        {
                            pops.push(((z.x, z.z), z.radius, z.raw));
                        } else {
                            kept.push(z);
                        }
                    }
                    self.zones = kept;
                    for (pat, prad, praw) in pops {
                        self.hit_circle(owner, 1, pat, prad + 0.5, praw * 1.25, Some(Control {
                            kind: EffectKind::Stun, seconds: 0.9, strength: 0.0,
                        }), events);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SNAPJAWS,
                            "slot":1,"zone":"cavitation_pop","x":pat.0,"z":pat.1,"radius":prad + 0.5}));
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == SOOTWHISKER && shot.slot == 2 {
                    self.catalyst_hit_zones_along_bolt(&mut shot, events);
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == 0 && shot.slot == 0 && !shot.empowered {
                    let team = self.players[shot.owner].team;
                    if self.zones.iter().any(|zone| self.players[zone.owner].team == team
                        && zone.kind == ZoneKind::HearthRing && zone.left > 0.0
                        && (zone.x - shot.x).hypot(zone.z - shot.z) <= zone.radius) {
                        shot.empowered = true;
                        shot.damage *= 1.20;
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == 8 && shot.slot == 0 {
                    let team = self.players[shot.owner].team;
                    let mut surges = Vec::new();
                    for zone in &mut self.zones {
                        if self.players[zone.owner].team == team && zone.kind == ZoneKind::Whirlpool
                            && zone.left > 0.0 && !zone.done_pets.contains(&shot.id)
                            && (zone.x - shot.x).hypot(zone.z - shot.z) <= zone.radius + shot.radius + 0.55 {
                            zone.done_pets.push(shot.id);
                            surges.push(((zone.x, zone.z), zone.radius));
                        }
                    }
                    let owner = shot.owner;
                    let seat = self.players[owner].seat;
                    let control = Some(Control { kind: EffectKind::Stun, seconds: 1.25,
                        strength: 0.0 });
                    for (at, radius) in surges {
                        let catch_r = radius + 0.65;
                        for victim in self.champions_near(team, true, at, catch_r) {
                            let self_popped = shot.empowered
                                && !self.players[victim].effects.untouchable()
                                && self.pop_soaked(owner, owner, victim, events);
                            let landed = self.ability_strike(owner, victim, 0, shot.damage,
                                control, (0.0, 0.0), events);
                            if self_popped && !landed.blocked && !landed.killed {
                                self.apply_control(victim, Some(owner), 0, Control {
                                    kind: EffectKind::Slow, seconds: 1.5, strength: 0.30,
                                }, (0.0, 0.0), events);
                            }
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < catch_r {
                                self.damage_spar_bot(team as usize, shot.damage);
                                self.apply_control_spar(owner, control, at, events);
                            }
                        } else {
                            self.blast_pets(owner, at, catch_r, shot.damage, control, events);
                        }
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":8,
                            "slot":0,"zone":"riptide_surge","x":at.0,"z":at.1,"radius":radius}));
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == 6 && shot.slot == 1 {
                    // Sno W (Glacial Wave): shields & hastens every ally touched + detonates Snow Piles!
                    let owner = shot.owner;
                    let team = self.players[owner].team;
                    let seat = self.players[owner].seat;
                    let spec = ability_spec(6, 1);
                    let caster_stats = self.players[owner].stats();
                    let haste = spec.power_at(1, shot.rank);
                    let haste_secs = spec.seconds_at(1, shot.rank);
                    let allies: Vec<usize> = self.players.iter().enumerate()
                        .filter(|&(ai, p)| ai != owner && p.team == team && p.in_play()
                            && !shot.hit_champs.contains(&ai)
                            && (p.runner.x - shot.x).hypot(p.runner.z - shot.z)
                                <= shot.radius + champion_gameplay_radius(p.champ) + 0.35)
                        .map(|(ai, _)| ai)
                        .collect();
                    for ally in allies {
                        shot.hit_champs.push(ally);
                        let ally_hp = self.players[ally].stats().health;
                        let amount = spec.shield_at(1, shot.rank, &caster_stats, ally_hp);
                        let shielded = self.support_shield(owner, ally, amount, spec.shield_seconds, 1);
                        self.players[ally].effects.apply(Effect::new(
                            EffectKind::Haste, Some(seat), 1, haste_secs, haste,
                        ));
                        let target = &self.players[ally];
                        events.push(json!({"kind":"pet_arena_support","seat":seat,
                            "target":target.seat,"effect":"glacial_wave","healed":0.0,
                            "shielded":shielded,"x":target.runner.x,"z":target.runner.z}));
                    }
                    // Detonate any of Sno's Snow Piles crossed by Glacial Wave into a support heal/shield burst!
                    let mut detonated = Vec::new();
                    for zone in &mut self.zones {
                        if zone.owner == owner && zone.kind == ZoneKind::SnowPile && zone.left > 0.0
                            && (zone.x - shot.x).hypot(zone.z - shot.z) <= zone.radius + shot.radius + 0.65
                        {
                            zone.left = 0.0;
                            detonated.push((zone.x, zone.z));
                        }
                    }
                    for pat in detonated {
                        let br = spec.blast;
                        let heal_base = spec.heal_at(1, shot.rank, &caster_stats);
                        let bonus_shield = spec.shield_at(1, shot.rank, &caster_stats, caster_stats.health) * 0.55;
                        for ally in self.champions_near(team, false, pat, br) {
                            let amax = self.players[ally].stats().health;
                            let missing = (amax - self.players[ally].hp).max(0.0);
                            let healed = self.kit_heal(owner, ally, heal_base + missing * 0.06, events);
                            let shielded = self.support_shield(owner, ally, bonus_shield, spec.shield_seconds, 1);
                            let t = &self.players[ally];
                            events.push(json!({"kind":"pet_arena_support","seat":seat,
                                "target":t.seat,"effect":"glacial_wave","healed":healed,
                                "shielded":shielded,"x":t.runner.x,"z":t.runner.z}));
                        }
                        self.hit_circle(owner, 1, pat, br, shot.damage * 0.55, shot.control, events);
                        self.players[owner].kit.snow_mass = (self.players[owner].kit.snow_mass + 15.0).min(100.0);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":6,
                            "slot":1,"zone":"frostbite_melt","x":pat.0,"z":pat.1,"radius":br}));
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == SLEETJAW && shot.slot == 1 {
                    // Velor W (Ink Trail): paint overlapping slowing Ink Puddles along the skillshot path!
                    let owner = shot.owner;
                    let step_len = (shot.x - prev_pos.0).hypot(shot.z - prev_pos.1);
                    let prev_t = (shot.travelled - step_len).max(0.0);
                    for mark in [2.4f32, 5.2, 7.8] {
                        if prev_t < mark && shot.travelled >= mark {
                            let p_rad = ability_spec(SLEETJAW, 1).blast.max(2.3);
                            self.spawn_ink_puddle(owner, (shot.x, shot.z), p_rad);
                            events.push(json!({"kind":"pet_arena_blast","seat":self.players[owner].seat,
                                "champ":SLEETJAW,"slot":1,"zone":"ink_blot",
                                "x":shot.x,"z":shot.z,"radius":p_rad}));
                        }
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == SPITJET && shot.slot == 0 {
                    let team = self.players[shot.owner].team;
                    let mut puddles = Vec::new();
                    for zone in &mut self.zones {
                        if self.players[zone.owner].team == team && zone.kind == ZoneKind::WaterPuddle
                            && zone.left > 0.0 && !zone.done_pets.contains(&shot.id)
                            && (zone.x - shot.x).hypot(zone.z - shot.z) <= zone.radius {
                            zone.done_pets.push(shot.id);
                            puddles.push(((zone.x, zone.z), zone.radius + 2.2));
                        }
                    }
                    for (pat, prad) in puddles {
                        self.hit_circle(shot.owner, 0, pat, prad, shot.damage * 0.65, None, events);
                        events.push(json!({"kind":"pet_arena_blast","seat":self.players[shot.owner].seat,
                            "champ":SPITJET,"slot":0,"zone":"refraction_shot","x":pat.0,"z":pat.1,"radius":prad}));
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == TINKERTUSK && shot.slot == 0 {
                    let team = self.players[shot.owner].team;
                    for zone in &mut self.zones {
                        if self.players[zone.owner].team == team
                            && zone.kind == ZoneKind::ClockTurret && zone.left > 0.0
                            && !zone.done_pets.contains(&shot.id)
                            && (zone.x - shot.x).hypot(zone.z - shot.z) <= 2.5 {
                            zone.done_pets.push(shot.id);
                            zone.left += 2.0;
                            zone.total += 2.0;
                        }
                    }
                }
                if !shot.spell_ice_line && self.players[shot.owner].champ == 2 && (shot.slot == 0 || shot.slot == 1) {
                    let refract_radius = ability_spec(2, 2).blast;
                    let mut refracted = Vec::new();
                    for zone in &mut self.zones {
                        if zone.owner == shot.owner && zone.kind == ZoneKind::LeyConduit
                            && (zone.x - shot.x).hypot(zone.z - shot.z) <= LEY_CONDUIT_REFRACT_RANGE
                            && !zone.done_pets.contains(&shot.id) {
                            zone.done_pets.push(shot.id);
                            refracted.push(((zone.x, zone.z), refract_radius, zone.raw));
                        }
                    }
                    for (at, radius, raw) in refracted {
                        let owner = shot.owner;
                        let team = self.players[owner].team;
                        let seat = self.players[owner].seat;
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":2,
                            "slot":2,"zone":"ley_conduit","x":at.0,"z":at.1,"radius":radius}));
                        let (burst_dmg, control) = if shot.slot == 0 {
                            (raw, None)
                        } else {
                            (raw * 0.7, Some(Control { kind: EffectKind::Root, seconds: 1.0,
                                strength: 0.0 }))
                        };
                        for victim in self.champions_near(team, true, at, radius) {
                            self.ability_strike(owner, victim, shot.slot, burst_dmg, control,
                                (0.0, 0.0), events);
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < radius {
                                self.damage_spar_bot(team as usize, burst_dmg);
                                if let Some(Control { kind: EffectKind::Root, seconds, .. }) = control {
                                    self.root_spar(owner, seconds);
                                }
                            }
                        } else {
                            self.blast_pets(owner, at, radius, burst_dmg, None, events);
                        }
                    }
                }
                let seg_dist = |px: f32, pz: f32| -> f32 {
                    let (ax, az) = prev_pos;
                    let (bx, bz) = (shot.x, shot.z);
                    let (abx, abz) = (bx - ax, bz - az);
                    let len_sq = abx * abx + abz * abz;
                    if len_sq <= 1.0e-6 {
                        return (px - bx).hypot(pz - bz);
                    }
                    let t = (((px - ax) * abx + (pz - az) * abz) / len_sq).clamp(0.0, 1.0);
                    (px - (ax + abx * t)).hypot(pz - (az + abz * t))
                };
                let owner = &self.players[shot.owner];
                let team = owner.team;
                let hookbill_q = !shot.spell_ice_line && shot.slot == 0 && owner.champ == HOOKBILL;
                let hookbill_w = !shot.spell_ice_line && shot.slot == 1 && owner.champ == HOOKBILL;
                let hookbill_e = !shot.spell_ice_line && shot.slot == 2 && owner.champ == HOOKBILL;
                let hooks = hookbill_q || hookbill_e;
                let axl_tether = !shot.spell_ice_line && shot.slot == 0 && owner.champ == AXLBLOOM;
                let spitjet_q = !shot.spell_ice_line && shot.slot == 0 && owner.champ == SPITJET;
                let is_basic_shot = !shot.spell_ice_line && shot.slot == 4;
                let champ_reach = |champ: usize| -> f32 {
                    if is_basic_shot { 0.45 } else { champion_gameplay_radius(champ) }
                };
                if spitjet_q {
                    let best_champ = self.players.iter().enumerate()
                        .filter(|(index, p)| *index != shot.owner && p.team != team && p.selected
                            && p.respawn <= 0.0 && !p.busy && !p.effects.untouchable()
                            && self.same_duel_realm(*index, Some(shot.owner)))
                        .filter_map(|(index, p)| {
                            ray_circle_hit(prev_pos.0, prev_pos.1, shot.x, shot.z,
                                p.runner.x, p.runner.z, shot.radius + champ_reach(p.champ))
                                .map(|t| (t, index))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some(wt) = wall_t.filter(|&wt| best_champ.is_none_or(|(ct, _)| wt < ct)) {
                        let wx = prev_pos.0 + (shot.x - prev_pos.0) * wt;
                        let wz = prev_pos.1 + (shot.z - prev_pos.1) * wt;
                        if shot.bounces > 0 {
                            let (nx, nz) = self.wall_bounce_normal(shot_team, prev_pos, (wx, wz));
                            let dot = shot.vx * nx + shot.vz * nz;
                            shot.vx -= 2.0 * dot * nx;
                            shot.vz -= 2.0 * dot * nz;
                            shot.x = prev_pos.0 + nx * 0.15;
                            shot.z = prev_pos.1 + nz * 0.15;
                            shot.bounces -= 1;
                            if !shot.ricocheted {
                                shot.ricocheted = true;
                                shot.damage *= RICOCHET_DAMAGE_BONUS;
                            }
                            shot.remaining += RICOCHET_BONUS_RANGE;
                            let o = &self.players[shot.owner];
                            events.push(json!({
                                "kind": "crownfall_ricochet",
                                "seat": o.seat,
                                "champ": o.champ,
                                "slot": shot.slot,
                                "id": shot.id,
                                "x": shot.x,
                                "z": shot.z,
                                "yaw": shot.vx.atan2(shot.vz),
                            }));
                            continue;
                        }
                        (shot.x, shot.z) = (wx, wz);
                        hit = true;
                        hit_wall = true;
                        break;
                    }
                    if let Some((_, index)) = best_champ {
                        if !shot.deflected && shot.lock.is_none() && self.players[index].deflect_left > 0.0 {
                            let old_owner = shot.owner;
                            let (ox, oz) = (self.players[old_owner].runner.x, self.players[old_owner].runner.z);
                            let (px, pz) = (self.players[index].runner.x, self.players[index].runner.z);
                            let spd = shot.vx.hypot(shot.vz).max(1.0) * DEFLECT_SPEED_SCALE;
                            let (dx, dz) = (ox - px, oz - pz);
                            let gap = dx.hypot(dz);
                            if gap > 0.05 && self.players[old_owner].in_play() {
                                shot.vx = dx / gap * spd;
                                shot.vz = dz / gap * spd;
                            } else {
                                shot.vx = -shot.vx * DEFLECT_SPEED_SCALE;
                                shot.vz = -shot.vz * DEFLECT_SPEED_SCALE;
                            }
                            shot.owner = index;
                            shot.deflected = true;
                            shot.hit_champs.clear();
                            shot.hit_pets.clear();
                            shot.hit_spar = false;
                            shot.remaining = shot.remaining.max(10.0);
                            self.players[index].deflect_left = 0.0;
                            events.push(json!({
                                "kind": "crownfall_deflect",
                                "seat": self.players[index].seat,
                                "from_seat": self.players[old_owner].seat,
                                "id": shot.id,
                                "x": px,
                                "z": pz,
                                "yaw": shot.vx.atan2(shot.vz),
                            }));
                            continue;
                        }
                        (shot.x, shot.z) = (self.players[index].runner.x, self.players[index].runner.z);
                        self.shot_on_champion(&shot, index, events);
                        self.shot_follow(&shot, Some(Struck::Champion(index)), events);
                        hit = true;
                        break;
                    }
                    if self.time < DRAFT && !shot.hit_spar {
                        let spar = &self.spar[team as usize];
                        if seg_dist(spar.x, spar.z) < shot.radius + 0.55 {
                            (shot.x, shot.z) = (spar.x, spar.z);
                            shot.hit_spar = true;
                            self.shot_on_spar(&shot, events);
                            hit = true;
                            break;
                        }
                    }
                    let pet_ids: Vec<u32> = self.minions.iter()
                        .filter(|m| m.team != team && m.hp > 0.0 && !shot.hit_pets.contains(&m.id)
                            && (m.x - shot.x).hypot(m.z - shot.z) < shot.radius + m.kind.stats().radius.max(0.55))
                        .map(|m| m.id).collect();
                    for pet_id in pet_ids {
                        shot.hit_pets.push(pet_id);
                        if let Some(index) = self.minions.iter().position(|m| m.id == pet_id && m.hp > 0.0) {
                            self.damage_pet(index, shot.damage * 0.5, Some(shot.owner), events);
                        }
                    }
                    continue;
                }
                if shot.pierce {
                    let champs: Vec<usize> = self.players.iter().enumerate()
                        .filter(|(index, p)| *index != shot.owner && p.team != team && p.selected
                            && p.respawn <= 0.0 && !p.busy && !p.effects.untouchable()
                            && self.same_duel_realm(*index, Some(shot.owner))
                            && !shot.hit_champs.contains(index)
                            && shot.lock.is_none_or(|lock| matches!(lock, ShotLock::Champion(seat) if seat == p.seat))
                            && seg_dist(p.runner.x, p.runner.z)
                                < shot.radius + champ_reach(p.champ))
                        .map(|(index, _)| index)
                        .collect();
                    let mut deflected_now = false;
                    for index in champs {
                        if !shot.deflected && shot.lock.is_none() && shot.slot != 4
                            && self.players[index].deflect_left > 0.0
                        {
                            let old_owner = shot.owner;
                            let (ox, oz) = (self.players[old_owner].runner.x, self.players[old_owner].runner.z);
                            let (px, pz) = (self.players[index].runner.x, self.players[index].runner.z);
                            let spd = shot.vx.hypot(shot.vz).max(1.0) * DEFLECT_SPEED_SCALE;
                            let (dx, dz) = (ox - px, oz - pz);
                            let gap = dx.hypot(dz);
                            if gap > 0.05 && self.players[old_owner].in_play() {
                                shot.vx = dx / gap * spd;
                                shot.vz = dz / gap * spd;
                            } else {
                                shot.vx = -shot.vx * DEFLECT_SPEED_SCALE;
                                shot.vz = -shot.vz * DEFLECT_SPEED_SCALE;
                            }
                            shot.owner = index;
                            shot.deflected = true;
                            shot.hit_champs.clear();
                            shot.hit_pets.clear();
                            shot.hit_spar = false;
                            shot.remaining = shot.remaining.max(10.0);
                            self.players[index].deflect_left = 0.0;
                            events.push(json!({
                                "kind": "crownfall_deflect",
                                "seat": self.players[index].seat,
                                "from_seat": self.players[old_owner].seat,
                                "id": shot.id,
                                "x": px,
                                "z": pz,
                                "yaw": shot.vx.atan2(shot.vz),
                            }));
                            deflected_now = true;
                            break;
                        }
                        shot.hit_champs.push(index);
                        let (tx, tz) = (self.players[index].runner.x, self.players[index].runner.z);
                        let is_barnaby_sphere = !shot.spell_ice_line
                            && self.players[shot.owner].champ == KESTREL
                            && matches!(shot.slot, 0 | 3);
                        self.shot_on_champion(&shot, index, events);
                        self.shot_follow(&shot, Some(Struck::Champion(index)), events);
                        if is_barnaby_sphere {
                            if shot.empowered {
                                shot.empowered = false;
                                self.apply_control(
                                    index, Some(shot.owner), 2,
                                    Control { kind: EffectKind::Stun, seconds: 1.15, strength: 0.0 },
                                    (0.0, 0.0), events,
                                );
                            }
                            if shot.slot == 3 && shot.bounces > 0 {
                                // Multiball spheres bounce off enemies too!
                                let (ox, oz) = (shot.x - tx, shot.z - tz);
                                let d = ox.hypot(oz).max(0.01);
                                let (nx, nz) = (ox / d, oz / d);
                                let dot = shot.vx * nx + shot.vz * nz;
                                if dot < 0.0 {
                                    shot.vx -= 2.0 * dot * nx;
                                    shot.vz -= 2.0 * dot * nz;
                                } else {
                                    shot.vx = -shot.vx;
                                    shot.vz = -shot.vz;
                                }
                                shot.bounces -= 1;
                                shot.ricocheted = true;
                                let dmg_cap = 260.0 + 30.0 * f32::from(self.players[shot.owner].level);
                                shot.damage = (shot.damage * 1.06).min(dmg_cap);
                                shot.remaining = (shot.remaining + 2.5).min(10.0);
                            }
                            if self.players[shot.owner].kit.jackpot_left > 0.0 {
                                self.barnaby_jackpot_tick(shot.owner, (tx, tz), events);
                            }
                        }
                        events.push(json!({"kind":"pet_arena_shot_impact","seat":self.players[shot.owner].seat,
                            "slot":shot.slot,"id":shot.id,"x":tx,"z":tz,
                            "growth":self.shot_growth(&shot)}));
                    }
                    if deflected_now { continue; }
                    if self.time < DRAFT && !shot.hit_spar && shot.lock.is_none_or(|lock|
                        matches!(lock, ShotLock::Spar(spar_team) if spar_team == team as usize)) {
                        let spar = &self.spar[team as usize];
                        if seg_dist(spar.x, spar.z) < shot.radius + 0.55 {
                            let (tx, tz) = (spar.x, spar.z);
                            shot.hit_spar = true;
                            self.shot_on_spar(&shot, events);
                            if !shot.spell_ice_line && self.players[shot.owner].champ == KESTREL
                                && matches!(shot.slot, 0 | 3)
                            {
                                if shot.empowered {
                                    shot.empowered = false;
                                    self.stun_spar(shot.owner, 1.15, events);
                                }
                                if self.players[shot.owner].kit.jackpot_left > 0.0 {
                                    self.barnaby_jackpot_tick(shot.owner, (tx, tz), events);
                                }
                            }
                            events.push(json!({"kind":"pet_arena_shot_impact","seat":self.players[shot.owner].seat,
                                "slot":shot.slot,"id":shot.id,"x":tx,"z":tz,
                                "growth":self.shot_growth(&shot)}));
                        }
                    }
                    let pet_ids: Vec<u32> = self.minions.iter()
                        .filter(|m| {
                            let reach = m.kind.stats().radius.max(0.55);
                            m.team != team && m.hp > 0.0 && !shot.first_champion
                                && !shot.hit_pets.contains(&m.id)
                                && shot.lock.is_none_or(|lock| matches!(lock, ShotLock::Minion(id) if id == m.id))
                                && seg_dist(m.x, m.z) < shot.radius + reach
                        })
                        .map(|m| m.id)
                        .collect();
                    for pet_id in pet_ids {
                        shot.hit_pets.push(pet_id);
                        if let Some(index) = self.minions.iter()
                            .position(|m| m.id == pet_id && m.hp > 0.0) {
                            let (tx, tz) = (self.minions[index].x, self.minions[index].z);
                            if self.damage_pet(index, shot.damage, Some(shot.owner), events) {
                                if shot.slot == 0 && self.players[shot.owner].champ == NIGHTLYNX {
                                    self.players[shot.owner].cooldown[0] =
                                        self.players[shot.owner].cooldown[0].min(1.0);
                                }
                            } else {
                                if !hooks { self.control_pet(index, shot.control); }
                                if shot.slot == 0 && self.players[shot.owner].champ == DUSKQUILL {
                                    self.quill_pet(shot.owner, index, 1);
                                }
                                if shot.slot == 0 && self.players[shot.owner].champ == NIGHTLYNX {
                                    self.players[shot.owner].kit.veil_pet = Some((pet_id, VEIL_MARK_SECONDS));
                                }
                                if shot.slot == 0 && self.players[shot.owner].champ == VOLTRAM {
                                    self.mark_pet_storm(shot.owner, pet_id);
                                }
                            }
                            if self.players[shot.owner].champ == TINKERTUSK {
                                self.scrap_salvage(shot.owner);
                            }
                            self.shot_follow(&shot, Some(Struck::Pet(pet_id)), events);
                            events.push(json!({"kind":"pet_arena_shot_impact","seat":self.players[shot.owner].seat,
                                "slot":shot.slot,"id":shot.id,"x":tx,"z":tz,
                                "growth":self.shot_growth(&shot)}));
                        }
                    }
                    let summon_ids: Vec<u32> = self.zones.iter()
                        .filter(|z| {
                            let tag = z.id | 0x8000_0000;
                            z.kind == ZoneKind::HiveTitan && z.hp > 0.0
                                && self.players[z.owner].team != team
                                && !shot.hit_pets.contains(&tag)
                                && shot.lock.is_none_or(|lock| matches!(lock, ShotLock::Turret(id) if id == z.id))
                                && seg_dist(z.x, z.z) < shot.radius + 0.90
                        })
                        .map(|z| z.id)
                        .collect();
                    for summon_id in summon_ids {
                        shot.hit_pets.push(summon_id | 0x8000_0000);
                        if let Some((sx, sz)) = self.zones.iter()
                            .find(|z| z.id == summon_id && z.kind == ZoneKind::HiveTitan && z.hp > 0.0)
                            .map(|z| (z.x, z.z)) {
                            if !self.damage_summon(summon_id, shot.damage, Some(shot.owner), events) {
                                self.control_summon(summon_id, shot.control, Some(prev_pos));
                            }
                            events.push(json!({"kind":"pet_arena_shot_impact","seat":self.players[shot.owner].seat,
                                "slot":shot.slot,"id":shot.id,"x":sx,"z":sz,
                                "growth":self.shot_growth(&shot)}));
                        }
                    }
                    continue;
                }
                #[derive(Clone, Copy)]
                enum FirstHit {
                    Wall(f32),
                    Champ(f32, usize),
                    Ally(f32, usize),
                    Spar(f32),
                    Summon(f32, u32),
                    Minion(f32, usize),
                }
                impl FirstHit {
                    fn t(self) -> f32 {
                        match self {
                            FirstHit::Wall(t)
                            | FirstHit::Champ(t, _)
                            | FirstHit::Ally(t, _)
                            | FirstHit::Spar(t)
                            | FirstHit::Summon(t, _)
                            | FirstHit::Minion(t, _) => t,
                        }
                    }
                    fn priority(self) -> u8 {
                        // On exact-same-t ties (e.g. t == 0.0 overlap at cast), favor
                        // champions/allies over summons, minions, and walls.
                        match self {
                            FirstHit::Champ(_, _) => 0,
                            FirstHit::Ally(_, _) => 1,
                            FirstHit::Spar(_) => 2,
                            FirstHit::Summon(_, _) => 3,
                            FirstHit::Minion(_, _) => 4,
                            FirstHit::Wall(_) => 5,
                        }
                    }
                }
                let mut best: Option<FirstHit> = wall_t.map(FirstHit::Wall);
                let mut consider = |cand: FirstHit| {
                    let replace = match best {
                        None => true,
                        Some(cur) => {
                            cand.t() + 1e-4 < cur.t()
                                || ((cand.t() - cur.t()).abs() <= 1e-4
                                    && cand.priority() < cur.priority())
                        }
                    };
                    if replace {
                        best = Some(cand);
                    }
                };
                for (index, p) in self.players.iter().enumerate() {
                    if index == shot.owner
                        || p.team == team
                        || !p.selected
                        || p.respawn > 0.0
                        || p.busy
                        || p.effects.untouchable()
                        || !self.same_duel_realm(index, Some(shot.owner))
                        || !shot.lock.is_none_or(|lock| matches!(lock, ShotLock::Champion(seat) if seat == p.seat))
                    {
                        continue;
                    }
                    if let Some(t) = ray_circle_hit(
                        prev_pos.0, prev_pos.1, shot.x, shot.z,
                        p.runner.x, p.runner.z, shot.radius + champ_reach(p.champ),
                    ) {
                        consider(FirstHit::Champ(t, index));
                    }
                }
                if hooks || axl_tether {
                    for (index, p) in self.players.iter().enumerate() {
                        if index == shot.owner
                            || p.team != team
                            || !p.in_play()
                            || !self.same_duel_realm(index, Some(shot.owner))
                        {
                            continue;
                        }
                        if let Some(t) = ray_circle_hit(
                            prev_pos.0, prev_pos.1, shot.x, shot.z,
                            p.runner.x, p.runner.z, shot.radius + champion_gameplay_radius(p.champ),
                        ) {
                            consider(FirstHit::Ally(t, index));
                        }
                    }
                }
                if self.time < DRAFT
                    && shot.lock.is_none_or(|lock| matches!(lock, ShotLock::Spar(spar_team) if spar_team == team as usize))
                {
                    let spar = &self.spar[team as usize];
                    if let Some(t) = ray_circle_hit(
                        prev_pos.0, prev_pos.1, shot.x, shot.z,
                        spar.x, spar.z, shot.radius + 0.55,
                    ) {
                        consider(FirstHit::Spar(t));
                    }
                }
                if !shot.first_champion {
                    for (index, m) in self.minions.iter().enumerate() {
                        if m.team == team
                            || m.hp <= 0.0
                            || !shot.lock.is_none_or(|lock| matches!(lock, ShotLock::Minion(id) if id == m.id))
                        {
                            continue;
                        }
                        let reach = if shot.slot == 4 {
                            PET_SHOT_REACH
                        } else {
                            m.kind.stats().radius.max(0.55)
                        };
                        if let Some(t) = ray_circle_hit(
                            prev_pos.0, prev_pos.1, shot.x, shot.z,
                            m.x, m.z, shot.radius + reach,
                        ) {
                            consider(FirstHit::Minion(t, index));
                        }
                    }
                }
                if shot.lock.is_none() {
                    for z in &self.zones {
                        if z.kind != ZoneKind::HiveTitan
                            || z.hp <= 0.0
                            || self.players[z.owner].team == team
                        {
                            continue;
                        }
                        if let Some(t) = ray_circle_hit(
                            prev_pos.0, prev_pos.1, shot.x, shot.z,
                            z.x, z.z, shot.radius + 0.90,
                        ) {
                            consider(FirstHit::Summon(t, z.id));
                        }
                    }
                }
                if let Some(FirstHit::Wall(wt)) = best {
                    let wx = prev_pos.0 + (shot.x - prev_pos.0) * wt;
                    let wz = prev_pos.1 + (shot.z - prev_pos.1) * wt;
                    if shot.bounces > 0 {
                        let (nx, nz) = self.wall_bounce_normal(shot_team, prev_pos, (wx, wz));
                        let dot = shot.vx * nx + shot.vz * nz;
                        shot.vx -= 2.0 * dot * nx;
                        shot.vz -= 2.0 * dot * nz;
                        shot.x = prev_pos.0 + nx * 0.15;
                        shot.z = prev_pos.1 + nz * 0.15;
                        shot.bounces -= 1;
                        if !shot.ricocheted {
                            shot.ricocheted = true;
                            shot.damage *= RICOCHET_DAMAGE_BONUS;
                        }
                        shot.remaining += RICOCHET_BONUS_RANGE;
                        let o = &self.players[shot.owner];
                        events.push(json!({
                            "kind": "crownfall_ricochet",
                            "seat": o.seat,
                            "champ": o.champ,
                            "slot": shot.slot,
                            "id": shot.id,
                            "x": shot.x,
                            "z": shot.z,
                            "yaw": shot.vx.atan2(shot.vz),
                        }));
                        continue;
                    }
                    (shot.x, shot.z) = (wx, wz);
                    hit = true;
                    hit_wall = true;
                    break;
                } else if let Some(FirstHit::Champ(_, index)) = best {
                    if !shot.deflected && shot.lock.is_none() && (shot.spell_ice_line || shot.slot != 4)
                        && self.players[index].deflect_left > 0.0
                    {
                        let old_owner = shot.owner;
                        let (ox, oz) = (self.players[old_owner].runner.x, self.players[old_owner].runner.z);
                        let (px, pz) = (self.players[index].runner.x, self.players[index].runner.z);
                        let spd = shot.vx.hypot(shot.vz).max(1.0) * DEFLECT_SPEED_SCALE;
                        let (dx, dz) = (ox - px, oz - pz);
                        let gap = dx.hypot(dz);
                        if gap > 0.05 && self.players[old_owner].in_play() {
                            shot.vx = dx / gap * spd;
                            shot.vz = dz / gap * spd;
                        } else {
                            shot.vx = -shot.vx * DEFLECT_SPEED_SCALE;
                            shot.vz = -shot.vz * DEFLECT_SPEED_SCALE;
                        }
                        shot.owner = index;
                        shot.deflected = true;
                        shot.hit_champs.clear();
                        shot.hit_pets.clear();
                        shot.hit_spar = false;
                        shot.remaining = shot.remaining.max(10.0);
                        self.players[index].deflect_left = 0.0;
                        events.push(json!({
                            "kind": "crownfall_deflect",
                            "seat": self.players[index].seat,
                            "from_seat": self.players[old_owner].seat,
                            "id": shot.id,
                            "x": px,
                            "z": pz,
                            "yaw": shot.vx.atan2(shot.vz),
                        }));
                        continue;
                    }
                    (shot.x, shot.z) = (self.players[index].runner.x, self.players[index].runner.z);
                    if !shot.spell_ice_line && shot.slot == 4 {
                        self.basic_on_champion(shot.owner, index, events);
                    } else {
                        self.shot_on_champion(&shot, index, events);
                        self.shot_follow(&shot, Some(Struck::Champion(index)), events);
                    }
                    hit = true;
                } else if let Some(FirstHit::Ally(_, ally)) = best {
                    (shot.x, shot.z) = (self.players[ally].runner.x, self.players[ally].runner.z);
                    if axl_tether {
                        let heal = 78.0 + 0.54 * self.players[shot.owner].stats().spell;
                        let healed = self.kit_heal(shot.owner, ally, heal, events);
                        let target = &self.players[ally];
                        events.push(json!({"kind":"pet_arena_support","seat":self.players[shot.owner].seat,
                            "target":target.seat,"effect":"mend","healed":healed,"shielded":0.0,
                            "x":target.runner.x,"z":target.runner.z}));
                    } else if hookbill_e {
                        self.reel_ally_to_hookbill(shot.owner, ally, shot.rank, events);
                    } else {
                        self.reel_to_ally(&shot, ally, events);
                    }
                    hit = true;
                } else if let Some(FirstHit::Spar(_)) = best {
                    let spar = &self.spar[team as usize];
                    let (sx, sz) = (spar.x, spar.z);
                    (shot.x, shot.z) = (sx, sz);
                    self.shot_on_spar(&shot, events);
                    hit = true;
                } else if let Some(FirstHit::Summon(_, summon_id)) = best {
                    if let Some((sx, sz)) = self.zones.iter()
                        .find(|z| z.id == summon_id && z.kind == ZoneKind::HiveTitan && z.hp > 0.0)
                        .map(|z| (z.x, z.z))
                    {
                        (shot.x, shot.z) = (sx, sz);
                        if !self.damage_summon(summon_id, shot.damage, Some(shot.owner), events) {
                            self.control_summon(summon_id, shot.control, Some(prev_pos));
                        }
                        events.push(json!({"kind":"pet_arena_shot_impact","seat":self.players[shot.owner].seat,
                            "slot":shot.slot,"id":shot.id,"x":sx,"z":sz,
                            "growth":self.shot_growth(&shot)}));
                        hit = true;
                    }
                } else if let Some(FirstHit::Minion(_, index)) = best {
                    (shot.x, shot.z) = (self.minions[index].x, self.minions[index].z);
                    if shot.slot == 4 {
                        self.basic_hit_pet(shot.owner, index, events);
                    } else {
                        let pet_id = self.minions[index].id;
                        let pet_dmg = if shot.slot == 0 && self.players[shot.owner].champ == LOOMMOTH {
                            shot.damage * (1.0 + 1.40 * self.shot_growth(&shot))
                        } else {
                            shot.damage
                        };
                        if !self.damage_pet(index, pet_dmg, Some(shot.owner), events) {
                            if hookbill_w || hookbill_e {
                                // Tug enemy minions toward Hookbill (small 1.6u yank on E, fuller pull + stun on W).
                                let ox = self.players[shot.owner].runner.x;
                                let oz = self.players[shot.owner].runner.z;
                                let mx = self.minions[index].x;
                                let mz = self.minions[index].z;
                                let gap = (ox - mx).hypot(oz - mz);
                                let pull = if hookbill_w {
                                    (gap - 1.2).clamp(0.0, 4.5)
                                } else {
                                    1.6f32.min((gap - 1.2).max(0.0))
                                };
                                if gap > 0.05 && pull > 0.05 {
                                    let raw = (mx + (ox - mx) / gap * pull, mz + (oz - mz) / gap * pull);
                                    let clamped = self.layout().clamp_bounds(raw);
                                    if !self.layout().in_wall(clamped.0, clamped.1, 0.35) {
                                        self.minions[index].x = clamped.0;
                                        self.minions[index].z = clamped.1;
                                    }
                                }
                                if hookbill_w {
                                    self.control_pet(index, Some(Control {
                                        kind: EffectKind::Stun,
                                        seconds: 1.15,
                                        strength: 0.0,
                                    }));
                                }
                            } else if !hooks {
                                self.control_pet(index, shot.control);
                            }
                            if shot.slot == 0 && self.players[shot.owner].champ == DUSKQUILL {
                                self.quill_pet(shot.owner, index, 1);
                            }
                            if shot.slot == 0 && self.players[shot.owner].champ == NIGHTLYNX {
                                self.players[shot.owner].kit.veil_pet = Some((pet_id, VEIL_MARK_SECONDS));
                            }
                            if shot.slot == 0 && self.players[shot.owner].champ == VOLTRAM {
                                self.mark_pet_storm(shot.owner, pet_id);
                            }
                        }
                        if self.players[shot.owner].champ == TINKERTUSK {
                            self.scrap_salvage(shot.owner);
                        }
                        if hookbill_e {
                            self.drop_hook_buoy(shot.owner, shot.rank, (shot.x, shot.z), events);
                        }
                        self.shot_follow(&shot, Some(Struck::Pet(pet_id)), events);
                    }
                    hit = true;
                } else if let Some(ShotLock::Tower(index)) = shot.lock {
                    let t = &self.towers[index];
                    let (tx, tz) = (t.x, t.z);
                    if t.team != team && t.hp > 0.0 && self.tower_open(index)
                        && (tx-shot.x).hypot(tz-shot.z) < shot.radius + 1.0 {
                        (shot.x, shot.z) = (tx, tz);
                        if shot.slot == 4 {
                            self.attack_tower(index, shot.owner, events);
                        } else {
                            let amount = self.structure_hit(shot.owner, t.max_hp) * SHADE_SHADOW_AUTO_RATIO;
                            let before = self.towers[index].hp;
                            self.damage_tower(index, amount, events);
                            self.players[shot.owner].tally.structures += before - self.towers[index].hp;
                        }
                        hit = true;
                    }
                } else if shot.lock == Some(ShotLock::Crown) && self.crown_open(team as usize) {
                    let crown = self.layout().crowns[1-team as usize];
                    if (crown.0-shot.x).hypot(crown.1-shot.z) < shot.radius + 1.2 {
                        (shot.x, shot.z) = crown;
                        if shot.slot == 4 {
                            self.attack_crown(shot.owner, events);
                        } else {
                            let target = 1 - team as usize;
                            let amount = self.structure_hit(shot.owner, self.crown_max_hp()) * SHADE_SHADOW_AUTO_RATIO;
                            self.damage_crown(target, amount, Some(shot.owner), events);
                        }
                        hit = true;
                    }
                } else if let Some(ShotLock::Beacon(id)) = shot.lock {
                    if let Some((bx, bz)) = self.beacons.iter()
                        .find(|b| b.id == id && (b.x - shot.x).hypot(b.z - shot.z) < shot.radius + 0.5)
                        .map(|b| (b.x, b.z)) {
                        (shot.x, shot.z) = (bx, bz);
                        self.hit_beacon(id, shot.owner, events);
                        hit = true;
                    }
                } else if let Some(ShotLock::Turret(id)) = shot.lock {
                    if let Some((tx, tz)) = self.zones.iter()
                        .find(|z| z.id == id && z.is_targetable_zone()
                            && (z.x - shot.x).hypot(z.z - shot.z) < shot.radius + 0.95)
                        .map(|z| (z.x, z.z)) {
                        (shot.x, shot.z) = (tx, tz);
                        self.hit_turret_or_summon(id, shot.owner, events);
                        hit = true;
                    }
                }
                if hit { break; }
            }
            // League-style max-range skillshot lollipop: a subtle +0.10m tip check
            // on non-locked, non-piercing linear skillshots so max-range hits feel fair.
            if !hit && !hit_wall && shot.remaining <= 0.01 && !shot.pierce
                && shot.lock.is_none() && (shot.spell_ice_line || shot.slot != 4)
                && !(!shot.spell_ice_line && shot.slot == 0 && self.players[shot.owner].champ == SPITJET)
            {
                let team = self.players[shot.owner].team;
                let ignores_walls = !shot.spell_ice_line
                    && self.players[shot.owner].champ == VESPERWING
                    && shot.slot == 0;
                if let Some(index) = self.players.iter().enumerate()
                    .filter(|(index, p)| *index != shot.owner && p.team != team && p.selected
                        && p.respawn <= 0.0 && !p.busy && !p.effects.untouchable()
                        && self.same_duel_realm(*index, Some(shot.owner))
                        && (ignores_walls || self.layout().line_clear((shot.x, shot.z), (p.runner.x, p.runner.z))))
                    .map(|(index, p)| (index, (p.runner.x - shot.x).hypot(p.runner.z - shot.z), champion_gameplay_radius(p.champ)))
                    .filter(|&(_, dist, rad)| dist < shot.radius + rad + 0.10)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(index, _, _)| index)
                {
                    (shot.x, shot.z) = (self.players[index].runner.x, self.players[index].runner.z);
                    self.shot_on_champion(&shot, index, events);
                    self.shot_follow(&shot, Some(Struck::Champion(index)), events);
                    hit = true;
                }
            }
            if (hit_wall || (!hit && shot.remaining <= 0.01))
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == SOOTWHISKER && shot.slot == 0 {
                let team = self.players[shot.owner].team;
                let mut center = (shot.x, shot.z);
                // If the shattering flask catches a target in its blast radius, center
                // the explosion and Acid Pool directly under that hit target's middle.
                let hit_champ = self.players.iter()
                    .filter(|p| p.team != team && p.in_play())
                    .map(|p| ((p.runner.x, p.runner.z), (p.runner.x - center.0).hypot(p.runner.z - center.1)))
                    .filter(|&(_, d)| d < 2.8)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(pos, _)| pos);
                if let Some(pos) = hit_champ {
                    center = pos;
                } else if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - center.0).hypot(spar.z - center.1) < 2.8 {
                        center = (spar.x, spar.z);
                    }
                } else if let Some(pos) = self.minions.iter()
                    .filter(|m| m.team != team && m.hp > 0.0)
                    .map(|m| ((m.x, m.z), (m.x - center.0).hypot(m.z - center.1)))
                    .filter(|&(_, d)| d < 2.8)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(pos, _)| pos) {
                    center = pos;
                }
                let (ax, az) = self.layout().clamp_bounds(center);
                self.add_zone(shot.owner, ZoneKind::AcidPool, (ax, az), 2.8, 0.0, 4.5,
                    shot.damage);
                events.push(json!({"kind":"pet_arena_blast",
                    "seat":self.players[shot.owner].seat,"champ":SOOTWHISKER,
                    "slot":0,"zone":"acid_pool","x":ax,"z":az,"radius":2.8}));
            }
            if (hit_wall || (!hit && shot.remaining <= 0.01))
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == PRISMINK && shot.slot == 0 {
                let (ax, az) = self.layout().clamp_bounds((shot.x, shot.z));
                let pid = self.add_zone(shot.owner, ZoneKind::PaintPool, (ax, az), PAINT_POOL_RADIUS, 0.0, PAINT_POOL_SECONDS, 0.0);
                if let Some(pz_zone) = self.zones.iter_mut().find(|z| z.id == pid) {
                    pz_zone.superheat_ticks = 1; // Cyan pool
                }
            }
            if (hit_wall || (!hit && shot.remaining <= 0.01))
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == SOOTBARREL && matches!(shot.slot, 0 | 3) {
                let owner = shot.owner;
                let (ax, az) = self.layout().clamp_bounds((shot.x, shot.z));
                if shot.slot == 3 {
                    let stun_ctrl = Some(Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 });
                    self.hit_circle(owner, 3, (ax, az), 3.4, shot.damage * 0.65, stun_ctrl, events);
                    events.push(json!({"kind":"pet_arena_blast",
                        "seat":self.players[owner].seat,"champ":SOOTBARREL,
                        "slot":3,"zone":"overtime_onetimer","x":ax,"z":az,"radius":3.4}));
                } else {
                    events.push(json!({"kind":"pet_arena_blast",
                        "seat":self.players[owner].seat,"champ":SOOTBARREL,
                        "slot":0,"zone":"slap_shot","x":ax,"z":az,"radius":2.0}));
                }
            }
            if hit_wall && !shot.spell_ice_line && self.players[shot.owner].champ == KETTLESHELL && shot.slot == 0 {
                let p = &mut self.players[shot.owner];
                p.cooldown[0] *= 0.65;
                p.kit.q_bounce_window = 2.0;
            }
            if (hit_wall || (!hit && shot.remaining <= 0.01))
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == 6 && shot.slot == 0 {
                let owner = shot.owner;
                let seat = self.players[owner].seat;
                let at = self.layout().clamp_bounds((shot.x, shot.z));
                let blast = ability_spec(6, 0).blast;
                let slow_ctrl = Some(Control { kind: EffectKind::Slow, seconds: 1.8, strength: 0.35 });
                self.hit_circle(owner, 0, at, blast, shot.damage * 0.65, slow_ctrl, events);
                let piles: Vec<u32> = self.zones.iter()
                    .filter(|z| z.owner == owner && z.kind == ZoneKind::SnowPile)
                    .map(|z| z.id)
                    .collect();
                if piles.len() >= 4 {
                    let oldest = piles[0];
                    self.zones.retain(|z| z.id != oldest);
                }
                self.add_zone(owner, ZoneKind::SnowPile, at, 1.35, 0.0, 12.0, 0.0);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":6,
                    "slot":0,"zone":"packed_slag","x":at.0,"z":at.1,"radius":blast}));
            }
            if (hit_wall || (!hit && shot.remaining <= 0.01))
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == RUMBLEHORN && shot.slot == 1 {
                let (ax, az) = self.layout().clamp_bounds((shot.x, shot.z));
                let kit = &mut self.players[shot.owner].kit;
                kit.fetch_left = 4.5;
                kit.fetch_target = None;
                kit.fetch_spar = false;
                kit.fetch_pos = Some((ax, az));
                events.push(json!({"kind":"pet_arena_blast",
                    "seat":self.players[shot.owner].seat,"champ":RUMBLEHORN,
                    "slot":1,"zone":"fetch_embed","x":ax,"z":az,"radius":1.4}));
            }
            if (hit_wall || (!hit && shot.remaining <= 0.01))
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == HOOKBILL && shot.slot == 2 {
                self.drop_hook_buoy(shot.owner, shot.rank, (shot.x, shot.z), events);
            }
            if (hit || shot.remaining <= 0.01)
                && !shot.spell_ice_line
                && self.players[shot.owner].champ == HOOKBILL
                && matches!(shot.slot, 0 | 1 | 2) {
                // Keep Q/W/E locked briefly while the empty hook visually retracts back to Hookbill's arm.
                self.players[shot.owner].kit.hook_busy =
                    self.players[shot.owner].kit.hook_busy.max(0.22);
            }
            if hit {
                events.push(json!({"kind":"pet_arena_shot_impact","seat":self.players[shot.owner].seat,
                    "slot":shot.slot,"id":shot.id,"x":shot.x,"z":shot.z,
                    "growth":self.shot_growth(&shot)}));
            } else if shot.remaining > 0.01 {
                active.push(shot);
            }
        }
        // Shots fired by what the others set off.
        active.append(&mut self.skillshots);
        self.skillshots = active;
        self.catch_deferred = false;
        for from in std::mem::take(&mut self.pending_catch) {
            self.catch_of_the_day(from, events);
        }
    }
    /// Swept segment vs map/enemy-player wall check returning the earliest
    /// normalized hit parameter `t ∈ [0, 1]`, preventing fast shots from
    /// tunneling thin player walls or cancelling hits in front of a wall.
    fn ray_wall_t(&self, shot_team: u8, from: (f32, f32), to: (f32, f32)) -> Option<f32> {
        let dx = to.0 - from.0;
        let dz = to.1 - from.1;
        let dist = dx.hypot(dz);
        let samples = (dist / 0.22).ceil().clamp(1.0, 8.0) as usize;
        for i in 1..=samples {
            let t = i as f32 / samples as f32;
            let px = from.0 + dx * t;
            let pz = from.1 + dz * t;
            if self.layout().in_wall(px, pz, 0.0)
                || self.point_in_enemy_wall(shot_team, (px, pz), 0.15)
            {
                return Some(t);
            }
        }
        None
    }
    /// Enemy champions in a cone in front of a caster and not behind a wall.
    /// Uses edge-to-edge circle-vs-sector intersection so point-blank enemies
    /// and targets partially inside the cone boundary register cleanly.
    pub(super) fn cone_victims(&self, index: usize, yaw: f32, range: f32, cone: f32) -> Vec<usize> {
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let (dx, dz) = direction(yaw);
        let half = cone.clamp(-1.0, 1.0).acos();
        let left_dir = direction(yaw - half);
        let right_dir = direction(yaw + half);
        let left_end = (from.0 + left_dir.0 * range, from.1 + left_dir.1 * range);
        let right_end = (from.0 + right_dir.0 * range, from.1 + right_dir.1 * range);
        let team = self.players[index].team;
        self.players.iter().enumerate()
            .filter(|(other, p)| *other != index && p.team != team && p.in_play()
                && self.same_duel_realm(*other, Some(index)))
            .filter(|(_, p)| {
                let target = (p.runner.x, p.runner.z);
                let target_r = champion_gameplay_radius(p.champ);
                let offset = (target.0 - from.0, target.1 - from.1);
                let distance = offset.0.hypot(offset.1);
                if distance > range + target_r {
                    return false;
                }
                let inside = distance <= target_r
                    || (offset.0 * dx + offset.1 * dz) / distance >= cone
                    || gap_to_segment(from, left_end, target) <= target_r
                    || gap_to_segment(from, right_end, target) <= target_r;
                inside && self.layout().line_clear(from, target)
            }).map(|(other, _)| other).collect()
    }
    /// A cone ability: every enemy champion and pet in it, and the
    /// sparring bot. Returns how many champions it hit.
    fn hit_cone(&mut self, index: usize, slot: usize, yaw: f32, raw: f32,
        events: &mut Vec<Value>) -> usize {
        let spec = ability_spec(self.players[index].champ, slot);
        let Shape::Cone { degrees } = spec.shape else { return 0 };
        let cone = (degrees.to_radians() * 0.5).cos();
        let champ = self.players[index].champ;
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let range_scale = |at: (f32, f32)| -> f32 {
            if champ == DUSKQUILL && slot == 3 {
                let dist = (at.0 - from.0).hypot(at.1 - from.1);
                1.0 + 0.75 * (dist / spec.range.max(0.1)).clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        let mut hits = 0;
        for target in self.cone_victims(index, yaw, spec.range, cone) {
            let tpos = (self.players[target].runner.x, self.players[target].runner.z);
            let scaled = raw * range_scale(tpos);
            if !self.ability_strike(index, target, slot as u8, scaled, spec.control, (0.0, 0.0),
                events).blocked {
                hits += 1;
            }
        }
        let spar_scaled = if self.time < DRAFT {
            let team = self.players[index].team as usize;
            raw * range_scale((self.spar[team].x, self.spar[team].z))
        } else {
            raw
        };
        self.damage_spar(index, spar_scaled, 0.0, spec.range, yaw, cone, events);
        if self.time < DRAFT && self.spar_in_cone(index, spec.range, yaw, cone) {
            self.apply_control_spar(index, spec.control, from, events);
            if champ == 3 && matches!(slot, 0 | 3) {
                let team = self.players[index].team as usize;
                self.spar[team].thorn = 4.0;
            }
            if champ == DUSKQUILL && slot == 3 {
                self.quill_spar(index, QUILL_STORM);
            }
        }
        let pet_scaled = if champ == DUSKQUILL && slot == 3 { raw * 1.35 } else { raw };
        let pets = self.damage_minions(index, pet_scaled, spec.control, spec.range, yaw, cone, events);
        if champ == DUSKQUILL && slot == 3 {
            for minion in pets { self.quill_pet(index, minion, QUILL_STORM); }
        }
        hits
    }
    /// Where a dash of `travel` toward `yaw` ends. A dash stops at a wall, a
    /// structure and the edge of the map; a leap or blink crosses walls and
    /// lands at the furthest open ground.
    pub(super) fn dash_end(&self, from: (f32, f32), yaw: f32, travel: f32, crosses: bool)
        -> (f32, f32) {
        self.dash_end_for_team(u8::MAX, from, yaw, travel, crosses)
    }
    pub(super) fn dash_end_for_team(&self, team: u8, from: (f32, f32), yaw: f32, travel: f32,
        crosses: bool) -> (f32, f32) {
        let playing = self.time >= DRAFT;
        let layout = self.layout();
        let landing = if crosses {
            let landed = if playing {
                layout.dash_landing(from, yaw, travel).unwrap_or(from)
            } else {
                let (dx, dz) = direction(yaw);
                layout.clamp_bounds((from.0 + dx * travel, from.1 + dz * travel))
            };
            if team < 2 {
                self.push_out_of_enemy_walls(team, landed, 0.45)
            } else {
                landed
            }
        } else {
            let (dx, dz) = direction(yaw);
            let steps = (travel / 0.1).ceil().max(1.0) as usize;
            let mut at = from;
            for step in 1..=steps {
                let gone = travel * step as f32 / steps as f32;
                let next = (from.0 + dx * gone, from.1 + dz * gone);
                if (playing && layout.in_wall(next.0, next.1, 0.45))
                    || !layout.in_bounds(next)
                    || (team < 2 && self.point_in_enemy_wall(team, next, 0.45)) {
                    break;
                }
                at = next;
            }
            at
        };
        if playing { self.paths.keep_out(landing, from) } else { landing }
    }
    /// The point a placed ability lands on: the pointer, pulled in to the
    /// ability's range. With only a direction it is the nearest enemy
    /// champion that way, or most of the range.
    pub(super) fn aim_point(&self, index: usize, yaw: f32, reach: f32, range: f32) -> (f32, f32) {
        let p = &self.players[index];
        let (dx, dz) = direction(yaw);
        let reach = if reach > 0.0 { reach.min(range) } else {
            self.target(index, yaw, range, 0.9)
                .map_or(range * 0.7, |target| distance(p, &self.players[target]))
        };
        (p.runner.x + dx * reach, p.runner.z + dz * reach)
    }
    /// The enemy champion a targeted ability takes: the one nearest the
    /// pointer, in sight, in range and not behind a wall.
    fn aimed_enemy(&self, index: usize, yaw: f32, reach: f32, range: f32) -> Option<usize> {
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        let (dx, dz) = direction(yaw);
        let point = (reach > 0.0).then(|| (from.0 + dx * reach, from.1 + dz * reach));
        self.players.iter().enumerate()
            .filter(|(other, enemy)| enemy.team != p.team && enemy.in_play()
                && !enemy.effects.untouchable() && !self.hidden_from(index, *other)
                && distance(p, enemy) <= range
                && self.layout().line_clear(from, (enemy.runner.x, enemy.runner.z)))
            .filter_map(|(other, enemy)| {
                let (x, z) = (enemy.runner.x, enemy.runner.z);
                let gap = match point {
                    Some(point) => (x - point.0).hypot(z - point.1),
                    None => {
                        let (ox, oz) = (x - from.0, z - from.1);
                        let gap = ox.hypot(oz);
                        if gap >= 0.5 && (ox * dx + oz * dz) / gap < 0.5 { return None; }
                        gap
                    }
                };
                (point.is_none() || gap <= 3.0).then_some((other, gap))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1)).map(|(other, _)| other)
    }
    /// The ally champion, allied minion or allied Beacon Guardian Leap locks onto:
    /// an allied champion within `GUARDIAN_ALLY_REACH` of the aim point takes
    /// priority over an allied minion or Beacon within `GUARDIAN_UNIT_REACH`.
    fn guardian_leap_target(&self, index: usize, yaw: f32, reach: f32) -> Option<GuardianTarget> {
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        let team = p.team;
        let range = ability_spec(NIGHTLYNX, 1).range;
        let (dx, dz) = direction(yaw);
        let aim = (from.0 + dx * reach.min(range), from.1 + dz * reach.min(range));
        let directional = reach <= 0.0;
        let pick_gap = |x: f32, z: f32, limit: f32| -> Option<f32> {
            let (ox, oz) = (x - from.0, z - from.1);
            let d = ox.hypot(oz);
            if d > range { return None; }
            if directional {
                ((ox * dx + oz * dz) / d.max(0.01) >= 0.82).then_some(d)
            } else {
                let g = (x - aim.0).hypot(z - aim.1);
                (g <= limit).then_some(g)
            }
        };
        let champ_pick = self.players.iter().enumerate()
            .filter(|(i, ally)| *i != index && ally.team == team && ally.in_play())
            .filter_map(|(i, ally)| {
                pick_gap(ally.runner.x, ally.runner.z, GUARDIAN_ALLY_REACH).map(|g| (i, g))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| GuardianTarget::Champion(i));
        if champ_pick.is_some() { return champ_pick; }
        let minion_pick = self.minions.iter()
            .filter(|m| m.team == team && m.hp > 0.0)
            .filter_map(|m| pick_gap(m.x, m.z, GUARDIAN_UNIT_REACH).map(|g| ((m.x, m.z), g)));
        let beacon_pick = self.beacons.iter()
            .filter(|b| b.team == team && b.left > 0.0)
            .filter_map(|b| pick_gap(b.x, b.z, GUARDIAN_UNIT_REACH).map(|g| ((b.x, b.z), g)));
        minion_pick.chain(beacon_pick)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(pos, _)| GuardianTarget::Unit(pos.0, pos.1))
    }
    /// Finds a valid Volt Zip (Jolthare E) target near the player's aim within range:
    /// an enemy champion, enemy/neutral minion or camp creature, Draft spar bot, or own Tesla Spike.
    pub(super) fn jolthare_zip_target(
        &self,
        index: usize,
        yaw: f32,
        reach: f32,
        aim_end: Option<(f32, f32)>,
    ) -> Option<((f32, f32), Option<u32>)> {
        let p = &self.players[index];
        let team = p.team;
        let from = (p.runner.x, p.runner.z);
        let spec = ability_spec(VOLTRAM, 2);
        let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
        let mut best: Option<((f32, f32), Option<u32>, f32)> = None;
        let mut consider = |pos: (f32, f32), node_id: Option<u32>, bias: f32| {
            let dist = (pos.0 - from.0).hypot(pos.1 - from.1);
            if dist > spec.range + 0.8 {
                return;
            }
            let aim_gap = (pos.0 - aim.0).hypot(pos.1 - aim.1);
            let score = aim_gap + bias;
            if aim_gap <= 4.0 && best.is_none_or(|(_, _, s)| score < s) {
                best = Some((pos, node_id, score));
            }
        };
        for (vi, vp) in self.players.iter().enumerate() {
            if vi != index && vp.team != team && vp.in_play() && !vp.effects.untouchable()
                && vp.effects.find(EffectKind::Mark, Some(p.seat), TAG_VOLT_ZIP_LOCK).is_none()
            {
                consider((vp.runner.x, vp.runner.z), None, 0.0);
            }
        }
        for z in &self.zones {
            if z.owner == index && z.kind == ZoneKind::TeslaSpike {
                consider((z.x, z.z), Some(z.id), 0.35);
            }
        }
        if self.time < DRAFT {
            let sp = &self.spar[team as usize];
            consider((sp.x, sp.z), None, 0.25);
        } else {
            for m in &self.minions {
                if m.team != team && m.hp > 0.0 {
                    consider((m.x, m.z), None, 0.50);
                }
            }
        }
        best.map(|(pos, nid, _)| (pos, nid))
    }
    /// Alt+Right-Click summon movement command: moves controllable clones, shadows, and pets
    /// (`VeilGhost`, `MirrorClone`, `HiveTitan`, `BansheeClone`) without casting R!
    pub(super) fn command_summons(&mut self, index: usize, target: (f32, f32), events: &mut Vec<Value>) {
        if !self.players[index].in_play() {
            return;
        }
        let clamped = self.layout().clamp_bounds(target);
        let seat = self.players[index].seat;
        let mut moved_zone: Option<&'static str> = None;
        for z in &mut self.zones {
            if z.owner == index
                && matches!(
                    z.kind,
                    ZoneKind::VeilGhost
                        | ZoneKind::MirrorClone
                        | ZoneKind::HiveTitan
                        | ZoneKind::BansheeClone
                )
            {
                z.end = clamped;
                moved_zone = Some(z.kind.code());
            }
        }
        if let Some(code) = moved_zone {
            events.push(json!({"kind":"crownfall_zone_pulse","zone":code,
                "seat":seat,"x":clamped.0,"z":clamped.1,"radius":1.4}));
        }
    }

    /// Why an ability cannot be cast now, in the order a player would fix it.
    pub(super) fn cast_block(&self, index: usize, slot: usize) -> Option<&'static str> {
        let p = &self.players[index];
        let spec = active_ability_spec(p.champ, p.kit.feral, slot);
        if p.respawn > 0.0 { return Some("down"); }
        if self.time >= DRAFT && p.ranks[slot] == 0 && !(p.champ == VESPERWING && slot == 3) {
            return Some("locked");
        }
        let w_combo = (p.champ == TUSKRAM && slot == 1)
            && p.kit.travel.is_some_and(|t| t.slot == 2);
        if p.kit.casting.is_some() || (p.kit.travel.is_some() && !w_combo) {
            return Some("casting");
        }
        if p.effects.cannot_cast() || p.kit.veiled > 0.0 || self.kind == 0 && p.lock > 0.0 {
            return Some("held");
        }
        // A second press: hop down from the perch, command active summon,
        // or recast Spirit Rush dashes.
        if p.champ == FLINTFINCH && slot == 3 && p.kit.roost > 0.0 {
            return (p.kit.roost_age < ROOST_MINIMUM).then_some("cooldown");
        }
        if p.champ == GLASSVEIL && slot == 3
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::MirrorClone) {
            return None;
        }
        if p.champ == HONEYGRIT && slot == 3
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::HiveTitan) {
            return None;
        }
        if p.champ == ECHOJAY && slot == 3
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BansheeClone) {
            return None;
        }
        if p.champ == KESTREL && slot == 0 && p.kit.flip_q_cd <= 0.0
            && self.skillshots.iter().any(|s| s.owner == index && matches!(s.slot, 0 | 3) && s.bounces > 0)
        {
            return None;
        }
        if p.champ == CINDERCLAW && slot == 1 && p.kit.furnace_left > 0.0 {
            return if p.kit.furnace_age >= 1.5 { None } else { Some("cooldown") };
        }
        if p.champ == RUMBLEHORN && slot == 0 && p.cooldown[0] > 0.0
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BuriedBone
                && (z.x - p.runner.x).hypot(z.z - p.runner.z) <= 14.0)
        {
            return if p.kit.dig_cd <= 0.0 { None } else { Some("cooldown") };
        }
        if p.champ == RUMBLEHORN && slot == 1 && p.kit.fetch_left > 0.0 {
            if p.effects.has(EffectKind::Root) {
                return Some("rooted");
            }
            return None;
        }
        if p.champ == MIRETOAD && slot == 3
            && (p.kit.swallow_victim.is_some() || p.kit.swallow_spar.is_some())
        {
            return None;
        }
        if p.champ == BUNKERCRAB && slot == 3 && p.kit.crane_claw.is_some() {
            return None;
        }
        if p.champ == TUSKRAM && slot == 3 && p.kit.snowball.is_some() {
            return None;
        }
        if p.champ == SLEETJAW && slot == 1 && p.kit.ink_submerged > 0.0 {
            return None;
        }
        if p.champ == 1 && slot == 1
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow)
        {
            if p.kit.shadow_w_cd > 0.0 {
                return Some("cooldown");
            }
            if p.effects.has(EffectKind::Root) {
                return Some("rooted");
            }
            return None;
        }
        if p.champ == 1 && slot == 2 && p.kit.shadow_e_recast > 0.0
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow)
        {
            if p.effects.has(EffectKind::Root) {
                return Some("rooted");
            }
            return None;
        }
        if p.champ == GLASSVEIL && slot == 2
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::VeilGhost)
        {
            return None;
        }
        if p.champ == GLASSVEIL && slot == 1 && p.kit.mirror_spin_left > 0.0 {
            return None;
        }
        if p.champ == PUFFGUARD && slot == 3
            && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::PuffClone)
        {
            return None;
        }
        if p.champ == SOOTBARREL && slot == 3
            && p.kit.gordie_powerplay > 0.0 && p.kit.gordie_onetimer > 0
        {
            return None;
        }
        if p.champ == VOLTRAM && slot == 2 {
            let max_zips = ability_spec(VOLTRAM, 2).power_at(2, p.ranks[2].max(1)).round() as u8;
            if p.kit.volt_zip_cd > 0.0 || p.kit.volt_zip_used >= max_zips {
                return Some("cooldown");
            }
            if p.effects.has(EffectKind::Root) {
                return Some("rooted");
            }
            if p.mana < spec.mana_at(p.ranks[slot].max(1)) {
                return Some("mana");
            }
            return None;
        }
        if p.cooldown[slot] > 0.0 { return Some("cooldown"); }
        if p.champ == HOOKBILL && matches!(slot, 0 | 1 | 2) && self.hookbill_hook_out(index) {
            return Some("hook_out");
        }
        if (spec.shape.moves() || p.champ == 1 && slot == 3
            || p.champ == NIGHTLYNX && matches!(slot, 1 | 2)
            || p.champ == FLICKERFANG && slot == 3
            || p.champ == GLASSVEIL && slot == 3)
            && p.effects.has(EffectKind::Root) {
            return Some("rooted");
        }
        if p.mana < spec.mana_at(p.ranks[slot].max(1)) { return Some("mana"); }
        if p.champ == VOLTRAM && slot == 1 && self.voltbun_w_targets(index) == 0 {
            return Some("no_target");
        }
        if p.champ == TUSKRAM && slot == 1 && self.tuskram_fling_targets(index) == 0 {
            return Some("no_target");
        }
        None
    }
    /// A key press: the cast time runs, then the ability is released.
    pub(super) fn begin_cast(&mut self, index: usize, slot: usize, yaw: f32,
        events: &mut Vec<Value>) -> bool {
        if self.cast_block(index, slot).is_some() { return false; }
        let p = &self.players[index];
        let champ = p.champ;
        let spec = active_ability_spec(champ, p.kit.feral, slot);
        let second_press = (champ == FLINTFINCH && slot == 3 && p.kit.roost > 0.0)
            || (champ == GLASSVEIL && slot == 3
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::MirrorClone))
            || (champ == HONEYGRIT && slot == 3
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::HiveTitan))
            || (champ == ECHOJAY && slot == 3
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BansheeClone))
            || (champ == KESTREL && slot == 0 && p.kit.flip_q_cd <= 0.0
                && self.skillshots.iter().any(|s| s.owner == index && matches!(s.slot, 0 | 3) && s.bounces > 0))
            || (champ == CINDERCLAW && slot == 1 && p.kit.furnace_left > 0.0 && p.kit.furnace_age >= 1.5)
            || (champ == RUMBLEHORN && slot == 0 && p.kit.dig_cd <= 0.0
                && (p.cooldown[0] > 0.0 || self.zones.iter().filter(|z| z.owner == index && z.kind == ZoneKind::BuriedBone).count() >= 3)
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BuriedBone
                    && (z.x - p.runner.x).hypot(z.z - p.runner.z) <= 14.0))
            || (champ == RUMBLEHORN && slot == 1 && p.kit.fetch_left > 0.0)
            || (champ == MIRETOAD && slot == 3
                && (p.kit.swallow_victim.is_some() || p.kit.swallow_spar.is_some()))
            || (champ == BUNKERCRAB && slot == 3 && p.kit.crane_claw.is_some())
            || (champ == TUSKRAM && slot == 3 && p.kit.snowball.is_some())
            || (champ == SLEETJAW && slot == 1 && p.kit.ink_submerged > 0.0)
            || (champ == 1 && slot == 1
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow))
            || (champ == 1 && slot == 2 && p.kit.shadow_e_recast > 0.0
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow))
            || (champ == GLASSVEIL && slot == 2
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::VeilGhost))
            || (champ == GLASSVEIL && slot == 1 && p.kit.mirror_spin_left > 0.0)
            || (champ == PUFFGUARD && slot == 3
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::PuffClone))
            || (champ == SOOTBARREL && slot == 3
                && p.kit.gordie_powerplay > 0.0 && p.kit.gordie_onetimer > 0);
        if spec.cast_time <= 0.0 || second_press {
            return self.cast(index, slot, yaw, events);
        }
        if matches!(spec.shape, Shape::Enemy)
            && matches!((champ, slot), (MIRETOAD, 3))
        {
            let reach = p.aim_reach;
            let has_champ = self.aimed_enemy(index, yaw, reach, spec.range).is_some()
                || (champ == MIRETOAD && slot == 3
                    && self.aimed_swallow_ally(index, yaw, reach, spec.range).is_some());
            let has_spar = self.time < DRAFT && {
                let spar = &self.spar[p.team as usize];
                (spar.x - p.runner.x).hypot(spar.z - p.runner.z) <= spec.range + 0.25
            };
            if !has_champ && !has_spar {
                return false;
            }
        }
        let reach = p.aim_reach;
        let end = p.aim_end;
        let (seat, team, x, z) = (p.seat, p.team, p.runner.x, p.runner.z);
        let (dx, dz) = direction(yaw);
        let (tx, tz) = match spec.shape {
            Shape::Circle { .. } | Shape::Zone { .. } | Shape::Trap => {
                end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range))
            }
            Shape::Dash | Shape::Leap | Shape::Blink => {
                let travel = if reach > 0.0 { spec.dash.min(reach.max(1.0)) } else { spec.dash };
                self.dash_end_for_team(team, (x, z), yaw, travel, spec.shape.crosses_walls())
            }
            Shape::Own => (x, z),
            Shape::Ally => {
                let ally = self.pointer_ally(index, yaw, reach, spec.range);
                (self.players[ally].runner.x, self.players[ally].runner.z)
            }
            Shape::Enemy => {
                if let Some(enemy) = self.aimed_enemy(index, yaw, reach, spec.range) {
                    (self.players[enemy].runner.x, self.players[enemy].runner.z)
                } else {
                    end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range))
                }
            }
            Shape::Strike { .. } if end.is_some() => end.unwrap(),
            Shape::Line { .. } | Shape::Strike { .. } | Shape::Cone { .. }
            | Shape::Toss { .. } | Shape::Beam { .. } | Shape::Wave { .. } => {
                (x + dx * spec.range, z + dz * spec.range)
            }
        };
        let (shape_name, width, radius, degrees) = match spec.shape {
            Shape::Line { width, .. } => ("line", Some(width), None, None),
            Shape::Strike { width } => ("strike", Some(width), None, None),
            Shape::Cone { degrees } => ("cone", None, None, Some(degrees)),
            Shape::Circle { radius, .. } => ("circle", None, Some(radius), None),
            Shape::Zone { radius, .. } => ("zone", None, Some(radius), None),
            Shape::Trap => ("trap", None, (spec.blast > 0.0).then_some(spec.blast), None),
            Shape::Own => ("own", None, (spec.blast > 0.0).then_some(spec.blast), None),
            Shape::Ally => ("ally", None, None, None),
            Shape::Enemy => ("enemy", None, (spec.blast > 0.0).then_some(spec.blast), None),
            Shape::Toss { width, .. } => ("toss", Some(width), None, None),
            Shape::Dash => ("dash", None, (spec.blast > 0.0).then_some(spec.blast), None),
            Shape::Leap => ("leap", None, (spec.blast > 0.0).then_some(spec.blast), None),
            Shape::Blink => ("blink", None, None, None),
            Shape::Beam { width } => ("beam", Some(width), None, None),
            Shape::Wave { width, .. } => ("wave", Some(width), None, None),
        };
        self.reveal_actor(index);
        self.face_action(index, yaw);
        self.players[index].aim_end = None;
        if champ == PEBBLEPOP && slot == 3 {
            self.players[index].kit.slingshot_origin = Some((x, z));
        }
        self.players[index].kit.casting = Some(Casting { slot, yaw, reach, end,
            left: spec.cast_time, total: spec.cast_time });
        let mut ev = json!({"kind":"crownfall_cast_start","seat":seat,"champ":champ,
            "slot":slot,"x":x,"z":z,"tx":tx,"tz":tz,"yaw":yaw,"reach":reach,
            "range":spec.range,"seconds":spec.cast_time,"shape":shape_name,
            "width":width,"radius":radius});
        if let Some(deg) = degrees {
            ev["degrees"] = json!(deg);
        }
        events.push(ev);
        true
    }
    /// Runs a cast time down; the ability is released when it ends, and
    /// lost with nothing spent when the caster is stunned, knocked or
    /// silenced first.
    pub(super) fn step_casting(&mut self, index: usize, dt: f32, events: &mut Vec<Value>) {
        let Some(mut casting) = self.players[index].kit.casting else { return };
        let p = &mut self.players[index];
        let spec = active_ability_spec(p.champ, p.kit.feral, casting.slot);
        let root_cancelled = p.effects.has(EffectKind::Root)
            && (spec.shape.moves()
                || p.champ == 1 && casting.slot == 3
                || p.champ == NIGHTLYNX && matches!(casting.slot, 1 | 2)
                || p.champ == FLICKERFANG && casting.slot == 3
                || p.champ == GLASSVEIL && casting.slot == 3);
        if p.effects.cannot_cast() || p.respawn > 0.0 || p.hp <= 0.0 || root_cancelled {
            p.kit.casting = None;
            p.kit.slingshot_origin = None;
            events.push(json!({"kind":"crownfall_cast_cancel","seat":p.seat,
                "slot":casting.slot}));
            return;
        }
        casting.left -= dt;
        if casting.left > 0.0 {
            let is_pebble_r = p.champ == PEBBLEPOP && casting.slot == 3;
            p.kit.casting = Some(casting);
            if is_pebble_r {
                // Pull Pebblepop & every champion getting ready inside the 3.8u pocket smoothly into
                // position along the taut slingshot line as the elastic bands stretch backward!
                let origin = self.players[index].kit.slingshot_origin
                    .unwrap_or((self.players[index].runner.x, self.players[index].runner.z));
                let team = self.players[index].team;
                let (dx, dz) = direction(casting.yaw);
                let (sx, sz) = (dz, -dx); // perpendicular line across the slingshot
                let share = (1.0 - casting.left / casting.total.max(0.01)).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - share) * (1.0 - share);
                let pull_back = 0.35 + 2.35 * ease;
                let pouch = (origin.0 - dx * pull_back, origin.1 - dz * pull_back);
                let layout = self.layout();

                // Gather eligible riders inside 3.8u of origin (Pebblepop centered, others sorted side-to-side)
                let mut others: Vec<(usize, f32)> = self.players.iter().enumerate()
                    .filter(|&(i, pl)| {
                        if i == index || !pl.in_play() || pl.effects.untouchable() { return false; }
                        if (pl.runner.x - origin.0).hypot(pl.runner.z - origin.1) > 4.2 { return false; }
                        if !self.same_duel_realm(index, Some(i)) { return false; }
                        if pl.team == team && pl.recall > 0.0 { return false; }
                        true
                    })
                    .map(|(i, pl)| {
                        let proj = (pl.runner.x - origin.0) * sx + (pl.runner.z - origin.1) * sz;
                        (i, proj)
                    })
                    .collect();
                others.sort_by(|a, b| a.1.total_cmp(&b.1));
                let mut lined: Vec<(usize, f32)> = vec![(index, 0.0)];
                let slots = [-1.15f32, 1.15, -2.25, 2.25, -3.05, 3.05];
                for (k, (ri, _)) in others.into_iter().enumerate() {
                    let off = slots.get(k).copied().unwrap_or(0.0);
                    lined.push((ri, off));
                }
                for (ri, off) in lined {
                    let target = layout.clamp_bounds((pouch.0 + sx * off, pouch.1 + sz * off));
                    let pl = &mut self.players[ri];
                    let mx = target.0 - pl.runner.x;
                    let mz = target.1 - pl.runner.z;
                    let d = mx.hypot(mz);
                    let max_step = (12.0 * dt).min(d);
                    if d > 0.01 {
                        pl.runner.x += mx / d * max_step;
                        pl.runner.z += mz / d * max_step;
                    }
                    pl.facing = casting.yaw;
                }
                // In Draft Practice, also line up the sparring bot on the slingshot band if in range!
                if self.time < DRAFT {
                    let sp = &mut self.spar[team as usize];
                    if (sp.x - origin.0).hypot(sp.z - origin.1) <= 4.2 {
                        let off = if (sp.x - origin.0) * sx + (sp.z - origin.1) * sz >= 0.0 { 1.15 } else { -1.15 };
                        let target = layout.clamp_bounds((pouch.0 + sx * off, pouch.1 + sz * off));
                        let mx = target.0 - sp.x;
                        let mz = target.1 - sp.z;
                        let d = mx.hypot(mz);
                        let max_step = (12.0 * dt).min(d);
                        if d > 0.01 {
                            sp.x += mx / d * max_step;
                            sp.z += mz / d * max_step;
                        }
                    }
                }
            }
            return;
        }
        p.kit.casting = None;
        p.aim_reach = casting.reach;
        p.aim_end = casting.end;
        self.cast(index, casting.slot, casting.yaw, events);
    }
    /// Releases an ability: pays for it and does what it does.
    pub(super) fn cast(&mut self, index: usize, slot: usize, yaw: f32, events: &mut Vec<Value>) -> bool {
        if self.cast_block(index, slot).is_some() { return false; }
        let champ = self.players[index].champ;
        let feral = self.players[index].kit.feral;
        let spec = active_ability_spec(champ, feral, slot);
        // The draft is a preview: everything can be tried at its first rank.
        let rank = self.players[index].ranks[slot].max(1);
        let stats = self.players[index].stats();
        let seat = self.players[index].seat;
        let team = self.players[index].team;
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let reach = self.players[index].aim_reach;
        let aim_end = self.players[index].aim_end.take();
        // Second presses and casts that need a target settle before anything is paid.
        #[derive(Clone, Copy)]
        enum VeilTarget {
            Champion(usize),
            Minion(usize),
            Spar,
        }
        let mut enemy = None;
        let mut swallow_ally = None;
        let mut enemy_spar = false;
        let mut plucked = Vec::new();
        let mut plucked_pets = Vec::new();
        let mut plucked_spar: u8 = 0;
        let mut guardian_target = None;
        let mut veil_target = None;
        let mut volt_zip_target: Option<((f32, f32), Option<u32>)> = None;
        match (champ, slot) {
            (FLINTFINCH, 3) if self.players[index].kit.roost > 0.0 => {
                self.players[index].kit.roost = 0.0;
                events.push(json!({"kind":"crownfall_roost","seat":seat,"on":false,
                    "x":from.0,"z":from.1}));
                return true;
            }
            (GLASSVEIL, 3) if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::MirrorClone) => {
                let target = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, 24.0));
                if let Some(z) = self.zones.iter_mut()
                    .find(|z| z.owner == index && z.kind == ZoneKind::MirrorClone) {
                    z.end = target;
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"mirror_clone",
                        "seat":seat,"x":target.0,"z":target.1,"radius":1.4}));
                }
                return true;
            }
            (HONEYGRIT, 3) if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::HiveTitan) => {
                let target = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, 24.0));
                if let Some(z) = self.zones.iter_mut()
                    .find(|z| z.owner == index && z.kind == ZoneKind::HiveTitan) {
                    z.end = target;
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"hive_titan",
                        "seat":seat,"x":target.0,"z":target.1,"radius":1.6}));
                }
                return true;
            }
            (ECHOJAY, 3) if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BansheeClone) => {
                let target = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, 24.0));
                if let Some(z) = self.zones.iter_mut()
                    .find(|z| z.owner == index && z.kind == ZoneKind::BansheeClone) {
                    z.end = target;
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"banshee_clone",
                        "seat":seat,"x":target.0,"z":target.1,"radius":1.5}));
                }
                return true;
            }
            (SOOTBARREL, 3) if self.players[index].kit.gordie_powerplay > 0.0
                && self.players[index].kit.gordie_onetimer > 0 =>
            {
                // Gordie R Recast (Hat Trick Slap!): consume 1 spiraling Overtime Puck to rip a blistering
                // 180% Attack damage 3D puck straight toward cursor that explodes in a 1.0s STUN ice shockwave!
                self.players[index].kit.gordie_onetimer -= 1;
                self.face_action(index, yaw);
                self.reveal_actor(index);
                let ot_dmg = stats.attack * 1.80;
                let stun_ctrl = Some(Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 });
                let (dx, dz) = direction(yaw);
                self.launch_skillshot(index, 3, yaw, 11.5, ot_dmg, stun_ctrl);
                if let Some(s) = self.skillshots.last_mut() {
                    s.vx = dx * 32.0;
                    s.vz = dz * 32.0;
                    s.radius = 0.72;
                    s.empowered = true;
                }
                events.push(json!({"kind":"pet_arena_cast","seat":seat,"champ":SOOTBARREL,
                    "slot":3,"x":from.0,"z":from.1,"yaw":yaw,"reach":11.5}));
                return true;
            }
            (CINDERCLAW, 1) if self.players[index].kit.furnace_left > 0.0
                && self.players[index].kit.furnace_age >= 1.5 =>
            {
                // Ignis W Recast (Blast Furnace Detonation!): erupts in a 3.8u fiery blast knocking back adjacent foes!
                self.players[index].kit.furnace_left = 0.0;
                self.players[index].kit.furnace_age = 0.0;
                let burst_dmg = spec.damage_at(1, rank, &stats) * 0.95;
                let blast_r = 3.8;
                let knock_ctrl = Some(Control { kind: EffectKind::Knock, seconds: 0.35, strength: 2.4 });
                for victim in self.champions_near(team, true, from, blast_r) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - from.0, vp.1 - from.1);
                    let d = ox.hypot(oz).max(0.01);
                    let push = (ox / d * 2.4 / 0.35, oz / d * 2.4 / 0.35);
                    self.ability_strike(index, victim, 1, burst_dmg, knock_ctrl, push, events);
                    self.ignis_ignite(index, victim, 22.0, events);
                }
                if self.time >= DRAFT {
                    self.blast_pets(index, from, blast_r, burst_dmg, knock_ctrl, events);
                } else {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < blast_r {
                        self.damage_spar_bot(team as usize, burst_dmg);
                        self.burn_spar(index, 3.5);
                        self.ignis_add_heat(index, 22.0, events);
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CINDERCLAW,
                    "slot":1,"zone":"blast_furnace_detonate","x":from.0,"z":from.1,"radius":blast_r}));
                return true;
            }
            (RUMBLEHORN, 0) if self.players[index].kit.dig_cd <= 0.0
                && (self.players[index].cooldown[0] > 0.0
                    || self.zones.iter().filter(|z| z.owner == index && z.kind == ZoneKind::BuriedBone).count() >= 3)
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BuriedBone
                    && (z.x - from.0).hypot(z.z - from.1) <= 14.0) =>
            {
                // Marrow Q Recast (DIG!): excavate nearest Cursed Femur for 135% AoE physical damage,
                // 1.0 s knock-up Stun, and an empowered Bone Club basic attack!
                let ref_pt = aim_end.unwrap_or(from);
                if let Some(zi) = self.zones.iter().enumerate()
                    .filter(|(_, z)| z.owner == index && z.kind == ZoneKind::BuriedBone
                        && (z.x - from.0).hypot(z.z - from.1) <= 14.0)
                    .min_by(|a, b| (a.1.x - ref_pt.0).hypot(a.1.z - ref_pt.1)
                        .total_cmp(&(b.1.x - ref_pt.0).hypot(b.1.z - ref_pt.1)))
                    .map(|(i, _)| i)
                {
                    let bone = self.zones.remove(zi);
                    let at = (bone.x, bone.z);
                    let rank = self.players[index].ranks[0].max(1);
                    let stats = self.players[index].stats();
                    let dig_dmg = ability_spec(RUMBLEHORN, 0).damage_at(0, rank, &stats) * 1.35;
                    let blast_r = ability_spec(RUMBLEHORN, 0).blast;
                    let stun = Some(Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 });
                    self.players[index].kit.empower = 4.5;
                    self.players[index].kit.dig_cd = 0.25;
                    self.face_action(index, (at.0 - from.0).atan2(at.1 - from.1));
                    self.hit_circle(index, 0, at, blast_r, dig_dmg, stun, events);
                    if self.time < DRAFT {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < blast_r + 0.55 {
                            self.damage_spar_bot(team as usize, dig_dmg);
                            self.stun_spar(index, 1.0, events);
                        }
                    }
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                        "slot":0,"zone":"dig_up","x":at.0,"z":at.1,"radius":blast_r}));
                }
                return true;
            }
            (RUMBLEHORN, 1) if self.players[index].kit.fetch_left > 0.0 => {
                // Marrow W Recast (FETCH!): sprint straight to the embedded rib-bone, catching enemy
                // projectiles along the path and ripping it out on arrival for 140% burst + 50% Slow!
                let dest_raw = if let Some(victim) = self.players[index].kit.fetch_target {
                    if self.players.get(victim).is_some_and(|p| p.team != team && p.in_play()) {
                        (self.players[victim].runner.x, self.players[victim].runner.z)
                    } else {
                        self.players[index].kit.fetch_pos.unwrap_or(from)
                    }
                } else if self.players[index].kit.fetch_spar && self.time < DRAFT {
                    (self.spar[team as usize].x, self.spar[team as usize].z)
                } else {
                    self.players[index].kit.fetch_pos.unwrap_or(from)
                };
                let (ox, oz) = (dest_raw.0 - from.0, dest_raw.1 - from.1);
                let dist = ox.hypot(oz).min(11.5);
                let fetch_yaw = if dist > 0.05 { ox.atan2(oz) } else { yaw };
                let landing = self.dash_end_for_team(team, from, fetch_yaw, dist, true);
                let rank = self.players[index].ranks[1].max(1);
                let stats = self.players[index].stats();
                let raw = ability_spec(RUMBLEHORN, 1).damage_at(1, rank, &stats);
                self.players[index].kit.fetch_left = 0.0;
                self.face_action(index, fetch_yaw);
                self.start_dash_travel(index, 1, from, landing, raw, None, events);
                return true;
            }
            (KESTREL, 0) if self.players[index].kit.flip_q_cd <= 0.0
                && self.skillshots.iter().any(|s| s.owner == index && matches!(s.slot, 0 | 3) && s.bounces > 0) =>
            {
                // Barnaby Q Recast: swing mechanical flipper to redirect & supercharge nearest sphere toward cursor!
                let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, 14.0));
                if let Some(si) = self.skillshots.iter().enumerate()
                    .filter(|(_, s)| s.owner == index && matches!(s.slot, 0 | 3) && s.bounces > 0)
                    .min_by(|a, b| (a.1.x - from.0).hypot(a.1.z - from.1)
                        .total_cmp(&(b.1.x - from.0).hypot(b.1.z - from.1)))
                    .map(|(i, _)| i)
                {
                    let s = &mut self.skillshots[si];
                    let (rx, rz) = (aim.0 - s.x, aim.1 - s.z);
                    let rd = rx.hypot(rz).max(0.01);
                    let (ux, uz) = if rd > 0.25 { (rx / rd, rz / rd) } else { direction(yaw) };
                    let spd = (s.vx.hypot(s.vz) * 1.30).clamp(22.0, 36.0);
                    s.vx = ux * spd;
                    s.vz = uz * spd;
                    s.bounces = s.bounces.saturating_sub(1);
                    s.ricocheted = true;
                    s.damage *= 1.12;
                    s.remaining = s.remaining.max(11.0);
                    s.hit_champs.clear();
                    s.hit_pets.clear();
                    s.hit_spar = false;
                    let (sx, sz, sid, sslot, syaw) = (s.x, s.z, s.id, s.slot, s.vx.atan2(s.vz));
                    self.players[index].kit.flip_q_cd = 0.35;
                    self.face_action(index, yaw);
                    events.push(json!({"kind":"crownfall_ricochet","seat":seat,"champ":KESTREL,
                        "slot":sslot,"id":sid,"x":sx,"z":sz,"yaw":syaw,"flipper":true}));
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"flipper_swing",
                        "seat":seat,"x":from.0,"z":from.1,"radius":2.0}));
                }
                return true;
            }
            (MIRETOAD, 3)
                if self.players[index].kit.swallow_victim.is_some()
                    || self.players[index].kit.swallow_spar.is_some() =>
            {
                self.face_action(index, yaw);
                if self.players[index].kit.swallow_victim.is_some() {
                    self.release_swallow(index, yaw, events);
                } else {
                    self.release_swallow_spar(index, yaw, events);
                }
                return true;
            }
            (BUNKERCRAB, 3) if self.players[index].kit.crane_claw.is_some() => {
                // Live arcade crane mouse steering: glide the hoisted champion toward the aimed point!
                let steer = self.aim_point(index, yaw, reach, CRANE_LEASH);
                if let Some(ref mut claw) = self.players[index].kit.crane_claw {
                    claw.target = steer;
                }
                return true;
            }
            (TUSKRAM, 3) if self.players[index].kit.snowball.is_some() => {
                self.face_action(index, yaw);
                self.detonate_snowball(index, events);
                return true;
            }
            (1, 1) if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow) => {
                // Zed-style Living Shadow swap: swap positions with your active shadow (shadow stays alive at your old spot!),
                // slicing every enemy along the path for scaling physical damage!
                if let Some(pos) = self.zones.iter().position(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow) {
                    let sx = self.zones[pos].x;
                    let sz = self.zones[pos].z;
                    let dest = self.layout().clamp_bounds((sx, sz));
                    self.zones[pos].x = from.0;
                    self.zones[pos].z = from.1;
                    self.shadepaw_shadow_path_strike(index, 1, from, dest, events);
                    self.players[index].runner.x = dest.0;
                    self.players[index].runner.z = dest.1;
                    self.players[index].kit.travel = None;
                    self.players[index].kit.claw_primed = true;
                    self.players[index].kit.shadow_w_cd = 0.35;
                    self.players[index].kit.shadow_e_recast = 0.0;
                    events.push(json!({"kind":"crownfall_shadow_swap","seat":seat,
                        "from_x":from.0,"from_z":from.1,"to_x":dest.0,"to_z":dest.1}));
                }
                return true;
            }
            (1, 2) if self.players[index].kit.shadow_e_recast > 0.0
                && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow) => {
                // Shadow Slash 3s recast: snap right back to the other shadow, slicing every enemy along the path for scaling physical damage!
                self.players[index].kit.shadow_e_recast = 0.0;
                if let Some(pos) = self.zones.iter().position(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow) {
                    let sx = self.zones[pos].x;
                    let sz = self.zones[pos].z;
                    self.zones.remove(pos);
                    let dest = self.layout().clamp_bounds((sx, sz));
                    self.shadepaw_shadow_path_strike(index, 2, from, dest, events);
                    self.players[index].runner.x = dest.0;
                    self.players[index].runner.z = dest.1;
                    self.players[index].kit.travel = None;
                    self.players[index].kit.claw_primed = true;
                    self.players[index].auto_cd = 0.0;
                    self.cancel_attack(index);
                    events.push(json!({"kind":"crownfall_shadow_swap","seat":seat,
                        "from_x":from.0,"from_z":from.1,"to_x":dest.0,"to_z":dest.1}));
                }
                return true;
            }
            (GLASSVEIL, 2) if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::VeilGhost) => {
                // Glassveil E Ghost Step recast: snap right back to your Ghost anchor!
                if let Some(pos) = self.zones.iter().position(|z| z.owner == index && z.kind == ZoneKind::VeilGhost) {
                    let gx = self.zones[pos].x;
                    let gz = self.zones[pos].z;
                    self.zones.remove(pos);
                    let dest = self.layout().clamp_bounds((gx, gz));
                    self.players[index].runner.x = dest.0;
                    self.players[index].runner.z = dest.1;
                    self.players[index].kit.travel = None;
                    events.push(json!({"kind":"crownfall_shadow_swap","seat":seat,
                        "from_x":from.0,"from_z":from.1,"to_x":dest.0,"to_z":dest.1}));
                }
                return true;
            }
            (GLASSVEIL, 1) if self.players[index].kit.mirror_spin_left > 0.0 => {
                // Re-press W early to detonate Mirror Cyclone immediately (on self + active Ghost/Clone!).
                let raw = self.players[index].kit.mirror_spin_raw;
                self.players[index].kit.mirror_spin_left = 0.0;
                let slow = Some(Control { kind: EffectKind::Slow, seconds: 1.2, strength: 0.30 });
                self.hit_circle(index, 1, from, 3.4, raw * 0.65, slow, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,"slot":1,
                    "zone":"mirror_cyclone_pop","x":from.0,"z":from.1,"radius":3.4}));
                let echoes: Vec<(f32, f32)> = self.zones.iter()
                    .filter(|z| z.owner == index && matches!(z.kind, ZoneKind::VeilGhost | ZoneKind::MirrorClone))
                    .map(|z| (z.x, z.z))
                    .collect();
                for pos in echoes {
                    self.hit_circle(index, 1, pos, 3.4, raw * 0.45, slow, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,"slot":1,
                        "zone":"mirror_cyclone_pop","x":pos.0,"z":pos.1,"radius":3.4}));
                }
                return true;
            }
            (PUFFGUARD, 3) if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::PuffClone) => {
                // Clone Chorus recast: swap into the clone nearest cursor & knockback-pop old spot!
                let aim = self.aim_point(index, yaw, reach, 9.0);
                if let Some((ci, _)) = self.zones.iter().enumerate()
                    .filter(|(_, z)| z.owner == index && z.kind == ZoneKind::PuffClone)
                    .map(|(i, z)| (i, (z.x - aim.0).hypot(z.z - aim.1)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                {
                    let cx = self.zones[ci].x;
                    let cz = self.zones[ci].z;
                    let raw = self.zones[ci].raw;
                    self.zones.remove(ci);
                    // Knockback pop at old body spot!
                    self.hit_circle(index, 3, from, 3.6, raw * 0.55,
                        Some(Control { kind: EffectKind::Knock, seconds: 0.4, strength: 2.6 }), events);
                    let dest = self.layout().clamp_bounds((cx, cz));
                    self.players[index].runner.x = dest.0;
                    self.players[index].runner.z = dest.1;
                    self.players[index].kit.travel = None;
                    events.push(json!({"kind":"crownfall_shadow_swap","seat":seat,
                        "from_x":from.0,"from_z":from.1,"to_x":dest.0,"to_z":dest.1}));
                }
                return true;
            }
            (MIRETOAD, 3) => {
                let e = self.aimed_enemy(index, yaw, reach, spec.range);
                let a = self.aimed_swallow_ally(index, yaw, reach, spec.range);
                let aim = self.aim_point(index, yaw, reach, spec.range);
                let spar_aim_dist = if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    ((spar.x - from.0).hypot(spar.z - from.1) <= spec.range + 0.25)
                        .then(|| (spar.x - aim.0).hypot(spar.z - aim.1))
                } else {
                    None
                };
                match (e, a) {
                    (Some(ei), Some(ai)) => {
                        let de = (self.players[ei].runner.x - aim.0).hypot(self.players[ei].runner.z - aim.1);
                        let da = (self.players[ai].runner.x - aim.0).hypot(self.players[ai].runner.z - aim.1);
                        if da < de { swallow_ally = Some(ai); } else { enemy = Some(ei); }
                    }
                    (Some(ei), None) => { enemy = Some(ei); }
                    (None, Some(ai)) => {
                        let da = (self.players[ai].runner.x - aim.0).hypot(self.players[ai].runner.z - aim.1);
                        if spar_aim_dist.is_some_and(|ds| ds < da) {
                            enemy_spar = true;
                        } else {
                            swallow_ally = Some(ai);
                        }
                    }
                    (None, None) => {
                        if spar_aim_dist.is_some() {
                            enemy_spar = true;
                        }
                    }
                }
                if enemy.is_none() && swallow_ally.is_none() && !enemy_spar { return false; }
            }
            (1, 3) => {
                enemy = self.aimed_enemy(index, yaw, reach, spec.range);
                if enemy.is_none() && self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) <= spec.range + 0.6 {
                        enemy_spar = true;
                    }
                }
                if enemy.is_none() && !enemy_spar { return false; }
            }
            (DUSKQUILL, 1) => {
                plucked = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range)
                    .filter_map(|(victim, p)| p.effects.find(EffectKind::Mark, Some(seat),
                        TAG_QUILL).map(|row| (victim, row.strength)))
                    .collect();
                plucked_pets = self.pet_quills.iter().filter(|row| row.seat == seat)
                    .filter_map(|row| self.minions.iter().position(|m| m.id == row.id
                        && m.hp > 0.0 && (m.x - from.0).hypot(m.z - from.1) <= spec.range)
                        .map(|minion| (minion, row.count)))
                    .collect();
                if self.kind == 1 && self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if spar.quills > 0 && (spar.x - from.0).hypot(spar.z - from.1) <= spec.range {
                        plucked_spar = spar.quills;
                    }
                }
                if plucked.is_empty() && plucked_pets.is_empty() && plucked_spar == 0 { return false; }
            }
            (NIGHTLYNX, 1) => {
                guardian_target = self.guardian_leap_target(index, yaw, reach);
                if guardian_target.is_none() { return false; }
            }
            (NIGHTLYNX, 2) => {
                let aim = self.aim_point(index, yaw, reach, spec.range);
                let champ_target = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range
                        && p.effects.find(EffectKind::Mark, Some(seat), TAG_VEIL).is_some())
                    .min_by(|a, b| {
                        let da = (a.1.runner.x - aim.0).hypot(a.1.runner.z - aim.1);
                        let db = (b.1.runner.x - aim.0).hypot(b.1.runner.z - aim.1);
                        da.total_cmp(&db)
                    })
                    .map(|(victim, _)| VeilTarget::Champion(victim));
                let pet_target = self.players[index].kit.veil_pet.and_then(|(id, left)| {
                    (left > 0.0).then(|| self.minions.iter().position(|m| m.id == id
                        && m.hp > 0.0 && m.team != team
                        && (m.x - from.0).hypot(m.z - from.1) <= spec.range))
                        .flatten()
                        .map(VeilTarget::Minion)
                });
                let spar_target = (self.kind == 1 && self.time < DRAFT
                    && self.players[index].kit.veil_spar > 0.0
                    && (self.spar[team as usize].x - from.0)
                        .hypot(self.spar[team as usize].z - from.1) <= spec.range)
                    .then_some(VeilTarget::Spar);
                veil_target = champ_target.or(pet_target).or(spar_target);
                if veil_target.is_none() { return false; }
            }
            (VOLTRAM, 1) => {
                if self.voltbun_w_targets(index) == 0 {
                    return false;
                }
            }
            (VOLTRAM, 2) => {
                volt_zip_target = self.jolthare_zip_target(index, yaw, reach, aim_end);
                if volt_zip_target.is_none() {
                    return false;
                }
            }
            (SLEETJAW, 1) if self.players[index].kit.ink_submerged > 0.0 => {
                self.emerge_velor_submerged(index, events);
                return true;
            }
            (SLEETJAW, 3) => {
                enemy = self.aimed_enemy(index, yaw, reach, spec.range);
                if enemy.is_none() && self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) <= spec.range + 0.8 {
                        enemy_spar = true;
                    }
                }
                if enemy.is_none() && !enemy_spar {
                    return false;
                }
            }
            _ => {}
        }
        let p = &mut self.players[index];
        p.cooldown[slot] = spec.cooldown_at(slot, rank, stats.haste);
        p.mana -= spec.mana_at(rank);
        p.cast = slot as u8;
        p.action_n = p.action_n.wrapping_add(1);
        self.reveal_actor(index);
        self.face_action(index, yaw);
        self.item_on_cast(index);
        match champ {
            KETTLESHELL => {
                self.players[index].kit.steam = (self.players[index].kit.steam + 25.0).min(100.0);
            }
            QUILLSTRIDE => {
                let p = &mut self.players[index];
                let step = if p.kit.last_rhythm_basic { 1 } else { 1 };
                p.kit.last_rhythm_basic = false;
                p.kit.rhythm = (p.kit.rhythm + step).min(3);
                p.kit.rhythm_left = 4.0;
                let stacks = f32::from(p.kit.rhythm);
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 4.0, 0.072 * stacks));
                p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_PASSIVE, 4.0, 0.096 * stacks));
                events.push(json!({"kind":"crownfall_passive","passive":"rhythm_step",
                    "seat":seat,"x":from.0,"z":from.1,"stacks":p.kit.rhythm}));
            }
            GLASSVEIL => {
                self.players[index].kit.shift_primed = true;
            }
            ECHOJAY if slot != 1 => {
                self.echo_sound_mirror(index, events);
            }
            LOOMMOTH => {
                let stacks = (self.players[index].kit.moon_stacks + 1).min(3);
                self.players[index].kit.moon_stacks = stacks;
                let cap = stats.mana;
                self.players[index].mana = (self.players[index].mana + 10.0).min(cap);
                let bolt = stacks >= 3;
                if bolt {
                    self.players[index].kit.moon_stacks = 0;
                }
                let pulse_dmg = if bolt {
                    25.0 + 5.0 * f32::from(self.players[index].level) + 0.29 * stats.spell
                } else {
                    11.5 + 0.11 * stats.spell
                };
                for victim in self.champions_near(team, true, from, 3.4) {
                    self.passive_hit(index, victim, pulse_dmg, DamageType::Magic, events);
                }
                events.push(json!({"kind":"crownfall_passive","passive":"moonlit_orbit",
                    "seat":seat,"x":from.0,"z":from.1,"bolt":bolt}));
            }
            PEBBLEPOP => {
                self.players[index].kit.quartz_rock = !self.players[index].kit.quartz_rock;
            }
            SNAPCLAW if slot != 0 => {
                self.players[index].kit.claw_heat = (self.players[index].kit.claw_heat + 1).min(4);
            }
            PUFFGUARD if matches!(slot, 0 | 1) => {
                let p = &mut self.players[index];
                p.kit.inflate = (p.kit.inflate + 1).min(3);
                p.kit.inflate_left = 4.0;
                events.push(json!({"kind":"crownfall_passive","passive":"inflate",
                    "seat":seat,"x":from.0,"z":from.1,"stacks":p.kit.inflate}));
            }
            _ => {}
        }
        let damage = spec.damage_at(slot, rank, &stats);
        let (dx, dz) = direction(yaw);
        if cast_opens_deflect(champ, slot) {
            self.players[index].deflect_left = self.players[index].deflect_left.max(DEFLECT_WINDOW);
        } else if self.players[index].has_augment(2, 0)
            && matches!(slot, 1 | 2)
            && self.time >= self.players[index].deflect_aug_ready_at
        {
            self.players[index].deflect_aug_ready_at = self.time + DEFLECT_AUGMENT_ICD;
            self.players[index].deflect_left = self.players[index].deflect_left.max(DEFLECT_AUGMENT_WINDOW);
        }
        if matches!(spec.shape, Shape::Blink) {
            self.trigger_snowstep_mirage(index, events);
        }
        if champ == SOOTBARREL && slot < 3 {
            self.players[index].kit.mimic_slot = Some(slot as u8);
        }
        if champ == 6 {
            self.players[index].kit.snow_mass = (self.players[index].kit.snow_mass + 8.0).min(100.0);
        }
        if champ == ECHOJAY && slot < 3 {
            let p = &mut self.players[index];
            p.kit.echo_history.push((from.0, from.1, yaw, Some((slot as u8, yaw))));
            if p.kit.echo_history.len() > 32 {
                p.kit.echo_history.remove(0);
            }
        }
        let cast_reach = if matches!(spec.shape, Shape::Trap | Shape::Zone { .. } | Shape::Circle { .. }) {
            let at = self.aim_point(index, yaw, reach, spec.range);
            (at.0 - from.0).hypot(at.1 - from.1)
        } else if reach > 0.0 {
            reach.min(spec.range)
        } else {
            0.0
        };
        events.push(json!({"kind":"pet_arena_cast","seat":seat,"champ":champ,
            "slot":slot,"x":from.0,"z":from.1,"yaw":yaw,"reach":cast_reach}));
        let travel = if reach > 0.0 { spec.dash.min(reach.max(1.0)) } else { spec.dash };
        let dash_event = |events: &mut Vec<Value>, landing: (f32, f32)| {
            events.push(json!({"kind":"pet_arena_dash","seat":seat,"champ":champ,
                "slot":slot,"x":from.0,"z":from.1,"target_x":landing.0,"target_z":landing.1}));
        };
        match (champ, slot) {
            (CINDERCLAW, 0) => {
                // Ignis Q (Pyre Strike): wide 100° molten glaive crescent sweep!
                // Outer blade sweet spot (dist >= 3.2) deals +50% bonus damage, 30% slow, and spawns Smoldering Cinders!
                use std::f32::consts::{PI, TAU};
                let Shape::Cone { degrees } = spec.shape else { return true };
                let half = degrees.to_radians() * 0.5;
                let sweet_inner = spec.range * 0.55;
                let mut sweet_hit_pt: Option<(f32, f32)> = None;
                for victim in self.champions_near(team, true, from, spec.range) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let dist = (vp.0 - from.0).hypot(vp.1 - from.1);
                    let ang = ((vp.0 - from.0).atan2(vp.1 - from.1) - yaw + PI).rem_euclid(TAU) - PI;
                    if ang.abs() <= half || dist <= 1.25 {
                        let sweet = dist >= sweet_inner;
                        let hit_dmg = if sweet { damage * 1.30 } else { damage };
                        let ctrl = if sweet { spec.control } else { None };
                        if sweet && sweet_hit_pt.is_none() { sweet_hit_pt = Some(vp); }
                        self.ability_strike(index, victim, 0, hit_dmg, ctrl, (0.0, 0.0), events);
                        self.ignis_ignite(index, victim, if sweet { 22.0 } else { 14.0 }, events);
                    }
                }
                if self.time >= DRAFT {
                    for mi in 0..self.minions.len() {
                        let m = &self.minions[mi];
                        if m.team == team || m.hp <= 0.0 { continue; }
                        let dist = (m.x - from.0).hypot(m.z - from.1);
                        if dist > spec.range { continue; }
                        let ang = ((m.x - from.0).atan2(m.z - from.1) - yaw + PI).rem_euclid(TAU) - PI;
                        if ang.abs() <= half || dist <= 1.25 {
                            let sweet = dist >= sweet_inner;
                            let hit_dmg = if sweet { damage * 1.50 } else { damage };
                            if !self.damage_pet(mi, hit_dmg, Some(index), events) && sweet {
                                self.control_pet(mi, spec.control);
                            }
                        }
                    }
                } else {
                    let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                    let dist = (sp.0 - from.0).hypot(sp.1 - from.1);
                    let ang = ((sp.0 - from.0).atan2(sp.1 - from.1) - yaw + PI).rem_euclid(TAU) - PI;
                    if dist <= spec.range && (ang.abs() <= half || dist <= 1.25) {
                        let sweet = dist >= sweet_inner;
                        self.damage_spar_bot(team as usize, if sweet { damage * 1.50 } else { damage });
                        self.burn_spar(index, 3.5);
                        self.ignis_add_heat(index, if sweet { 25.0 } else { 15.0 }, events);
                        if sweet { sweet_hit_pt = Some(sp); }
                    }
                }
                // Always leave Smoldering Cinders at the outer sweet-spot crescent edge (or struck sweet-spot foe)!
                let cinder_pt = sweet_hit_pt.unwrap_or((from.0 + dx * (spec.range * 0.78), from.1 + dz * (spec.range * 0.78)));
                self.add_active_zone(index, ZoneKind::MagmaPool, cinder_pt, spec.blast, 3.0, damage * 0.52);
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":CINDERCLAW,
                    "slot":0,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (CINDERCLAW, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (CINDERCLAW, 3) => {
                // Ignis R (Cataclysmic Inferno): skyward leap over terrain to slam his molten glaive down!
                let landing = self.dash_end_for_team(team, from, yaw, travel, true);
                self.start_dash_travel(index, 3, from, landing, damage, None, events);
            }
            (TINKERTUSK, 1) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                if self.zones.iter().filter(|z| z.owner == index
                    && z.kind == ZoneKind::ClockTurret).count() >= TURRET_LIMIT {
                    if let Some(oldest) = self.zones.iter().position(|z| z.owner == index
                        && z.kind == ZoneKind::ClockTurret) {
                        self.zones.remove(oldest);
                    }
                }
                self.add_zone(index, ZoneKind::ClockTurret, at, spec.shape.radius(), 0.0,
                    spec.seconds_at(1, rank), damage);
            }
            (STARWEAVER, 0) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let origin = self.zones.iter()
                    .find(|z| z.owner == index && z.kind == ZoneKind::GravityOrb)
                    .map(|z| (z.x, z.z))
                    .unwrap_or(from);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::GravityOrb));
                let id = self.add_zone(index, ZoneKind::GravityOrb, at, spec.shape.radius(), 0.0,
                    spec.seconds_at(0, rank), damage);
                self.zone_end(id, origin);
                self.players[index].kit.gravity_orb_pos = Some(at);
                if self.players[index].kit.abyssal_grab_left > 0.0 {
                    self.players[index].cooldown[0] = self.players[index].cooldown[0].min(0.65);
                }
            }
            (STARWEAVER, 1) => {
                // Tidal Whip: whips the Jellyfish Gravity Orb along a wide curved crescent arc
                // (dynamically curving toward the nearest enemy champion along the path, or
                // slingshot-mirroring it past Starweaver if aimed on top of the orb),
                // damaging, shredding, and sweeping enemies toward the landing spot + hastening Starweaver.
                let existing = self.zones.iter()
                    .find(|z| z.owner == index && z.kind == ZoneKind::GravityOrb)
                    .map(|z| (z.x, z.z));
                let aimed = self.aim_point(index, yaw, reach, spec.range);
                let mut enemy_pts: Vec<(f32, f32)> = self.players.iter()
                    .filter(|p| p.team != team && p.in_play())
                    .map(|p| (p.runner.x, p.runner.z))
                    .collect();
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    enemy_pts.push((sp.x, sp.z));
                }
                let (origin, raw_at, _, _) = starweaver_whip_arc(
                    from,
                    existing,
                    aimed,
                    yaw,
                    spec.range,
                    &enemy_pts,
                );
                let at = self.layout().clamp_bounds(raw_at);
                let bulge = starweaver_whip_bulge(from, origin, at, &enemy_pts);

                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                    1, 2.2, 0.22));
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::GravityOrb));
                let id = self.add_zone(index, ZoneKind::GravityOrb, at, spec.shape.radius(), 0.0,
                    spec.seconds_at(1, rank), damage);
                self.zone_end(id, origin);
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == id) {
                    z.superheat_ticks = 1; // Curved Tidal Whip trajectory flag!
                    z.travelled = bulge;
                }
                self.players[index].kit.gravity_orb_pos = Some(at);
                if self.players[index].kit.abyssal_grab_left > 0.0 {
                    self.players[index].cooldown[1] = self.players[index].cooldown[1].min(0.75);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":STARWEAVER,
                    "slot":1,"zone":"tidal_whip","from_x":origin.0,"from_z":origin.1,
                    "x":at.0,"z":at.1,"bulge":bulge,"radius":spec.shape.radius()}));
            }
            (STARWEAVER, 3) => {
                let at = self.zones.iter()
                    .find(|z| z.owner == index && z.kind == ZoneKind::GravityOrb)
                    .map(|z| {
                        let age = (z.total - z.left).max(0.0);
                        Self::gravity_orb_eval(z.end, (z.x, z.z), age, z.superheat_ticks > 0, z.travelled).0
                    })
                    .unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                let Shape::Circle { delay, .. } = spec.shape else { return true };
                self.add_zone(index, ZoneKind::Supernova, at, spec.shape.radius(), delay, 0.0,
                    damage);
            }
            (CLOCKOWL, 3) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let Shape::Zone { radius, seconds } = spec.shape else { return true };
                self.add_zone(index, ZoneKind::MidnightToll, at, radius, 0.0, seconds, damage);
                self.trigger_global_rewind(index, events);
            }
            (IRONPAW, 0) => {
                let origin = self.players[index].kit.anvil_pos.unwrap_or(from);
                let mut dest = self.aim_point(index, yaw, reach, spec.range);
                if self.layout().in_wall(dest.0, dest.1, 0.45) || !self.layout().in_bounds(dest) {
                    dest = self.layout().walk_target(dest);
                }
                dest = self.layout().clamp_bounds(dest);
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(origin, dest, (p.runner.x, p.runner.z)) <= 0.95)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    self.ability_strike(index, victim, 0, damage, spec.control, (0.0, 0.0),
                        events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if gap_to_segment(origin, dest, (spar.x, spar.z)) <= 0.95 {
                        self.damage_spar_bot(team as usize, damage);
                        if let Some(Control { kind: EffectKind::Slow, seconds, .. }) = spec.control {
                            self.slow_spar(index, seconds);
                        }
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(origin, dest, (m.x, m.z)) <= 0.95
                            && !self.damage_pet(minion, damage, Some(index), events) {
                            self.control_pet(minion, spec.control);
                        }
                    }
                }
                self.players[index].kit.anvil_pos = Some(dest);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":IRONPAW,"slot":0,
                    "zone":"anvil_hurl","from_x":origin.0,"from_z":origin.1,
                    "x":dest.0,"z":dest.1,"radius":1.4}));
            }
            (IRONPAW, 1) => {
                let center = self.players[index].kit.anvil_pos.unwrap_or(from);
                let touched = self.hit_circle(index, 1, center, spec.blast, damage, spec.control,
                    events);
                for victim in touched {
                    if self.players[victim].in_play() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Shred,
                            Some(seat), 1, 3.0, 12.0));
                    }
                }
                if (from.0 - center.0).hypot(from.1 - center.1) <= spec.blast {
                    let shield = spec.shield_at(1, rank, &stats, stats.health);
                    self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":IRONPAW,"slot":1,
                    "zone":"ringing_quake","x":center.0,"z":center.1,"radius":spec.blast}));
            }
            (IRONPAW, 2) => {
                let was_deployed = self.players[index].kit.anvil_pos.is_some();
                let chain_from = self.players[index].kit.anvil_pos.take()
                    .unwrap_or((from.0 + dx * 3.2, from.1 + dz * 3.2));
                let mut hit_any = false;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(chain_from, from, (p.runner.x, p.runner.z)) <= 1.15)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (from.0 - vx, from.1 - vz);
                    let dist = ox.hypot(oz);
                    let pull = (dist - 1.45).clamp(0.0, 2.4);
                    let push = if dist > 0.01 && pull > 0.0 {
                        let speed = pull / 0.28;
                        (ox / dist * speed, oz / dist * speed)
                    } else {
                        (0.0, 0.0)
                    };
                    let control = Some(Control {
                        kind: EffectKind::Knock,
                        seconds: 0.28,
                        strength: pull,
                    });
                    if !self.ability_strike(index, victim, 2, damage, control, push, events).blocked {
                        hit_any = true;
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if gap_to_segment(chain_from, from, (spar.x, spar.z)) <= 1.15 {
                        let (ox, oz) = (from.0 - spar.x, from.1 - spar.z);
                        let dist = ox.hypot(oz);
                        let pull = (dist - 1.45).clamp(0.0, 2.4);
                        self.damage_spar_bot(team as usize, damage);
                        if dist > 0.01 && pull > 0.0 {
                            let speed = pull / 0.28;
                            self.knock_spar(index, ox / dist * speed, oz / dist * speed, 0.28);
                        }
                        hit_any = true;
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(chain_from, from, (m.x, m.z)) <= 1.15 {
                            hit_any = true;
                            if !self.damage_pet(minion, damage, Some(index), events) {
                                self.control_pet(minion, spec.control);
                            }
                        }
                    }
                }
                if hit_any || !was_deployed {
                    let shield = spec.shield_at(2, rank, &stats, stats.health);
                    self.kit_shield(index, index, shield, spec.shield_seconds, 2, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":IRONPAW,"slot":2,
                    "zone":"chain_yank","from_x":chain_from.0,"from_z":chain_from.1,
                    "x":from.0,"z":from.1,"radius":1.2}));
            }
            (IRONPAW, 3) => {
                let center = self.players[index].kit.anvil_pos.unwrap_or(from);
                let Shape::Circle { radius, delay } = spec.shape else { return true };
                self.add_zone(index, ZoneKind::CrucibleSlam, center, radius, delay, 0.0, damage);
                if let Some((ax, az)) = self.players[index].kit.anvil_pos {
                    let dist = (ax - from.0).hypot(az - from.1);
                    if dist <= ANVIL_LEASH + 0.5 && !self.players[index].effects.has(EffectKind::Root) {
                        let landing = if dist > 0.01 {
                            self.dash_end(from, (ax - from.0).atan2(az - from.1), dist, true)
                        } else {
                            from
                        };
                        self.cancel_attack(index);
                        self.players[index].kit.travel = Some(Travel { slot: 3, from,
                            to: landing, left: 0.50, total: 0.50, raw: 0.0, target: None });
                        dash_event(events, landing);
                    }
                }
            }
            (GRITFANG, 0) => {
                let Shape::Strike { width } = spec.shape else { return true };
                let mut end = from;
                for step in 1..=(spec.range / 0.25).ceil() as usize {
                    let gone = (step as f32 * 0.25).min(spec.range);
                    let next = self.layout().clamp_bounds((from.0 + dx * gone, from.1 + dz * gone));
                    if self.time >= DRAFT && !self.layout().line_clear(from, next) { break; }
                    end = next;
                }
                let hit_radius = width * 0.5 + SKILLSHOT_CHAMPION_RADIUS;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(from, end, (p.runner.x, p.runner.z)) < hit_radius)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                let mut healed_any = false;
                for victim in victims {
                    let landed = self.ability_strike(index, victim, 0, damage, spec.control,
                        (0.0, 0.0), events);
                    if !landed.blocked {
                        healed_any = true;
                        if !landed.killed {
                            self.players[victim].effects.apply(Effect::new(EffectKind::Shred,
                                Some(seat), 0, 3.5, 14.0));
                        }
                    }
                }
                if healed_any {
                    let low_mult = if self.players[index].hp < stats.health * 0.5 { 2.0 } else { 1.0 };
                    self.heal(index, (30.0 + 0.03 * stats.health) * low_mult);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if gap_to_segment(from, end, (spar.x, spar.z)) < hit_radius {
                        self.damage_spar_bot(team as usize, damage);
                        self.apply_control_spar(index, spec.control, from, events);
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(from, end, (m.x, m.z))
                                < width * 0.5 + m.kind.stats().radius.max(0.55) {
                            self.damage_pet(minion, damage, Some(index), events);
                        }
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GRITFANG,"slot":0,
                    "zone":"jaw_clamp","x":end.0,"z":end.1,"radius":width}));
            }
            (GRITFANG, 1) => {
                let fortify = spec.power_at(1, rank);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Braced, Some(seat), 1, 2.5, 0.0));
                p.effects.apply(Effect::new(EffectKind::Fortify, Some(seat), 1, 2.5, fortify));
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                self.hit_circle(index, 1, from, spec.blast, damage, spec.control, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GRITFANG,"slot":1,
                    "zone":"bristle_guard","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (GRITFANG, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (GRITFANG, 3) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, true);
                self.start_dash_travel(index, 3, from, landing, damage, None, events);
            }
            (CRAGBEAVER, 0) => {
                let center = self.aim_point(index, yaw, reach, spec.range);
                let (p0, p1) = match aim_end {
                    Some((ex, ez)) if (ex - center.0).hypot(ez - center.1) >= 0.05 => {
                        let (vx, vz) = (ex - center.0, ez - center.1);
                        let len = vx.hypot(vz);
                        let clamped = len.clamp(2.4, 6.0);
                        (center, (center.0 + vx / len * clamped, center.1 + vz / len * clamped))
                    }
                    _ => {
                        let (px, pz) = (-dz, dx);
                        (
                            (center.0 - px * 2.4, center.1 - pz * 2.4),
                            (center.0 + px * 2.4, center.1 + pz * 2.4),
                        )
                    }
                };
                let layout = self.layout();
                let p0 = layout.clamp_bounds(p0);
                let p1 = layout.clamp_bounds(p1);
                let secs = spec.seconds_at(0, rank);
                self.spawn_wall(index, p0, p1, secs);
                self.trigger_timber_mason(index, events);
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(p0, p1, (p.runner.x, p.runner.z)) < 1.2)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    let landed = self.ability_strike(index, victim, 0, damage, spec.control,
                        (0.0, 0.0), events);
                    if !landed.blocked && !landed.killed {
                        let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                        let closest = closest_on_segment(p0, p1, vp);
                        let (ox, oz) = (vp.0 - closest.0, vp.1 - closest.1);
                        let dist = ox.hypot(oz);
                        let (nx, nz) = if dist > 1.0e-4 {
                            (ox / dist, oz / dist)
                        } else {
                            let (wx, wz) = (p1.0 - p0.0, p1.1 - p0.1);
                            let wlen = wx.hypot(wz).max(1.0e-4);
                            (-wz / wlen, wx / wlen)
                        };
                        let nudged = self.layout().clamp_bounds((vp.0 + nx * 0.8, vp.1 + nz * 0.8));
                        if self.time < DRAFT || !self.layout().in_wall(nudged.0, nudged.1, 0.45) {
                            let safe = self.push_out_of_enemy_walls(
                                self.players[victim].team, nudged, CHAMPION_RADIUS);
                            self.players[victim].runner.x = safe.0;
                            self.players[victim].runner.z = safe.1;
                        }
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if gap_to_segment(p0, p1, (spar.x, spar.z)) < 1.2 {
                        self.damage_spar_bot(team as usize, damage);
                        if let Some(Control { kind: EffectKind::Slow, seconds, .. }) = spec.control {
                            self.slow_spar(index, seconds);
                        }
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(p0, p1, (m.x, m.z)) < 1.2
                            && !self.damage_pet(minion, damage, Some(index), events) {
                            self.control_pet(minion, spec.control);
                        }
                    }
                }
                let mid = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CRAGBEAVER,
                    "slot":0,"zone":"ice_rampart","x":mid.0,"z":mid.1,
                    "x0":p0.0,"z0":p0.1,"x1":p1.0,"z1":p1.1,"radius":2.4}));
            }
            (CRAGBEAVER, 2) => {
                let end = self.dash_end_for_team(team, from, yaw, travel, false);
                let run = (end.0 - from.0).hypot(end.1 - from.1);
                let along = |x: f32, z: f32| (x - from.0) * dx + (z - from.1) * dz;
                let met_champ = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && gap_to_segment(from, end, (p.runner.x, p.runner.z)) < 1.2)
                    .map(|(other, p)| (other, along(p.runner.x, p.runner.z)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let met_spar = (self.time < DRAFT).then(|| {
                    let spar = &self.spar[team as usize];
                    (gap_to_segment(from, end, (spar.x, spar.z)) < 1.2)
                        .then(|| along(spar.x, spar.z))
                }).flatten();
                let (stop, target) = match (met_champ, met_spar) {
                    (Some((victim, gap)), spar) if spar.is_none_or(|sg| gap <= sg) => {
                        ((gap - 1.0).clamp(0.0, run), Some(self.players[victim].seat))
                    }
                    (_, Some(sg)) => ((sg - 1.0).clamp(0.0, run), Some(u8::MAX)),
                    _ => (run, None),
                };
                let landing = (from.0 + dx * stop, from.1 + dz * stop);
                self.start_dash_travel(index, 2, from, landing, damage, target, events);
            }
            (CRAGBEAVER, 1) => {
                let mut exploded = Vec::new();
                let mut kept = Vec::with_capacity(self.walls.len());
                for w in std::mem::take(&mut self.walls) {
                    if w.owner == index && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), from) <= 12.0 {
                        exploded.push(w);
                    } else {
                        kept.push(w);
                    }
                }
                self.walls = kept;
                if exploded.is_empty() {
                    self.hit_circle(index, 1, from, 3.2, damage, spec.control, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CRAGBEAVER,
                        "slot":1,"zone":"wall_shatter","x":from.0,"z":from.1,"radius":3.2}));
                } else {
                    let mut champ_hits = vec![0u8; self.players.len()];
                    for w in &exploded {
                        for (victim, p) in self.players.iter().enumerate() {
                            if p.team != team && p.in_play()
                                && gap_to_segment((w.x0, w.z0), (w.x1, w.z1),
                                    (p.runner.x, p.runner.z)) <= spec.blast + 0.45 {
                                champ_hits[victim] += 1;
                            }
                        }
                        let mid = ((w.x0 + w.x1) * 0.5, (w.z0 + w.z1) * 0.5);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CRAGBEAVER,
                            "slot":1,"zone":"wall_shatter","x":mid.0,"z":mid.1,
                            "radius":spec.blast}));
                    }
                    for (victim, hits) in champ_hits.into_iter().enumerate() {
                        if hits > 0 {
                            let mult = 1.0 + 0.5 * f32::from(hits - 1);
                            self.ability_strike(index, victim, 1, damage * mult, spec.control,
                                (0.0, 0.0), events);
                        }
                    }
                    if self.time < DRAFT {
                        let spar = &self.spar[team as usize];
                        let spar_hits = exploded.iter().filter(|w|
                            gap_to_segment((w.x0, w.z0), (w.x1, w.z1), (spar.x, spar.z))
                                <= spec.blast).count();
                        if spar_hits > 0 {
                            let mult = 1.0 + 0.5 * (spar_hits - 1) as f32;
                            self.damage_spar_bot(team as usize, damage * mult);
                            if let Some(Control { kind: EffectKind::Slow, seconds, .. }) = spec.control {
                                self.slow_spar(index, seconds);
                            }
                        }
                    } else {
                        for minion in 0..self.minions.len() {
                            let m = &self.minions[minion];
                            if m.team == team || m.hp <= 0.0 { continue; }
                            let pet_hits = exploded.iter().filter(|w|
                                gap_to_segment((w.x0, w.z0), (w.x1, w.z1), (m.x, m.z))
                                    <= spec.blast).count();
                            if pet_hits > 0 {
                                let mult = 1.0 + 0.5 * (pet_hits - 1) as f32;
                                if !self.damage_pet(minion, damage * mult, Some(index), events) {
                                    self.control_pet(minion, spec.control);
                                }
                            }
                        }
                    }
                }
            }
            (CRAGBEAVER, 3) => {
                let Shape::Circle { radius, delay } = spec.shape else { return true };
                let at = self.aim_point(index, yaw, reach, spec.range);
                let zone_id = self.add_zone(index, ZoneKind::GlacierFortress, at, radius, delay,
                    0.0, damage);
                let (ox, oz) = (at.0 - from.0, at.1 - from.1);
                let dist = ox.hypot(oz);
                let dir = if dist > 0.01 { (ox / dist, oz / dist) } else { (dx, dz) };
                self.zone_end(zone_id, dir);
            }
            (VESPERWING, 0) if feral => {
                // Storm-Raven Q: Lightning Swoop dash through enemies, slowing all hit on arrival.
                let dash_dist = if reach > 0.0 {
                    reach.clamp(1.0, spec.dash)
                } else {
                    spec.dash
                };
                let landing = self.dash_end_for_team(team, from, yaw, dash_dist, false);
                self.start_dash_travel(index, 0, from, landing, damage, None, events);
            }
            (VESPERWING, 1) if feral => {
                // Storm-Raven W: Feather Vortex pulls enemies inward, shreds Armor/Resist, and heals per champion hit.
                let mut hit_champs = 0usize;
                for victim in self.champions_near(team, true, from, spec.blast + 0.45) {
                    let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vx - from.0, vz - from.1);
                    let gap = ox.hypot(oz);
                    let (ux, uz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let secs = 0.25;
                    let pull = 1.6f32.min((gap - 0.5).max(0.0));
                    let (control, push) = if pull > 0.05 {
                        (
                            Some(Control { kind: EffectKind::Knock, seconds: secs, strength: pull }),
                            (-ux * pull / secs, -uz * pull / secs),
                        )
                    } else {
                        (None, (0.0, 0.0))
                    };
                    let landed = self.ability_strike(index, victim, 1, damage, control, push, events);
                    if !landed.blocked {
                        hit_champs += 1;
                        if !landed.killed {
                            self.players[victim].effects.apply(Effect::new(EffectKind::Shred,
                                Some(seat), 1, 3.5, 14.0));
                        }
                    }
                }
                if hit_champs > 0 {
                    let heal = (35.0 + 0.15 * stats.spell) * hit_champs as f32;
                    self.kit_heal(index, index, heal, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < spec.blast {
                        let (ox, oz) = (spar.x - from.0, spar.z - from.1);
                        let gap = ox.hypot(oz);
                        let (ux, uz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                        self.damage_spar_bot(team as usize, damage);
                        let pull = 1.6f32.min((gap - 0.5).max(0.0));
                        if pull > 0.05 {
                            self.knock_spar(index, -ux * pull / 0.25, -uz * pull / 0.25, 0.25);
                        }
                    }
                } else {
                    self.blast_pets(index, from, spec.blast, damage, None, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":VESPERWING,
                    "slot":1,"zone":"cyclone_gust","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (VESPERWING, 2) if feral => {
                // Storm-Raven E: Thunder Dive aerial slam-leap (crosses walls; overcharges inside Tempest Beacon!).
                let leap_dist = if reach > 0.0 { reach.clamp(0.8, spec.dash) } else { spec.dash };
                let landing = self.dash_end_for_team(team, from, yaw, leap_dist, true);
                let duration = spec.seconds_at(2, rank).max(0.25);
                self.players[index].kit.travel = Some(Travel {
                    slot: 2, from, to: landing, left: duration, total: duration,
                    raw: damage, target: None,
                });
                dash_event(events, landing);
            }
            (VESPERWING, 2) => {
                // Oracle E: Twilight Gust frontal gale cone knocking enemies back & shielding Vesperwing.
                let Shape::Cone { degrees } = spec.shape else { return true };
                let shield = spec.shield_at(2, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 2, events);
                let cone_cos = (degrees.to_radians() * 0.5).cos();
                let mut victims = Vec::new();
                for (other, p) in self.players.iter().enumerate() {
                    if p.team == team || !p.in_play() { continue; }
                    let (ox, oz) = (p.runner.x - from.0, p.runner.z - from.1);
                    let gap = ox.hypot(oz);
                    if gap <= spec.range + 0.45 && (gap < 0.4 || (ox * dx + oz * dz) / gap >= cone_cos) {
                        victims.push((other, ox, oz, gap));
                    }
                }
                for (victim, ox, oz, gap) in victims {
                    let (ux, uz) = if gap > 0.05 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (ux * speed, uz * speed)
                    });
                    self.ability_strike(index, victim, 2, damage, spec.control, push, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    let (ox, oz) = (spar.x - from.0, spar.z - from.1);
                    let gap = ox.hypot(oz);
                    if gap <= spec.range + 0.45 && (gap < 0.4 || (ox * dx + oz * dz) / gap >= cone_cos) {
                        self.damage_spar_bot(team as usize, damage);
                        if let Some(c) = spec.control {
                            let (ux, uz) = if gap > 0.05 { (ox / gap, oz / gap) } else { (dx, dz) };
                            let speed = c.strength / c.seconds.max(0.01);
                            self.knock_spar(index, ux * speed, uz * speed, c.seconds);
                        }
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team == team || m.hp <= 0.0 { continue; }
                        let (ox, oz) = (m.x - from.0, m.z - from.1);
                        let gap = ox.hypot(oz);
                        if gap <= spec.range + 0.35 && (gap < 0.4 || (ox * dx + oz * dz) / gap >= cone_cos) {
                            self.damage_pet(minion, damage, Some(index), events);
                        }
                    }
                }
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":VESPERWING,"slot":2,
                    "x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (VESPERWING, 3) => {
                let level = self.players[index].level;
                let max_mana = self.players[index].stats().mana;
                let shield = 45.0 + 7.0 * f32::from(level);
                let feral_now = {
                    let p = &mut self.players[index];
                    p.kit.feral = !p.kit.feral;
                    for s in 0..3 {
                        std::mem::swap(&mut p.cooldown[s], &mut p.kit.alt_cooldown[s]);
                    }
                    p.mana = (p.mana + TEMPEST_WINGS_MANA).min(max_mana);
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3,
                        TEMPEST_WINGS_SECONDS, TEMPEST_WINGS_HASTE));
                    p.kit.feral
                };
                self.add_shield(index, shield, 2.0, Some(seat), 3);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":VESPERWING,
                    "slot":3,"zone":"raven_shift","x":from.0,"z":from.1,"radius":2.2,
                    "feral":feral_now}));
            }
            (SOOTWHISKER, 0) => {
                let aim = self.aim_point(index, yaw, reach, spec.range);
                let throw_dist = (aim.0 - from.0).hypot(aim.1 - from.1).clamp(0.5, spec.range);
                self.launch_skillshot(index, 0, yaw, throw_dist, damage, None);
            }
            (SOOTBARREL, 0) => {
                // Gordie Q (Slap Shot): high-velocity piercing hockey puck!
                // If Gordie has a One-Timer charge or Power Play active, fires a Full-Charge Slap Shot
                // (+50% dmg, knockback, and shatters into a cone of ice shards on hit)!
                let charged = self.players[index].kit.gordie_onetimer > 0
                    || self.players[index].kit.gordie_powerplay > 0.0;
                if self.players[index].kit.gordie_onetimer > 0 {
                    self.players[index].kit.gordie_onetimer -= 1;
                }
                let q_dmg = if charged { damage * 1.50 } else { damage };
                let ctrl = if charged {
                    Some(Control { kind: EffectKind::Knock, seconds: 0.35, strength: 2.0 })
                } else {
                    Some(Control { kind: EffectKind::Slow, seconds: 1.2, strength: 0.20 })
                };
                self.launch_skillshot(index, 0, yaw, spec.range, q_dmg, ctrl);
                if let Some(s) = self.skillshots.last_mut() {
                    s.first_champion = true;
                    s.empowered = charged;
                }
            }
            (SOOTBARREL, 1) => {
                // Gordie W (Give & Go): forms a 6s Pass Link with nearest allied champion within 8.5u
                // (or bank-passes solo off the ice!), sends a glowing Pass Puck to Gordie (+1 One-Timer),
                // and grants +30% Movement Speed for 2s to both Gordie and the linked ally!
                let ally = self.players.iter().enumerate()
                    .filter(|&(i, p)| i != index && p.team == team && p.in_play()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range)
                    .min_by(|a, b| (a.1.runner.x - from.0).hypot(a.1.runner.z - from.1)
                        .total_cmp(&(b.1.runner.x - from.0).hypot(b.1.runner.z - from.1)))
                    .map(|(i, _)| i);
                let speed_boost = spec.power_at(1, rank).max(0.30);
                let pass_from = if let Some(ai) = ally {
                    let apos = (self.players[ai].runner.x, self.players[ai].runner.z);
                    self.players[ai].effects.apply(Effect::new(
                        EffectKind::Haste, Some(seat), 1, 2.0, speed_boost,
                    ));
                    self.players[index].kit.gordie_pass_link = Some((ai, 6.0, 0.0));
                    apos
                } else {
                    (from.0 + dx * 3.8, from.1 + dz * 3.8)
                };
                {
                    let p = &mut self.players[index];
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 2.0, speed_boost));
                    p.kit.gordie_onetimer = (p.kit.gordie_onetimer + 1).min(3);
                    p.kit.gordie_onetimer_left = 6.0;
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                    "slot":1,"zone":"give_and_go","x":from.0,"z":from.1,
                    "from_x":pass_from.0,"from_z":pass_from.1,"radius":2.6}));
            }
            (KETTLESHELL, 1) => {
                // Kettle Boil: heavy Shield + Braced + +30 Boiler Pressure + 3s scalding steam aura!
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                let secs = spec.seconds_at(1, rank);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Braced, Some(seat), 1, 2.5, 0.30));
                p.kit.steam = (p.kit.steam + 30.0).min(100.0);
                self.hit_circle(index, 1, from, spec.blast, damage, spec.control, events);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::BoilerTrail));
                self.add_active_zone(index, ZoneKind::BoilerTrail, from, spec.blast, secs, damage * 1.4);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":KETTLESHELL,
                    "slot":1,"zone":"vent_parry","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (KETTLESHELL, 2) => {
                // Steam-Jet Ram: twin boiler-jet dash forward that shoves foes and pops Steam on arrival.
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (KETTLESHELL, 3) => {
                // Overpressure Meltdown: seal & pressurize Steampango's boiler for 1.35 s!
                // Steampango can move, cast Q (Boiler Grapple) to zip straight into the enemy team,
                // and use W/E during the countdown — then detonates in a massive AoE stun right on arrival!
                let p = &mut self.players[index];
                p.kit.steam = 100.0;
                p.kit.boiler_fuse_left = BOILER_DETONATE_FUSE;
                p.kit.boiler_fuse_raw = damage;
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, BOILER_DETONATE_FUSE, 0.22));
                events.push(json!({
                    "kind": "pet_arena_blast", "seat": seat, "champ": KETTLESHELL,
                    "slot": 3, "zone": "boiler_charge",
                    "x": from.0, "z": from.1, "radius": spec.blast
                }));
            }
            (SNAPJAWS, 0) | (QUILLSTRIDE, 0) => {
                let Shape::Strike { width } = spec.shape else { return true };
                let strike_range = if champ == QUILLSTRIDE && reach > 0.0 {
                    reach.clamp(0.8, spec.range)
                } else {
                    spec.range
                };
                let mut end = from;
                for step in 1..=(strike_range / 0.25).ceil().max(1.0) as usize {
                    let gone = (step as f32 * 0.25).min(strike_range);
                    let next = self.layout().clamp_bounds((from.0 + dx * gone, from.1 + dz * gone));
                    if self.time >= DRAFT && !self.layout().line_clear(from, next) { break; }
                    end = next;
                }
                let hit_r = width * 0.5 + SKILLSHOT_CHAMPION_RADIUS;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(from, end, (p.runner.x, p.runner.z)) < hit_r)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                let heavy = champ == BUNKERCRAB && self.players[index].kit.heavy_shell > 0;
                let pinch_bonus = if heavy {
                    let b = (20.0 + 4.0 * f32::from(self.players[index].level)) * f32::from(self.players[index].kit.heavy_shell);
                    self.players[index].kit.heavy_shell = 0;
                    b
                } else { 0.0 };
                for victim in victims {
                    let landed = self.ability_strike(index, victim, 0, damage + pinch_bonus, spec.control, (0.0, 0.0), events);
                    if champ == BUNKERCRAB && !landed.blocked && !landed.killed {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 3.0, 12.0));
                        let gap = distance(&self.players[index], &self.players[victim]);
                        let pull = 1.2f32.min((gap - 0.8).max(0.0));
                        if pull > 0.05 {
                            let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                            let (ox, oz) = (from.0 - vp.0, from.1 - vp.1);
                            let d = ox.hypot(oz).max(0.01);
                            let next = (vp.0 + ox / d * pull, vp.1 + oz / d * pull);
                            if self.time < DRAFT || !self.layout().in_wall(next.0, next.1, 0.45) {
                                self.players[victim].runner.x = next.0;
                                self.players[victim].runner.z = next.1;
                            }
                        }
                        if heavy {
                            self.apply_control(victim, Some(index), 0, Control {
                                kind: EffectKind::Root, seconds: 0.85, strength: 0.0,
                            }, (0.0, 0.0), events);
                        }
                    }
                }
                if self.time < DRAFT {
                    let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    if gap_to_segment(from, end, (sx, sz)) < hit_r {
                        self.damage_spar_bot(team as usize, damage + pinch_bonus);
                        self.apply_control_spar(index, spec.control, from, events);
                        if champ == BUNKERCRAB {
                            let (ox, oz) = (from.0 - sx, from.1 - sz);
                            let gap = ox.hypot(oz);
                            let pull = 1.2f32.min((gap - 0.8).max(0.0));
                            if pull > 0.05 && gap > 0.01 {
                                let secs = 0.2;
                                self.knock_spar(index, ox / gap * pull / secs, oz / gap * pull / secs, secs);
                            }
                            if heavy {
                                self.root_spar(index, 0.85);
                            }
                        }
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0 && gap_to_segment(from, end, (m.x, m.z)) < hit_r {
                            self.damage_pet(minion, damage, Some(index), events);
                        }
                    }
                }
                if champ == QUILLSTRIDE {
                    // Katarina Bouncing Quills: ricochet between up to 4 enemies & drop a spinning SpinBlade pickup!
                    let mut bounced: Vec<usize> = Vec::new();
                    let mut last_pos = end;
                    for _ in 0..4 {
                        let next = self.players.iter().enumerate()
                            .filter(|&(vi, p)| p.team != team && p.in_play() && !bounced.contains(&vi)
                                && !p.effects.untouchable()
                                && (p.runner.x - last_pos.0).hypot(p.runner.z - last_pos.1) <= 5.5)
                            .map(|(vi, p)| (vi, (p.runner.x - last_pos.0).hypot(p.runner.z - last_pos.1)))
                            .min_by(|a, b| a.1.total_cmp(&b.1));
                        let Some((vi, _)) = next else { break };
                        bounced.push(vi);
                        last_pos = (self.players[vi].runner.x, self.players[vi].runner.z);
                        self.ability_strike(index, vi, 0, damage * 0.55, None, (0.0, 0.0), events);
                        self.mark(index, vi, TAG_STOMP, 4.0, 0.0, "stomp", events);
                    }
                    let blade_at = if bounced.is_empty() {
                        // Place SpinBlade right where the player aimed (supports short placements!).
                        end
                    } else {
                        self.layout().clamp_bounds((last_pos.0 + dx * 1.1, last_pos.1 + dz * 1.1))
                    };
                    self.add_active_zone(index, ZoneKind::SpinBlade, blade_at, 1.65, 5.0, damage);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,
                    "slot":0,"x":end.0,"z":end.1,"radius":width}));
            }
            (SNAPJAWS, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, 0.0, None, events);
            }
            (SNAPJAWS, 1) => {
                // Cavitation Bubbles detonate when the Wave projectile hits them in `step_skillshots`.
                self.launch_skillshot(index, 1, yaw, spec.range, damage, spec.control);
            }
            (SNAPJAWS, 3) => {
                // Sonic Uppercut: surges forward into a rising uppercut cone!
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                let landing = self.dash_end_for_team(team, from, yaw, 3.4, false);
                let sweep_range = spec.range + 1.2;
                let victims = self.cone_victims(index, yaw, sweep_range, cone);
                for victim in &victims {
                    let vp = (self.players[*victim].runner.x, self.players[*victim].runner.z);
                    self.ability_strike(index, *victim, 3, damage, spec.control, (0.0, 0.0), events);
                    self.add_zone(index, ZoneKind::CavitationBubble, vp, 2.2, 0.35, 0.0, damage * 0.54);
                }
                self.damage_spar(index, damage, spec.stun_seconds(), sweep_range, yaw, cone, events);
                if self.spar_in_cone(index, sweep_range, yaw, cone) {
                    let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                    self.apply_control_spar(index, spec.control, from, events);
                    self.spar[team as usize].fling_arc = true;
                    self.add_zone(index, ZoneKind::CavitationBubble, sp, 2.2, 0.35, 0.0, damage * 0.54);
                }
                self.damage_minions(index, damage, spec.control, sweep_range, yaw, cone, events);
                self.start_dash_travel(index, 3, from, landing, 0.0, None, events);
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":3,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (HONEYGRIT, 1) => {
                let fortify = spec.power_at(1, rank);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Braced, Some(seat), 1, 2.5, 0.0));
                p.effects.apply(Effect::new(EffectKind::Fortify, Some(seat), 1, 2.5, fortify));
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                self.heal(index, 22.0 + 0.03 * stats.health);
                for victim in self.champions_near(team, true, from, 2.8) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - from.0, vp.1 - from.1);
                    let gap = ox.hypot(oz);
                    let (kx, kz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    self.apply_control(victim, Some(index), 1, Control {
                        kind: EffectKind::Knock, seconds: 0.25, strength: 1.6,
                    }, (kx * 6.4, kz * 6.4), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) <= 2.8 {
                        self.apply_control_spar(index, Some(Control {
                            kind: EffectKind::Knock, seconds: 0.25, strength: 1.6,
                        }), from, events);
                    }
                }
            }
            (HONEYGRIT, 3) => {
                // Summon Grizzle (Annie Tibbers): slam fiery honey-golem onto circle, stunning foes,
                // then persist as a controllable companion (Alt+Right-Click or re-press R).
                let secs = spec.seconds_at(3, rank);
                let at = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                {
                    let p = &mut self.players[index];
                    p.kit.berserk_left = 4.0;
                    p.effects.apply(Effect::new(EffectKind::Braced, Some(seat), 3, 2.5, 0.0));
                }
                self.hit_circle(index, 3, at, spec.blast, damage, spec.control, events);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::HiveTitan));
                self.add_active_zone(index, ZoneKind::HiveTitan, at, 2.8, secs, damage);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":HONEYGRIT,
                    "slot":3,"zone":"dont_care","x":at.0,"z":at.1,"radius":spec.blast}));
            }
            (QUILLSTRIDE, 1) => {
                let Shape::Cone { degrees } = spec.shape else { return true };
                let secs = spec.seconds_at(1, rank);
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, secs, spec.power_at(1, rank)));
                self.kit_shield(index, index, 45.0 + 0.03 * stats.health, 2.0, 1, events);
                let cone_cos = (degrees.to_radians() * 0.5).cos();
                let marked: Vec<usize> = self.players.iter().enumerate()
                    .filter(|&(vi, vp)| vi != index && vp.team != team && vp.in_play() && !vp.effects.untouchable() && {
                        let (ox, oz) = (vp.runner.x - from.0, vp.runner.z - from.1);
                        let d = ox.hypot(oz);
                        d <= spec.range + 0.45 && (d < 0.01 || (ox * dx + oz * dz) / d >= cone_cos)
                    })
                    .map(|(vi, _)| vi)
                    .collect();
                self.hit_cone(index, 1, yaw, damage, events);
                for victim in marked {
                    if self.players[victim].in_play() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Mark, Some(seat), TAG_STOMP, 4.0, 0.0));
                    }
                }
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":1,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (QUILLSTRIDE, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (QUILLSTRIDE, 3) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1), true);
                let secs = spec.seconds_at(3, rank).max(0.35);
                self.cancel_attack(index);
                self.players[index].kit.travel = Some(Travel {
                    slot: 3, from, to: landing, left: secs, total: secs, raw: damage, target: None,
                });
                // Quill Tempest: scatter 3 Katarina SpinBlade pickups in a triangle around landing!
                for k in 0..3 {
                    let a = yaw + (k as f32) * (std::f32::consts::TAU / 3.0);
                    let bp = self.layout().clamp_bounds((landing.0 + a.sin() * 2.6, landing.1 + a.cos() * 2.6));
                    self.add_active_zone(index, ZoneKind::SpinBlade, bp, 1.65, 6.0, damage * 0.55);
                }
                dash_event(events, landing);
            }
            (GLASSVEIL, 2) => {
                // Ghost Step: dash forward leaving a glowing VeilGhost at takeoff (re-press E to snap back!).
                self.hit_circle(index, 2, from, spec.blast, damage, Some(Control {
                    kind: EffectKind::Slow, seconds: 1.5, strength: 0.30,
                }), events);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::VeilGhost));
                self.add_active_zone(index, ZoneKind::VeilGhost, from, 1.0, spec.seconds_at(2, rank), 0.0);
                if let Some(z) = self.zones.last_mut() {
                    z.end = from;
                    z.travelled = yaw;
                }
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Untouchable, Some(seat), 2, spec.untouchable, 0.0));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2, 1.5, 0.25));
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
                self.hit_circle(index, 2, landing, spec.blast, damage * 0.65, None, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,
                    "slot":2,"zone":"shed_decoy","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (GLASSVEIL, 1) => {
                // Mirror Cyclone: spinning razor mirror ring orbiting Glassveil AND active Ghost/Clone for 4s!
                let dur = spec.seconds_at(1, rank);
                self.players[index].kit.mirror_spin_left = dur;
                self.players[index].kit.mirror_spin_pulse = 0.0;
                self.players[index].kit.mirror_spin_raw = damage;
                for victim in self.champions_near(team, true, from, spec.blast + 0.45) {
                    let sticky = self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_STICKY);
                    let missing = (self.players[victim].stats().health - self.players[victim].hp).max(0.0);
                    let raw = if sticky { damage * 0.65 + 0.12 * missing } else { damage * 0.45 };
                    let landed = self.ability_strike(index, victim, 1, raw, None, (0.0, 0.0), events);
                    if sticky && !landed.blocked {
                        self.pop(index, victim, "sticky", raw - damage * 0.45, events);
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < spec.blast {
                        self.damage_spar_bot(team as usize, damage * 0.5);
                    }
                } else {
                    self.blast_pets(index, from, spec.blast, damage * 0.45, None, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,
                    "slot":1,"zone":"swivel_strike","x":from.0,"z":from.1,"radius":spec.blast}));
                let echoes: Vec<(f32, f32)> = self.zones.iter()
                    .filter(|z| z.owner == index && matches!(z.kind, ZoneKind::VeilGhost | ZoneKind::MirrorClone))
                    .map(|z| (z.x, z.z))
                    .collect();
                for pos in echoes {
                    self.hit_circle(index, 1, pos, spec.blast, damage * 0.35, None, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,
                        "slot":1,"zone":"swivel_strike","x":pos.0,"z":pos.1,"radius":spec.blast}));
                }
            }
            (GLASSVEIL, 3) => {
                // Mirror Clone (Shaco Hallucinate): brief vanish + short split blink + controllable Mirror Clone!
                let secs = spec.seconds_at(3, rank);
                let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                let self_pos = self.dash_end(from, yaw + 0.55, 1.35, false);
                let clone_pos = self.dash_end(from, yaw - 0.55, 1.35, false);
                let p = &mut self.players[index];
                p.runner.x = self_pos.0;
                p.runner.z = self_pos.1;
                p.effects.apply(Effect::new(EffectKind::Untouchable, Some(seat), 3, spec.untouchable, 0.0));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 2.0, 0.25));
                dash_event(events, self_pos);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::MirrorClone));
                self.add_active_zone(index, ZoneKind::MirrorClone, clone_pos, spec.blast, secs, damage);
                if let Some(z) = self.zones.last_mut() {
                    z.end = aim;
                    z.travelled = yaw;
                }
                self.hit_circle(index, 3, from, spec.blast, damage * 0.65, spec.control, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,
                    "slot":3,"zone":"mirror_clone","x":clone_pos.0,"z":clone_pos.1,"radius":2.0}));
                // If W Ghost is active, it also echoes the R prismatic burst!
                let ghosts: Vec<(f32, f32)> = self.zones.iter()
                    .filter(|z| z.owner == index && z.kind == ZoneKind::VeilGhost)
                    .map(|z| (z.x, z.z))
                    .collect();
                for gpos in ghosts {
                    self.hit_circle(index, 3, gpos, spec.blast, damage * 0.45, spec.control, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,
                        "slot":3,"zone":"mirror_clone","x":gpos.0,"z":gpos.1,"radius":spec.blast}));
                }
            }
            (ECHOJAY, 3) => {
                // Phantom Encore (Shaco-style 3-way split):
                // Vanish briefly (Untouchable) and split right from your spot into 3 lookalike Grimwails:
                // 1) Real Grimwail steps toward cursor
                // 2) Wild Haunt (AI scrambler firing 45% Death Shriek skillshots)
                // 3) Bound Wraith (player-controlled clone obeying R/Alt+Right-Click, mirroring Q at 55%, silencing on expiry)
                let secs = spec.seconds_at(3, rank);
                let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                let self_pos = self.dash_end(from, yaw, 1.55, false);
                let haunt_pos = self.dash_end(from, yaw + 2.094, 1.55, false);
                let clone_pos = self.dash_end(from, yaw - 2.094, 1.55, false);
                let p = &mut self.players[index];
                p.runner.x = self_pos.0;
                p.runner.z = self_pos.1;
                p.effects.apply(Effect::new(EffectKind::Untouchable, Some(seat), 3, spec.untouchable, 0.0));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 2.0, 0.22));
                dash_event(events, self_pos);
                self.zones.retain(|z| !(z.owner == index
                    && matches!(z.kind, ZoneKind::BansheeClone | ZoneKind::BansheeHaunt)));
                let haunt_id = self.add_active_zone(index, ZoneKind::BansheeHaunt, haunt_pos, 2.2, secs, damage);
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == haunt_id) {
                    z.end = haunt_pos;
                    z.travelled = yaw;
                    z.attack_cd = 0.55;
                }
                let clone_id = self.add_active_zone(index, ZoneKind::BansheeClone, clone_pos, spec.blast, secs, damage);
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == clone_id) {
                    z.end = aim;
                    z.travelled = yaw;
                }
                // Immediate spectral split burst right where Grimwail vanished!
                self.hit_circle(index, 3, from, spec.blast, damage * 0.50, None, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":ECHOJAY,
                    "slot":3,"zone":"banshee_encore","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (ECHOJAY, 1) => {
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                if shield > 0.0 {
                    self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                }
                let landing = self.dash_end(from, yaw, travel, true);
                self.start_dash_travel(index, 1, from, landing, 0.0, None, events);
            }
            (ECHOJAY, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (FLICKERFANG, 1) => {
                let secs = spec.seconds_at(1, rank);
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), 1, secs, spec.power_at(1, rank)));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, secs, 0.25));
                p.kit.empower = secs;
            }
            (FLICKERFANG, 2) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let dist = (at.0 - from.0).hypot(at.1 - from.1);
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1), dist, true);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (FLICKERFANG, 3) => {
                // 1v1 Silk Thunderdome: isolate Flickerfang and target enemy inside a 4.5s silk pocket dimension!
                let at = self.aim_point(index, yaw, reach, spec.range);
                let dur = spec.seconds_at(3, rank);
                let arena_rad = 5.4;
                let victim = self.champions_near(team, true, at, 4.8).into_iter()
                    .min_by(|&a, &b| {
                        let da = (self.players[a].runner.x - at.0).hypot(self.players[a].runner.z - at.1);
                        let db = (self.players[b].runner.x - at.0).hypot(self.players[b].runner.z - at.1);
                        da.total_cmp(&db)
                    });
                let spar_hit = victim.is_none() && self.time < DRAFT && {
                    let s = &self.spar[team as usize];
                    (s.x - at.0).hypot(s.z - at.1) <= 5.2
                };
                let center = if let Some(vi) = victim {
                    let vp = (self.players[vi].runner.x, self.players[vi].runner.z);
                    let mid = ((from.0 + vp.0) * 0.5, (from.1 + vp.1) * 0.5);
                    let resisted = self.players[vi].effects.has(EffectKind::Braced);
                    self.ability_strike(index, vi, 3, damage, spec.control, (0.0, 0.0), events);
                    if !resisted {
                        self.duel_realms.retain(|r| r.owner != index);
                        self.duel_realms.push(DuelRealm {
                            owner: index, victim: Some(vi), spar_team: None,
                            center: mid, radius: arena_rad, left: dur,
                        });
                    }
                    mid
                } else if spar_hit {
                    let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                    let mid = ((from.0 + sp.0) * 0.5, (from.1 + sp.1) * 0.5);
                    self.damage_spar_bot(team as usize, damage);
                    self.stun_spar(index, spec.stun_seconds(), events);
                    self.duel_realms.retain(|r| r.owner != index);
                    self.duel_realms.push(DuelRealm {
                        owner: index, victim: None, spar_team: Some(team),
                        center: mid, radius: arena_rad, left: dur,
                    });
                    mid
                } else {
                    self.hit_circle(index, 3, at, 3.6, damage, spec.control, events);
                    self.duel_realms.retain(|r| r.owner != index);
                    self.duel_realms.push(DuelRealm {
                        owner: index, victim: None, spar_team: None,
                        center: at, radius: arena_rad, left: dur,
                    });
                    at
                };
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::SilkArena));
                self.add_active_zone(index, ZoneKind::SilkArena, center, arena_rad, dur, 0.0);
                events.push(json!({"kind":"crownfall_thunderdome","seat":seat,
                    "x":center.0,"z":center.1,"radius":arena_rad,"seconds":dur}));
            }
            (SOOTBARREL, 2) => {
                // Gordie E (Power Skate): rapid bladed hockey stride forward ignoring unit collision!
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (SOOTBARREL, 3) => {
                // Gordie R (Overtime Slapshot / The Hat Trick):
                // 8s Power Play (+40/50/60% AS), bursts an icy blue-line shockwave (4.5u AoE + Slow),
                // and instantly spawns 3 ready-to-hit One-Timer Pucks spiraling around Gordie!
                let dur = spec.seconds_at(3, rank).max(8.0);
                let as_bonus = spec.power_at(3, rank).max(0.40);
                {
                    let p = &mut self.players[index];
                    p.kit.gordie_powerplay = dur;
                    p.kit.gordie_onetimer = 3;
                    p.kit.gordie_onetimer_left = dur;
                    p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), 3, dur, as_bonus));
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 2.5, 0.25));
                }
                let slow_ctrl = Some(Control { kind: EffectKind::Slow, seconds: 1.5, strength: 0.35 });
                self.hit_circle(index, 3, from, spec.blast, damage, slow_ctrl, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                    "slot":3,"zone":"overtime_slapshot","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (GOSSAMER, 0) => {
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                for target in self.cone_victims(index, yaw, spec.range, cone) {
                    let glued = self.players[target].effects.remove_from(EffectKind::Mark, Some(seat), TAG_GLUE);
                    let ctrl = if glued {
                        Some(Control { kind: EffectKind::Root, seconds: 1.0, strength: 0.0 })
                    } else {
                        spec.control
                    };
                    let landed = self.ability_strike(index, target, 0, damage, ctrl, (0.0, 0.0), events);
                    if glued && !landed.blocked {
                        self.pop(index, target, "glue", 0.0, events);
                    }
                }
                self.damage_spar(index, damage, 0.0, spec.range, yaw, cone, events);
                if self.spar_in_cone(index, spec.range, yaw, cone) {
                    self.apply_control_spar(index, spec.control, from, events);
                }
                self.damage_minions(index, damage, spec.control, spec.range, yaw, cone, events);
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":0,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (GOSSAMER, 2) | (CLOCKOWL, 0) => {
                self.throw_toss(index, slot as u8, rank, yaw, damage, &spec);
            }
            (LOOMMOTH, 0) => {
                // Lunar Spindle: slow long-range spear scaling from 1.0x to 2.4x damage with flight distance.
                self.launch_skillshot(index, 0, yaw, spec.range, damage, spec.control);
            }
            (LOOMMOTH, 2) => {
                // Flutter Veil: shield self, burst slowing moth dust at takeoff, and flutter-dash.
                let shield = spec.shield_at(2, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 2, events);
                self.hit_circle(index, 2, from, spec.blast, damage, spec.control, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":LOOMMOTH,
                    "slot":2,"zone":"flutter_veil","x":from.0,"z":from.1,"radius":spec.blast}));
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, 0.0, None, events);
            }
            (LOOMMOTH, 3) => {
                // Puppet Strings: latch lunar threads onto an enemy for 2.5s (forces friendly-fire!)
                // while unfurling Eclipse Tapestry so Q still gets amplified!
                let Shape::Zone { radius, seconds } = spec.shape else { return true };
                let at = self.aim_point(index, yaw, reach, spec.range);
                self.hit_circle(index, 3, at, radius, damage * 0.45, spec.control, events);
                self.add_active_zone(index, ZoneKind::EclipseNova, at, radius, seconds, damage);
                if let Some(victim) = self.champions_near(team, true, at, radius + 0.8).into_iter()
                    .min_by(|&a, &b| {
                        let da = (self.players[a].runner.x - at.0).hypot(self.players[a].runner.z - at.1);
                        let db = (self.players[b].runner.x - at.0).hypot(self.players[b].runner.z - at.1);
                        da.total_cmp(&db)
                    })
                {
                    if !self.players[victim].effects.untouchable() {
                        self.players[victim].kit.puppet_by = Some((index, 2.5, 0.20));
                        let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                        events.push(json!({"kind":"crownfall_puppet","seat":seat,
                            "target":self.players[victim].seat,"x":vp.0,"z":vp.1,"seconds":2.5}));
                    }
                } else if self.time < DRAFT {
                    // Draft Practice Yard: latch Puppet Strings onto the sparring bot so it visibly marches
                    // under Loommoth's lunar marionette control!
                    let bot = &mut self.spar[team as usize];
                    if (bot.x - at.0).hypot(bot.z - at.1) <= radius + 1.1 {
                        bot.puppet = 2.5;
                        bot.puppet_caster = Some(index);
                        bot.puppet_tick = 0.25;
                        let (bx, bz) = (bot.x, bot.z);
                        events.push(json!({"kind":"crownfall_puppet","seat":seat,
                            "x":bx,"z":bz,"seconds":2.5}));
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":LOOMMOTH,
                    "slot":3,"zone":"eclipse_tapestry","x":at.0,"z":at.1,"radius":radius}));
            }
            (CLOCKOWL, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, true);
                self.cancel_attack(index);
                let p = &mut self.players[index];
                if matches!(p.orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                    p.orders.current = None;
                }
                p.runner.x = landing.0;
                p.runner.z = landing.1;
                p.cooldown[0] *= 0.50;
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2, 1.8, 0.22));
                dash_event(events, landing);
                let mut hit_pts: Vec<(f32, f32)> = Vec::new();
                if self.time >= DRAFT {
                    for m in &self.minions {
                        if m.team != team && m.hp > 0.0
                            && (m.x - landing.0).hypot(m.z - landing.1) < spec.blast + 0.55
                        {
                            hit_pts.push((m.x, m.z));
                        }
                    }
                } else {
                    let spar = &self.spar[team as usize];
                    if (spar.x - landing.0).hypot(spar.z - landing.1) < spec.blast + 0.55 {
                        hit_pts.push((spar.x, spar.z));
                    }
                }
                let hit_champs = self.hit_circle(index, 2, landing, spec.blast, damage, None, events);
                for victim in hit_champs {
                    let vp = &self.players[victim];
                    hit_pts.push((vp.runner.x, vp.runner.z));
                }
                self.players[index].kit.silent_primed = true;
                for (hx, hz) in hit_pts {
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CLOCKOWL,
                        "slot":2,"zone":"clockowl_e_hit","from_x":landing.0,"from_z":landing.1,
                        "x":hx,"z":hz,"radius":1.0}));
                }
            }
            (SPITJET, 2) => {
                // Riptide Blast (no dash): pressurized water cone peeling divers back with knockback +
                // 35% slow, resetting basic attack, granting Attack Speed, and refunding 40% CD in water!
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone_cos = (degrees.to_radians() * 0.5).cos();
                let slow_ctrl = Control { kind: EffectKind::Slow, seconds: 1.5, strength: 0.35 };
                for target in self.cone_victims(index, yaw, spec.range, cone_cos) {
                    let (tx, tz) = (self.players[target].runner.x, self.players[target].runner.z);
                    let (ox, oz) = (tx - from.0, tz - from.1);
                    let gap = ox.hypot(oz);
                    let (nx, nz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (nx * speed, nz * speed)
                    });
                    let landed = self.ability_strike(index, target, 2, damage, spec.control, push, events);
                    if !landed.blocked && !landed.killed {
                        self.apply_control(target, Some(index), 2, slow_ctrl, (0.0, 0.0), events);
                    }
                }
                if self.time < DRAFT {
                    self.damage_spar(index, damage, 0.0, spec.range, yaw, cone_cos, events);
                    if self.spar_in_cone(index, spec.range, yaw, cone_cos) {
                        self.apply_control_spar(index, spec.control, from, events);
                        self.slow_spar(index, slow_ctrl.seconds);
                    }
                } else {
                    self.damage_minions(index, damage, spec.control, spec.range, yaw, cone_cos, events);
                }
                let secs = spec.seconds_at(2, rank);
                let bonus_as = spec.power_at(2, rank);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), 2, secs, bonus_as));
                if p.kit.in_water {
                    p.cooldown[2] *= 0.60;
                }
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":SPITJET,
                    "slot":2,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (SPITJET, 3) => {
                // Prism Ricochet: drop 2 angled Prism Mirror pylons for 6s, grant Q 4 ricochet bounces,
                // AND fire a multi-bounce Hydro Beam (+25% damage per bounce)!
                self.players[index].kit.prism_mirror_left = 6.0;
                let (px, pz) = (-dz, dx);
                let layout = self.layout();
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::PrismMirror));
                for side in [-1.0_f32, 1.0] {
                    let mpos = layout.clamp_bounds((from.0 + dx * 5.2 + px * side * 3.0, from.1 + dz * 5.2 + pz * side * 3.0));
                    let zid = self.add_active_zone(index, ZoneKind::PrismMirror, mpos, 1.2, 6.0, 0.0);
                    if let Some(z) = self.zones.iter_mut().find(|z| z.id == zid) {
                        z.travelled = yaw + side * 0.78;
                    }
                }
                self.cast_beam(index, SPITJET, yaw, false, events);
                // Also fire a fast 4-bounce trick-shot prism hydro bolt (+25% dmg per bounce)!
                self.launch_skillshot_from(index, 3, from, yaw, 14.0, damage * 0.40, None, false);
                if let Some(s) = self.skillshots.last_mut() {
                    s.bounces = 4;
                    s.empowered = true;
                }
            }
            (PEBBLEPOP, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (PEBBLEPOP, 3) => {
                // Boulder Slingshot (Team Slingshot): catapults Pebblepop AND nearby allies/enemies
                // standing in the 3.8-unit slingshot pocket across walls; respects Silk Thunderdome
                // boundaries and refuses to yank recalling allies or launch allies into enemy fountain.
                let origin = self.players[index].kit.slingshot_origin.take().unwrap_or(from);
                let mut landing = self.aim_point(index, yaw, reach, spec.range);
                if self.time >= DRAFT && (self.layout().in_wall(landing.0, landing.1, 0.45) || !self.layout().in_bounds(landing)) {
                    landing = self.layout().walk_target(landing);
                }
                landing = self.layout().clamp_bounds(landing);
                if let Some(realm) = self.duel_realm_for(index) {
                    let (dx, dz) = (landing.0 - realm.center.0, landing.1 - realm.center.1);
                    let d = dx.hypot(dz);
                    if d > realm.radius - 0.3 && d > 0.01 {
                        let scale = (realm.radius - 0.3) / d;
                        landing = (realm.center.0 + dx * scale, realm.center.1 + dz * scale);
                    }
                }
                let enemy_hut = self.layout().huts[usize::from(1 - team)];
                let into_enemy_fountain = self.time >= DRAFT
                    && (landing.0 - enemy_hut.0).hypot(landing.1 - enemy_hut.1) < 8.5;
                let mut riders: Vec<usize> = self.players.iter().enumerate()
                    .filter(|&(i, p)| {
                        if i == index { return true; }
                        if !p.in_play() || p.effects.untouchable() { return false; }
                        let d_orig = (p.runner.x - origin.0).hypot(p.runner.z - origin.1);
                        let d_cur = (p.runner.x - from.0).hypot(p.runner.z - from.1);
                        if d_orig.min(d_cur) > 4.2 { return false; }
                        if !self.same_duel_realm(index, Some(i)) { return false; }
                        if p.team == team && (p.recall > 0.0 || into_enemy_fountain) { return false; }
                        true
                    })
                    .map(|(i, _)| i)
                    .collect();
                if !riders.contains(&index) { riders.push(index); }
                let count = riders.len();
                let layout = self.layout();
                for (k, &ri) in riders.iter().enumerate() {
                    let ang = (k as f32) * (std::f32::consts::TAU / (count.max(1) as f32));
                    let spread = if k == 0 { 0.0 } else { 0.85 };
                    let dest = layout.clamp_bounds((landing.0 + ang.sin() * spread, landing.1 + ang.cos() * spread));
                    self.players[ri].runner.x = dest.0;
                    self.players[ri].runner.z = dest.1;
                    self.players[ri].kit.travel = None;
                    if ri == index {
                        self.hit_circle(index, 3, dest, spec.blast, damage, spec.control, events);
                    } else if self.players[ri].team == team {
                        self.hit_circle(index, 3, dest, spec.blast, damage * 0.55, spec.control, events);
                    } else {
                        // Bowling-ball impact: scooped enemy slams into their own nearby teammates!
                        let others: Vec<usize> = self.players.iter().enumerate()
                            .filter(|&(oi, op)| oi != ri && op.team != team && op.in_play()
                                && !op.effects.untouchable()
                                && (op.runner.x - dest.0).hypot(op.runner.z - dest.1) <= spec.blast)
                            .map(|(oi, _)| oi)
                            .collect();
                        for oi in others {
                            self.ability_strike(index, oi, 3, damage * 0.45, spec.control, (0.0, 0.0), events);
                        }
                    }
                }
                // In Draft Practice, also launch the sparring bot if lined up in the slingshot pocket!
                if self.time < DRAFT {
                    let sp = &mut self.spar[team as usize];
                    let d_orig = (sp.x - origin.0).hypot(sp.z - origin.1);
                    let d_cur = (sp.x - from.0).hypot(sp.z - from.1);
                    if d_orig.min(d_cur) <= 4.2 {
                        let dest = layout.clamp_bounds((landing.0 + 0.9, landing.1));
                        sp.x = dest.0;
                        sp.z = dest.1;
                        self.damage_spar_bot(team as usize, damage);
                        self.stun_spar(index, spec.stun_seconds(), events);
                    }
                }
                events.push(json!({"kind":"crownfall_slingshot","seat":seat,
                    "from_x":origin.0,"from_z":origin.1,"x":landing.0,"z":landing.1,
                    "radius":spec.blast,"launched":count}));
            }
            (PEBBLEPOP, 1) => {
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                let quartz = self.players[index].kit.quartz_rock;
                for target in self.cone_victims(index, yaw, spec.range, cone) {
                    let landed = self.ability_strike(index, target, 1, damage, spec.control, (0.0, 0.0), events);
                    if !landed.blocked && !landed.killed {
                        self.players[target].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 1, 3.5, 14.0));
                        if quartz {
                            self.apply_control(target, Some(index), 1, Control {
                                kind: EffectKind::Stun, seconds: 0.65, strength: 0.0,
                            }, (0.0, 0.0), events);
                        }
                    }
                }
                self.damage_spar(index, damage, if quartz { 0.65 } else { 0.0 }, spec.range, yaw, cone, events);
                if self.spar_in_cone(index, spec.range, yaw, cone) {
                    self.apply_control_spar(index, spec.control, from, events);
                }
                self.damage_minions(index, damage, spec.control, spec.range, yaw, cone, events);
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":1,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (SNAPCLAW, 2) => {
                let heat = self.players[index].kit.claw_heat;
                self.players[index].kit.claw_heat = 0;
                let scorch = damage * (1.0 + 0.15 * f32::from(heat));
                self.hit_circle(index, 2, from, spec.blast, scorch, spec.control, events);
                let back_yaw = yaw + std::f32::consts::PI;
                let landing = self.dash_end_for_team(team, from, back_yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, 0.0, None, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SNAPCLAW,
                    "slot":2,"zone":"vent_backstep","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (PUFFGUARD, 0) => {
                // Q: Spine Volley -> 3.0s rapid-fire Machine Gun mode (overheats & turns off after 3s)!
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                let stacks = f32::from(self.players[index].kit.inflate);
                let scaled = damage * (1.0 + 0.10 * stacks);
                let burst_dmg = scaled * 0.14;
                {
                    let p = &mut self.players[index];
                    p.kit.puff_mg_left = 3.0;
                    p.kit.puff_mg_tick = 0.0;
                    p.kit.puff_mg_raw = burst_dmg;
                    p.kit.puff_overheat_left = 0.0;
                }
                let victims = self.cone_victims(index, yaw, spec.range, cone);
                let mut hits = 0usize;
                for target in victims {
                    if !self.ability_strike(index, target, 0, burst_dmg, spec.control, (0.0, 0.0), events).blocked {
                        hits += 1;
                    }
                }
                if hits > 0 {
                    let p = &mut self.players[index];
                    p.kit.inflate = (p.kit.inflate + hits as u8).min(3);
                    p.kit.inflate_left = 4.0;
                }
                self.damage_spar(index, burst_dmg, 0.0, spec.range, yaw, cone, events);
                if self.spar_in_cone(index, spec.range, yaw, cone) {
                    self.apply_control_spar(index, spec.control, from, events);
                }
                self.damage_minions(index, burst_dmg, spec.control, spec.range, yaw, cone, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,
                    "slot":0,"zone":"puff_mg_burst","x":from.0,"z":from.1,"yaw":yaw,"radius":spec.range}));
                // Puffguard Clone Chorus: surviving PuffClones fire synchronized 45% machine-gun bursts!
                let clones: Vec<(f32, f32)> = self.zones.iter()
                    .filter(|z| z.owner == index && z.kind == ZoneKind::PuffClone)
                    .map(|z| (z.x, z.z))
                    .collect();
                for cpos in clones {
                    self.hit_circle(index, 0, (cpos.0 + dx * 2.4, cpos.1 + dz * 2.4), 2.1, burst_dmg * 0.30, spec.control, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,
                        "slot":0,"zone":"puff_mg_burst","x":cpos.0,"z":cpos.1,"yaw":yaw,"radius":spec.range * 0.85}));
                }
            }
            (PUFFGUARD, 1) => {
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                for victim in self.champions_near(team, true, from, spec.blast + 0.45) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - from.0, vp.1 - from.1);
                    let gap = ox.hypot(oz);
                    let (kx, kz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (kx * speed, kz * speed)
                    });
                    self.ability_strike(index, victim, 1, damage, spec.control, push, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < spec.blast {
                        self.damage_spar_bot(team as usize, damage);
                        self.apply_control_spar(index, spec.control, from, events);
                    }
                } else {
                    self.blast_pets(index, from, spec.blast, damage, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                    "slot":1,"zone":"belly_bounce","x":from.0,"z":from.1,"radius":spec.blast}));
                let clones: Vec<(f32, f32)> = self.zones.iter()
                    .filter(|z| z.owner == index && z.kind == ZoneKind::PuffClone)
                    .map(|z| (z.x, z.z))
                    .collect();
                for cpos in clones {
                    self.hit_circle(index, 1, cpos, spec.blast * 0.85, damage * 0.45, spec.control, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                        "slot":1,"zone":"belly_bounce","x":cpos.0,"z":cpos.1,"radius":spec.blast * 0.85}));
                }
            }
            (PUFFGUARD, 3) => {
                // Clone Chorus: split into 3 identical puff-clones in a triangle for 6s!
                self.players[index].kit.inflate = 3;
                self.players[index].kit.inflate_left = 4.0;
                let shield = spec.shield_at(3, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 3, events);
                self.hit_circle(index, 3, from, spec.blast, damage, spec.control, events);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::PuffClone));
                let base_angle = yaw + ((self.turn % 3) as f32) * (std::f32::consts::TAU / 3.0);
                let layout = self.layout();
                // Shuffle Puffguard onto vertex 0 and place 3 clones around the perimeter!
                let self_v = layout.clamp_bounds((from.0 + base_angle.sin() * 1.4, from.1 + base_angle.cos() * 1.4));
                if self.time < DRAFT || !layout.in_wall(self_v.0, self_v.1, 0.35) {
                    self.players[index].runner.x = self_v.0;
                    self.players[index].runner.z = self_v.1;
                }
                for k in 1..=3 {
                    let a = base_angle + (k as f32) * (std::f32::consts::TAU / 4.0);
                    let mut cp = layout.clamp_bounds((from.0 + a.sin() * 2.4, from.1 + a.cos() * 2.4));
                    if self.time >= DRAFT && layout.in_wall(cp.0, cp.1, 0.35) {
                        cp = layout.walk_target(cp);
                    }
                    self.add_active_zone(index, ZoneKind::PuffClone, cp, 1.3, 6.0, damage);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                    "slot":3,"zone":"maximum_puff","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (PUFFGUARD, 2) => {
                // E: Skillshot Jump-In -> Whirlwind Spin Stun -> Jump Back!
                let leap_dist = if reach > 0.0 { reach.clamp(0.8, spec.range) } else { spec.range };
                let landing = self.dash_end_for_team(team, from, yaw, leap_dist, true);
                {
                    let p = &mut self.players[index];
                    p.kit.puff_e_origin = from;
                    p.kit.puff_e_spin_left = 0.0;
                    p.kit.puff_e_spin_raw = damage;
                }
                if matches!(self.players[index].orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                    self.players[index].orders.current = None;
                }
                self.cancel_attack(index);
                self.trigger_snowstep_mirage(index, events);
                let dist = (landing.0 - from.0).hypot(landing.1 - from.1);
                let seconds = (dist / 18.5).clamp(0.22, 0.34);
                self.players[index].kit.travel = Some(Travel {
                    slot: 2, from, to: landing, left: seconds, total: seconds, raw: damage, target: None,
                });
                events.push(json!({"kind":"pet_arena_dash","seat":seat,"champ":PUFFGUARD,
                    "slot":2,"x":from.0,"z":from.1,"target_x":landing.0,"target_z":landing.1}));
            }
            (BUNKERCRAB, 0) => {
                // Q: Right-Arm Scrap Cleave — huge right-arm swing shredding Armor & spilling Soda Cans!
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                let mut hit_spot: Option<(f32, f32)> = None;
                for target in self.cone_victims(index, yaw, spec.range, cone) {
                    let vp = (self.players[target].runner.x, self.players[target].runner.z);
                    let landed = self.ability_strike(index, target, 0, damage, spec.control, from, events);
                    if !landed.blocked && !landed.killed {
                        self.players[target].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 3.0, 12.0));
                    }
                    if hit_spot.is_none() {
                        hit_spot = Some(((from.0 + vp.0) * 0.5, (from.1 + vp.1) * 0.5));
                    }
                }
                self.damage_spar(index, damage, 0.0, spec.range, yaw, cone, events);
                if self.spar_in_cone(index, spec.range, yaw, cone) {
                    self.apply_control_spar(index, spec.control, from, events);
                    if hit_spot.is_none() {
                        let sp = &self.spar[team as usize];
                        hit_spot = Some(((from.0 + sp.x) * 0.5, (from.1 + sp.z) * 0.5));
                    }
                }
                self.damage_minions(index, damage, spec.control, spec.range, yaw, cone, events);
                // Spill collectible Soda Can trash pile(s) right where you swung!
                let drop = hit_spot.unwrap_or((from.0 + dx * 2.2, from.1 + dz * 2.2));
                self.spawn_scrap_pile(index, drop);
                if hit_spot.is_some() {
                    self.spawn_scrap_pile(index, (drop.0 - dz * 0.9, drop.1 + dx * 0.9));
                }
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":0,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (BUNKERCRAB, 1) => {
                // W: Trash Barrage — hurls ALL collected Soda Cans & trash at the aimed target!
                let held = self.players[index].kit.scrap_held;
                let total_cans = held.max(1);
                let bonus_dmg = f32::from(held) * 18.0;
                self.players[index].kit.scrap_held = 0;
                self.launch_skillshot(index, 1, yaw, spec.range, damage + bonus_dmg, spec.control);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":BUNKERCRAB,
                    "slot":1,"zone":"trash_barrage","x":from.0,"z":from.1,"yaw":yaw,
                    "radius":spec.range,"cans":total_cans}));
            }
            (BUNKERCRAB, 2) => {
                // E: Scrap Shield — vacuums all nearby Soda Cans & grants massive shield scaling with trash!
                self.collect_scrap_piles(index, SCRAP_MAGNET_RADIUS, events);
                let trash_count = u32::from(self.players[index].kit.scrap_held)
                    + u32::from(self.players[index].kit.scrap_stacks).min(12);
                let scrap_bonus = trash_count as f32 * 24.0;
                let shield = spec.shield_at(2, rank, &stats, stats.health) + scrap_bonus;
                self.kit_shield(index, index, shield, spec.shield_seconds, 2, events);
                let fortify = spec.power_at(2, rank);
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Fortify, Some(seat), 2, spec.shield_seconds, fortify));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2, 2.0, 0.22));
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":BUNKERCRAB,
                    "slot":2,"zone":"junkyard_plating","x":from.0,"z":from.1,"radius":SCRAP_MAGNET_RADIUS}));
            }
            (BUNKERCRAB, 3) => {
                // R: Crane Drop — giant overhead arcade toy-machine claw drops at target spot,
                // hoists an enemy champion, slowly tracks mouse cursor for 2.5 s, then drops & stuns 0.5 s!
                let at = self.aim_point(index, yaw, reach, spec.range);
                let zid = self.add_active_zone(index, ZoneKind::CraneClaw, at, spec.blast, CRANE_DROP_DELAY + CRANE_CARRY_SECONDS + 0.5, damage);
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == zid) {
                    z.rank = rank;
                    z.delay = CRANE_DROP_DELAY;
                    z.end = at;
                    z.superheat_ticks = 0;
                }
                self.players[index].kit.crane_claw = Some(CraneClaw {
                    zone_id: zid,
                    x: at.0,
                    z: at.1,
                    target: at,
                    drop_left: CRANE_DROP_DELAY,
                    carry_left: 0.0,
                    victim: None,
                    spar_team: None,
                    raw: damage,
                    rank,
                });
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":BUNKERCRAB,
                    "slot":3,"zone":"crane_drop","x":at.0,"z":at.1,"radius":spec.blast}));
            }
            (TUSKRAM, 0) => {
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                for target in self.cone_victims(index, yaw, spec.range, cone) {
                    let landed = self.ability_strike(index, target, 0, damage, None, (0.0, 0.0), events);
                    if !landed.blocked && !landed.killed {
                        self.apply_control(target, Some(index), 0, Control {
                            kind: EffectKind::Slow, seconds: 1.5, strength: 0.25,
                        }, (0.0, 0.0), events);
                    }
                }
                self.damage_spar(index, damage, 0.0, spec.range, yaw, cone, events);
                if self.spar_in_cone(index, spec.range, yaw, cone) {
                    self.slow_spar(index, 1.5);
                }
                self.damage_minions(index, damage, None, spec.range, yaw, cone, events);
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":0,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (TUSKRAM, 2) | (QUIRKYBILL, 2) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1), true);
                let secs = spec.seconds_at(2, rank).max(0.35);
                self.cancel_attack(index);
                self.players[index].kit.travel = Some(Travel {
                    slot: 2, from, to: landing, left: secs, total: secs, raw: damage, target: None,
                });
                dash_event(events, landing);
            }
            (TUSKRAM, 1) => {
                // Tusk Fling: close-range tusk scoop. If timed near the landing of E
                // (Mammoth Stomp), land on the spot and replace E's knock-away with a backward
                // fling over Tuskram's tusks while staying put. Pressing W too early cancels
                // the leap where Tuskram currently is.
                let mid_e = self.players[index].kit.travel.take().filter(|t| t.slot == 2);
                let momentum_bonus = if self.players[index].kit.steam >= 70.0 { 1.20 } else { 1.0 };
                let (at, combo_dir, extra_dmg) = if let Some(travel) = mid_e {
                    let rem_dist = (travel.to.0 - from.0).hypot(travel.to.1 - from.1);
                    let timed = travel.left <= travel.total * 0.55 || rem_dist <= spec.blast;
                    if timed {
                        let p = &mut self.players[index];
                        p.runner.x = travel.to.0;
                        p.runner.z = travel.to.1;
                        let (ox, oz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                        let dist = ox.hypot(oz);
                        let fwd = if dist > 0.01 { (ox / dist, oz / dist) } else { (dx, dz) };
                        let e_spec = ability_spec(TUSKRAM, 2);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":TUSKRAM,
                            "slot":2,"zone":"belly_flop","x":travel.to.0,"z":travel.to.1,
                            "radius":e_spec.blast}));
                        (travel.to, Some(fwd), travel.raw * momentum_bonus)
                    } else {
                        (from, None, 0.0)
                    }
                } else {
                    (from, None, 0.0)
                };
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                self.players[index].effects.apply(Effect::new(EffectKind::Fortify, Some(seat), 1, 3.0, 20.0));
                let total_damage = damage + extra_dmg;
                let fling_secs = spec.control.map_or(0.48, |c| c.seconds.max(0.01));
                let fling_behind = if combo_dir.is_some() { 5.0 } else { 4.6 };
                let hit_radius = spec.blast + 0.20;
                let compute_fling_push = |vpos: (f32, f32)| -> (f32, f32) {
                    let fwd = combo_dir.unwrap_or_else(|| {
                        let (ox, oz) = (vpos.0 - at.0, vpos.1 - at.1);
                        let gap = ox.hypot(oz);
                        if gap > 0.15 { (ox / gap, oz / gap) } else { (dx, dz) }
                    });
                    let dest = (at.0 - fwd.0 * fling_behind, at.1 - fwd.1 * fling_behind);
                    let (fx, fz) = (dest.0 - vpos.0, dest.1 - vpos.1);
                    let len = fx.hypot(fz);
                    let clamped = len.min(7.4);
                    let scale = if len > 0.01 { clamped / len } else { 0.0 };
                    (fx * scale / fling_secs, fz * scale / fling_secs)
                };
                for victim in self.champions_near(team, true, at, hit_radius) {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let push = compute_fling_push(vpos);
                    if !self.ability_strike(index, victim, 1, total_damage, spec.control, push, events).blocked {
                        self.players[victim].kit.fling_arc_left = fling_secs;
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    let vpos = (spar.x, spar.z);
                    if (vpos.0 - at.0).hypot(vpos.1 - at.1) < hit_radius {
                        let push = compute_fling_push(vpos);
                        self.damage_spar_bot(team as usize, total_damage);
                        self.knock_spar(index, push.0, push.1, fling_secs);
                        self.spar[team as usize].fling_arc = true;
                    }
                } else {
                    self.blast_pets(index, at, spec.blast, total_damage, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":TUSKRAM,
                    "slot":1,"zone":"tusk_fling","x":at.0,"z":at.1,"radius":spec.blast}));
            }
            (TUSKRAM, 3) => {
                // Glacial Katamari: unstoppable growing snowball that scoops up minions & enemy champions;
                // press R early, slam a wall, or collide with a 2nd champion to explode & stun!
                self.cancel_attack(index);
                self.players[index].facing = yaw;
                self.players[index].kit.travel = None;
                self.players[index].kit.snowball = Some(SnowballRoll {
                    yaw,
                    left: spec.seconds_at(3, rank),
                    size: 1.25,
                    speed: 8.0,
                    raw: damage,
                    rank,
                    carried_champs: Vec::new(),
                    carried_pets: Vec::new(),
                    carried_spar: false,
                });
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":TUSKRAM,
                    "slot":3,"zone":"katamari_start","x":from.0,"z":from.1,"radius":2.0}));
            }
            (GOSSAMER, 3) => {
                // Twin Fate Tether: binds 2 enemy champions together OR 1 enemy (or spar bot) to a Silk Beacon!
                let mut at = self.aim_point(index, yaw, reach, spec.range);
                if self.layout().in_wall(at.0, at.1, 0.45) || !self.layout().in_bounds(at) {
                    at = self.layout().walk_target(at);
                }
                at = self.layout().clamp_bounds(at);
                let dur = spec.seconds_at(3, rank);
                let rad = spec.blast;
                self.hit_circle(index, 3, at, rad, damage, spec.control, events);
                let mut enemies: Vec<(usize, f32)> = self.champions_near(team, true, at, rad)
                    .into_iter()
                    .map(|vi| (vi, (self.players[vi].runner.x - at.0).hypot(self.players[vi].runner.z - at.1)))
                    .collect();
                enemies.sort_by(|a, b| a.1.total_cmp(&b.1));
                self.fate_tethers.retain(|t| t.owner != index);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::SilkBeacon));
                if enemies.len() >= 2 {
                    self.fate_tethers.push(FateTether {
                        owner: index, team,
                        a_champ: Some(enemies[0].0), a_spar: false,
                        b_champ: Some(enemies[1].0), beacon_pos: None,
                        max_len: 5.5, left: dur, total: dur,
                    });
                } else {
                    let single_champ = enemies.first().map(|&(vi, _)| vi);
                    let single_spar = single_champ.is_none() && self.time < DRAFT && {
                        let spar = &self.spar[team as usize];
                        (spar.x - at.0).hypot(spar.z - at.1) <= rad + 0.8
                    };
                    // Offset beacon slightly from single target so the taut golden silk cord reads unmistakably!
                    let mut bpos = at;
                    if let Some(vi) = single_champ {
                        let vp = (self.players[vi].runner.x, self.players[vi].runner.z);
                        if (vp.0 - bpos.0).hypot(vp.1 - bpos.1) < 1.8 {
                            bpos = self.layout().clamp_bounds((vp.0 - dx * 2.6, vp.1 - dz * 2.6));
                        }
                    } else if single_spar {
                        let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                        if (sp.0 - bpos.0).hypot(sp.1 - bpos.1) < 1.8 {
                            bpos = self.layout().clamp_bounds((sp.0 - dx * 2.6, sp.1 - dz * 2.6));
                        }
                    }
                    self.add_active_zone(index, ZoneKind::SilkBeacon, bpos, 1.1, dur, 0.0);
                    self.fate_tethers.push(FateTether {
                        owner: index, team,
                        a_champ: single_champ, a_spar: single_spar,
                        b_champ: None, beacon_pos: Some(bpos),
                        max_len: 5.5, left: dur, total: dur,
                    });
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GOSSAMER,
                    "slot":3,"zone":"fate_tether","x":at.0,"z":at.1,"radius":rad}));
            }
            (CHINCHIME, 3) => {
                // Scale Chime: target-smart Shrink Ray (enemy: 45% scale, -35% dmg, 2x knockback)
                // or Colossus Growth (ally/self: 185% scale, thick shield, contact shove)!
                let aim = self.aim_point(index, yaw, reach, spec.range);
                let dur = spec.seconds_at(3, rank);
                let best_enemy = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range + 1.2)
                    .map(|(i, p)| (i, (p.runner.x - aim.0).hypot(p.runner.z - aim.1)))
                    .filter(|&(_, d)| d <= 3.5)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let best_ally = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team == team && p.in_play()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range + 1.2)
                    .map(|(i, p)| (i, (p.runner.x - aim.0).hypot(p.runner.z - aim.1)))
                    .filter(|&(_, d)| d <= 3.5)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let spar_dist = if self.time < DRAFT {
                    let s = &self.spar[team as usize];
                    let d = (s.x - aim.0).hypot(s.z - aim.1);
                    (d <= 3.5 && (s.x - from.0).hypot(s.z - from.1) <= spec.range + 1.5).then_some(d)
                } else { None };
                if let Some((ei, ed)) = best_enemy {
                    if best_ally.is_none_or(|(_, ad)| ed <= ad + 0.5) {
                        self.ability_strike(index, ei, 3, damage, None, (0.0, 0.0), events);
                        self.players[ei].kit.scale_mult = 0.45;
                        self.players[ei].kit.scale_left = dur;
                        let ep = (self.players[ei].runner.x, self.players[ei].runner.z);
                        events.push(json!({"kind":"crownfall_scale_shift","seat":self.players[ei].seat,
                            "scale":0.45,"seconds":dur,"x":ep.0,"z":ep.1}));
                    } else if let Some((ai, _)) = best_ally {
                        let shield = spec.shield_at(3, rank, &stats, self.players[ai].stats().health);
                        self.kit_shield(index, ai, shield, dur, 3, events);
                        self.players[ai].kit.scale_mult = 1.85;
                        self.players[ai].kit.scale_left = dur;
                        let ap = (self.players[ai].runner.x, self.players[ai].runner.z);
                        events.push(json!({"kind":"crownfall_scale_shift","seat":self.players[ai].seat,
                            "scale":1.85,"seconds":dur,"x":ap.0,"z":ap.1}));
                    }
                } else if spar_dist.is_some() && best_ally.is_none_or(|(_, ad)| spar_dist.unwrap() <= ad + 0.5) {
                    self.damage_spar_bot(team as usize, damage);
                    self.spar[team as usize].scale_left = dur;
                    let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                    events.push(json!({"kind":"crownfall_scale_shift","spar":team,
                        "scale":0.45,"seconds":dur,"x":sp.0,"z":sp.1}));
                } else {
                    let ai = best_ally.map(|(i, _)| i).unwrap_or(index);
                    let shield = spec.shield_at(3, rank, &stats, self.players[ai].stats().health);
                    self.kit_shield(index, ai, shield, dur, 3, events);
                    self.players[ai].kit.scale_mult = 1.85;
                    self.players[ai].kit.scale_left = dur;
                    let ap = (self.players[ai].runner.x, self.players[ai].runner.z);
                    events.push(json!({"kind":"crownfall_scale_shift","seat":self.players[ai].seat,
                        "scale":1.85,"seconds":dur,"x":ap.0,"z":ap.1}));
                }
            }
            (AXLBLOOM, 3) => {
                // Target-smart Vial (4.0s):
                // - Enemy / Spar Bot: Mortal Vial — 0 base + 90% Spell magic damage, -20 Resist (4s),
                //   30% Slow (2s), and stores 30% (+8% per 100 Spell) of all damage taken to detonate at expiry!
                // - Ally / Self: Immortal Vial (Death-Debt) — cannot drop below 1 HP for 4.0s + shield!
                let aim = self.aim_point(index, yaw, reach, spec.range);
                let dur = spec.seconds_at(3, rank);
                let best_enemy = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range + 1.2)
                    .map(|(i, p)| (i, (p.runner.x - aim.0).hypot(p.runner.z - aim.1)))
                    .filter(|&(_, d)| d <= 3.5)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let best_ally = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team == team && p.in_play()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range + 1.2)
                    .map(|(i, p)| (i, (p.runner.x - aim.0).hypot(p.runner.z - aim.1)))
                    .filter(|&(_, d)| d <= 3.5)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let spar_dist = if self.time < DRAFT {
                    let s = &self.spar[team as usize];
                    let d = (s.x - aim.0).hypot(s.z - aim.1);
                    (d <= 3.5 && (s.x - from.0).hypot(s.z - from.1) <= spec.range + 1.5).then_some(d)
                } else { None };
                let pop_share = (0.30 + 0.08 * (stats.spell / 100.0)).min(0.65);

                if let Some((ei, ed)) = best_enemy.filter(|&(_, ed)| best_ally.is_none_or(|(_, ad)| ed <= ad + 0.5)) {
                    let _ = ed;
                    let ep = (self.players[ei].runner.x, self.players[ei].runner.z);
                    self.players[ei].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 3, dur, 20.0));
                    let slow = Some(Control { kind: EffectKind::Slow, seconds: 2.0, strength: 0.30 });
                    self.players[ei].kit.mortal_vial_left = dur;
                    self.players[ei].kit.mortal_vial_stored = 0.0;
                    self.players[ei].kit.mortal_vial_caster = Some((index, pop_share));
                    if damage > 0.0 {
                        self.ability_strike(index, ei, 3, damage, slow, (0.0, 0.0), events);
                    } else if let Some(ctrl) = slow {
                        self.apply_control(ei, Some(index), 3, ctrl, (0.0, 0.0), events);
                    }
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":AXLBLOOM,"slot":3,
                        "zone":"mortal_vial","x":ep.0,"z":ep.1,"radius":2.4}));
                } else if spar_dist.is_some() && best_ally.is_none_or(|(_, ad)| spar_dist.unwrap() <= ad + 0.5) {
                    let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                    self.spar[team as usize].mortal_vial_left = dur;
                    self.spar[team as usize].mortal_vial_stored = 0.0;
                    self.spar[team as usize].mortal_vial_share = pop_share;
                    self.slow_spar(index, 2.0);
                    if damage > 0.0 {
                        self.damage_spar_bot(team as usize, damage);
                    }
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":AXLBLOOM,"slot":3,
                        "zone":"mortal_vial","x":sp.0,"z":sp.1,"radius":2.4}));
                } else {
                    let ally = best_ally.map(|(i, _)| i).unwrap_or_else(|| self.pointer_ally(index, yaw, reach, spec.range));
                    let shield = spec.shield_at(3, rank, &stats, self.players[ally].stats().health);
                    self.kit_shield(index, ally, shield, dur, 3, events);
                    self.players[ally].kit.death_debt_left = dur;
                    self.players[ally].kit.death_debt_stored = 0.0;
                    self.players[ally].kit.death_debt_rank = rank;
                    let ap = (self.players[ally].runner.x, self.players[ally].runner.z);
                    events.push(json!({"kind":"pet_arena_support","seat":seat,"target":self.players[ally].seat,
                        "effect":"mend","healed":0.0,"shielded":shield,"x":ap.0,"z":ap.1}));
                    events.push(json!({"kind":"crownfall_vial_bless","seat":self.players[ally].seat,
                        "seconds":dur,"x":ap.0,"z":ap.1}));
                }
            }
            (CHINCHIME, 1) => {
                let ally = self.pointer_ally(index, yaw, reach, spec.range);
                self.players[ally].effects.remove(EffectKind::Slow);
                self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 2.0, 0.15));
                let heal = spec.heal_at(1, rank, &stats);
                let healed = self.kit_heal(index, ally, heal, events);
                let shield = spec.shield_at(1, rank, &stats, self.players[ally].stats().health);
                let shielded = self.kit_shield(index, ally, shield, spec.shield_seconds, 1, events);
                let ally_at = (self.players[ally].runner.x, self.players[ally].runner.z);
                self.add_active_zone(index, ZoneKind::DustBath, ally_at, 3.2, 3.5, shield);
                events.push(json!({"kind":"pet_arena_support","seat":seat,"target":self.players[ally].seat,
                    "effect":"mend","healed":healed,"shielded":shielded,"x":ally_at.0,"z":ally_at.1}));
            }
            (AXLBLOOM, 1) => {
                // Gill Pulse (hybrid Support / Mid AP): aim at an ally/self OR at an enemy/wave.
                // Heals & hastes allies in 3.8u, and splashes enemies/minions/spar bot for 0 base + 72% Spell!
                let aim = self.aim_point(index, yaw, reach, spec.range);
                let radius = spec.blast.max(3.8);
                let best_ally = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team == team && p.in_play()
                        && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range + 1.0)
                    .map(|(i, p)| (i, (p.runner.x - aim.0).hypot(p.runner.z - aim.1)))
                    .filter(|&(_, d)| d <= 3.2)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let center = if let Some((ai, _)) = best_ally {
                    (self.players[ai].runner.x, self.players[ai].runner.z)
                } else {
                    aim
                };
                let heal = spec.heal_at(1, rank, &stats);
                let haste = spec.power_at(1, rank);
                let secs = spec.seconds_at(1, rank);
                let allies = self.champions_near(team, false, center, radius);
                let primary_ally = best_ally.map(|(ai, _)| ai);
                if !allies.is_empty() {
                    if allies.iter().any(|&a| a != index) {
                        self.pay_health_cost(index, 0.04, 0.25);
                    }
                    for other_ally in allies {
                        let amt = if primary_ally.is_none_or(|p| other_ally == p) { heal } else { heal * 0.50 };
                        let healed = self.kit_heal(index, other_ally, amt, events);
                        self.players[other_ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, secs, haste));
                        let target = &self.players[other_ally];
                        events.push(json!({"kind":"pet_arena_support","seat":seat,"target":target.seat,
                            "effect":"mend","healed":healed,"shielded":0.0,"x":target.runner.x,"z":target.runner.z}));
                    }
                }
                if damage > 0.0 {
                    for victim in self.champions_near(team, true, center, radius) {
                        self.ability_strike(index, victim, 1, damage, None, (0.0, 0.0), events);
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(index, center, radius, damage, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - center.0).hypot(spar.z - center.1) <= radius + 0.5 {
                            self.damage_spar_bot(team as usize, damage);
                        }
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":AXLBLOOM,"slot":1,
                    "zone":"frill_pulse","x":center.0,"z":center.1,"radius":radius}));
            }
            (AXLBLOOM, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, 0.0, None, events);
            }
            (QUIRKYBILL, 1) => {
                let Shape::Cone { degrees } = spec.shape else { return true };
                let cone = (degrees.to_radians() * 0.5).cos();
                for target in self.cone_victims(index, yaw, spec.range, cone) {
                    let vp = (self.players[target].runner.x, self.players[target].runner.z);
                    let (ox, oz) = (vp.0 - from.0, vp.1 - from.1);
                    let gap = ox.hypot(oz);
                    let (kx, kz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let landed = self.ability_strike(index, target, 1, damage, spec.control, (0.0, 0.0), events);
                    if !landed.blocked && !landed.killed {
                        self.players[target].effects.apply(Effect::new(EffectKind::Reveal, Some(seat), 1, 3.0, 0.0));
                        let nudged = self.layout().clamp_bounds((vp.0 + kx * 1.0, vp.1 + kz * 1.0));
                        let tteam = self.players[target].team;
                        if self.time < DRAFT
                            || (!self.layout().in_wall(nudged.0, nudged.1, 0.45)
                                && !self.point_in_enemy_wall(tteam, nudged, 0.45))
                        {
                            let safe = if self.time >= DRAFT {
                                self.paths.keep_out(nudged, vp)
                            } else {
                                nudged
                            };
                            self.players[target].kit.travel = None;
                            self.players[target].runner.x = safe.0;
                            self.players[target].runner.z = safe.1;
                        }
                    }
                }
                self.damage_spar(index, damage, spec.stun_seconds(), spec.range, yaw, cone, events);
                if let Some(Control { kind: EffectKind::Silence, seconds, .. }) = spec.control {
                    if self.spar_in_cone(index, spec.range, yaw, cone) {
                        self.silence_spar(index, seconds);
                    }
                }
                self.damage_minions(index, damage, spec.control, spec.range, yaw, cone, events);
                if let Some(ally) = self.players.iter().enumerate()
                    .filter(|(i, a)| *i != index && a.team == team && a.in_play() && distance(a, &self.players[index]) <= 5.5)
                    .min_by(|a, b| distance(a.1, &self.players[index]).total_cmp(&distance(b.1, &self.players[index])))
                    .map(|(i, _)| i) {
                    let shield = 50.0 + 0.30 * stats.spell;
                    self.kit_shield(index, ally, shield, 2.5, 1, events);
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 2.0, 0.20));
                }
                events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                    "slot":1,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,"degrees":degrees}));
            }
            (QUIRKYBILL, 3) => {
                // Wormhole Gate: permanent linked portal pair (max 2; placing a 3rd replaces oldest),
                // oriented along the player's vector-dragged exit direction (`aim_end`) or cast yaw.
                let aim_end = self.players[index].aim_end.take();
                let mut at = self.aim_point(index, yaw, reach, spec.range);
                if self.layout().in_wall(at.0, at.1, 0.45) || !self.layout().in_bounds(at) {
                    at = self.layout().walk_target(at);
                }
                at = self.layout().clamp_bounds(at);
                let portal_yaw = aim_end
                    .filter(|&(tx, tz)| (tx - at.0).hypot(tz - at.1) >= 0.25)
                    .map_or(yaw, |(tx, tz)| (tx - at.0).atan2(tz - at.1));
                let existing: Vec<usize> = self.zones.iter().enumerate()
                    .filter(|(_, z)| z.owner == index && z.kind == ZoneKind::WormholePortal)
                    .map(|(i, _)| i)
                    .collect();
                if existing.len() >= 2 {
                    self.zones.remove(existing[0]);
                }
                let id = self.add_active_zone(index, ZoneKind::WormholePortal, at, spec.blast, 9999.0, damage);
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == id) {
                    z.rank = rank;
                    z.end = at;
                    z.travelled = portal_yaw;
                }
                // Immediately link pair coordinates so snapshot reflects pairing on this tick.
                let pair_idx: Vec<usize> = self.zones.iter().enumerate()
                    .filter(|(_, z)| z.owner == index && z.kind == ZoneKind::WormholePortal)
                    .map(|(i, _)| i)
                    .collect();
                if pair_idx.len() == 2 {
                    let a = (self.zones[pair_idx[0]].x, self.zones[pair_idx[0]].z);
                    let b = (self.zones[pair_idx[1]].x, self.zones[pair_idx[1]].z);
                    self.zones[pair_idx[0]].end = b;
                    self.zones[pair_idx[1]].end = a;
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":QUIRKYBILL,
                    "slot":3,"zone":"wormhole_portal","x":at.0,"z":at.1,"yaw":portal_yaw,"radius":spec.blast}));
            }
            (SOOTWHISKER, 1) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let actual_reach = (at.0 - from.0).hypot(at.1 - from.1);
                let Shape::Zone { radius, seconds } = spec.shape else { return true };
                if actual_reach < 2.2 {
                    self.add_zone(index, ZoneKind::SmokeCloud, from, radius, 0.0, seconds, damage);
                    if !self.players[index].effects.has(EffectKind::Root) {
                        let back_yaw = yaw + std::f32::consts::PI;
                        let landing = self.dash_end_for_team(team, from, back_yaw, 2.6, true);
                        self.cancel_attack(index);
                        self.players[index].kit.travel = Some(Travel {
                            slot: 1, from, to: landing, left: 0.22, total: 0.22,
                            raw: 0.0, target: None,
                        });
                        dash_event(events, landing);
                    }
                } else {
                    self.add_zone(index, ZoneKind::SmokeCloud, at, radius, 0.0, seconds, damage);
                }
            }
            (RIMEBULL, 1) => {
                let haste = spec.power_at(1, rank);
                let allies = self.champions_near(team, false, from, spec.blast);
                for ally in allies {
                    let shield = spec.shield_at(1, rank, &stats, self.players[ally].stats().health);
                    let shielded = self.support_shield(index, ally, shield, spec.shield_seconds, 1);
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        1, 2.5, haste));
                    let target = &self.players[ally];
                    events.push(json!({"kind":"pet_arena_support","seat":seat,"target":target.seat,
                        "effect":"shield","healed":0.0,"shielded":shielded,
                        "x":target.runner.x,"z":target.runner.z}));
                }
                let push_radius = 3.6;
                for victim in self.champions_near(team, true, from, push_radius + 0.45) {
                    let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vx - from.0, vz - from.1);
                    let gap = ox.hypot(oz);
                    let (nx, nz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (nx * speed, nz * speed)
                    });
                    self.ability_strike(index, victim, 1, damage, spec.control, push, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < push_radius {
                        self.damage_spar_bot(team as usize, damage);
                        self.apply_control_spar(index, spec.control, from, events);
                    }
                } else {
                    self.blast_pets(index, from, push_radius, damage, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RIMEBULL,"slot":1,
                    "zone":"hearth_bell","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (FLINTFINCH, 0) if self.players[index].kit.roost > 0.0 => {
                // Perched Siege Artillery Q: lob a glowing brass 18u cross-screen mortar crater (40% faster CD)!
                let at = self.aim_point(index, yaw, reach, ROOST_RANGE);
                self.players[index].cooldown[0] *= 0.60;
                self.add_zone(
                    index,
                    ZoneKind::SiegeShell,
                    at,
                    SIEGE_SHELL_RADIUS,
                    SIEGE_SHELL_DELAY,
                    0.0,
                    damage * 1.15,
                );
            }
            (FLINTFINCH, 2) if self.players[index].kit.roost > 0.0 => {
                // Perched Shove Stone reaches the full 18u siege artillery range!
                self.launch_skillshot(index, 2, yaw, ROOST_RANGE, damage, spec.control);
            }
            (VOLTRAM, 3) => {
                let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                let target = self.layout().clamp_bounds(aim);
                let dur = spec.seconds_at(3, rank);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::BallLightning));
                self.add_zone(index, ZoneKind::BallLightning, target, spec.blast, 0.45, dur, damage);
                {
                    let p = &mut self.players[index];
                    p.kit.volt_zip_used = p.kit.volt_zip_used.saturating_sub(2);
                    if p.kit.volt_zip_used == 0 {
                        p.kit.volt_zip_timer = 0.0;
                    }
                    let max_zips = ability_spec(VOLTRAM, 2).power_at(2, p.ranks[2].max(1)).round() as u8;
                    if p.kit.volt_zip_used < max_zips && p.cooldown[2] > VOLT_ZIP_LOCKOUT {
                        p.cooldown[2] = 0.0;
                    }
                }
            }
            (KESTREL, 3) => {
                // Barnaby R (MULTIBALL! Jackpot):
                // 1) Rapid-fire 10 hyper-charged big Kinetic Spheres IN A ROW toward the mouse!
                //    (0.13s apart; 6 bounces each off walls, bumpers & enemies!)
                // 2) Drop a 5.5s Dual-Flipper Barrier (`PlayerWall`) behind Barnaby perpendicular to aim!
                // 3) Open 6.5s JACKPOT meter (every 5 sphere hits -> massive 5.2-radius stunning shockwave!)
                let sphere_dmg = damage * 0.085;
                self.fire_barnaby_multiball_orb(index, yaw, sphere_dmg, events);
                // Drop Dual-Flipper Barrier 2.4u behind Barnaby perpendicular to his aim!
                let (rx, rz) = (dz, -dx);
                let back = (from.0 - dx * 2.4, from.1 - dz * 2.4);
                let p0 = (back.0 - rx * 3.5, back.1 - rz * 3.5);
                let p1 = (back.0 + rx * 3.5, back.1 + rz * 3.5);
                self.spawn_wall(index, p0, p1, 5.5);
                let p = &mut self.players[index];
                p.kit.jackpot_hits = 0;
                p.kit.multiball_burst = Some((9, 0.13, yaw, sphere_dmg));
                p.kit.jackpot_left = 6.5;
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":KESTREL,
                    "slot":3,"zone":"multiball_launch","x":from.0,"z":from.1,"radius":3.2}));
            }
            (_, _) if matches!(spec.shape, Shape::Line { .. }) => {
                self.launch_skillshot(index, slot as u8, yaw, spec.range, damage, spec.control);
                if champ == KESTREL && slot == 0 {
                    // Barnaby Q (Ball Launch): piercing brass Kinetic Sphere with 5 rebounds!
                    if let Some(s) = self.skillshots.last_mut() {
                        s.pierce = true;
                        s.bounces = 5;
                    }
                }
                if champ == GLASSVEIL && slot == 0 {
                    let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                    let echoes: Vec<(usize, (f32, f32))> = self.zones.iter().enumerate()
                        .filter(|(_, z)| z.owner == index
                            && matches!(z.kind, ZoneKind::VeilGhost | ZoneKind::MirrorClone))
                        .map(|(zi, z)| (zi, (z.x, z.z)))
                        .collect();
                    for (zi, pos) in echoes {
                        let gyaw = if (aim.0 - pos.0).hypot(aim.1 - pos.1) > 0.2 {
                            (aim.0 - pos.0).atan2(aim.1 - pos.1)
                        } else {
                            yaw
                        };
                        if let Some(z) = self.zones.get_mut(zi) {
                            z.travelled = gyaw;
                        }
                        self.launch_skillshot_from(
                            index, 0, pos, gyaw, spec.range, damage * 0.60, spec.control, false,
                        );
                    }
                }
                if champ == ECHOJAY && slot == 0 {
                    // Controllable Bound Wraith mirrors Grimwail's Q Death Shriek at 55% power!
                    let aim = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                    let echoes: Vec<(usize, (f32, f32))> = self.zones.iter().enumerate()
                        .filter(|(_, z)| z.owner == index && z.kind == ZoneKind::BansheeClone)
                        .map(|(zi, z)| (zi, (z.x, z.z)))
                        .collect();
                    for (zi, pos) in echoes {
                        let gyaw = if (aim.0 - pos.0).hypot(aim.1 - pos.1) > 0.2 {
                            (aim.0 - pos.0).atan2(aim.1 - pos.1)
                        } else {
                            yaw
                        };
                        if let Some(z) = self.zones.get_mut(zi) {
                            z.travelled = gyaw;
                        }
                        self.launch_skillshot_from(
                            index, 0, pos, gyaw, spec.range, damage * 0.55, spec.control, false,
                        );
                        events.push(json!({"kind":"crownfall_echo_replay","seat":seat,
                            "slot":0,"x":pos.0,"z":pos.1}));
                    }
                }
            }
            (_, _) if matches!(spec.shape, Shape::Cone { .. }) => {
                let sun_marked: Vec<usize> = if champ == 7 {
                    let Shape::Cone { degrees } = spec.shape else { unreachable!() };
                    let cos_half = (degrees.to_radians() * 0.5).cos();
                    let (ax, az) = direction(yaw);
                    self.champions_near(team, true, from, spec.range + 0.5)
                        .into_iter()
                        .filter(|&v| {
                            let vp = (self.players[v].runner.x, self.players[v].runner.z);
                            let (vx, vz) = (vp.0 - from.0, vp.1 - from.1);
                            let d = vx.hypot(vz);
                            let in_cone = d <= 0.65 || (vx * ax + vz * az) / d.max(0.01) >= cos_half;
                            in_cone && self.players[v].effects.find(EffectKind::Mark, Some(seat), TAG_SUNMARK).is_some()
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                let hits = self.hit_cone(index, slot, yaw, damage, events);
                if champ == 7 {
                    if hits > 0 {
                        let amount = spec.shield_at(slot, rank, &stats, stats.health)
                            * hits.min(ROAR_SHIELD_HITS) as f32;
                        self.support_shield(index, index, amount, spec.shield_seconds, 1);
                    }
                    // Already-Sunmarked foes inside Solar Flare Roar are stunned (0.85s) and yanked inward!
                    for victim in sun_marked {
                        if !self.players[victim].in_play() {
                            continue;
                        }
                        let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                        let (tx, tz) = (from.0 - vp.0, from.1 - vp.1);
                        let dist = tx.hypot(tz);
                        if dist > 1.3 {
                            let pull = 1.35f32.min(dist - 1.1);
                            let pulled = self.paths.keep_out(
                                (vp.0 + tx / dist * pull, vp.1 + tz / dist * pull),
                                vp,
                            );
                            self.players[victim].runner.x = pulled.0;
                            self.players[victim].runner.z = pulled.1;
                        }
                        self.apply_control(
                            victim,
                            Some(index),
                            1,
                            Control { kind: EffectKind::Stun, seconds: 0.85, strength: 0.0 },
                            (0.0, 0.0),
                            events,
                        );
                        events.push(json!({
                            "kind": "pet_arena_blast",
                            "seat": seat,
                            "champ": 7,
                            "slot": 1,
                            "zone": "solar_flare",
                            "x": self.players[victim].runner.x,
                            "z": self.players[victim].runner.z,
                            "radius": 1.8
                        }));
                    }
                    events.push(json!({"kind":"pet_arena_roar","seat":seat,"champ":champ,
                        "x":from.0,"z":from.1,"yaw":yaw,"range":spec.range}));
                } else if champ == 3 && slot == 0 {
                    // Fault Slam (Q): slam the ground and tear open a glowing Volatile Fault Line
                    // that erupts 0.85 s later (or earlier for a wider knock-up if Bram E-vaults onto it!).
                    let mut fault_center = (from.0 + dx * 2.9, from.1 + dz * 2.9);
                    if self.time >= DRAFT {
                        fault_center = self.layout().clamp_bounds(fault_center);
                    }
                    self.add_active_zone(index, ZoneKind::BrambleFault, fault_center, 2.65, 0.85, damage);
                    if let Some(z) = self.zones.last_mut() {
                        z.superheat_ticks = 1;
                        z.travelled = yaw;
                    }
                    let Shape::Cone { degrees } = spec.shape else { return true };
                    events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":3,
                        "slot":0,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,
                        "degrees":degrees}));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":3,
                        "slot":0,"zone":"bramble_fault_open",
                        "x":fault_center.0,"z":fault_center.1,"yaw":yaw,"radius":2.65}));
                } else {
                    let Shape::Cone { degrees } = spec.shape else { return true };
                    events.push(json!({"kind":"crownfall_cone","seat":seat,"champ":champ,
                        "slot":slot,"x":from.0,"z":from.1,"yaw":yaw,"range":spec.range,
                        "degrees":degrees}));
                }
            }
            (_, _) if !(champ == 1 && slot == 1) && !(champ == 3 && slot == 3) && !(champ == RUMBLEHORN && slot == 3) && !(champ == SLEETJAW && slot == 0) && matches!(spec.shape, Shape::Circle { .. } | Shape::Zone { .. }) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let (kind, delay, seconds) = match (champ, spec.shape) {
                    (0, Shape::Circle { delay, .. }) => (ZoneKind::Cinderfall, delay, 0.0),
                    (6, Shape::Circle { delay, .. }) => (ZoneKind::Freeze, delay, 0.0),
                    (PRISMINK, Shape::Circle { delay, .. }) => {
                        if slot == 1 {
                            (ZoneKind::PaintBomb, delay, 0.0)
                        } else {
                            (ZoneKind::PaintCanvas, delay, spec.seconds_at(3, rank))
                        }
                    }
                    (GLIMMERBELL, Shape::Circle { delay, .. }) => (ZoneKind::SolsticeBloom, delay, 0.0),
                    (TINKERTUSK, Shape::Circle { delay, .. }) => (ZoneKind::Barrage, delay, 0.0),
                    (SOOTWHISKER, Shape::Circle { delay, .. }) => (ZoneKind::CatalystSpark, delay, 0.0),
                    (BUNKERCRAB, Shape::Circle { delay, .. }) => (ZoneKind::ScrapMortar, delay, 0.0),
                    (_, Shape::Circle { delay, .. }) => (ZoneKind::NetCast, delay, 0.0),
                    (0, Shape::Zone { seconds, .. }) => (ZoneKind::HearthRing, 0.0, seconds),
                    (2, Shape::Zone { seconds, .. }) => if slot == 2 {
                        (ZoneKind::LeyConduit, 0.0, seconds)
                    } else {
                        (ZoneKind::ArcStorm, 0.0, seconds)
                    },
                    (4, Shape::Zone { seconds, .. }) => (ZoneKind::Sanctuary, 0.0, seconds),
                    (8, Shape::Zone { seconds, .. }) => (ZoneKind::Whirlpool, 0.0, seconds),
                    (GLIMMERBELL, Shape::Zone { seconds, .. }) => (ZoneKind::Moonbeam, 0.0, seconds),
                    (CINDERCLAW, Shape::Zone { seconds, .. }) => (ZoneKind::MagmaPool, 0.0, seconds),
                    (KESTREL, Shape::Zone { seconds, .. }) => {
                        let owned: Vec<u32> = self.zones.iter()
                            .filter(|z| z.owner == index && z.kind == ZoneKind::SpringBumper)
                            .map(|z| z.id)
                            .collect();
                        if owned.len() >= 3 {
                            let oldest = owned[0];
                            self.zones.retain(|z| z.id != oldest);
                        }
                        (ZoneKind::SpringBumper, 0.0, seconds)
                    }
                    (RUMBLEHORN, Shape::Zone { seconds, .. }) => {
                        let owned: Vec<u32> = self.zones.iter()
                            .filter(|z| z.owner == index && z.kind == ZoneKind::BuriedBone)
                            .map(|z| z.id)
                            .collect();
                        if owned.len() >= 3 {
                            let oldest = owned[0];
                            self.zones.retain(|z| z.id != oldest);
                        }
                        self.players[index].kit.dig_cd = 0.25;
                        (ZoneKind::BuriedBone, 0.0, seconds)
                    }
                    (SOOTWHISKER, Shape::Zone { seconds, .. }) => match slot {
                        0 => (ZoneKind::AcidPool, 0.0, seconds),
                        1 => (ZoneKind::SmokeCloud, 0.0, seconds),
                        _ => (ZoneKind::GrandElixir, 0.0, seconds),
                    },
                    (BOREALIS, Shape::Zone { seconds, .. }) => if slot == 1 {
                        (ZoneKind::AuroraVeil, 0.0, seconds)
                    } else {
                        (ZoneKind::NorthernLights, 0.0, seconds)
                    },
                    (VESPERWING, Shape::Zone { seconds, .. }) => (ZoneKind::TempestBeacon, 0.0, seconds),
                    (HONEYGRIT, Shape::Zone { seconds, .. }) => (ZoneKind::WildHive, 0.0, seconds),
                    (GOSSAMER, Shape::Zone { seconds, .. }) => (ZoneKind::AmberDeluge, 0.0, seconds),
                    (CLOCKOWL, Shape::Zone { seconds, .. }) => (ZoneKind::MidnightToll, 0.0, seconds),
                    (SPITJET, Shape::Zone { seconds, .. }) => (ZoneKind::WaterPuddle, 0.0, seconds),
                    (CHINCHIME, Shape::Zone { seconds, .. }) => if slot == 3 {
                        (ZoneKind::PlushStorm, 0.0, seconds)
                    } else {
                        (ZoneKind::Whiteout, 0.0, seconds)
                    },
                    (AXLBLOOM, Shape::Zone { seconds, .. }) => (ZoneKind::Sanctuary, 0.0, seconds),
                    (SNAPCLAW, Shape::Zone { seconds, .. }) => (ZoneKind::SightBeacon, 0.0, seconds),
                    (_, Shape::Zone { seconds, .. }) => (ZoneKind::Whiteout, 0.0, seconds),
                    _ => return true,
                };
                let raw = if matches!(champ, 4 | AXLBLOOM) { spec.heal_at(slot, rank, &stats) } else { damage };
                let zone_id = self.add_zone(index, kind, at, spec.shape.radius(), delay, seconds,
                    raw);
                if matches!(champ, 4 | AXLBLOOM) && slot == 3 {
                    let shield = spec.shield_at(3, rank, &stats, stats.health);
                    for ally in self.champions_near(team, false, at, spec.shape.radius()) {
                        self.kit_shield(index, ally, shield, spec.shield_seconds, 3, events);
                    }
                }
                if champ == CHINCHIME && slot == 2 {
                    let shield = 45.0 + 0.30 * stats.spell;
                    if let Some(ally) = self.champions_near(team, false, at, spec.shape.radius()).into_iter().next() {
                        self.kit_shield(index, ally, shield, 2.5, 2, events);
                    }
                    for victim in self.champions_near(team, true, at, spec.shape.radius()) {
                        if self.players[victim].effects.find(EffectKind::Mark, Some(seat), TAG_FLUFF).is_none() {
                            self.mark(index, victim, TAG_FLUFF, 4.0, 0.0, "fluff", events);
                        }
                    }
                }
                if kind == ZoneKind::WaterPuddle && (from.0 - at.0).hypot(from.1 - at.1) < spec.shape.radius() {
                    self.players[index].kit.in_water = true;
                }
                if kind == ZoneKind::Barrage {
                    // Tinkertusk R (Arc-Magnet Spotlight): drop a 5.0s golden magnet dome right away
                    // that curves every nearby linear skillshot straight toward its center!
                    self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::MagnetBeam));
                    self.add_active_zone(index, ZoneKind::MagnetBeam, at, 5.5, 5.0, 0.0);
                    if self.players[index].kit.salvage_stacks >= SALVAGE_MAX {
                        if let Some(z) = self.zones.iter_mut().find(|z| z.id == zone_id) {
                            z.superheat_ticks = 1;
                        }
                        let turrets: Vec<((f32, f32), f32)> = self.zones.iter()
                            .filter(|z| z.owner == index && z.kind == ZoneKind::ClockTurret)
                            .map(|z| ((z.x, z.z), z.raw))
                            .collect();
                        for (tat, traw) in turrets {
                            self.fire_clock_turret(index, tat, traw, events);
                        }
                    }
                }
                if kind == ZoneKind::GrandElixir {
                    self.trigger_alchemist_equalizer(index, at, spec.shape.radius(), rank, events);
                }
                if champ == 6 && slot == 3 && kind == ZoneKind::Whiteout {
                    // Frostmole R (Global Whiteout Blackout): plunge enemy team into 4.0s blizzard blackout!
                    self.blackouts.retain(|&(s, _, _, _)| s != seat);
                    self.blackouts.push((seat, team, 4.0, 4.0));
                    events.push(json!({"kind":"crownfall_blackout","seat":seat,"team":team,
                        "seconds":4.0,"x":at.0,"z":at.1}));
                }
                if champ == 4 && slot == 3 && kind == ZoneKind::Sanctuary {
                    // Misttail R (Magnetic Polarity): blasts from Misttail's last W-shielded Magnetic Anchor ally!
                    let anchor = self.players[index].kit.magnetic_anchor
                        .filter(|&a| a < self.players.len() && self.players[a].in_play())
                        .unwrap_or(index);
                    let apos = (self.players[anchor].runner.x, self.players[anchor].runner.z);
                    let nearby = self.champions_near(team, true, apos, 5.4);
                    let pol_dmg = 95.0 + 0.45 * stats.spell;
                    if nearby.len() >= 2 {
                        // Opposite charges slam grouped enemies together at their midpoint for collision stun!
                        let mid = (
                            nearby.iter().map(|&v| self.players[v].runner.x).sum::<f32>() / nearby.len() as f32,
                            nearby.iter().map(|&v| self.players[v].runner.z).sum::<f32>() / nearby.len() as f32,
                        );
                        for v in nearby {
                            self.players[v].runner.x = mid.0;
                            self.players[v].runner.z = mid.1;
                            self.ability_strike(index, v, 3, pol_dmg,
                                Some(Control { kind: EffectKind::Stun, seconds: 1.35, strength: 0.0 }),
                                (0.0, 0.0), events);
                        }
                    } else {
                        // Same-charge repel: violently shove approaching assassin away from your carry!
                        for v in nearby {
                            let vp = (self.players[v].runner.x, self.players[v].runner.z);
                            let (ox, oz) = (vp.0 - apos.0, vp.1 - apos.1);
                            let d = ox.hypot(oz).max(0.01);
                            self.ability_strike(index, v, 3, pol_dmg * 0.85,
                                Some(Control { kind: EffectKind::Knock, seconds: 0.4, strength: 3.4 }),
                                (ox / d * 8.5, oz / d * 8.5), events);
                        }
                    }
                    events.push(json!({"kind":"crownfall_polarity","seat":seat,
                        "anchor":self.players[anchor].seat,"x":apos.0,"z":apos.1,"radius":5.4}));
                }
                if kind == ZoneKind::NorthernLights {
                    // Borealis R (Aurora Swap): instantaneously swap positions with targeted champion (ally or enemy)
                    // or Practice Yard sparring bot, shielding swapped allies and damaging/marking swapped enemies!
                    let best = self.players.iter().enumerate()
                        .filter(|&(i, p)| i != index && p.in_play() && !p.effects.untouchable()
                            && (p.runner.x - from.0).hypot(p.runner.z - from.1) <= spec.range + 1.5)
                        .map(|(i, p)| (i, (p.runner.x - at.0).hypot(p.runner.z - at.1)))
                        .filter(|&(_, d)| d <= 4.5)
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    if let Some((target_i, _)) = best {
                        let tpos = (self.players[target_i].runner.x, self.players[target_i].runner.z);
                        self.players[index].runner.x = tpos.0;
                        self.players[index].runner.z = tpos.1;
                        self.players[target_i].runner.x = from.0;
                        self.players[target_i].runner.z = from.1;
                        self.players[index].kit.travel = None;
                        self.players[target_i].kit.travel = None;
                        if self.players[target_i].team == team {
                            self.kit_shield(index, target_i, 150.0, 3.0, 3, events);
                            self.kit_shield(index, index, 150.0, 3.0, 3, events);
                        } else {
                            self.ability_strike(index, target_i, 3, damage * 1.4, spec.control, (0.0, 0.0), events);
                        }
                        events.push(json!({"kind":"crownfall_body_swap","seat":seat,
                            "target":self.players[target_i].seat,
                            "ax":from.0,"az":from.1,"bx":tpos.0,"bz":tpos.1}));
                    } else if self.time < DRAFT {
                        let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                        if (sp.0 - at.0).hypot(sp.1 - at.1) <= 5.0 {
                            self.players[index].runner.x = sp.0;
                            self.players[index].runner.z = sp.1;
                            self.spar[team as usize].x = from.0;
                            self.spar[team as usize].z = from.1;
                            self.damage_spar_bot(team as usize, damage * 1.2);
                            events.push(json!({"kind":"crownfall_body_swap","seat":seat,"spar":team,
                                "ax":from.0,"az":from.1,"bx":sp.0,"bz":sp.1}));
                        }
                    }
                    for victim in self.champions_near(team, true, at, spec.shape.radius()) {
                        self.mark(index, victim, TAG_STARLIT, STARLIT_SECONDS, 0.0, "starlit",
                            events);
                    }
                }
                if kind == ZoneKind::LeyConduit {
                    self.hit_circle(index, 2, at, spec.shape.radius(), raw, None, events);
                    self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        2, 2.0, 0.25));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":2,
                        "slot":2,"zone":"ley_conduit","x":at.0,"z":at.1,
                        "radius":spec.shape.radius()}));
                }
            }
            (5, 1) | (9, 1) => {
                let aim = self.aim_point(index, yaw, reach, spec.range);
                // A trap is set at the last open point on the way to the aim.
                let gap = (aim.0 - from.0).hypot(aim.1 - from.1);
                let mut at = from;
                for step in 1..=(gap / 0.25).ceil() as usize {
                    let gone = (step as f32 * 0.25).min(gap);
                    let next = self.layout().clamp_bounds((from.0 + dx * gone, from.1 + dz * gone));
                    if self.time >= DRAFT && !self.layout().line_clear(from, next) { break; }
                    at = next;
                }
                let limit = if champ == 9 { POD_LIMIT } else { SNARE_LIMIT };
                if self.seed_traps.iter().filter(|trap| trap.owner == index).count() >= limit {
                    if let Some(oldest) = self.seed_traps.iter().position(|trap| trap.owner == index) {
                        self.seed_traps.remove(oldest);
                    }
                }
                self.seed_traps.push(Trap { owner: index, champ, damage, x: at.0, z: at.1,
                    arm: if champ == 9 { POD_ARM } else { SNARE_ARM },
                    remaining: spec.seconds_at(slot, rank), scale: 1.0 });
                if champ == 9 {
                    let p = &mut self.players[index];
                    let charge = spec.cooldown_at(slot, rank, stats.haste);
                    p.kit.pods_used += 1;
                    if p.kit.pod_timer <= 0.0 { p.kit.pod_timer = charge; }
                    p.cooldown[slot] = if p.kit.pods_used >= POD_CHARGES { p.kit.pod_timer }
                        else { POD_BETWEEN };
                }
            }
            (4, 1) | (8, 1) => {
                let ally = self.pointer_ally(index, yaw, reach, spec.range);
                if champ == 4 {
                    // Stamp targeted ally as Misttail's Magnetic Anchor (shown on HUD) + grant a shield!
                    self.players[index].kit.magnetic_anchor = Some(ally);
                    let shield = 55.0 + 0.25 * stats.spell;
                    self.kit_shield(index, ally, shield, 3.5, 1, events);
                    let base_heal = spec.heal_at(slot, rank, &stats);
                    let healed = self.kit_heal(index, ally, base_heal, events);
                    let echo_ready = self.time <= self.players[index].kit.misted_until;
                    if echo_ready {
                        self.players[index].kit.misted_until = 0.0;
                        self.players[ally].effects.apply(Effect::new(EffectKind::Haste,
                            Some(seat), 1, 1.5, 0.20));
                        let ally_at = (self.players[ally].runner.x, self.players[ally].runner.z);
                        let second = self.players.iter().enumerate()
                            .filter(|(i, p)| *i != ally && p.team == team && p.in_play()
                                && p.hp < p.stats().health
                                && (p.runner.x - ally_at.0).hypot(p.runner.z - ally_at.1) <= 6.0)
                            .min_by(|a, b| (a.1.hp / a.1.stats().health)
                                .total_cmp(&(b.1.hp / b.1.stats().health)))
                            .map(|(i, _)| i);
                        if let Some(other) = second {
                            let echo_healed = self.kit_heal(index, other, base_heal * 0.40, events);
                            let target2 = &self.players[other];
                            events.push(json!({"kind":"pet_arena_support","seat":seat,
                                "target":target2.seat,"effect":"mend","healed":echo_healed,
                                "shielded":0.0,"x":target2.runner.x,"z":target2.runner.z}));
                        }
                    }
                    let target = &self.players[ally];
                    events.push(json!({"kind":"pet_arena_support","seat":seat,
                        "target":target.seat,"effect":"mend","healed":healed,"shielded":0.0,
                        "x":target.runner.x,"z":target.runner.z}));
                } else {
                    self.players[index].kit.bubble_empowers = 4.0;
                    let amount = spec.shield_at(slot, rank, &stats,
                        self.players[ally].stats().health);
                    let shielded = self.support_shield(index, ally, amount,
                        spec.shield_seconds, 1);
                    let target = &self.players[ally];
                    events.push(json!({"kind":"pet_arena_support","seat":seat,
                        "target":target.seat,"effect":"bubble","healed":0.0,
                        "shielded":shielded,"x":target.runner.x,"z":target.runner.z}));
                }
            }
            (1, 0) => {
                // The first enemy along a short line: a champion, a pet or
                // the sparring bot.
                let Shape::Strike { width } = spec.shape else { return true };
                let mut end = from;
                for step in 1..=(spec.range / 0.25).ceil() as usize {
                    let gone = (step as f32 * 0.25).min(spec.range);
                    let next = (from.0 + dx * gone, from.1 + dz * gone);
                    if self.time >= DRAFT && !self.layout().line_clear(from, next) { break; }
                    end = next;
                }
                let along = |x: f32, z: f32| (x - from.0) * dx + (z - from.1) * dz;
                let champion = self.players.iter().enumerate()
                    .filter(|(other, p)| p.team != team && p.in_play()
                        && !self.hidden_from(index, *other)
                        && gap_to_segment(from, end, (p.runner.x, p.runner.z))
                            < width * 0.5 + SKILLSHOT_CHAMPION_RADIUS)
                    .map(|(other, p)| (other, along(p.runner.x, p.runner.z)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let pet = self.minions.iter().enumerate()
                    .filter(|(_, m)| m.team != team && m.hp > 0.0 && self.time >= DRAFT
                        && gap_to_segment(from, end, (m.x, m.z))
                            < width * 0.5 + m.kind.stats().radius.max(0.55))
                    .map(|(minion, m)| (minion, along(m.x, m.z)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let dmg = if self.players[index].kit.empower > 0.0 {
                    damage * 1.18
                } else {
                    damage
                };
                let mut refunded = false;
                match (champion, pet) {
                    (Some((victim, near)), pet) if pet.is_none_or(|(_, gap)| near <= gap) => {
                        let landed = self.ability_strike(index, victim, 0, dmg, None,
                            (0.0, 0.0), events);
                        let target = &self.players[victim];
                        if !landed.blocked && target.hp < target.stats().health * 0.5 {
                            self.players[index].cooldown[0] *= 1.0 - FANG_REFUND;
                            refunded = true;
                        }
                    }
                    (_, Some((minion, _))) => {
                        let killed = self.damage_pet(minion, dmg, Some(index), events);
                        let below_half = killed
                            || self.minions.get(minion).is_some_and(|m| m.hp < m.max_hp * 0.5);
                        if below_half {
                            self.players[index].cooldown[0] *= 1.0 - FANG_REFUND;
                            refunded = true;
                        }
                    }
                    _ if self.time < DRAFT => {
                        let spar = &self.spar[team as usize];
                        if gap_to_segment(from, end, (spar.x, spar.z))
                            < width * 0.5 + SKILLSHOT_CHAMPION_RADIUS {
                            self.damage_spar_bot(team as usize, dmg);
                        }
                    }
                    _ => {}
                }
                // Zed-style Living Shadow Q Mimic: active ShadeShadow simultaneously slashes
                // directly toward the player's cursor so both Qs converge on the aim point!
                let cursor = if reach > 0.05 {
                    (from.0 + dx * reach, from.1 + dz * reach)
                } else {
                    (from.0 + dx * spec.range, from.1 + dz * spec.range)
                };
                if let Some((spos, sdx, sdz)) = self.zones.iter_mut()
                    .find(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow)
                    .map(|z| {
                        let spos = (z.x, z.z);
                        let vx = cursor.0 - spos.0;
                        let vz = cursor.1 - spos.1;
                        let vlen = vx.hypot(vz);
                        let (sdx, sdz) = if vlen > 0.15 { (vx / vlen, vz / vlen) } else { (dx, dz) };
                        z.travelled = sdx.atan2(sdz);
                        (spos, sdx, sdz)
                    })
                {
                    let mut send = spos;
                    for step in 1..=(spec.range / 0.25).ceil() as usize {
                        let gone = (step as f32 * 0.25).min(spec.range);
                        let next = (spos.0 + sdx * gone, spos.1 + sdz * gone);
                        if self.time >= DRAFT && !self.layout().line_clear(spos, next) { break; }
                        send = next;
                    }
                    let shadow_dmg = dmg * 0.60;
                    events.push(json!({
                        "kind": "pet_arena_blast", "seat": seat, "champ": 1, "slot": 0,
                        "zone": "shadow_q_echo",
                        "from_x": spos.0, "from_z": spos.1,
                        "x": send.0, "z": send.1, "radius": spec.range
                    }));
                    for vi in 0..self.players.len() {
                        let p = &self.players[vi];
                        if p.team != team && p.in_play()
                            && gap_to_segment(spos, send, (p.runner.x, p.runner.z)) < width * 0.6 + SKILLSHOT_CHAMPION_RADIUS
                        {
                            let landed = self.ability_strike(index, vi, 0, shadow_dmg, None, (0.0, 0.0), events);
                            let target = &self.players[vi];
                            if !refunded && !landed.blocked && target.hp < target.stats().health * 0.5 {
                                self.players[index].cooldown[0] *= 1.0 - FANG_REFUND;
                                refunded = true;
                            }
                        }
                    }
                    if self.time >= DRAFT {
                        let hit_pets: Vec<usize> = self.minions.iter().enumerate()
                            .filter(|(_, m)| m.team != team && m.hp > 0.0
                                && gap_to_segment(spos, send, (m.x, m.z))
                                    < width * 0.55 + m.kind.stats().radius.max(0.55))
                            .map(|(mi, _)| mi)
                            .collect();
                        for mi in hit_pets {
                            let killed = self.damage_pet(mi, shadow_dmg, Some(index), events);
                            let below_half = killed
                                || self.minions.get(mi).is_some_and(|m| m.hp < m.max_hp * 0.5);
                            if !refunded && below_half {
                                self.players[index].cooldown[0] *= 1.0 - FANG_REFUND;
                                refunded = true;
                            }
                        }
                    } else {
                        let spar = &self.spar[team as usize];
                        if gap_to_segment(spos, send, (spar.x, spar.z)) < width * 0.6 + SKILLSHOT_CHAMPION_RADIUS {
                            self.damage_spar_bot(team as usize, shadow_dmg);
                        }
                    }
                }
            }
            (1, 1) => {
                // Zed-style Living Shadow: throw a stationary shadow clone for 5s (mimics Q/E/R; press W again to swap!).
                let mut dest = self.aim_point(index, yaw, reach, spec.range);
                if self.time >= DRAFT {
                    if self.layout().in_wall(dest.0, dest.1, 0.35) || !self.layout().in_bounds(dest) {
                        dest = self.layout().walk_target(dest);
                    }
                    dest = self.layout().clamp_bounds(dest);
                }
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::ShadeShadow));
                self.add_active_zone(index, ZoneKind::ShadeShadow, dest, 1.35, spec.seconds_at(1, rank), 0.0);
                if let Some(z) = self.zones.last_mut() {
                    z.travelled = yaw;
                }
                let p = &mut self.players[index];
                p.effects.apply(Effect::new(EffectKind::Untouchable, Some(seat), 1,
                    spec.untouchable, 0.0));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 2.2, 0.38));
                p.kit.claw_primed = true;
                self.cancel_attack(index);
            }
            (1, 2) => {
                // Shadow Slash (builds directly on W Living Shadow!):
                // 1) Resets Shadepaw's basic attack and spin-slashes 3.1u around Shadepaw
                //    (-1.5s W cooldown per enemy champion hit).
                // 2) If W Living Shadow is active, the Shadow simultaneously spin-slashes 3.3u
                //    (40% Slow, +0.75s Root & convergence burst on double-hit, +1.5s shadow duration).
                // 3) Launches a separate homing Shadow Kunai from the Shadow (or Shadepaw) at the
                //    nearest enemy champion (falling back to sparring bot / nearest minion).
                self.cancel_attack(index);
                self.players[index].auto_cd = 0.0;
                let self_radius = spec.blast.max(3.1);
                let self_hit = self.hit_circle(index, 2, from, self_radius, damage, None, events);
                if !self_hit.is_empty() {
                    let refund = 1.5 * self_hit.len() as f32;
                    self.players[index].cooldown[1] = (self.players[index].cooldown[1] - refund).max(0.0);
                }
                self.blast_pets(index, from, self_radius, damage, None, events);
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    if (sp.x - from.0).hypot(sp.z - from.1) <= self_radius + 0.55 {
                        self.damage_spar_bot(team as usize, damage);
                    }
                }
                events.push(json!({
                    "kind": "pet_arena_blast", "seat": seat, "champ": 1, "slot": 2,
                    "zone": "shadow_slash", "x": from.0, "z": from.1, "radius": self_radius
                }));

                // Echo through active W Living Shadow + TRICKY SHADOW CROSS-SWAP!
                // Both spin-slash, then Shadepaw & his Shadow instantly swap places (leaving
                // the Shadow at Shadepaw's old spot so you can re-press W to juke back!),
                // slicing every enemy caught along the shadow-tether line between them!
                let shadow_pos = self.zones.iter_mut()
                    .find(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow)
                    .map(|z| {
                        let old_shadow = (z.x, z.z);
                        z.left = (z.left + 1.5).clamp(3.0, 5.0);
                        if !self.players[index].effects.cannot_move() {
                            z.x = from.0;
                            z.z = from.1;
                            z.travelled = (old_shadow.0 - from.0).atan2(old_shadow.1 - from.1);
                        }
                        old_shadow
                    });
                if let Some(spos) = shadow_pos {
                    let s_radius = 3.3;
                    let slow_ctrl = spec.control;
                    let shadow_dmg = damage * 0.72;
                    let mut shadow_hit: Vec<usize> = Vec::new();
                    for victim in self.champions_near(team, true, spos, s_radius) {
                        let overlap = self_hit.contains(&victim);
                        let ctrl = if overlap {
                            Some(Control { kind: EffectKind::Root, seconds: 0.75, strength: 0.0 })
                        } else {
                            slow_ctrl
                        };
                        let dealt_dmg = if overlap { shadow_dmg * 1.35 } else { shadow_dmg };
                        self.ability_strike(index, victim, 2, dealt_dmg, ctrl, (0.0, 0.0), events);
                        shadow_hit.push(victim);
                    }
                    // Slice enemies caught along the Cross-Swap shadow tether between `from` and `spos`!
                    let cross_dmg = damage * 0.45;
                    for vi in 0..self.players.len() {
                        let p = &self.players[vi];
                        if p.team != team && p.in_play() && !shadow_hit.contains(&vi)
                            && gap_to_segment(from, spos, (p.runner.x, p.runner.z)) < 1.35
                        {
                            self.ability_strike(index, vi, 2, cross_dmg, slow_ctrl, (0.0, 0.0), events);
                        }
                    }
                    self.blast_pets(index, spos, s_radius, shadow_dmg, slow_ctrl, events);
                    // Also slice enemy minions/camp creatures caught along the shadow swap path!
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && (m.x - spos.0).hypot(m.z - spos.1) >= s_radius
                            && gap_to_segment(from, spos, (m.x, m.z)) < 1.35
                            && !self.damage_pet(minion, cross_dmg, Some(index), events)
                        {
                            self.control_pet(minion, slow_ctrl);
                        }
                    }
                    if self.time < DRAFT {
                        let sp = &self.spar[team as usize];
                        if (sp.x - spos.0).hypot(sp.z - spos.1) <= s_radius + 0.55 {
                            self.damage_spar_bot(team as usize, shadow_dmg);
                        } else if gap_to_segment(from, spos, (sp.x, sp.z)) < 1.35 {
                            self.damage_spar_bot(team as usize, cross_dmg);
                        }
                    }
                    if !self.players[index].effects.cannot_move() {
                        let p = &mut self.players[index];
                        p.runner.x = spos.0;
                        p.runner.z = spos.1;
                        p.kit.shadow_e_recast = 3.0;
                        dash_event(events, spos);
                    }
                    events.push(json!({
                        "kind": "pet_arena_blast", "seat": seat, "champ": 1, "slot": 2,
                        "zone": "shadow_slash",
                        "from_x": from.0, "from_z": from.1,
                        "x": spos.0, "z": spos.1, "radius": s_radius
                    }));
                }

                // Fire separate homing Shadow Kunai from the active W Shadow (or Shadepaw)
                // at nearest enemy champion, falling back to sparring bot / minion.
                let kunai_origin = shadow_pos.unwrap_or(from);
                let kunai_range = 8.5;
                let kunai_dmg = empowered_bonus(1, rank, &stats);
                let nearest_champ = self.players.iter().enumerate()
                    .filter(|(i, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && !self.hidden_from(index, *i))
                    .map(|(_, p)| ((p.runner.x - kunai_origin.0).hypot(p.runner.z - kunai_origin.1),
                        (p.runner.x, p.runner.z), p.seat))
                    .filter(|(d, _, _)| *d <= kunai_range)
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, pos, vseat)) = nearest_champ {
                    self.launch_homing_bolt(index, 2, kunai_origin, pos, ShotLock::Champion(vseat), kunai_dmg);
                } else if self.time < DRAFT
                    && (self.spar[team as usize].x - kunai_origin.0).hypot(self.spar[team as usize].z - kunai_origin.1) <= kunai_range
                {
                    let spos = (self.spar[team as usize].x, self.spar[team as usize].z);
                    self.launch_homing_bolt(index, 2, kunai_origin, spos, ShotLock::Spar(team as usize), kunai_dmg);
                } else if let Some((_, pos, pid)) = self.minions.iter()
                    .filter(|m| m.team != team && m.hp > 0.0)
                    .map(|m| ((m.x - kunai_origin.0).hypot(m.z - kunai_origin.1), (m.x, m.z), m.id))
                    .filter(|(d, _, _)| *d <= kunai_range)
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                {
                    self.launch_homing_bolt(index, 2, kunai_origin, pos, ShotLock::Minion(pid), kunai_dmg);
                }
            }
            (1, 3) => {
                let (to, target) = if let Some(victim) = enemy {
                    ((self.players[victim].runner.x, self.players[victim].runner.z),
                        Some(self.players[victim].seat))
                } else if enemy_spar {
                    ((self.spar[team as usize].x, self.spar[team as usize].z), Some(u8::MAX))
                } else {
                    return true;
                };
                let gap = (to.0 - from.0).hypot(to.1 - from.1);
                let share = ((gap - 1.2) / gap.max(0.01)).max(0.0);
                let landing = (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share);
                let landing = if self.time >= DRAFT { self.paths.keep_out(landing, from) }
                    else { landing };
                self.cancel_attack(index);
                self.players[index].kit.travel = Some(Travel { slot, from, to: landing,
                    left: FINAL_CUT_SECONDS, total: FINAL_CUT_SECONDS, raw: damage,
                    target });
                dash_event(events, landing);
            }
            (3, 1) => {
                let amount = spec.shield_at(slot, rank, &stats, stats.health);
                if self.support_shield(index, index, amount, spec.shield_seconds, 1) > 0.0 {
                    self.players[index].kit.barkskin = true;
                }
                if let Some(ctrl) = spec.control {
                    for victim in self.champions_near(team, true, from, spec.blast + 0.35) {
                        self.apply_control(victim, Some(index), 1, ctrl, (0.0, 0.0), events);
                    }
                    if self.time < DRAFT {
                        let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                        if (sx - from.0).hypot(sz - from.1) <= spec.blast + 0.55 {
                            self.taunt_spar(index, ctrl.seconds);
                            // Prompt the taunted practice bot to strike into Barkskin right away!
                            self.spar[team as usize].shot = self.spar[team as usize].shot.min(0.25);
                            events.push(json!({
                                "kind": "crownfall_control", "seat": seat, "control": "taunt",
                                "x": sx, "z": sz, "seconds": ctrl.seconds
                            }));
                        }
                    }
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":3,"slot":1,
                        "zone":"bramble_taunt","x":from.0,"z":from.1,"radius":spec.blast}));
                }
            }
            (3, 2) => {
                // Charge stops at the first enemy champion (or Practice Bot in draft) in the way.
                let end = self.dash_end_for_team(team, from, yaw, travel, false);
                let run = (end.0 - from.0).hypot(end.1 - from.1);
                let along = |p: &Fighter| (p.runner.x - from.0) * dx + (p.runner.z - from.1) * dz;
                let met = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && gap_to_segment(from, end, (p.runner.x, p.runner.z)) < 1.2)
                    .map(|(other, p)| (other, along(p)))
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let spar_stop = if met.is_none() && self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    if gap_to_segment(from, end, (sp.x, sp.z)) < 1.35 {
                        let gap = (sp.x - from.0) * dx + (sp.z - from.1) * dz;
                        Some((gap - 1.0).clamp(0.0, run))
                    } else {
                        None
                    }
                } else {
                    None
                };
                let stop = met.map(|(_, gap)| (gap - 1.0).clamp(0.0, run))
                    .or(spar_stop)
                    .unwrap_or(run);
                let landing = (from.0 + dx * stop, from.1 + dz * stop);
                let target = met.map(|(v, _)| self.players[v].seat);
                self.start_dash_travel(index, 2, from, landing, damage, target, events);
            }
            (3, 3) => {
                // Continental Clamp (R): tear two giant stone ridges on either side of the target
                // area while growing into a +30% Stone Colossus; 0.65 s later the two ridges SLAM
                // TOGETHER, crushing everyone caught between them into the center for a 1.5 s stun
                // and leaving a detonatable Volatile Fault Line down the seam!
                let mut at = aim_end.unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                if self.time >= DRAFT {
                    at = self.layout().clamp_bounds(at);
                }
                {
                    let p = &mut self.players[index];
                    p.kit.scale_mult = p.kit.scale_mult.max(1.30);
                    p.kit.scale_left = p.kit.scale_left.max(4.5);
                    p.effects.apply(Effect::new(EffectKind::Fortify, Some(seat), 3, 4.5, 25.0));
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 4.5, 0.20));
                }
                // Initial tectonic upheaval: slow foes caught between the rising ridges so the clamp threatens them!
                let slow = Some(Control { kind: EffectKind::Slow, seconds: 0.80, strength: 0.45 });
                let upheaval = damage * 0.20;
                for victim in self.champions_near(team, true, at, spec.blast) {
                    self.ability_strike(index, victim, 3, upheaval, slow, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    if (sx - at.0).hypot(sz - at.1) <= spec.blast + 0.55 {
                        self.damage_spar_bot(team as usize, upheaval);
                        self.slow_spar(index, 0.80);
                    }
                    self.blast_summons(index, at, spec.blast, upheaval, slow, events);
                } else {
                    self.blast_pets(index, at, spec.blast, upheaval, slow, events);
                }
                self.add_active_zone(index, ZoneKind::BrambleFault, at, spec.blast, 0.65, damage);
                if let Some(z) = self.zones.last_mut() {
                    z.superheat_ticks = 2;
                    z.travelled = yaw;
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":3,
                    "slot":3,"zone":"continental_clamp_open",
                    "x":at.0,"z":at.1,"yaw":yaw,"radius":spec.blast}));
            }
            (4, 2) => {
                let Shape::Wave { width, speed } = spec.shape else { return true };
                let p = &mut self.players[index];
                p.effects.remove(EffectKind::Slow);
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2,
                    BREEZE_HASTE_SECONDS, BREEZE_HASTE));
                let id = self.add_zone(index, ZoneKind::BreezeRibbon, from, width * 0.5, 0.0,
                    spec.range / speed + 0.05, damage);
                self.zone_end(id, (dx, dz));
            }
            (5, 3) => self.cast_beam(index, 5, yaw, true, events),
            (6, 1) => {
                // Sno W (Glacial Wave): grants Sno a baseline Ice Shield and launches a wide piercing
                // frost wave that shields & hastens allies, slows enemies, and detonates Snow Piles!
                let self_shield = spec.shield_at(1, rank, &stats, stats.health) * 0.70;
                let shielded = self.support_shield(index, index, self_shield, spec.shield_seconds, 1);
                events.push(json!({"kind":"pet_arena_support","seat":seat,"target":seat,
                    "effect":"glacial_wave","healed":0.0,"shielded":shielded,
                    "x":from.0,"z":from.1}));
                self.launch_skillshot(index, 1, yaw, spec.range, damage, spec.control);
            }
            (6, 2) => {
                // Sno E (Blizzard Blink): dissolve into a freezing frost-blink and reassemble at target
                // (or snap onto a SnowPile within 2.8 u for +35% burst, +20 Mass, and 40% E cooldown refund!),
                // leaving the giant snowball roll exclusively to Tuskram's R Glacial Katamari!
                let aimed = self.aim_point(index, yaw, reach, spec.range);
                let pile_idx = self.zones.iter().enumerate()
                    .filter(|(_, z)| z.owner == index && z.kind == ZoneKind::SnowPile && z.left > 0.0)
                    .map(|(zi, z)| (zi, (z.x - aimed.0).hypot(z.z - aimed.1)))
                    .filter(|&(_, d)| d <= 2.8)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(zi, _)| zi);
                let (dest, snapped_pile) = if let Some(zi) = pile_idx {
                    let pz = (self.zones[zi].x, self.zones[zi].z);
                    self.zones.remove(zi);
                    (pz, true)
                } else {
                    (aimed, false)
                };
                let d_yaw = (dest.0 - from.0).atan2(dest.1 - from.1);
                let d_len = (dest.0 - from.0).hypot(dest.1 - from.1).min(spec.range);
                let landing = self.dash_end(from, d_yaw, d_len, true);
                self.cancel_attack(index);
                self.players[index].facing = d_yaw;
                self.players[index].runner.x = landing.0;
                self.players[index].runner.z = landing.1;
                self.players[index].effects.remove(EffectKind::Slow);
                let final_dmg = if snapped_pile { damage * 1.35 } else { damage };
                if snapped_pile {
                    self.players[index].kit.snow_mass = (self.players[index].kit.snow_mass + 20.0).min(100.0);
                    let full_cd = spec.cooldown_at(2, rank, stats.haste);
                    self.players[index].cooldown[2] = (self.players[index].cooldown[2] - full_cd * 0.40).max(0.5);
                } else {
                    self.players[index].kit.snow_mass = (self.players[index].kit.snow_mass + 10.0).min(100.0);
                }
                let knock_v = (d_yaw.sin() * 2.4 / 0.35, d_yaw.cos() * 2.4 / 0.35);
                let hit_champs: Vec<usize> = self.players.iter().enumerate()
                    .filter(|&(vi, vp)| vi != index && vp.team != team && vp.in_play() && !vp.effects.untouchable()
                        && (gap_to_segment(from, landing, (vp.runner.x, vp.runner.z)) <= 2.1
                            || (vp.runner.x - landing.0).hypot(vp.runner.z - landing.1) <= spec.blast))
                    .map(|(vi, _)| vi)
                    .collect();
                for vi in hit_champs {
                    self.ability_strike(index, vi, 2, final_dmg, spec.control, knock_v, events);
                }
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    if gap_to_segment(from, landing, (sp.x, sp.z)) <= 2.1
                        || (sp.x - landing.0).hypot(sp.z - landing.1) <= spec.blast + 0.6
                    {
                        self.damage_spar_bot(team as usize, final_dmg);
                        self.knock_spar(index, knock_v.0, knock_v.1, 0.35);
                    }
                } else {
                    self.blast_pets(index, landing, spec.blast, final_dmg, spec.control, events);
                }
                self.add_active_zone(index, ZoneKind::SnoSlush, landing, spec.blast, 3.5, final_dmg * 0.25);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":6,"slot":2,
                    "zone":"whiteout_avalanche","x":landing.0,"z":landing.1,"radius":spec.blast}));
            }
            (6, 3) => {
                // Sno R (Glacier Drop): leap skyward and crash down into a cataclysmic blizzard avalanche!
                let at = self.aim_point(index, yaw, reach, spec.range);
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1), true);
                let seconds = spec.seconds_at(3, rank);
                self.cancel_attack(index);
                self.players[index].kit.travel = Some(Travel { slot: 3, from, to: landing,
                    left: seconds, total: seconds, raw: damage, target: None });
                dash_event(events, landing);
            }
            (7, 2) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1), true);
                let seconds = spec.seconds_at(slot, rank);
                self.cancel_attack(index);
                let p = &mut self.players[index];
                p.kit.travel = Some(Travel { slot, from, to: landing, left: seconds,
                    total: seconds, raw: damage, target: None });
                dash_event(events, landing);
            }
            (7, 0) => {
                // Sunfang Lunge: aimed directional lunge-bite skillshot along `yaw` (+35% True
                // Damage vs Sunmarked), heals on hit, brands Sunmark, and resets basic attack!
                let corridor_half = 1.55;
                let max_hit_dist = spec.range + 0.55;
                let along_corridor = |tx: f32, tz: f32| -> Option<f32> {
                    let rx = tx - from.0;
                    let rz = tz - from.1;
                    let along = rx * dx + rz * dz;
                    let perp = (rx * dz - rz * dx).abs();
                    (along >= -0.45 && along <= max_hit_dist && perp <= corridor_half)
                        .then_some(along.max(0.0))
                };
                let aimed_champ = self
                    .champions_near(team, true, from, max_hit_dist + 0.5)
                    .into_iter()
                    .filter_map(|v| {
                        along_corridor(self.players[v].runner.x, self.players[v].runner.z)
                            .map(|along| (v, along))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                let lunge_dist = if let Some((_, along)) = aimed_champ {
                    (along - 0.95).clamp(0.0, spec.dash)
                } else {
                    reach.clamp(1.2, spec.dash)
                };
                if lunge_dist > 0.2 && !self.players[index].effects.cannot_move() {
                    let landing = self.dash_end_for_team(team, from, yaw, lunge_dist, false);
                    let p = &mut self.players[index];
                    p.runner.x = landing.0;
                    p.runner.z = landing.1;
                    dash_event(events, landing);
                }
                let bite_raw = empowered_bonus(7, rank, &stats);
                if let Some((victim, _)) = aimed_champ {
                    let was_marked = self.players[victim].effects.remove_from(
                        EffectKind::Mark,
                        Some(seat),
                        TAG_SUNMARK,
                    );
                    let (dmg, dtype) = if was_marked {
                        (bite_raw * 1.35, DamageType::True)
                    } else {
                        (bite_raw * 0.85, DamageType::Physical)
                    };
                    let landed = self.strike(index, victim, dmg, dtype, 0, None, events);
                    if !landed.blocked {
                        let dealt = landed.health + landed.shield;
                        self.heal(index, dealt * 0.30);
                        let vat = (self.players[victim].runner.x, self.players[victim].runner.z);
                        if was_marked {
                            self.players[index].cooldown[2] =
                                (self.players[index].cooldown[2] - 1.5).max(0.0);
                            self.players[index].effects.apply(Effect::new(
                                EffectKind::Haste,
                                Some(seat),
                                0,
                                1.5,
                                0.22,
                            ));
                            self.pop(index, victim, "sunmark", dmg, events);
                        } else if !landed.killed {
                            self.mark(index, victim, TAG_SUNMARK, SUNMARK_SECONDS, 0.0, "sunmark", events);
                        }
                        events.push(json!({
                            "kind": "pet_arena_blast",
                            "seat": seat,
                            "champ": 7,
                            "slot": 0,
                            "zone": "sun_bite",
                            "x": vat.0,
                            "z": vat.1,
                            "radius": 2.0
                        }));
                    }
                } else if self.time < DRAFT
                    && along_corridor(self.spar[team as usize].x, self.spar[team as usize].z).is_some()
                {
                    let (bx, bz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    self.damage_spar_bot(team as usize, bite_raw * 0.85);
                    self.heal(index, bite_raw * 0.25);
                    events.push(json!({
                        "kind": "pet_arena_blast",
                        "seat": seat,
                        "champ": 7,
                        "slot": 0,
                        "zone": "sun_bite",
                        "x": bx,
                        "z": bz,
                        "radius": 2.0
                    }));
                } else if let Some(mi) = self
                    .minions
                    .iter()
                    .enumerate()
                    .filter_map(|(i, m)| {
                        (m.team != team && m.hp > 0.0)
                            .then(|| along_corridor(m.x, m.z).map(|along| (i, along)))
                            .flatten()
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
                {
                    let (mx, mz) = (self.minions[mi].x, self.minions[mi].z);
                    self.damage_pet(mi, bite_raw * 0.90, Some(index), events);
                    self.heal(index, bite_raw * 0.20);
                    events.push(json!({
                        "kind": "pet_arena_blast",
                        "seat": seat,
                        "champ": 7,
                        "slot": 0,
                        "zone": "sun_bite",
                        "x": mx,
                        "z": mz,
                        "radius": 1.8
                    }));
                }
                let p = &mut self.players[index];
                p.kit.empower = spec.seconds_at(slot, rank);
                p.kit.quick = p.kit.empower;
            }
            (7, 3) => {
                // Supernova Meteor: soar across walls and crash down into a 3.4u knock-up stun crater
                // that brands every enemy hit with Sunmark, while immediately igniting Solar Frenzy!
                let at = self.aim_point(index, yaw, reach, spec.range);
                let landing = self.dash_end(
                    from,
                    (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1),
                    true,
                );
                self.cancel_attack(index);
                let p = &mut self.players[index];
                p.kit.frenzy = spec.seconds_at(slot, rank);
                p.effects.remove(EffectKind::Slow);
                p.effects.apply(Effect::new(
                    EffectKind::Haste,
                    Some(seat),
                    3,
                    p.kit.frenzy,
                    0.25,
                ));
                p.kit.travel = Some(Travel {
                    slot: 3,
                    from,
                    to: landing,
                    left: 0.42,
                    total: 0.42,
                    raw: damage,
                    target: None,
                });
                dash_event(events, landing);
                events.push(json!({
                    "kind": "crownfall_frenzy",
                    "seat": seat,
                    "x": landing.0,
                    "z": landing.1,
                    "seconds": p.kit.frenzy
                }));
            }
            (8, 3) => {
                let id = self.add_zone(index, ZoneKind::HighTide, from, 2.5, 0.0,
                    spec.range / 9.0 + 0.05, damage);
                self.zone_end(id, (dx, dz));
            }
            (PRISMINK, 2) => {
                // Gold Turpentine: Gold Paint Shield + 3.4u Gold Paint takeoff burst (1.25s Root + Color-Mix + Gold Pool) + 5.2u artist-hop!
                let shield = spec.shield_at(2, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 2, events);
                let struck = self.hit_circle(index, 2, from, spec.blast, damage, spec.control, events);
                for victim in struck {
                    self.apply_paint(index, victim, 3, events);
                }
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    if (sp.x - from.0).hypot(sp.z - from.1) < spec.blast + 0.55 {
                        self.apply_paint_spar(index, 3, events);
                    }
                }
                let pid = self.add_zone(index, ZoneKind::PaintPool, from, PAINT_POOL_RADIUS, 0.0, 4.5, 0.0);
                if let Some(pz) = self.zones.iter_mut().find(|z| z.id == pid) {
                    pz.superheat_ticks = 3; // Gold pool
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PRISMINK,"slot":2,
                    "zone":"gold_turpentine","x":from.0,"z":from.1,"radius":spec.blast}));
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, 0.0, None, events);
            }
            (SLEETJAW, 2) => {
                // Velor E (Quill Lunge): swift ink dash through targets; landing resolves Blot & 60% reset!
                let travel = if reach > 0.0 { spec.dash.min(reach.max(1.2)) } else { spec.dash };
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (SLEETJAW, 0) => {
                // Velor Q (Ink Blot): throws a spinning black ink vial that splashes a 3.4u area,
                // dealing damage, Blotting, near-sighting (Blunted 35% + 25% Slow for 1.5s), and
                // painting a large 10s Ink Puddle!
                let at = self.aim_point(index, yaw, reach, spec.range);
                let radius = spec.blast.max(3.4);
                for victim in self.champions_near(team, true, at, radius) {
                    let landed = self.ability_strike(index, victim, 0, damage, None, (0.0, 0.0), events);
                    if !landed.blocked {
                        self.mark(index, victim, TAG_RAKE, 5.0, 0.0, "blot", events);
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Blunted, Some(seat), 0, 1.5, 0.35,
                        ));
                        self.apply_control(victim, Some(index), 0, Control {
                            kind: EffectKind::Slow, seconds: 1.5, strength: 0.25,
                        }, (0.0, 0.0), events);
                    }
                }
                if self.time >= DRAFT {
                    self.blast_pets(index, at, radius, damage, None, events);
                } else {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) <= radius + 0.6 {
                        self.damage_spar_bot(team as usize, damage);
                        self.slow_spar(index, 1.5);
                        self.players[index].kit.ink_blot_spar = 5.0;
                    }
                }
                self.spawn_ink_puddle(index, at, radius);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,
                    "slot":0,"zone":"ink_blot","x":at.0,"z":at.1,"from_x":from.0,"from_z":from.1,
                    "radius":radius}));
            }
            (SLEETJAW, 1) => {
                // Velor W (Ink Trail): sweeps a wide piercing ink skillshot in front of Velor that
                // damages, Blots, slows enemies, and paints slowing Ink Puddles along its path!
                let start_puddle = (from.0 + dx * 1.4, from.1 + dz * 1.4);
                let p_rad = spec.blast.max(2.3);
                self.spawn_ink_puddle(index, start_puddle, p_rad);
                self.launch_skillshot(index, 1, yaw, spec.range, damage, spec.control);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,
                    "slot":1,"zone":"ink_blot","x":start_puddle.0,"z":start_puddle.1,"radius":p_rad}));
            }
            (SLEETJAW, 3) => {
                // Velor R (Final Stroke): brands an enemy with a Death Warrant, blinking behind them
                // after 0.5s for a lethal cross-slash scaling with missing health!
                self.players[index].kit.final_stroke_window = 0.0;
                self.players[index].kit.final_stroke_saved_cd = 0.0;
                if let Some(victim) = enemy {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let vseat = self.players[victim].seat;
                    self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat), 3, 0.7, 0.0));
                    self.mark(index, victim, TAG_RAKE, 5.0, 0.0, "blot", events);
                    self.players[index].kit.death_warrant = Some((victim, 0.5, rank));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,
                        "slot":3,"zone":"death_warrant","x":vpos.0,"z":vpos.1,"target":vseat,"radius":2.4}));
                } else if enemy_spar {
                    let spos = (self.spar[team as usize].x, self.spar[team as usize].z);
                    self.players[index].kit.ink_blot_spar = 5.0;
                    self.players[index].kit.death_warrant = Some((usize::MAX, 0.5, rank));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,
                        "slot":3,"zone":"death_warrant","x":spos.0,"z":spos.1,"radius":2.4}));
                }
            }
            (DUSKQUILL, 1) => {
                let per = quill_damage(rank, &stats);
                let mut fast = false;
                for (victim, quills) in plucked {
                    self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat),
                        TAG_QUILL);
                    let raw = per * quills;
                    let control = (quills >= 3.0).then_some(Control {
                        kind: EffectKind::Slow,
                        seconds: 1.2,
                        strength: 0.30,
                    });
                    if quills >= 3.0 {
                        fast = true;
                    }
                    self.ability_strike(index, victim, 1, raw, control, (0.0, 0.0), events);
                    self.pop(index, victim, "quill", raw, events);
                }
                if plucked_spar > 0 {
                    let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    self.spar[team as usize].quills = 0;
                    self.spar[team as usize].quills_left = 0.0;
                    let raw = per * f32::from(plucked_spar);
                    if plucked_spar >= 3 {
                        self.slow_spar(index, 1.2);
                        fast = true;
                    }
                    events.push(json!({"kind":"crownfall_mark_pop","mark":"quill","seat":seat,
                        "spar":team,"amount":raw,"x":sx,"z":sz}));
                    self.damage_spar_bot(team as usize, raw);
                }
                if fast {
                    self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        1, 2.0, 0.20));
                }
                self.pet_quills.retain(|row| row.seat != seat
                    || !plucked_pets.iter().any(|&(minion, _)| self.minions[minion].id == row.id));
                for (minion, quills) in plucked_pets {
                    let m = &self.minions[minion];
                    let share = if m.camp.is_some() { 1.0 } else { QUILL_LANE_PET_SHARE };
                    let raw = per * quills * share;
                    events.push(json!({"kind":"crownfall_mark_pop","mark":"quill","seat":seat,
                        "pet":m.id,"amount":raw,"x":m.x,"z":m.z}));
                    self.damage_pet(minion, raw, Some(index), events);
                }
            }
            (DUSKQUILL, 2) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1), true);
                if matches!(self.players[index].orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                    self.players[index].orders.current = None;
                }
                self.cancel_attack(index);
                self.trigger_snowstep_mirage(index, events);
                let p = &mut self.players[index];
                p.kit.travel = Some(Travel { slot, from, to: landing, left: GLIDE_SECONDS,
                    total: GLIDE_SECONDS, raw: 0.0, target: None });
                dash_event(events, landing);
            }
            (FLINTFINCH, 1) => {
                let p = &mut self.players[index];
                p.kit.empower = UPDRAFT_ARMED;
                p.effects.apply(Effect::new(EffectKind::Gust, Some(seat), 1,
                    spec.seconds_at(slot, rank), spec.power_at(slot, rank)));
            }
            (FLINTFINCH, 3) => {
                let p = &mut self.players[index];
                p.kit.roost = spec.seconds_at(slot, rank);
                p.kit.roost_age = 0.0;
                p.cooldown[0] = 0.0;
                p.cooldown[1] = 0.0;
                p.cooldown[2] = 0.0;
                p.orders.clear();
                events.push(json!({"kind":"crownfall_roost","seat":seat,"on":true,
                    "x":from.0,"z":from.1,"seconds":p.kit.roost}));
            }
            (VOLTRAM, 1) => {
                // Chain Discharge: zaps ALL Volt-Marked enemies within 9.5u (magic damage, slow, Faraday Shield
                // per champion hit) AND supercharges every Arc Node within 11.5u to immediately bounce!
                let nodes: Vec<(f32, f32)> = self.zones.iter()
                    .filter(|z| z.owner == index && z.kind == ZoneKind::TeslaSpike
                        && (z.x - from.0).hypot(z.z - from.1) <= TESLA_ARC_RANGE)
                    .map(|z| (z.x, z.z))
                    .collect();
                let mut targets: Vec<(usize, (f32, f32))> = Vec::new();
                for (vi, vp) in self.players.iter().enumerate() {
                    if vi == index || vp.team == team || !vp.in_play() || vp.effects.untouchable() {
                        continue;
                    }
                    let vpos = (vp.runner.x, vp.runner.z);
                    let d_self = (vpos.0 - from.0).hypot(vpos.1 - from.1);
                    let marked = vp.effects.find(EffectKind::Mark, Some(seat), TAG_STORM_CHARGE).is_some();
                    if marked && d_self <= spec.range {
                        let src = nodes.iter()
                            .filter(|&&(nx, nz)| (vpos.0 - nx).hypot(vpos.1 - nz) <= 5.5)
                            .min_by(|a, b| (vpos.0 - a.0).hypot(vpos.1 - a.1)
                                .total_cmp(&(vpos.0 - b.0).hypot(vpos.1 - b.1)))
                            .copied()
                            .unwrap_or(from);
                        targets.push((vi, src));
                    }
                }
                let mut shocked_champs = 0usize;
                for (victim, src_pos) in targets {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_STORM_CHARGE);
                    events.push(json!({"kind":"crownfall_electric_arc","seat":seat,
                        "x0":src_pos.0,"z0":src_pos.1,"x1":vpos.0,"z1":vpos.1,"slot":1}));
                    let landed = self.ability_strike(index, victim, 1, damage, spec.control, (0.0, 0.0), events);
                    if !landed.blocked {
                        shocked_champs += 1;
                    }
                }
                if shocked_champs > 0 || !nodes.is_empty() {
                    let count = shocked_champs.max(1).min(3) as f32;
                    let shield = spec.shield_at(1, rank, &stats, stats.health) * count;
                    self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                }
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    let sp_pos = (sp.x, sp.z);
                    if self.players[index].kit.spar_storm_stacks > 0
                        && (sp.x - from.0).hypot(sp.z - from.1) <= spec.range
                    {
                        self.players[index].kit.spar_storm_stacks = 0;
                        self.damage_spar_bot(team as usize, damage);
                        self.apply_control_spar(index, spec.control, from, events);
                        events.push(json!({"kind":"crownfall_electric_arc","seat":seat,
                            "x0":from.0,"z0":from.1,"x1":sp_pos.0,"z1":sp_pos.1,"slot":1}));
                    }
                } else {
                    let marked_pets: Vec<u32> = self.minions.iter()
                        .filter(|m| m.team != team && m.hp > 0.0
                            && (m.x - from.0).hypot(m.z - from.1) <= spec.range
                            && self.players[index].kit.pet_storm_marks
                                .iter().any(|&(id, left)| id == m.id && left > 0.0))
                        .map(|m| m.id)
                        .collect();
                    self.players[index].kit.pet_storm_marks
                        .retain(|(id, _)| !marked_pets.contains(id));
                    for pid in marked_pets {
                        if let Some(mi) = self.minions.iter().position(|m| m.id == pid && m.hp > 0.0) {
                            let (mx, mz) = (self.minions[mi].x, self.minions[mi].z);
                            events.push(json!({"kind":"crownfall_electric_arc","seat":seat,
                                "x0":from.0,"z0":from.1,"x1":mx,"z1":mz,"slot":1}));
                            if !self.damage_pet(mi, damage, Some(index), events) {
                                self.control_pet(mi, spec.control);
                            }
                        }
                    }
                }
                self.overload_arc_grid(index, from, TESLA_ARC_RANGE, 1.0, false, 1, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":VOLTRAM,
                    "slot":1,"zone":"polarity_pulse","x":from.0,"z":from.1,"radius":3.4}));
            }
            (VOLTRAM, 2) => {
                // Volt Zip (4..=7 charges by rank): unit-targeted dash across walls through any enemy or Arc Node!
                let Some((tpos, targeted_node)) = volt_zip_target else { return false; };
                let max_zips = spec.power_at(2, rank).round() as u8;
                let charge_cd = spec.cooldown_at(2, rank, stats.haste);
                {
                    let p = &mut self.players[index];
                    p.kit.volt_zip_used = (p.kit.volt_zip_used + 1).min(max_zips);
                    if p.kit.volt_zip_timer <= 0.0 {
                        p.kit.volt_zip_timer = charge_cd;
                    }
                    if targeted_node.is_some() {
                        p.kit.volt_zip_timer = (p.kit.volt_zip_timer - charge_cd * 0.40).max(0.15);
                    }
                    p.kit.volt_zip_cd = VOLT_ZIP_LOCKOUT;
                    p.cooldown[2] = if p.kit.volt_zip_used >= max_zips {
                        p.kit.volt_zip_timer
                    } else {
                        VOLT_ZIP_LOCKOUT
                    };
                }
                let (tx, tz) = (tpos.0 - from.0, tpos.1 - from.1);
                let d = tx.hypot(tz);
                let (ux, uz) = if d > 0.05 { (tx / d, tz / d) } else { (dx, dz) };
                let step = (d + 0.95).min(spec.range + 0.6);
                let raw_land = (from.0 + ux * step, from.1 + uz * step);
                let to_yaw = (raw_land.0 - from.0).atan2(raw_land.1 - from.1);
                let to_dist = (raw_land.0 - from.0).hypot(raw_land.1 - from.1);
                let landing = self.dash_end_for_team(team, from, to_yaw, to_dist, true);
                let hit_champs: Vec<usize> = self.players.iter().enumerate()
                    .filter(|(vi, vp)| *vi != index && vp.team != team && vp.in_play()
                        && !vp.effects.untouchable()
                        && point_in_beam(from, landing, (vp.runner.x, vp.runner.z), 1.65))
                    .map(|(vi, _)| vi)
                    .collect();
                for &v in &hit_champs {
                    let landed = self.ability_strike(index, v, 2, damage, None, (0.0, 0.0), events);
                    if !landed.blocked {
                        self.mark_volt_target(index, v, events);
                        self.players[v].effects.apply(Effect::new(
                            EffectKind::Mark, Some(seat), TAG_VOLT_ZIP_LOCK, 6.0, 0.0,
                        ));
                    }
                }
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    if point_in_beam(from, landing, (sp.x, sp.z), 1.65) {
                        self.damage_spar_bot(team as usize, damage);
                        self.players[index].kit.spar_storm_stacks = 1;
                    }
                } else {
                    let pet_ids: Vec<u32> = self.minions.iter()
                        .filter(|m| m.team != team && m.hp > 0.0
                            && point_in_beam(from, landing, (m.x, m.z), 1.55))
                        .map(|m| m.id)
                        .collect();
                    for pid in pet_ids {
                        if let Some(mi) = self.minions.iter().position(|m| m.id == pid) {
                            if !self.damage_pet(mi, damage, Some(index), events) {
                                self.mark_pet_storm(index, pid);
                            }
                        }
                    }
                }
                if let Some(node_id) = targeted_node {
                    self.pulse_arc_node(index, node_id, tpos, 1.15, true, 2, events);
                }
                events.push(json!({"kind":"crownfall_electric_arc","seat":seat,
                    "x0":from.0,"z0":from.1,"x1":landing.0,"z1":landing.1,"slot":2}));
                self.cancel_attack(index);
                self.face_action(index, to_yaw);
                let secs = (to_dist / 42.0).clamp(0.08, 0.16);
                let p = &mut self.players[index];
                if matches!(p.orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                    p.orders.current = None;
                }
                p.kit.travel = Some(Travel {
                    slot: 2, from, to: landing, left: secs, total: secs, raw: 0.0, target: None,
                });
                dash_event(events, landing);
            }
            (RIMEBULL, 3) => {
                let Shape::Wave { width, speed } = spec.shape else { return true };
                let id = self.add_zone(index, ZoneKind::Stampede, from, width * 0.5, 0.0,
                    spec.range / speed + 0.05, damage);
                self.zone_end(id, (dx, dz));
                if champ == RIMEBULL {
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RIMEBULL,
                        "slot":3,"zone":"avalanche_stampede","x":from.0,"z":from.1,"radius":5.0}));
                }
            }
            (GLIMMERBELL, 1) => {
                let ally = self.pointer_ally(index, yaw, reach, spec.range);
                let heal = spec.heal_at(1, rank, &stats);
                let healed = self.kit_heal(index, ally, heal, events);
                let shield = spec.shield_at(1, rank, &stats, self.players[ally].stats().health);
                let shielded = self.support_shield(index, ally, shield, spec.shield_seconds, 1);
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                    1, 3.5, 0.18));
                self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                    1, 3.5, 0.18));
                let ally_at = (self.players[ally].runner.x, self.players[ally].runner.z);
                let mid = ((from.0 + ally_at.0) * 0.5, (from.1 + ally_at.1) * 0.5);
                for victim in self.champions_near(team, true, mid, 2.4) {
                    self.apply_control(victim, Some(index), 1, Control {
                        kind: EffectKind::Slow, seconds: 1.5, strength: 0.25,
                    }, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - mid.0).hypot(spar.z - mid.1) <= 2.4 {
                        self.slow_spar(index, 1.5);
                    }
                }
                events.push(json!({"kind":"pet_arena_support","seat":seat,
                    "target":self.players[ally].seat,"effect":"tether","healed":healed,
                    "shielded":shielded,"x":ally_at.0,"z":ally_at.1}));
            }
            (CINDERCLAW, 1) => {
                // Ignis W (Blast Furnace): max-HP-scaling shield + 3.5s burning aura (every 0.5s);
                // re-press W after 1.5s to violently detonate & knock back foes!
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.support_shield(index, index, shield, spec.shield_seconds, 1);
                {
                    let p = &mut self.players[index];
                    p.kit.furnace_left = spec.seconds_at(1, rank);
                    p.kit.furnace_age = 0.0;
                    p.kit.furnace_pulse = 0.50;
                }
                let pulse_dmg = damage * 0.45;
                for victim in self.champions_near(team, true, from, spec.blast) {
                    self.ability_strike(index, victim, 1, pulse_dmg, None, (0.0, 0.0), events);
                    self.ignis_ignite(index, victim, 14.0, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < spec.blast {
                        self.damage_spar_bot(team as usize, pulse_dmg);
                        self.burn_spar(index, 3.0);
                        self.ignis_add_heat(index, 14.0, events);
                    }
                } else {
                    self.blast_pets(index, from, spec.blast, pulse_dmg, None, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CINDERCLAW,
                    "slot":1,"zone":"boiling_carapace","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (TINKERTUSK, 2) => {
                let seconds = spec.seconds_at(2, rank);
                let rally = spec.power_at(2, rank);
                for ally in self.champions_near(team, false, from, spec.blast) {
                    let e = &mut self.players[ally].effects;
                    e.apply(Effect::new(EffectKind::Rallied, Some(seat), 2, seconds, rally));
                    e.apply(Effect::new(EffectKind::Haste, Some(seat), 2, seconds, 0.15));
                }
                let mut turrets = Vec::new();
                for zone in &mut self.zones {
                    if zone.owner == index && zone.kind == ZoneKind::ClockTurret {
                        zone.left += 3.0;
                        zone.total += 3.0;
                        turrets.push(((zone.x, zone.z), zone.raw));
                    }
                }
                for (tat, traw) in turrets {
                    self.fire_clock_turret(index, tat, traw, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":TINKERTUSK,
                    "slot":2,"zone":"overclock","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (MIRETOAD, 2) => {
                let at = self.aim_point(index, yaw, reach, spec.range);
                // Cannot Belly Bounce over walls while carrying a swallowed champion (or spar bot)!
                let cross_walls = self.players[index].kit.swallow_victim.is_none()
                    && self.players[index].kit.swallow_spar.is_none();
                let landing = self.dash_end(from, (at.0 - from.0).atan2(at.1 - from.1),
                    (at.0 - from.0).hypot(at.1 - from.1), cross_walls);
                let seconds = spec.seconds_at(2, rank);
                self.cancel_attack(index);
                self.players[index].kit.travel = Some(Travel { slot: 2, from, to: landing,
                    left: seconds, total: seconds, raw: damage, target: None });
                dash_event(events, landing);
            }
            (MIRETOAD, 1) => {
                let mut trimmed = false;
                for victim in self.champions_near(team, true, from, spec.blast + 0.45) {
                    let soggy = self.players[victim].effects
                        .find(EffectKind::Mark, Some(seat), TAG_SOGGY).is_some();
                    let control = spec.control.map(|mut c| {
                        if soggy { c.seconds += 0.4; }
                        c
                    });
                    let landed = self.ability_strike(index, victim, 1, damage, control,
                        (0.0, 0.0), events);
                    if soggy && !landed.blocked {
                        trimmed = true;
                    }
                }
                if trimmed {
                    self.players[index].cooldown[2] =
                        (self.players[index].cooldown[2] - 2.5).max(0.0);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < spec.blast {
                        self.damage_spar_bot(team as usize, damage);
                        self.apply_control_spar(index, spec.control, from, events);
                    }
                } else {
                    self.blast_pets(index, from, spec.blast, damage, spec.control, events);
                }
                for ally in self.champions_near(team, false, from, 5.0) {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                        1, 3.5, 22.0));
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                    "slot":1,"zone":"deep_croak","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (MIRETOAD, 3) => {
                let shield = spec.shield_at(3, rank, &stats, stats.health);
                if let Some(ally) = swallow_ally {
                    self.support_shield(index, ally, shield, spec.shield_seconds, 3);
                    // 35% self-slow while carrying an ally so enemies have clear counterplay
                    self.players[index].effects.apply(Effect::new(EffectKind::Slow, Some(seat), 3, 2.2, 0.35));
                    self.players[ally].effects.apply(Effect::new(EffectKind::Stasis, Some(seat), 3, 2.2, 0.0));
                    self.players[ally].kit.swallowed_by = Some(seat);
                    self.players[ally].runner.x = from.0;
                    self.players[ally].runner.z = from.1;
                    self.players[ally].orders.clear();
                    self.players[index].kit.swallow_victim = Some((ally, true, 2.2, 0.0, false));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                        "slot":3,"zone":"swallow_ally","x":from.0,"z":from.1,"radius":2.0}));
                } else if let Some(victim) = enemy {
                    self.support_shield(index, index, shield, spec.shield_seconds, 3);
                    let soggy_bite = self.players[victim].effects
                        .find(EffectKind::Mark, Some(seat), TAG_SOGGY).is_some();
                    if soggy_bite {
                        self.trigger_thick_mucus(index, events);
                    }
                    self.players[index].effects.apply(Effect::new(EffectKind::Slow, Some(seat), 3, 1.4, 0.25));
                    self.players[victim].effects.apply(Effect::new(EffectKind::Stasis, Some(seat), 3, 1.4, 0.0));
                    self.players[victim].kit.swallowed_by = Some(seat);
                    self.players[victim].runner.x = from.0;
                    self.players[victim].runner.z = from.1;
                    self.players[victim].orders.clear();
                    self.players[index].kit.swallow_victim = Some((victim, false, 1.4, damage, soggy_bite));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                        "slot":3,"zone":"swallow_enemy","x":from.0,"z":from.1,"radius":2.0}));
                } else if enemy_spar {
                    let t = team as usize;
                    self.support_shield(index, index, shield, spec.shield_seconds, 3);
                    self.players[index].effects.apply(Effect::new(
                        EffectKind::Slow, Some(seat), 3, 1.4, 0.25,
                    ));
                    self.players[index].kit.swallow_spar = Some((t, 1.4, damage));
                    self.spar[t].x = from.0;
                    self.spar[t].z = from.1;
                    self.spar[t].knock_left = 0.0;
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                        "slot":3,"zone":"swallow_whole","x":from.0,"z":from.1,"radius":spec.blast}));
                } else {
                    return true;
                }
            }
            (STARWEAVER, 2) => {
                let center = self.zones.iter()
                    .find(|z| z.owner == index && z.kind == ZoneKind::GravityOrb)
                    .map(|z| (z.x, z.z))
                    .unwrap_or_else(|| self.aim_point(index, yaw, reach, spec.range));
                let playing = self.time >= DRAFT;
                let mut hits = 0usize;
                for victim in self.champions_near(team, true, center, spec.blast) {
                    if !self.players[victim].effects.untouchable() {
                        let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                        let (ox, oz) = (center.0 - vpos.0, center.1 - vpos.1);
                        let gap = ox.hypot(oz);
                        if gap > 0.4 {
                            let pull = gap - 0.35;
                            let (px, pz) = (ox / gap, oz / gap);
                            let mut at = vpos;
                            let steps = (pull / 0.2).ceil().max(1.0) as usize;
                            for step in 1..=steps {
                                let gone = pull * step as f32 / steps as f32;
                                let next = (vpos.0 + px * gone, vpos.1 + pz * gone);
                                if playing && (self.layout().in_wall(next.0, next.1, 0.45)
                                    || !self.layout().in_bounds(next)) {
                                    break;
                                }
                                at = if playing { self.paths.keep_out(next, at) } else { next };
                            }
                            self.players[victim].runner.x = at.0;
                            self.players[victim].runner.z = at.1;
                        }
                    }
                    if !self.ability_strike(index, victim, 2, damage, spec.control,
                        (0.0, 0.0), events).blocked {
                        hits += 1;
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - center.0).hypot(spar.z - center.1) < spec.blast {
                        let (sx, sz) = (spar.x, spar.z);
                        let (ox, oz) = (center.0 - sx, center.1 - sz);
                        let gap = ox.hypot(oz);
                        if gap > 0.35 {
                            let pull = (gap - 0.3).max(0.0);
                            let drag_secs = 0.22;
                            self.knock_spar(index, (ox / gap) * pull / drag_secs,
                                (oz / gap) * pull / drag_secs, drag_secs);
                        }
                        self.damage_spar_bot(team as usize, damage);
                        self.apply_control_spar(index, spec.control, center, events);
                    }
                } else {
                    self.blast_pets(index, center, spec.blast, damage, spec.control, events);
                }
                self.astral_echo(index, hits, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":STARWEAVER,
                    "slot":2,"zone":"singularity_pull","x":center.0,"z":center.1,
                    "radius":spec.blast}));
            }
            (KESTREL, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (RUMBLEHORN, 2) => {
                // Marrow E (Tug-of-War): lunge forward and stop cleanly at bite range (1.25 u)
                // in front of the nearest enemy champion (or Draft Practice spar bot) along the lunge!
                let full_land = self.dash_end_for_team(team, from, yaw, travel, false);
                let (dx, dz) = direction(yaw);
                let max_len = (full_land.0 - from.0).hypot(full_land.1 - from.1);
                let mut best_stop = max_len;
                for (oi, other) in self.players.iter().enumerate() {
                    if oi == index || other.team == team || !other.in_play() || other.effects.untouchable() {
                        continue;
                    }
                    let (ox, oz) = (other.runner.x - from.0, other.runner.z - from.1);
                    let along = ox * dx + oz * dz;
                    let side = (ox * dz - oz * dx).abs();
                    if along > 0.2 && along <= max_len + 1.4 && side <= 2.1 {
                        best_stop = best_stop.min((along - 1.25).max(0.0));
                    }
                }
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    let (ox, oz) = (sp.x - from.0, sp.z - from.1);
                    let along = ox * dx + oz * dz;
                    let side = (ox * dz - oz * dx).abs();
                    if along > 0.2 && along <= max_len + 1.4 && side <= 2.1 {
                        best_stop = best_stop.min((along - 1.25).max(0.0));
                    }
                }
                let landing = self.dash_end_for_team(team, from, yaw, best_stop, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (RUMBLEHORN, 3) => {
                // Marrow R (Mark Territory): mark an 8 s spectral bone-fenced territory around Marrow,
                // dealing initial impact damage + stun, resetting Q Dig-Up, and granting AS + Braced!
                let secs = spec.seconds_at(3, rank);
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::BoneTerritory));
                self.add_zone(index, ZoneKind::BoneTerritory, from, spec.blast, 0.0, secs, damage);
                self.players[index].cooldown[0] = 0.0;
                self.players[index].kit.dig_cd = 0.0;
                self.players[index].effects.apply(Effect::new(
                    EffectKind::Rallied, Some(seat), 3, 1.0, 0.40,
                ));
                self.players[index].effects.apply(Effect::new(
                    EffectKind::Braced, Some(seat), 3, 1.0, 0.35,
                ));
                let stun = spec.control;
                self.hit_circle(index, 3, from, 3.8, damage * 0.65, stun, events);
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - from.0).hypot(spar.z - from.1) < 3.8 + 0.55 {
                        self.damage_spar_bot(team as usize, damage * 0.65);
                        self.stun_spar(index, spec.stun_seconds(), events);
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                    "slot":3,"zone":"bone_territory","x":from.0,"z":from.1,"radius":spec.blast}));
            }
            (BOREALIS, 2) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            (NIGHTLYNX, 1) => {
                let Some(target) = guardian_target else { return true };
                let (tx, tz, ally_seat) = match target {
                    GuardianTarget::Champion(ally) => (
                        self.players[ally].runner.x,
                        self.players[ally].runner.z,
                        Some(self.players[ally].seat),
                    ),
                    GuardianTarget::Unit(ux, uz) => (ux, uz, None),
                };
                let gap = (tx - from.0).hypot(tz - from.1);
                let landing = if gap <= 0.8 {
                    from
                } else {
                    let to_yaw = (tx - from.0).atan2(tz - from.1);
                    let cand = self.dash_end(from, to_yaw, gap - 0.8, true);
                    if (cand.0 - tx).hypot(cand.1 - tz) <= 1.2 { cand }
                    else { self.dash_end(from, to_yaw, gap, true) }
                };
                self.start_dash_travel(index, 1, from, landing, 0.0, ally_seat, events);
            }
            (NIGHTLYNX, 2) => {
                let Some(target) = veil_target else { return true };
                let (tx, tz, travel_target) = match target {
                    VeilTarget::Champion(v) => (
                        self.players[v].runner.x,
                        self.players[v].runner.z,
                        Some(self.players[v].seat),
                    ),
                    VeilTarget::Minion(m) => (self.minions[m].x, self.minions[m].z, None),
                    VeilTarget::Spar => (
                        self.spar[team as usize].x,
                        self.spar[team as usize].z,
                        Some(u8::MAX),
                    ),
                };
                let gap = (tx - from.0).hypot(tz - from.1);
                let to_yaw = (tx - from.0).atan2(tz - from.1);
                let landing = if gap > 0.9 {
                    let cand = self.dash_end(from, to_yaw, gap - 0.9, true);
                    if (cand.0 - tx).hypot(cand.1 - tz) <= 1.2 { cand }
                    else { self.dash_end(from, to_yaw, gap, true) }
                } else {
                    from
                };
                if matches!(self.players[index].orders.current, Some(crate::bout::ArenaOrder::Move { .. })) {
                    self.players[index].orders.current = None;
                }
                self.face_action(index, to_yaw);
                let dist = (landing.0 - from.0).hypot(landing.1 - from.1);
                let seconds = (dist / 26.0).clamp(0.10, 0.45);
                self.players[index].kit.travel = Some(Travel {
                    slot: 2,
                    from,
                    to: landing,
                    left: seconds,
                    total: seconds,
                    raw: damage,
                    target: travel_target,
                });
                dash_event(events, landing);
            }
            (NIGHTLYNX, 3) => {
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 3, from, landing, damage, None, events);
            }
            (_, 2) => {
                // The plain dashes: Roll, Tear Through.
                let landing = self.dash_end_for_team(team, from, yaw, travel, false);
                self.start_dash_travel(index, 2, from, landing, damage, None, events);
            }
            _ => {}
        }
        if champ == FLINTFINCH && matches!(slot, 0 | 2) && self.players[index].kit.roost > 0.0 {
            self.players[index].kit.roost += 1.0;
        }
        if resets_attack(champ, slot) { self.reset_attack(index); }
        true
    }
    /// Rail Surge / Razor Gale: a beam through every enemy up to the first wall.
    fn cast_beam(&mut self, index: usize, champ: usize, yaw: f32, falloff: bool,
        events: &mut Vec<Value>) {
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let (dx, dz) = direction(yaw);
        let spec = ability_spec(champ, 3);
        let Shape::Beam { width } = spec.shape else { return };
        let mut end = from;
        for step in 1..=(spec.range / 0.25).ceil() as usize {
            let gone = (step as f32 * 0.25).min(spec.range);
            let next = (from.0 + dx * gone, from.1 + dz * gone);
            if self.time >= DRAFT && !self.layout().line_clear(from, next) { break; }
            end = next;
        }
        let team = self.players[index].team;
        let along = |x: f32, z: f32| (x - from.0) * dx + (z - from.1) * dz;
        let mut struck = self.players.iter().enumerate()
            .filter(|(other, p)| *other != index && p.team != team && p.in_play()
                && point_in_beam(from, end, (p.runner.x, p.runner.z),
                    width * 0.5 + SKILLSHOT_CHAMPION_RADIUS))
            .map(|(other, p)| (Struck::Champion(other), along(p.runner.x, p.runner.z)))
            .collect::<Vec<_>>();
        if self.time >= DRAFT {
            struck.extend(self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0
                    && point_in_beam(from, end, (m.x, m.z),
                        width * 0.5 + m.kind.stats().radius.max(0.55)))
                .map(|m| (Struck::Pet(m.id), along(m.x, m.z))));
        }
        struck.sort_by(|a, b| a.1.total_cmp(&b.1));
        let damage = self.ability_damage(index, 3);
        for (place, (unit, _)) in struck.into_iter().enumerate() {
            let raw = if falloff {
                damage * (1.0 - RAIL_FALLOFF * place as f32).max(RAIL_FLOOR)
            } else {
                damage
            };
            match unit {
                Struck::Champion(victim) => {
                    let push = spec.control.filter(|c| c.kind == EffectKind::Knock).map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (dx * speed, dz * speed)
                    });
                    self.ability_strike(index, victim, 3, raw, spec.control, push, events);
                }
                Struck::Pet(id) => {
                    if let Some(minion) = self.minions.iter().position(|m| m.id == id) {
                        self.damage_pet(minion, raw, Some(index), events);
                    }
                }
            }
        }
        if self.time < DRAFT {
            let spar = &self.spar[team as usize];
            if point_in_beam(from, end, (spar.x, spar.z),
                width * 0.5 + SKILLSHOT_CHAMPION_RADIUS) {
                self.damage_spar_bot(team as usize, damage);
                self.apply_control_spar(index, spec.control, from, events);
            }
        }
        events.push(json!({"kind":"pet_arena_rail","seat":self.players[index].seat,
            "champ":champ,"slot":3,"x":from.0,"z":from.1,
            "target_x":end.0,"target_z":end.1}));
    }
    /// Finds a nearby living allied champion (not self) within Miretoad's swallow reach,
    /// closest to the cursor aim point.
    pub(super) fn aimed_swallow_ally(&self, index: usize, yaw: f32, reach: f32, range: f32) -> Option<usize> {
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        let aim = self.aim_point(index, yaw, reach, range);
        self.players.iter().enumerate()
            .filter(|(other, ally)| *other != index && ally.team == p.team && ally.in_play()
                && !ally.effects.untouchable()
                && (ally.runner.x - from.0).hypot(ally.runner.z - from.1) <= range + 0.5)
            .min_by(|a, b| {
                let da = (a.1.runner.x - aim.0).hypot(a.1.runner.z - aim.1);
                let db = (b.1.runner.x - aim.0).hypot(b.1.runner.z - aim.1);
                da.total_cmp(&db)
            })
            .map(|(other, _)| other)
    }
    /// Releases the champion held inside Miretoad's belly (ally safely hopped out,
    /// or enemy spat out with Swallow Whole damage + bile splash).
    pub(super) fn release_swallow_spar(&mut self, index: usize, yaw: f32, events: &mut Vec<Value>) {
        let Some((team, _, raw_damage)) = self.players[index].kit.swallow_spar.take() else {
            return;
        };
        let seat = self.players[index].seat;
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let (dx, dz) = direction(yaw);
        self.players[index].effects.remove_from(EffectKind::Slow, Some(seat), 3);
        let spec = ability_spec(MIRETOAD, 3);
        let spit = self.layout().clamp_bounds((from.0 + dx * 1.4, from.1 + dz * 1.4));
        self.spar[team].x = spit.0;
        self.spar[team].z = spit.1;
        self.damage_spar_bot(team, raw_damage);
        if let Some(c) = spec.control {
            let speed = c.strength / c.seconds.max(0.01);
            self.knock_spar(index, dx * speed, dz * speed, c.seconds);
        }
        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
            "slot":3,"zone":"swallow_whole","x":spit.0,"z":spit.1,"radius":spec.blast}));
    }

    pub(super) fn release_swallow(&mut self, index: usize, yaw: f32, events: &mut Vec<Value>) {
        let Some((victim, is_ally, _, raw_damage, soggy_bite)) =
            self.players[index].kit.swallow_victim.take()
        else {
            return;
        };
        let seat = self.players[index].seat;
        let team = self.players[index].team;
        let from = (self.players[index].runner.x, self.players[index].runner.z);
        let (dx, dz) = direction(yaw);
        self.players[index].effects.remove_from(EffectKind::Slow, Some(seat), 3);
        self.players[index].effects.remove_from(EffectKind::Haste, Some(seat), 3);
        if victim >= self.players.len() {
            return;
        }
        self.players[victim].kit.swallowed_by = None;
        self.players[victim].effects.remove_from(EffectKind::Stasis, Some(seat), 3);
        if !self.players[victim].in_play() {
            return;
        }
        let spec = ability_spec(MIRETOAD, 3);
        if is_ally {
            let landing = self.dash_end_for_team(team, from, yaw, 2.2, false);
            self.players[victim].runner.x = landing.0;
            self.players[victim].runner.z = landing.1;
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                "slot":3,"zone":"swallow_spit_ally","x":landing.0,"z":landing.1,"radius":2.0}));
        } else {
            let spit_start = self.dash_end(from, yaw, 1.0, false);
            self.players[victim].runner.x = spit_start.0;
            self.players[victim].runner.z = spit_start.1;
            let push = spec.control.map_or((0.0, 0.0), |c| {
                let speed = c.strength / c.seconds.max(0.01);
                (dx * speed, dz * speed)
            });
            let landed = self.ability_strike(index, victim, 3, raw_damage, spec.control, push, events);
            if soggy_bite && !landed.blocked {
                self.trigger_thick_mucus(index, events);
            }
            let splash_at = self.dash_end(spit_start, yaw, 3.8, false);
            for other in self.champions_near(team, true, splash_at, spec.blast) {
                if other != victim {
                    let splash_landed = self.ability_strike(index, other, 3, raw_damage * 0.6,
                        None, (0.0, 0.0), events);
                    if soggy_bite && !splash_landed.blocked && !splash_landed.killed {
                        self.mark(index, other, TAG_SOGGY, SOGGY_SECONDS, 0.0, "soggy", events);
                    }
                }
            }
            if self.time >= DRAFT {
                self.blast_pets(index, splash_at, spec.blast, raw_damage * 0.6, None, events);
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                "slot":3,"zone":"swallow_whole","x":splash_at.0,"z":splash_at.1,
                "radius":spec.blast}));
        }
    }
}

/// Earliest entry parameter `t ∈ [0, 1]` where the segment `(ax, az) -> (bx, bz)`
/// intersects the circle centered at `(cx, cz)` with radius `r`.
pub(super) fn ray_circle_hit(
    ax: f32,
    az: f32,
    bx: f32,
    bz: f32,
    cx: f32,
    cz: f32,
    r: f32,
) -> Option<f32> {
    let fx = ax - cx;
    let fz = az - cz;
    let r2 = r * r;
    if fx * fx + fz * fz <= r2 {
        return Some(0.0);
    }
    let dx = bx - ax;
    let dz = bz - az;
    let a = dx * dx + dz * dz;
    if a <= 1.0e-8 {
        return None;
    }
    let b = 2.0 * (fx * dx + fz * dz);
    let c = fx * fx + fz * fz - r2;
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    (0.0..=1.0).contains(&t).then_some(t)
}
