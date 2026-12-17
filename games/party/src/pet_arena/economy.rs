//! Experience, levels and what a takedown is worth.
use super::*;

pub const TAKEDOWN_GOLD: u16 = 150;
/// Added for the first takedown of a match.
pub const FIRST_TAKEDOWN_GOLD: u16 = 50;
pub const ASSIST_GOLD: u16 = 60;
/// Assist gold goes to this many champions, the most recent to touch the
/// victim first.
pub const ASSIST_PAID: usize = 3;
pub const PLATE_GOLD: u16 = 100;
/// Gold every champion on a team gains when it destroys a tower.
pub const TOWER_GOLD: u16 = 100;
/// Gold and experience every champion on a team gains for the Crown Rift.
pub const RIFT_GOLD: u16 = 60;
pub const RIFT_XP: u16 = 100;
pub const BEACON_GOLD: u16 = 15;
/// Experience every champion on a team gains when it destroys a tower.
pub const TOWER_XP: u16 = 80;
/// Enemy champions this near a dying pet share its experience.
pub const PET_XP_RANGE: f32 = 12.0;
/// Each assisting champion gains this share of a takedown's experience; the
/// champion who took it gains all of it.
pub const ASSIST_XP_SHARE: f32 = 0.5;
/// A champion below the enemy team's average level gains this much more
/// experience from pets and takedowns for each level of difference.
pub const CATCH_UP_PER_LEVEL: f32 = 0.2;
pub const CATCH_UP_CAP: f32 = 0.6;
/// Takedowns by one champion this close together count as one multi-kill.
pub const MULTIKILL_WINDOW: f32 = 10.0;
/// A takedown run this long without going down is a streak that carries a bounty.
pub const STREAK_START: u8 = 3;
/// Rush pays this many times the experience from every source.
pub const SHORT_XP: u16 = 2;
/// Team-deficit comeback bounty thresholds and bonuses.
pub const COMEBACK_GOLD_DEFICIT: u32 = 2000;
pub const COMEBACK_HIGH_GOLD_DEFICIT: u32 = 4000;
pub const COMEBACK_TOWER_DEFICIT: usize = 2;
pub const COMEBACK_ASSIST_BONUS: u16 = 35;
pub const COMEBACK_OBJECTIVE_BONUS: f32 = 0.20;

pub fn xp_to_next_level(level: u8) -> u16 {
    240 + 20 * u16::from(level.max(1) - 1)
}
pub fn takedown_xp(victim_level: u8) -> u16 {
    100 + 15 * u16::from(victim_level)
}
/// The gold for a takedown: more for ending a streak of three or more,
/// less for a champion who keeps going down without a takedown or assist.
pub fn takedown_gold(streak: u8, deaths_in_row: u8) -> u16 {
    match (streak, deaths_in_row) {
        (5.., _) => 300,
        (4, _) => 250,
        (3, _) => 200,
        (_, 3..) => 60,
        (_, 2) => 90,
        (_, 1) => 120,
        _ => TAKEDOWN_GOLD,
    }
}
/// The share of a pet's experience each of `count` champions near it gets.
pub fn pet_xp_share(count: usize) -> f32 {
    match count {
        0 | 1 => 1.0,
        2 => 0.75,
        _ => 0.55,
    }
}
pub fn assist_xp(victim_level: u8) -> u16 {
    (f32::from(takedown_xp(victim_level)) * ASSIST_XP_SHARE).round() as u16
}
pub fn catch_up_bonus(level: u8, enemy_average: f32) -> f32 {
    ((enemy_average - f32::from(level)).max(0.0) * CATCH_UP_PER_LEVEL).min(CATCH_UP_CAP)
}

impl PetArena {
    /// A champion's maximum health at a level with nothing bought.
    pub fn max_hp(champ: usize, level: u8) -> f32 {
        base_stats(champ, level).health
    }
    pub(super) fn set_champion(p: &mut Fighter, pick: usize) {
        if p.champ == pick { return; }
        let missing = (p.stats().health - p.hp).max(0.0);
        p.champ = pick;
        p.skin = 0;
        p.role = CHAMPION_ROLE[pick];
        p.kit = KitState::default();
        p.hp = (p.stats().health - missing).max(1.0);
        p.mana = p.mana.min(p.stats().mana);
    }
    /// Switches a player's champion and removes any lingering zones, walls, traps,
    /// or projectiles left behind by their previous champion (e.g. in Draft/Practice).
    pub(super) fn switch_champion(&mut self, index: usize, pick: usize) {
        if self.players[index].champ == pick { return; }
        Self::set_champion(&mut self.players[index], pick);
        self.zones.retain(|z| z.owner != index);
        self.walls.retain(|w| w.owner != index);
        self.seed_traps.retain(|t| t.owner != index);
        self.skillshots.retain(|s| s.owner != index);
    }
    pub(super) fn team_deficits(&self, team: u8) -> (u32, usize) {
        if team >= 2 { return (0, 0); }
        let gold = self.team_gold();
        let gold_deficit = gold[usize::from(1 - team)].saturating_sub(gold[usize::from(team)]);
        let own_towers = self.towers.iter().filter(|t| t.team == team && t.hp > 0.0).count();
        let enemy_towers = self.towers.iter().filter(|t| t.team == 1 - team && t.hp > 0.0).count();
        let tower_deficit = enemy_towers.saturating_sub(own_towers);
        (gold_deficit, tower_deficit)
    }
    pub(super) fn is_trailing(&self, team: u8) -> bool {
        let (gold_deficit, tower_deficit) = self.team_deficits(team);
        gold_deficit >= COMEBACK_GOLD_DEFICIT || tower_deficit >= COMEBACK_TOWER_DEFICIT
    }
    pub(super) fn comeback_takedown_gold(&self, killer_team: u8, streak: u8, deaths_in_row: u8) -> u16 {
        let base = takedown_gold(streak, deaths_in_row);
        if streak < STREAK_START || !self.is_trailing(killer_team) {
            return base;
        }
        let (gold_deficit, _) = self.team_deficits(killer_team);
        let bonus = if gold_deficit >= COMEBACK_HIGH_GOLD_DEFICIT { 0.50 } else { 0.25 };
        (f32::from(base) * (1.0 + bonus)).round() as u16
    }
    pub(super) fn comeback_objective_gold(&self, team: u8, base: u16) -> u16 {
        if self.is_trailing(team) {
            (f32::from(base) * (1.0 + COMEBACK_OBJECTIVE_BONUS)).round() as u16
        } else {
            base
        }
    }
    /// The Crown Rift's reward to every champion of the team that took it.
    pub(super) fn rift_reward(&mut self, team: u8, events: &mut Vec<Value>) {
        let gold = self.comeback_objective_gold(team, RIFT_GOLD);
        for index in 0..self.players.len() {
            if self.players[index].team == team && self.players[index].selected {
                self.players[index].earn(gold);
                self.gain_xp(index, RIFT_XP, events);
            }
        }
    }
    pub(super) fn xp_award_for(&self, index: usize, amount: u16) -> u16 {
        let p = &self.players[index];
        if p.level >= MAX_LEVEL { return 0; }
        if self.short {
            amount.saturating_mul(SHORT_XP)
        } else if self.is_crown_train() {
            (f32::from(amount) * 0.75).round().max(1.0) as u16
        } else {
            amount
        }
    }
    pub(super) fn gain_xp(&mut self, index: usize, amount: u16, events: &mut Vec<Value>) -> u16 {
        let amount = self.xp_award_for(index, amount);
        if amount == 0 { return 0; }
        let since_start = self.time - DRAFT;
        let p = &mut self.players[index];
        p.xp = p.xp.saturating_add(amount);
        while p.level < MAX_LEVEL {
            let needed = xp_to_next_level(p.level);
            if p.xp < needed {
                break;
            }
            let before = p.stats().health;
            p.xp -= needed;
            p.level += 1;
            p.points += 1;
            if let Some(gate) = ULTIMATE_LEVELS.iter().position(|level| *level == p.level) {
                p.level_times[gate] = Some(since_start);
            }
            // A level heals nothing: health rises only by what the maximum gained.
            if p.respawn <= 0.0 && p.hp > 0.0 {
                p.hp += p.stats().health - before;
            }
            events.push(
                json!({"kind":"pet_arena_level","seat":p.seat,"level":p.level,
                "x":p.runner.x,"z":p.runner.z}),
            );
        }
        if p.level == MAX_LEVEL { p.xp = 0; }
        amount
    }
    /// The average level of the champions not on `team`.
    pub(super) fn enemy_level(&self, team: u8) -> f32 {
        let levels = self.players.iter().filter(|p| p.team != team && p.selected)
            .map(|p| f32::from(p.level)).collect::<Vec<_>>();
        if levels.is_empty() { 0.0 } else { levels.iter().sum::<f32>() / levels.len() as f32 }
    }
    /// Experience for a part in a takedown, with more for a champion who is
    /// behind the enemy team.
    pub(super) fn gain_takedown_xp(&mut self, index: usize, experience: u16,
        events: &mut Vec<Value>) -> u16 {
        let average = self.enemy_level(self.players[index].team);
        let bonus = 1.0 + catch_up_bonus(self.players[index].level, average);
        self.gain_xp(index, (f32::from(experience) * bonus).round() as u16, events)
    }
    /// Experience for a pet that died at a point: shared by the enemy
    /// champions near it, with more for one who is behind.
    pub(super) fn share_pet_xp(&mut self, team: u8, at: (f32, f32), experience: u16,
        events: &mut Vec<Value>) {
        self.tally_pet_fell(team, at);
        if team >= 2 { return; }
        for (index, gained) in self.share_xp(1 - team, at, experience, events) {
            self.players[index].tally.pet_xp += u32::from(gained);
        }
    }
    /// Experience for something that died at a point, shared by one team's
    /// champions near it.
    pub(super) fn share_xp(&mut self, team: u8, at: (f32, f32), experience: u16,
        events: &mut Vec<Value>) -> Vec<(usize, u16)> {
        let near = (0..self.players.len()).filter(|&index| {
            let p = &self.players[index];
            p.team == team && p.selected && !p.busy && p.respawn <= 0.0
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) < PET_XP_RANGE
        }).collect::<Vec<_>>();
        let share = pet_xp_share(near.len());
        let average = self.enemy_level(team);
        near.into_iter().map(|index| {
            let bonus = 1.0 + catch_up_bonus(self.players[index].level, average);
            (index, self.gain_xp(index, (f32::from(experience) * share * bonus).round() as u16,
                events))
        }).collect()
    }
}
