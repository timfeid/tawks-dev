//! The playable lesson: a Rush against Easy bots in which each step waits
//! for the player to do the thing.
use super::*;

pub const LESSON_STEPS: u8 = 8;
pub const LESSON_CHAMPION: usize = 3;
pub const LESSON_LEVEL: u8 = 5;
/// The share of its health an enemy tower keeps when the last step begins,
/// so the player can finish the towers and reach the Crown in time.
pub const LESSON_LAST_TOWERS: f32 = 0.15;
const LESSON_WALK: f32 = 8.0;
const LESSON_LAST_HITS: u16 = 3;

#[derive(Clone, Debug)]
pub(super) struct Lesson {
    seat: u8,
    step: u8,
    walked: f32,
    last_at: (f32, f32),
    /// Last hits and bought pieces when the step began.
    last_hits: u16,
    pieces: usize,
    covered: bool,
    recalled: bool,
    done: bool,
    /// When the last step began; the lesson's clock counts from it.
    last_from: f32,
}

impl PetArena {
    pub(super) fn in_lesson(&self) -> bool {
        self.lesson.as_ref().is_some_and(|lesson| !lesson.done && lesson.step < LESSON_STEPS)
    }
    /// `None` outside a lesson; `f32::MAX` before its last step.
    pub(super) fn lesson_last_step_from(&self) -> Option<f32> {
        self.lesson.as_ref().map(|lesson| lesson.last_from)
    }
    fn weaken_lesson_towers(&mut self, team: u8) {
        for t in self.towers.iter_mut().filter(|t| t.team != team && t.hp > 0.0) {
            t.hp = t.hp.min(t.max_hp * LESSON_LAST_TOWERS);
        }
    }
    /// Turns a Rush that has not begun into the lesson for its one person:
    /// Thornhide at level five, no draft, and Easy bots. Only the room's
    /// `start_crownfall_lesson` asks for it.
    pub(super) fn begin_lesson(&mut self) {
        if !self.short || self.time > 0.0 { return; }
        let Some(index) = self.players.iter().position(|p| !p.is_bot) else { return };
        for p in self.players.iter_mut().filter(|p| p.is_bot) {
            p.skill = 0.35;
        }
        let p = &mut self.players[index];
        Self::set_champion(p, LESSON_CHAMPION);
        p.selected = true;
        p.level = LESSON_LEVEL;
        p.points = LESSON_LEVEL;
        p.ranks = [0; 4];
        p.hp = p.stats().health;
        p.mana = p.stats().mana;
        let (seat, at) = (p.seat, (p.runner.x, p.runner.z));
        for p in &mut self.players { p.selected = true; }
        self.lesson = Some(Lesson { seat, step: 1, walked: 0.0, last_at: at, last_hits: 0,
            pieces: 0, covered: false, recalled: false, done: false, last_from: f32::MAX });
        self.time = DRAFT - 0.02;
    }
    pub(super) fn step_lesson(&mut self, events: &mut Vec<Value>) {
        let Some(mut lesson) = self.lesson.clone() else { return };
        if lesson.done || self.time < DRAFT + MATCH_HOLD { return; }
        let Some(index) = self.players.iter().position(|p| p.seat == lesson.seat) else { return };
        // The lesson cannot be lost: the player's Crown holds.
        let team = usize::from(self.players[index].team);
        self.crown_hp[team] = self.crown_hp[team].max(self.crown_max_hp() * 0.25);
        let p = &self.players[index];
        let at = (p.runner.x, p.runner.z);
        let pieces = p.items.iter().filter(|slot| **slot > 0).count() + usize::from(p.flasks);
        let enemy_tower = self.towers.iter().enumerate().find(|(_, tower)| tower.team != p.team
            && tower.hp > 0.0 && (tower.x - at.0).hypot(tower.z - at.1) < TOWER_RANGE);
        let passed = match lesson.step {
            1 => {
                let moved = (at.0 - lesson.last_at.0).hypot(at.1 - lesson.last_at.1);
                if moved < 2.0 { lesson.walked += moved; }
                lesson.walked >= LESSON_WALK
            }
            2 => p.last_hits >= lesson.last_hits + LESSON_LAST_HITS,
            3 => p.ranks[0] > 0 && p.cooldown[0] > 0.0,
            4 => {
                let pets = enemy_tower.is_some_and(|(_, tower)| self.minions.iter().any(|m|
                    m.team == p.team && m.hp > 0.0
                    && (m.x - tower.x).hypot(m.z - tower.z) < TOWER_RANGE));
                lesson.covered |= enemy_tower.is_some() && pets;
                lesson.covered && enemy_tower.is_some() && !pets
            }
            5 => {
                lesson.recalled |= p.at_fountain && p.respawn <= 0.0;
                lesson.recalled && pieces > lesson.pieces
            }
            6 => self.beacons.iter().any(|beacon| beacon.owner == p.seat
                && self.pile_at(beacon.x, beacon.z).is_some()),
            7 => p.level >= 6 && p.ranks[3] > 0 && p.cooldown[3] > 0.0,
            _ => self.crown_hp[1 - team] <= 0.0 || self.time >= self.limit(),
        };
        lesson.last_at = at;
        let hits = p.last_hits;
        if passed {
            if lesson.step >= LESSON_STEPS {
                lesson.done = true;
            } else {
                lesson.step += 1;
                if lesson.step == LESSON_STEPS {
                    lesson.last_from = self.time;
                    self.weaken_lesson_towers(team as u8);
                }
                lesson.last_hits = hits;
                lesson.pieces = pieces;
            }
            events.push(json!({"kind":"crownfall_lesson_step","seat":lesson.seat,
                "step":lesson.step,"done":lesson.done}));
        }
        self.lesson = Some(lesson);
    }
    #[cfg(test)]
    pub(super) fn skip_lesson_to(&mut self, step: u8) {
        if let Some(lesson) = self.lesson.as_mut() { lesson.step = step; }
    }
    pub(super) fn lesson_view(&self) -> Value {
        let Some(lesson) = self.lesson.as_ref() else { return Value::Null };
        let hits = self.players.iter().find(|p| p.seat == lesson.seat)
            .map_or(0, |p| p.last_hits.saturating_sub(lesson.last_hits));
        let (count, of) = match lesson.step {
            1 => ((lesson.walked / LESSON_WALK * 100.0).min(100.0) as u16, 100),
            2 => (hits.min(LESSON_LAST_HITS), LESSON_LAST_HITS),
            4 => (u16::from(lesson.covered), 2),
            5 => (u16::from(lesson.recalled), 2),
            _ => (0, 1),
        };
        json!({"step":lesson.step,"steps":LESSON_STEPS,"count":count,"of":of,"done":lesson.done,
            "seat":lesson.seat})
    }
}
