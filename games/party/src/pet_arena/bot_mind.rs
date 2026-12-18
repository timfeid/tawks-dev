//! What makes a bot play like somebody at the keys: it acts on where the
//! enemy was a moment ago, turns its walk through an arc, carries on a beat
//! before it reverses, and aims with an error. All of it is drawn from the
//! match seed, so a match replays the same.
use std::collections::VecDeque;

use super::*;

/// Seconds of every champion's path a bot can look back over.
const TRAIL_SECONDS: f32 = 1.4;
/// A champion that moved further than this in a tick went home or came
/// back; nobody remembers it walking there.
const TRAIL_JUMP: f32 = 8.0;

/// How far behind the present a bot sees an enemy champion, lowest and
/// highest, for Easy, Steady and Sharp.
pub const BOT_SIGHT_LAG: [(f32, f32); 3] = [(0.32, 0.52), (0.12, 0.20), (0.05, 0.10)];
/// The chance, each time a bot's attention is drawn again, that it has
/// drifted and sees everything later still.
const BOT_LAPSE: [f32; 3] = [0.16, 0.02, 0.0];
const BOT_LAPSE_LAG: f32 = 2.0;
/// An enemy the bot is not fighting is watched this much less closely.
const BOT_SIDE_GLANCE: [f32; 3] = [1.7, 1.2, 1.05];
/// Radians a second a bot's walk can turn through.
pub const BOT_TURN: [f32; 3] = [6.5, 11.0, 15.0];
/// Seconds a bot carries on before it turns back on itself.
pub const BOT_CARRY_ON: [(f32, f32); 3] = [(0.14, 0.30), (0.06, 0.14), (0.03, 0.08)];
/// A change of course wider than this is a decision, not steering.
const BOT_REVERSAL: f32 = 1.75;
/// Having stopped, a bot stands at least this long.
const BOT_STAND: [f32; 3] = [0.14, 0.08, 0.04];
/// How much of an enemy's movement a bot's aim allows for.
pub const BOT_LEAD: [(f32, f32); 3] = [(0.0, 0.35), (0.58, 0.82), (0.90, 1.0)];
/// The widest a bot's aim is off, in radians.
pub const BOT_AIM_ERROR: [f32; 3] = [0.18, 0.05, 0.015];
/// The chance a bot never notices a circle or a shot coming.
pub const BOT_UNSEEN: [f32; 3] = [0.35, 0.08, 0.01];
/// Seconds a bot that has decided to back off keeps to it.
const BOT_RETREAT_HOLD: [(f32, f32); 3] = [(1.1, 2.2), (0.6, 1.2), (0.35, 0.75)];
/// Seconds a bot stays on the champion it picked.
const BOT_FOCUS_HOLD: (f32, f32) = (1.6, 3.2);

pub(super) fn tier_row(skill: f32) -> usize {
    match bot_tier(skill) { BotTier::Easy => 0, BotTier::Steady => 1, BotTier::Sharp => 2 }
}
fn mix(mut value: u64) -> u64 {
    value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
    value ^ value >> 31
}
fn unit(value: u64) -> f32 {
    (value >> 40) as f32 / (1u64 << 24) as f32
}
fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

#[derive(Clone, Debug)]
pub(super) struct BotMind {
    rng: u64,
    /// Where this champion has been: time, x, z.
    trail: VecDeque<(f32, f32, f32)>,
    lag: f32,
    lag_until: f32,
    /// The enemy champion it last acted against.
    pub focus: Option<u8>,
    pub focus_until: f32,
    pub retreat_until: f32,
    /// Until when what it is doing cannot wait for a turn: leaving a tower's
    /// reach, stepping out of a shot.
    pub urgent_until: f32,
    /// The fight it has committed to, and until when.
    pub engage: Option<u8>,
    pub engage_until: f32,
    /// How its reading of a fight is off for now, as a factor.
    pub misread: f32,
    /// How far inside its reach it likes to stand for now, as a share.
    pub spacing: f32,
    heading: f32,
    walking: bool,
    walked_at: f32,
    stopped_at: f32,
    swerve_at: f32,
    swerve_wait: f32,
}
impl Default for BotMind {
    fn default() -> Self {
        BotMind { rng: 0, trail: VecDeque::new(), lag: 0.0, lag_until: -1.0, focus: None,
            focus_until: 0.0, retreat_until: 0.0, urgent_until: 0.0, engage: None,
            engage_until: 0.0, misread: 1.0, spacing: 0.0, heading: 0.0, walking: false,
            walked_at: -1.0, stopped_at: -1.0, swerve_at: -1.0, swerve_wait: 0.0 }
    }
}
impl BotMind {
    /// Where the champion stood `ago` seconds back, and how fast it was
    /// walking then.
    fn recall(&self, now: f32, ago: f32) -> Option<((f32, f32), (f32, f32))> {
        let at = now - ago;
        let found = self.trail.iter().rposition(|row| row.0 <= at + 1.0e-4).unwrap_or(0);
        let row = self.trail.get(found)?;
        let earlier = self.trail.iter().take(found + 1).rev()
            .find(|old| row.0 - old.0 >= 0.15).or_else(|| self.trail.front())?;
        let span = row.0 - earlier.0;
        let pace = if span > 0.05 { ((row.1 - earlier.1) / span, (row.2 - earlier.2) / span) }
            else { (0.0, 0.0) };
        Some(((row.1, row.2), pace))
    }
}

/// The enemy positions a bot's decisions were shown, to be put back.
pub(super) type BotSight = Vec<(usize, f32, f32)>;

impl PetArena {
    /// A number from 0 to 1 that holds for `period` seconds, differs by
    /// seat on a team and by `salt`, and is the same for the two champions
    /// sharing a seat.
    pub(super) fn bot_noise(&self, index: usize, salt: u64, period: f32) -> f32 {
        let beat = (self.time / period.max(0.01)) as u64;
        unit(mix(self.seed ^ (self.players[index].slot as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15)
            ^ mix(salt.wrapping_mul(0xD6E8FEB86659FD93) ^ beat)))
    }
    /// The next number from 0 to 1 of a bot's own run of chances.
    pub(super) fn bot_roll(&mut self, index: usize) -> f32 {
        let seed = self.seed;
        let p = &mut self.players[index];
        if p.mind.rng == 0 {
            p.mind.rng = mix(seed ^ (p.slot as u64 + 1).wrapping_mul(0xA24BAED4963EE407)) | 1;
        }
        p.mind.rng = p.mind.rng.wrapping_add(0x9E3779B97F4A7C15);
        unit(mix(p.mind.rng))
    }
    pub(super) fn bot_between(&mut self, index: usize, range: (f32, f32)) -> f32 {
        range.0 + (range.1 - range.0) * self.bot_roll(index)
    }
    fn bot_remember(&mut self) {
        let now = self.time;
        for p in self.players.iter_mut() {
            let trail = &mut p.mind.trail;
            let jumped = |reach: f32| trail.back().is_some_and(|row|
                (row.1 - p.runner.x).hypot(row.2 - p.runner.z) > reach);
            // Moved with no time passing: it was placed there, not walked.
            if trail.back().is_some_and(|row| row.0 >= now) {
                if jumped(0.01) {
                    trail.clear();
                    trail.push_back((now, p.runner.x, p.runner.z));
                }
                continue;
            }
            if jumped(TRAIL_JUMP) { trail.clear(); }
            trail.push_back((now, p.runner.x, p.runner.z));
            while trail.front().is_some_and(|row| now - row.0 > TRAIL_SECONDS) {
                trail.pop_front();
            }
        }
    }
    /// How fast an enemy was walking when the bot last saw it.
    pub(super) fn bot_seen_pace(&self, index: usize, enemy: usize) -> (f32, f32) {
        let lag = self.players[index].mind.lag;
        self.players[enemy].mind.recall(self.time, lag).map_or((0.0, 0.0), |seen| seen.1)
    }
    /// Shows a bot the enemy champions where they were when it last looked.
    /// What comes back has to be handed to `bot_show_present` once the bot
    /// has decided.
    pub(super) fn bot_perceive(&mut self, seat: u8) -> BotSight {
        if self.kind != 1 || self.time < DRAFT { return Vec::new(); }
        self.bot_remember();
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else {
            return Vec::new();
        };
        let tier = tier_row(self.players[index].skill);
        if self.time >= self.players[index].mind.lag_until {
            let lapse = self.bot_roll(index) < BOT_LAPSE[tier];
            let lag = self.bot_between(index, BOT_SIGHT_LAG[tier])
                * if lapse { BOT_LAPSE_LAG } else { 1.0 };
            let hold = self.bot_between(index, (0.7, 1.6));
            let misread = self.bot_between(index, match tier {
                0 => (0.6, 1.6), 1 => (0.75, 1.3), _ => (0.92, 1.08) });
            let spacing = self.bot_between(index, (-0.10, 0.06));
            let mind = &mut self.players[index].mind;
            mind.lag = lag;
            mind.lag_until = self.time + hold;
            mind.misread = misread;
            mind.spacing = spacing;
        }
        let me = &self.players[index];
        let (team, lag, focus) = (me.team, me.mind.lag, me.mind.focus);
        let now = self.time;
        let mut sight = Vec::new();
        for (other, enemy) in self.players.iter_mut().enumerate() {
            if enemy.team == team || !enemy.in_play() { continue; }
            let late = if focus == Some(enemy.seat) { lag } else { lag * BOT_SIDE_GLANCE[tier] };
            let Some(((x, z), _)) = enemy.mind.recall(now, late.min(TRAIL_SECONDS)) else { continue };
            sight.push((other, enemy.runner.x, enemy.runner.z));
            enemy.runner.x = x;
            enemy.runner.z = z;
        }
        sight
    }
    pub(super) fn bot_show_present(&mut self, sight: BotSight) {
        for (index, x, z) in sight {
            self.players[index].runner.x = x;
            self.players[index].runner.z = z;
        }
    }
    /// Which enemy champion the bot is on, kept so it watches that one
    /// closest.
    pub(super) fn bot_attend(&mut self, seat: u8, input: &Input) {
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return };
        if let Some(ArenaTarget::Champion { seat: foe }) = input.arena_target {
            if self.players[index].mind.focus != Some(foe)
                || self.players[index].mind.focus_until <= self.time {
                let hold = self.bot_between(index, BOT_FOCUS_HOLD);
                let mind = &mut self.players[index].mind;
                mind.focus = Some(foe);
                mind.focus_until = self.time + hold;
            }
        } else if self.players[index].mind.focus_until <= self.time {
            self.players[index].mind.focus = None;
        }
    }
    /// The enemy the bot is still set on, if that champion can be fought.
    pub(super) fn bot_set_on(&self, index: usize) -> Option<usize> {
        let p = &self.players[index];
        let seat = p.mind.focus.filter(|_| p.mind.focus_until > self.time)?;
        self.players.iter().enumerate().find(|(other, enemy)| enemy.seat == seat
            && enemy.team != p.team && enemy.in_play() && !self.hidden_from(index, *other))
            .map(|(other, _)| other)
    }
    /// A bot that has started to back off keeps to it for a while.
    pub(super) fn bot_keeps_retreating(&mut self, index: usize, wanted: bool) -> bool {
        if wanted {
            if self.players[index].mind.retreat_until <= self.time {
                let hold = self.bot_between(index,
                    BOT_RETREAT_HOLD[tier_row(self.players[index].skill)]);
                self.players[index].mind.retreat_until = self.time + hold;
            }
            return true;
        }
        let p = &self.players[index];
        p.mind.retreat_until > self.time && self.players.iter().enumerate().any(|(other, enemy)|
            enemy.team != p.team && enemy.in_play() && !self.hidden_from(index, other)
            && distance(p, enemy) < 13.0)
    }
    /// Whether a bot goes on walking up to something it wants within
    /// `hold`: one already walking comes a little closer than one standing
    /// needs to, so it does not start and stop on the line.
    pub(super) fn bot_walks_up(&self, index: usize, gap: f32, hold: f32) -> bool {
        gap > hold * if self.players[index].mind.walking { 0.88 } else { 1.1 }
    }
    /// Where a bot aims an ability at an enemy: ahead of it by as much of
    /// its walk as the bot's tier allows for, and off by the tier's error.
    pub(super) fn bot_aim_point(&self, index: usize, slot: usize, foe: usize) -> ((f32, f32), f32) {
        let p = &self.players[index];
        let enemy = &self.players[foe];
        let there = (enemy.runner.x, enemy.runner.z);
        let spec = active_ability_spec(p.champ, p.kit.feral, slot);
        let flight = |dist: f32, speed: f32| dist / speed.max(1.0);
        let base_dist = distance(p, enemy);
        let travel = match spec.shape {
            Shape::Line { speed, .. } | Shape::Wave { speed, .. } => flight(base_dist, speed),
            Shape::Circle { delay, .. } => delay,
            Shape::Zone { .. } | Shape::Trap => 0.3,
            Shape::Cone { .. } | Shape::Beam { .. } | Shape::Strike { .. } => 0.0,
            _ => return (there, 0.0),
        };
        let tier = tier_row(p.skill);
        let salt = 0x41 + slot as u64 + ((enemy.slot as u64) << 8);
        let lead = BOT_LEAD[tier].0
            + (BOT_LEAD[tier].1 - BOT_LEAD[tier].0) * self.bot_noise(index, salt, 0.9);
        // Never overshoot an immobile (stunned/rooted) target using stale pre-CC velocity.
        let (mut lx, mut lz) = if enemy.effects.cannot_move() {
            (0.0, 0.0)
        } else {
            let pace = self.bot_seen_pace(index, foe);
            let mut ahead = (p.mind.lag + spec.cast_time + travel) * lead;
            // Two-step intercept refinement for moving skillshots at Steady/Sharp tiers.
            if tier >= 1 {
                if let Shape::Line { speed, .. } | Shape::Wave { speed, .. } = spec.shape {
                    let px = there.0 + pace.0 * ahead;
                    let pz = there.1 + pace.1 * ahead;
                    let refined_dist = (px - p.runner.x).hypot(pz - p.runner.z);
                    ahead = (p.mind.lag + spec.cast_time + flight(refined_dist, speed)) * lead;
                }
            }
            (pace.0 * ahead, pace.1 * ahead)
        };
        let far = lx.hypot(lz);
        if far > 5.5 { lx *= 5.5 / far; lz *= 5.5 / far; }
        // Mirrored for the other team, so a mirrored match stays one.
        let error = (self.bot_noise(index, salt ^ 0x9000, 0.6) * 2.0 - 1.0) * BOT_AIM_ERROR[tier]
            * if p.team == 0 { 1.0 } else { -1.0 };
        ((there.0 + lx, there.1 + lz), error)
    }
    /// Turns the stick a bot's decision asks for into the walk of somebody
    /// steering: a turn takes time, a reversal takes a beat longer, and a
    /// bot that has stopped stands for a moment.
    pub(super) fn bot_motor(&mut self, seat: u8, mut input: Input, dt: f32) -> Input {
        if self.kind != 1 || self.time < DRAFT + MATCH_HOLD { return input; }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let now = self.time;
        let tier = tier_row(self.players[index].skill);
        let push = input.stick.x.hypot(input.stick.z);
        let urgent = self.players[index].mind.urgent_until > now;
        let p = &self.players[index];
        if push < 0.1 || !p.in_play() || p.effects.cannot_move() {
            let mind = &mut self.players[index].mind;
            if mind.walking { mind.stopped_at = now; }
            mind.walking = false;
            mind.swerve_at = -1.0;
            return input;
        }
        let want = input.stick.x.atan2(input.stick.z);
        let fresh = !p.mind.walking || now - p.mind.walked_at > 0.2;
        if fresh && !urgent && p.auto_backswing <= 0.0 && p.auto_cd <= 0.0
            && now - p.mind.stopped_at < BOT_STAND[tier] {
            input.stick = Stick::default();
            return input;
        }
        let mut pace = 1.0;
        if fresh {
            self.players[index].mind.heading = want;
        } else {
            let at = (p.runner.x, p.runner.z);
            let old_ahead = (at.0 + p.mind.heading.sin() * BOT_WALL_LOOK,
                at.1 + p.mind.heading.cos() * BOT_WALL_LOOK);
            let wall_ahead = !self.short && !self.layout().line_clear(at, old_ahead);
            let turn = wrap(want - p.mind.heading);
            let reversing = turn.abs() > BOT_REVERSAL && !urgent && !wall_ahead;
            if reversing && p.mind.swerve_at < 0.0 {
                let wait = self.bot_between(index, BOT_CARRY_ON[tier]);
                let mind = &mut self.players[index].mind;
                mind.swerve_at = now;
                mind.swerve_wait = wait;
            }
            let mind = &mut self.players[index].mind;
            if wall_ahead || !reversing && turn.abs() < 0.7 { mind.swerve_at = -1.0; }
            let carrying_on = reversing && now - mind.swerve_at < mind.swerve_wait;
            if !carrying_on {
                let step = BOT_TURN[tier] * if urgent { 2.0 } else { 1.0 } * dt.clamp(0.0, 0.1);
                mind.heading = if turn.abs() <= step { want }
                    else { wrap(mind.heading + step * turn.signum()) };
                // Somebody turning hard slows through the turn.
                let left = wrap(want - mind.heading).abs();
                if left > 0.5 { pace = (left / 2.0).cos().max(0.4); }
            }
        }
        let mind = &mut self.players[index].mind;
        mind.walking = true;
        mind.walked_at = now;
        let (x, z) = (mind.heading.sin(), mind.heading.cos());
        input.stick = Stick { x: x * push * pace, z: z * push * pace };
        input
    }
}
