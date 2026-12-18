//! How a Steady or Sharp bot reads a fight before it takes or leaves it:
//! what each side can deal and take with the health, levels, items and
//! abilities it has now, and whose towers and pets stand over it.
use super::*;

/// How far around a fight champions count as part of it.
const FIGHT_REACH: f32 = 10.0;
/// The seconds of fighting a ready ability's damage is spread over.
const FIGHT_WINDOW: f32 = 4.0;
/// The odds a Sharp bot wants before it starts a fight. Steady bots
/// starting fights on a reading as well took a Steady match out of its
/// pacing bands (mean 17:20, overtime 4.5%).
const BOT_ENGAGE_ODDS: f32 = 1.25;
/// The odds under which a Steady and a Sharp bot leaves a fight.
const BOT_BAIL_ODDS: [f32; 3] = [0.0, 0.6, 0.75];
/// An enemy alone on the bot's side of the map is taken on thinner odds.
const BOT_OVERREACH: f32 = 0.85;
const BOT_ENGAGE_HOLD: (f32, f32) = (2.5, 4.0);

/// One side of a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct FightSide {
    /// Damage a second it deals, after the other side's defences.
    pub deals: f32,
    /// Health and shields it can lose.
    pub takes: f32,
    pub champions: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FightRead {
    pub foe: usize,
    /// Above one, the bot's side outlasts the other.
    pub odds: f32,
    /// What the bot can put on the foe at once is more than the foe has.
    pub finishes: bool,
}

impl PetArena {
    /// What a champion deals a second to `target` over a short fight:
    /// basic attacks and every ability it has ready, and at once (`burst`).
    fn bot_damage(&self, who: usize, target: usize) -> (f32, f32) {
        let p = &self.players[who];
        let enemy = &self.players[target].stats();
        let stats = p.stats();
        let physical = mitigation(enemy.armor, 0.0);
        let magic = mitigation(enemy.resist, 0.0);
        let hit = stats.attack * physical;
        let mut burst = hit * 2.0;
        let mut steady = hit * stats.attack_speed;
        for slot in 0..4 {
            if p.ranks[slot] == 0 || p.cooldown[slot] > 0.6 { continue; }
            let spec = active_ability_spec(p.champ, p.kit.feral, slot);
            if p.mana < spec.mana_at(p.ranks[slot]) { continue; }
            let raw = match (p.champ, slot) {
                // Account for multi-hit / echo / execute kits so bots respect real burst!
                (1, 0 | 2) => {
                    let has_shadow = p.cooldown[1] <= 0.6
                        || self.zones.iter().any(|z| z.owner == who && z.kind == ZoneKind::ShadeShadow);
                    spec.damage_at(slot, p.ranks[slot], &stats) * if has_shadow { 1.55 } else { 1.0 }
                }
                (1, 3) => spec.damage_at(slot, p.ranks[slot], &stats) * 1.35,
                // Pluck is worth the quills a combo leaves before it.
                (DUSKQUILL, 1) => quill_damage(p.ranks[slot], &stats) * f32::from(QUILL_MAX - 1),
                (SLEETJAW, 3) => {
                    let miss = (1.0 - self.players[target].hp / self.players[target].stats().health.max(1.0)).clamp(0.0, 1.0);
                    spec.damage_at(slot, p.ranks[slot], &stats)
                        * (1.0 + spec.power_at(slot, p.ranks[slot]) * miss)
                }
                _ => spec.damage_at(slot, p.ranks[slot], &stats),
            };
            let damage = raw
                * match spec.damage_type {
                    DamageType::Physical => physical,
                    DamageType::Magic => magic,
                    DamageType::True => 1.0,
                };
            burst += damage;
            steady += damage / FIGHT_WINDOW;
            // An ultimate with no damage of its own makes the attacks count for more.
            if slot == 3 && damage <= 0.0 && spec.heal == [0.0; 5] { steady *= 1.3; }
        }
        if p.effects.held() > 1.0 { steady *= 0.6; }
        if self.players[target].effects.cannot_move() {
            steady *= 1.15;
            burst *= 1.1;
        }
        (steady, burst)
    }
    fn bot_sustain(&self, who: usize) -> f32 {
        if self.duel() { return 0.0; }
        let p = &self.players[who];
        let stats = p.stats();
        let mut sustain = 0.0;
        for slot in 0..4 {
            let rank = p.ranks[slot];
            if rank == 0 || p.cooldown[slot] > 0.6 { continue; }
            let spec = ability_spec(p.champ, slot);
            if p.mana < spec.mana_at(rank)
                || matches!((p.champ, slot), (HOOKBILL, 0 | 1) | (8, 3)) {
                continue;
            }
            sustain += 0.5 * (spec.shield_at(slot, rank, &stats, stats.health)
                + spec.heal_at(slot, rank, &stats));
        }
        sustain
    }
    fn bot_fight_side(&self, team: u8, around: (f32, f32), target: usize, viewer: usize) -> FightSide {
        let mut side = FightSide::default();
        for (index, p) in self.players.iter().enumerate() {
            if p.team != team || !p.in_play()
                || (p.runner.x - around.0).hypot(p.runner.z - around.1) > FIGHT_REACH
                || p.team != self.players[viewer].team && self.hidden_from(viewer, index) {
                continue;
            }
            side.deals += self.bot_damage(index, target).0;
            side.takes += p.hp + p.effects.shield() + self.bot_sustain(index);
            side.champions += 1;
        }
        side
    }
    /// The fight a bot would have with `foe` now.
    pub(super) fn bot_read_fight(&self, index: usize, foe: usize) -> FightRead {
        let p = &self.players[index];
        let enemy = &self.players[foe];
        let middle = ((p.runner.x + enemy.runner.x) / 2.0, (p.runner.z + enemy.runner.z) / 2.0);
        let mut mine = self.bot_fight_side(p.team, middle, foe, index);
        let mut theirs = self.bot_fight_side(enemy.team, middle, index, index);
        // A tower over the fight shoots for its side, and pets with nothing
        // else to hit turn on a champion who hits theirs.
        let minutes = (self.time - DRAFT) / 60.0;
        for tower in self.towers.iter().filter(|tower| tower.hp > 0.0) {
            let over = |who: &Fighter| (tower.x - who.runner.x).hypot(tower.z - who.runner.z)
                < TOWER_RANGE;
            let shots = tower_shot_damage(minutes, 2) / tower_reload(tower.tier);
            if tower.team == p.team && over(enemy) { mine.deals += shots; }
            if tower.team == enemy.team && over(p) { theirs.deals += shots; }
        }
        let pets = |team: u8, at: &Fighter| self.minions.iter()
            .filter(|m| m.team == team && m.hp > 0.0 && m.camp.is_none()
                && (m.x - at.runner.x).hypot(m.z - at.runner.z) < PET_AGGRO + 1.0)
            .map(|m| m.attack).sum::<f32>();
        let shielded = |team: u8, at: &Fighter| self.minions.iter().any(|m| m.team == team
            && m.hp > 0.0 && (m.x - at.runner.x).hypot(m.z - at.runner.z) < 5.0);
        theirs.deals += pets(enemy.team, p) * if shielded(p.team, p) { 0.35 } else { 0.8 };
        mine.deals += pets(p.team, enemy) * if shielded(enemy.team, enemy) { 0.35 } else { 0.8 };
        let odds = (mine.deals * mine.takes) / (theirs.deals * theirs.takes).max(1.0);
        let burst = self.bot_damage(index, foe).1;
        FightRead { foe, odds, finishes: burst >= (enemy.hp + enemy.effects.shield()) * 1.1 }
    }
    fn bot_under_its_tower(&self, who: usize) -> bool {
        let p = &self.players[who];
        self.towers.iter().any(|tower| tower.team == p.team && tower.hp > 0.0
            && (tower.x - p.runner.x).hypot(tower.z - p.runner.z) < TOWER_RANGE + 0.8)
    }
    /// The enemy champion a Sharp (or Steady on CC/ally follow-up) bot takes a fight with:
    /// one it has already committed to and still stands to beat, or one in reach that
    /// its side outlasts by `BOT_ENGAGE_ODDS`. Its reading is off by its
    /// tier's error, and it holds a decision for a few seconds.
    pub(super) fn bot_engage(&mut self, index: usize) -> Option<usize> {
        let p = &self.players[index];
        let tier = tier_row(p.skill);
        if tier < 1 || self.kind != 1 || !p.in_play() || p.hp < p.stats().health * 0.3
            || p.mind.retreat_until > self.time {
            return None;
        }
        let misread = p.mind.misread;
        let now = self.time;
        if let Some(seat) = p.mind.engage.filter(|_| p.mind.engage_until > now) {
            let held = self.players.iter().enumerate().find(|(other, enemy)| enemy.seat == seat
                && enemy.in_play() && !self.hidden_from(index, *other)
                && distance(p, enemy) < FIGHT_REACH + 3.0).map(|(other, _)| other);
            if let Some(foe) = held {
                let read = self.bot_read_fight(index, foe);
                if !self.bot_under_its_tower(foe) || read.finishes {
                    if read.odds * misread >= BOT_BAIL_ODDS[tier] || read.finishes {
                        return Some(foe);
                    }
                }
            }
            self.players[index].mind.engage = None;
            return None;
        }
        let reach = p.stats().range.max(aimed_range(p.champ, 0)) + 3.5;
        let engaged_by_ally = |seat: u8, foe_idx: usize| self.players.iter().any(|ally| ally.team == p.team
            && ally.seat != p.seat && ally.in_play()
            && distance(ally, p) < FIGHT_REACH + 2.5
            && ((ally.mind.engage == Some(seat) && ally.mind.engage_until > now)
                || (ally.mind.focus == Some(seat)
                    && distance(ally, &self.players[foe_idx]) < 9.5
                    && now - self.players[foe_idx].hurt_at < 2.0)));
        let pick = self.players.iter().enumerate()
            .filter(|(other, enemy)| enemy.team != p.team && enemy.in_play()
                && !enemy.effects.untouchable() && !self.hidden_from(index, *other)
                && distance(p, enemy) < if engaged_by_ally(enemy.seat, *other) { FIGHT_REACH + 1.5 } else { reach }
                && !self.bot_under_its_tower(*other))
            .filter_map(|(other, enemy)| {
                let ally_on = engaged_by_ally(enemy.seat, other);
                let stunned = enemy.effects.cannot_move();
                let foe_share = enemy.hp / enemy.stats().health.max(1.0);
                let read = self.bot_read_fight(index, other);
                let alone = !self.players.iter().any(|friend| friend.team == enemy.team
                    && friend.seat != enemy.seat && friend.in_play()
                    && distance(friend, enemy) < FIGHT_REACH);
                let overreached = alone && self.layout().team_progress(p.team,
                    (enemy.runner.x, enemy.runner.z)) < -6.0;
                // Steady bots initiate on CC'd targets, ally follow-ups, or overextended foes
                // deep on our side of the map (preserving the Steady vs Sharp duel reading split).
                if tier == 1 && !(stunned || (ally_on && foe_share < 0.72) || (overreached && read.odds >= 1.35)) {
                    return None;
                }
                let gank_caution = if self.bot_gank_exposed(index) { 1.35 } else { 1.0 };
                let wanted = BOT_ENGAGE_ODDS
                    * gank_caution
                    * if overreached { BOT_OVERREACH } else { 1.0 }
                    * if ally_on { 0.88 } else { 1.0 }
                    * if stunned { 0.86 } else { 1.0 };
                let odds = read.odds * misread;
                let class_weight = match CHAMPION_STATS[enemy.champ % CHAMPIONS.len()].class {
                    Class::Carry | Class::Assassin => 0.76,
                    Class::Caster | Class::Support => 0.82,
                    Class::Control => 0.88,
                    Class::Skirmisher => 0.96,
                    Class::Frontline => 1.15,
                };
                let score = (enemy.hp + enemy.effects.shield())
                    * class_weight
                    * if stunned { 0.85 } else { 1.0 };
                (odds >= wanted || read.finishes && odds >= BOT_BAIL_ODDS[tier])
                    .then_some((other, score))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(other, _)| other)?;
        let hold = self.bot_between(index, BOT_ENGAGE_HOLD);
        let seat = self.players[pick].seat;
        let mind = &mut self.players[index].mind;
        mind.engage = Some(seat);
        mind.engage_until = now + hold;
        Some(pick)
    }
    /// A Steady or Sharp bot leaves a fight its side would lose: enemies in
    /// reach who are on it, and odds under its tier's.
    pub(super) fn bot_outmatched(&self, index: usize) -> bool {
        let p = &self.players[index];
        let tier = tier_row(p.skill);
        let scan = if self.short { 9.0 } else { 13.0 };
        let nearest = self.players.iter().enumerate()
            .filter(|(other, enemy)| enemy.team != p.team && enemy.in_play()
                && !self.hidden_from(index, *other) && distance(p, enemy) < scan)
            .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)));
        let Some((foe, enemy)) = nearest else { return false };
        let read = self.bot_read_fight(index, foe);
        if read.finishes { return false; }
        // Nobody runs from an enemy that is not coming: one in reach of the
        // bot, or one that has just hurt it. Respect fed/higher-level foes early!
        let fed_threat = enemy.level >= p.level + 2 || enemy.streak >= 3;
        let reach_pad = if fed_threat { 3.0 } else { 1.5 };
        let on_it = distance(p, enemy) < enemy.stats().range.max(aimed_range(enemy.champ, 0)) + reach_pad
            || self.time - p.hurt_at < 2.0;
        let bail = BOT_BAIL_ODDS[tier] * if fed_threat { 1.18 } else { 1.0 };
        on_it && read.odds * p.mind.misread < bail
    }
}
