//! The Crown Rift: a tug of war fought in the face-off circle, and the Surge
//! its capture gives a team's pets.
use super::*;

/// The first Rift opens this long after the draft.
pub const RIFT_FIRST: f32 = 300.0;
pub const RIFT_UNLOCK: f32 = DRAFT + RIFT_FIRST;
/// A captured Rift opens again this much later.
pub const RIFT_RETURN: f32 = 210.0;
/// 3v3 Snowdrift Rush Roaming Crown Hill (moving King of the Hill) cadence.
pub const SHORT_RIFT_FIRST: f32 = 150.0;
pub const SHORT_RIFT_RETURN: f32 = 150.0;
pub const SHORT_RIFT_SHIFT: f32 = 12.0;
const SHORT_RIFT_SPEED: f32 = 3.2;
pub const SHORT_RIFT_SPOTS: [(f32, f32); 5] = [
    (0.0, 0.0),
    (0.0, -7.5),
    (0.0, 7.5),
    (-8.5, 0.0),
    (8.5, 0.0),
];
pub const RIFT_WARNING: f32 = 30.0;
/// Warning countdown when a team fills Rift Shards to awaken the Rift (full 30 s warning).
pub const RIFT_SHARD_WARN: f32 = 30.0;
/// How near the centre a champion must stand to pull.
pub const RIFT_RADIUS: f32 = 9.0;
/// The marker runs from minus this (red has it) to plus this (blue has it).
pub const RIFT_MARKER: f32 = 100.0;
/// Pull a second for one to four champions in the circle.
pub const RIFT_PULL: [f32; 4] = [5.0, 8.0, 10.0, 11.0];
/// An empty circle lets the marker slide back to the middle this fast.
pub const RIFT_DRIFT: f32 = 4.0;
/// The team with fewer towers standing pulls this much harder.
pub const RIFT_TRAILING_PULL: f32 = 1.2;
/// Seconds of Surge for the first, the second and every later capture.
pub const SURGE_SECONDS: [f32; 3] = [60.0, 75.0, 90.0];
/// What a Surge multiplies a pet's health and damage by.
pub const SURGE_PET: f32 = 1.5;
/// Champions in an open circle stay Revealed this long after leaving it.
const RIFT_REVEAL: f32 = 0.5;

pub fn rift_pull(champions: usize) -> f32 {
    if champions == 0 { 0.0 } else { RIFT_PULL[champions.min(RIFT_PULL.len()) - 1] }
}
pub fn surge_seconds(earlier_captures: u8) -> f32 {
    SURGE_SECONDS[usize::from(earlier_captures).min(SURGE_SECONDS.len() - 1)]
}

/// One opening of the Rift, for the match reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiftRecord {
    /// Seconds into the match.
    pub opened: f32,
    pub captured: Option<f32>,
    pub team: Option<u8>,
    /// Both teams had a champion in the circle while it was open.
    pub contested: bool,
}

#[derive(Clone, Debug)]
pub(super) struct Rift {
    /// Match time of the next opening.
    pub(super) opens_at: f32,
    pub(super) open: bool,
    pub(super) warned: bool,
    pub(super) marker: f32,
    pub(super) captures: u8,
    pub(super) claims: [u8; 2],
    pub(super) surge: [f32; 2],
    /// Rift surge held back until the post-Rift Party Trial minigame finishes.
    pub(super) pending_surge: [f32; 2],
    pub(super) inside: [usize; 2],
    entered: [bool; 2],
    pub(super) records: Vec<RiftRecord>,
    /// Dynamic world position for 3v3 Rush's moving King of the Hill zone.
    pub(super) pos: (f32, f32),
    shift_timer: f32,
    shift_idx: usize,
}
impl Rift {
    pub(super) fn new(live: bool) -> Self {
        Self::new_at(live, RIFT_FIRST)
    }
    pub(super) fn new_at(live: bool, rift_first: f32) -> Self {
        Self { opens_at: if live { DRAFT + rift_first } else { f32::MAX }, open: false, warned: false,
            marker: 0.0, captures: 0, claims: [0; 2], surge: [0.0; 2], pending_surge: [0.0; 2],
            inside: [0; 2], entered: [false; 2], records: Vec::new(),
            pos: (0.0, 0.0), shift_timer: SHORT_RIFT_SHIFT, shift_idx: 0 }
    }
}

impl PetArena {
    /// Current world position of the Crown Rift (moving hill on 3v3 Rush, fixed layout pos elsewhere).
    pub(super) fn rift_pos(&self) -> (f32, f32) {
        if self.short && !self.duel() {
            self.rift.pos
        } else {
            self.layout().rift_pos
        }
    }
    /// The Rift is open, or will be within `lead` seconds.
    pub(super) fn rift_calls(&self, lead: f32) -> bool {
        self.rift.open || self.time >= self.rift.opens_at - lead
    }
    pub(super) fn surging(&self, team: u8) -> bool {
        team < 2 && self.rift.surge[usize::from(team)] > 0.0
    }
    fn rift_pullers(&self, team: u8) -> usize {
        let (rx, rz) = self.rift_pos();
        self.players.iter().filter(|p| p.team == team && p.in_play()
            && (p.runner.x - rx).hypot(p.runner.z - rz) <= RIFT_RADIUS
            && !p.effects.has(EffectKind::Stun) && !p.effects.has(EffectKind::Knock)
            && !p.effects.untouchable()).count()
    }
    pub(super) fn set_surge(&mut self, team: u8, on: bool) {
        let share = self.tuning.surge_pet;
        for m in self.minions.iter_mut().filter(|m| m.team == team && m.surged != on) {
            m.surged = on;
            if on {
                m.max_hp *= share;
                m.hp *= share;
            } else {
                m.max_hp /= share;
                m.hp = m.hp.min(m.max_hp);
            }
        }
    }
    /// Activates any Rift surge that was held while a post-Rift Party Trial ran.
    pub(super) fn release_pending_rift_surge(&mut self) {
        for team in 0..2u8 {
            let slot = usize::from(team);
            let pending = std::mem::take(&mut self.rift.pending_surge[slot]);
            if pending > 0.0 {
                self.rift.surge[slot] += pending;
                self.set_surge(team, true);
            }
        }
    }
    pub(super) fn capture_rift(&mut self, team: u8, events: &mut Vec<Value>) {
        let seconds = self.tuning.surge_seconds[usize::from(self.rift.captures)
            .min(SURGE_SECONDS.len() - 1)];
        let slot = usize::from(team);
        let rift = &mut self.rift;
        rift.captures = rift.captures.saturating_add(1);
        rift.claims[slot] = rift.claims[slot].saturating_add(1);
        rift.open = false;
        rift.warned = false;
        rift.marker = 0.0;
        rift.inside = [0; 2];
        rift.opens_at = if self.map.is_yule_valley() {
            f32::MAX
        } else if self.short {
            self.time + SHORT_RIFT_RETURN
        } else {
            self.time + self.tuning.rift_return
        };
        if self.short {
            rift.pos = (0.0, 0.0);
            rift.shift_timer = SHORT_RIFT_SHIFT;
            rift.shift_idx = 0;
        }
        if let Some(record) = rift.records.last_mut() {
            record.captured = Some(self.time - DRAFT);
            record.team = Some(team);
        }
        let capture = rift.captures;
        self.party_shards = [0, 0];
        let trial_scheduled = self.schedule_party_trial_after_rift(team, events);
        let surge = if trial_scheduled {
            self.rift.pending_surge[slot] += seconds;
            self.rift.pending_surge[slot]
        } else {
            self.rift.surge[slot] += seconds;
            self.set_surge(team, true);
            self.rift.surge[slot]
        };
        self.rift_reward(team, events);
        events.push(json!({"kind":"crownfall_rift_result","team":team,
            "surge":surge,"capture":capture,"after_trial":trial_scheduled}));
    }
    pub(super) fn step_rift(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 || self.duel() || self.time < DRAFT { return; }
        for team in 0..2u8 {
            let left = self.rift.surge[usize::from(team)];
            if left <= 0.0 { continue; }
            self.rift.surge[usize::from(team)] = (left - dt).max(0.0);
            if left <= dt {
                self.set_surge(team, false);
                events.push(json!({"kind":"crownfall_surge_over","team":team}));
            }
        }
        if !self.rift.open {
            if !self.rift.warned && self.time >= self.rift.opens_at - RIFT_WARNING {
                self.rift.warned = true;
                events.push(json!({"kind":"crownfall_rift_soon","seconds":RIFT_WARNING,
                    "first":self.rift.records.is_empty()}));
            }
            if self.time < self.rift.opens_at { return; }
            self.rift.open = true;
            self.rift.marker = 0.0;
            self.rift.entered = [false; 2];
            if self.short {
                let start = ((self.seed as usize).wrapping_add(usize::from(self.rift.captures)))
                    % SHORT_RIFT_SPOTS.len();
                let (sx, sz) = self.short_scale();
                let spot = SHORT_RIFT_SPOTS[start];
                self.rift.shift_idx = start;
                self.rift.pos = (spot.0 * sx, spot.1 * sz);
                self.rift.shift_timer = SHORT_RIFT_SHIFT;
            }
            self.rift.records.push(RiftRecord { opened: self.time - DRAFT, captured: None,
                team: None, contested: false });
            events.push(json!({"kind":"crownfall_rift_open"}));
        }
        if self.short {
            self.rift.shift_timer -= dt;
            if self.rift.shift_timer <= 0.0 {
                self.rift.shift_timer = SHORT_RIFT_SHIFT;
                self.rift.shift_idx = (self.rift.shift_idx + 1) % SHORT_RIFT_SPOTS.len();
            }
            let (sx, sz) = self.short_scale();
            let raw = SHORT_RIFT_SPOTS[self.rift.shift_idx];
            let target = (raw.0 * sx, raw.1 * sz);
            let dx = target.0 - self.rift.pos.0;
            let dz = target.1 - self.rift.pos.1;
            let dist = dx.hypot(dz);
            if dist > 0.05 {
                let step = (SHORT_RIFT_SPEED * dt).min(dist);
                self.rift.pos.0 += dx / dist * step;
                self.rift.pos.1 += dz / dist * step;
            }
        }
        let (rx, rz) = self.rift_pos();
        for p in self.players.iter_mut().filter(|p| p.in_play()
            && (p.runner.x - rx).hypot(p.runner.z - rz) <= RIFT_RADIUS) {
            p.effects.apply(Effect::timed(EffectKind::Reveal, RIFT_REVEAL));
            p.tally.rift_seconds += dt;
        }
        let inside = [0u8, 1].map(|team| self.rift_pullers(team));
        let towers = [0u8, 1].map(|team| self.towers.iter()
            .filter(|tower| tower.team == team && tower.hp > 0.0).count());
        let pull = [0usize, 1].map(|team| rift_pull(inside[team])
            * if towers[team] < towers[1 - team] { self.tuning.rift_trailing_pull } else { 1.0 });
        let rift = &mut self.rift;
        rift.inside = inside;
        for team in 0..2 { rift.entered[team] |= inside[team] > 0; }
        if rift.entered == [true; 2] {
            if let Some(record) = rift.records.last_mut() { record.contested = true; }
        }
        if inside == [0, 0] {
            let step = (RIFT_DRIFT * dt).min(rift.marker.abs());
            rift.marker -= rift.marker.signum() * step;
            return;
        }
        rift.marker = (rift.marker + (pull[0] - pull[1]) * dt).clamp(-RIFT_MARKER, RIFT_MARKER);
        if rift.marker.abs() >= RIFT_MARKER {
            let team = if rift.marker > 0.0 { 0 } else { 1 };
            self.capture_rift(team, events);
        }
    }
    pub(super) fn rift_view(&self) -> Value {
        let rift = &self.rift;
        let live = !self.duel() && (rift.open || rift.opens_at < f32::MAX);
        let (rx, rz) = self.rift_pos();
        json!({
            "live":live,
            "open":rift.open,
            "opens_in":if !live || rift.open { 0.0 } else { (rift.opens_at - self.time).max(0.0) },
            "x":rx,
            "z":rz,
            "marker":rift.marker,
            "marker_max":RIFT_MARKER,
            "inside":rift.inside,
            "radius":RIFT_RADIUS,
            "surge":rift.surge,
            "pending_surge":rift.pending_surge,
            "claims":rift.claims,
            "captures":rift.captures,
        })
    }
}
