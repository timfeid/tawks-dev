//! What each team can see: sight radii, snow piles, Reveal and Beacons.
use super::*;

pub const CHAMPION_SIGHT: f32 = 15.5;
pub const PET_SIGHT_RADIUS: f32 = 9.0;
pub const STRUCTURE_SIGHT: f32 = 12.5;
pub const BEACON_SIGHT: f32 = 10.5;
pub const PILE_RADIUS: f32 = 3.6;
/// An enemy this near sees a champion inside a snow pile.
pub const PILE_REVEAL_RANGE: f32 = 3.0;
/// A pet fighting a champion that goes out of its sight in a snow pile
/// keeps after it for this long, then loses track.
pub const PET_LOSE_TRACK: f32 = 2.0;
/// A champion that hits a lane pet from inside a snow pile is attacked by
/// that pet and by its allies this near it, from up to the reach, for as
/// long as acting reveals. The reach covers the longest basic attack.
pub const PILE_CALL_RANGE: f32 = 7.0;
pub const PILE_ANSWER_REACH: f32 = 7.5;

pub const BEACON_START: u8 = 0;
pub const BEACON_MAX_CHARGES: u8 = 2;
pub const BEACON_RECHARGE: f32 = 60.0;
pub const BEACON_REACH: f32 = 5.0;
pub const BEACON_CAST: f32 = 0.25;
pub const BEACON_SECONDS: f32 = 75.0;
pub const BEACON_HITS: u8 = 3;
/// How many Beacons one champion may have out.
pub const BEACON_LIMIT: usize = 2;
/// The cast slot that places a Beacon.
pub const BEACON_SLOT: u8 = 4;
/// Dedicated Alt+Right-Click summon movement order slot (moves controllable clones/shadows/pets
/// without consuming or accidentally triggering the champion's R ultimate).
pub const SUMMON_CMD_SLOT: u8 = 5;

#[derive(Clone, Debug)]
pub(super) struct Beacon {
    pub(super) id: u32,
    pub(super) team: u8,
    pub(super) owner: u8,
    pub(super) x: f32,
    pub(super) z: f32,
    pub(super) left: f32,
    pub(super) hits: u8,
    /// Seconds until it is planted and starts to see.
    pub(super) planting: f32,
    /// The enemy champions in its sight, by their place in the roster.
    pub(super) sees: u16,
}

impl PetArena {
    fn sees(&self, from: (f32, f32), radius: f32, at: (f32, f32)) -> bool {
        let dx = from.0 - at.0;
        let dz = from.1 - at.1;
        if dx * dx + dz * dz >= radius * radius || !self.layout().vision_clear(from, at) {
            return false;
        }
        // Player-created Thicket bushes also block line of sight from outside to behind them.
        for zone in &self.zones {
            if zone.kind != ZoneKind::Thicket {
                continue;
            }
            let r2 = zone.radius * zone.radius;
            let d_from2 = (from.0 - zone.x).powi(2) + (from.1 - zone.z).powi(2);
            let d_at2 = (at.0 - zone.x).powi(2) + (at.1 - zone.z).powi(2);
            if d_from2 < r2 || d_at2 < r2 {
                continue;
            }
            if gap_to_segment(from, at, (zone.x, zone.z)) < zone.radius {
                return false;
            }
        }
        true
    }
    pub(super) fn hidden_from(&self, observer: usize, target: usize) -> bool {
        self.hidden_from_team(self.players[observer].team, target)
    }
    /// Whether a team has no sight of a champion. Its own side always sees
    /// it, and a revealed champion is seen wherever it stands.
    pub(super) fn hidden_from_team(&self, team: u8, target: usize) -> bool {
        let b = &self.players[target];
        if b.team == team || b.effects.has(EffectKind::Reveal) {
            return false;
        }
        if b.champ == SLEETJAW && b.kit.ink_camo {
            let spotted_close = self.players.iter().any(|ally| ally.team == team && ally.in_play()
                && (ally.runner.x - b.runner.x).hypot(ally.runner.z - b.runner.z) < 4.5);
            if !spotted_close {
                return true;
            }
        }
        !self.champion_spot_seen_by_team(team, b.runner.x, b.runner.z)
    }
    /// Whether a team would see a champion standing at a point: in the
    /// open, anything of the team's that has sight of it; in a snow pile,
    /// only a champion of the team in the same pile or close by, or a
    /// Beacon of the team's standing in that pile.
    pub(super) fn champion_spot_seen_by_team(&self, team: u8, x: f32, z: f32) -> bool {
        let Some(pile) = self.pile_at(x, z) else {
            return self.point_visible_to_team(team, x, z);
        };
        let sight = self.champion_sight_radius();
        self.players.iter().any(|ally| ally.team == team && ally.respawn <= 0.0 && !ally.busy
            && self.sees((ally.runner.x, ally.runner.z), sight, (x, z))
            && (self.pile_at(ally.runner.x, ally.runner.z) == Some(pile)
                || (ally.runner.x - x).hypot(ally.runner.z - z) < PILE_REVEAL_RANGE))
            || self.beacons.iter().any(|beacon| beacon.team == team
                && beacon.planting <= 0.0 && self.pile_at(beacon.x, beacon.z) == Some(pile)
                && self.sees((beacon.x, beacon.z), BEACON_SIGHT, (x, z)))
    }
    pub(super) fn point_visible_to_team(&self, team: u8, x: f32, z: f32) -> bool {
        let at = (x, z);
        // Frostmole R (Global Whiteout Blackout): strips shared minion/tower/beacon sight and
        // shrinks enemy champion sight radius down to a tight 6.5-unit lantern ring!
        if self.blackouts.iter().any(|&(_, caster_team, left, _)| left > 0.0 && caster_team != team) {
            return self.players.iter().any(|p| p.team == team && p.respawn <= 0.0 && !p.busy
                && self.sees((p.runner.x, p.runner.z), 6.5, at));
        }
        let sight = self.champion_sight_radius();
        self.players.iter().any(|p| p.team == team && p.respawn <= 0.0 && !p.busy
            && self.sees((p.runner.x, p.runner.z), sight, at))
            || self.minions.iter().any(|m| m.team == team && m.hp > 0.0
                && self.sees((m.x, m.z), PET_SIGHT_RADIUS, at))
            || self.towers.iter().any(|t| t.team == team && t.hp > 0.0
                && self.sees((t.x, t.z), STRUCTURE_SIGHT, at))
            || self.sees(self.layout().crowns[team as usize], STRUCTURE_SIGHT, at)
            || self.beacons.iter().any(|b| b.team == team && b.planting <= 0.0
                && self.sees((b.x, b.z), BEACON_SIGHT, at))
            || self.seed_traps.iter().any(|trap| trap.champ == 9
                && self.players[trap.owner].team == team
                && self.sees((trap.x, trap.z), MYCELIUM_SIGHT, at))
    }
    /// Attacking or casting from inside a snow pile gives the champion away.
    pub(super) fn reveal_actor(&mut self, index: usize) {
        if self.players[index].champ == SLEETJAW {
            self.players[index].kit.ink_camo = false;
            self.players[index].kit.ink_puddle_time = 0.0;
        }
        let p = &self.players[index];
        if self.kind == 1 && self.pile_at(p.runner.x, p.runner.z).is_some() {
            self.players[index].effects.apply(Effect::timed(EffectKind::Reveal, REVEAL_ON_ACT));
        }
    }
    /// Plants a Beacon at a point, pulled in to the champion's reach. The
    /// oldest of a champion's Beacons goes when a third is placed.
    pub(super) fn place_beacon(&mut self, index: usize, x: f32, z: f32,
        events: &mut Vec<Value>) -> bool {
        let p = &self.players[index];
        let ready = if self.time < DRAFT { p.respawn <= 0.0 && !p.busy } else { p.in_play() };
        if self.kind != 1 || !ready || p.beacon_charges == 0
            || p.effects.cannot_cast() || !x.is_finite() || !z.is_finite() {
            return false;
        }
        let (dx, dz) = (x - p.runner.x, z - p.runner.z);
        let gap = dx.hypot(dz);
        let scale = if gap > BEACON_REACH { BEACON_REACH / gap } else { 1.0 };
        let mut at = (p.runner.x + dx * scale, p.runner.z + dz * scale);
        let layout = self.layout();
        if layout.kind == MapKind::Summit {
            at = summit_clamp_bounds_inset(at.0, at.1, 1.0);
        } else if layout.kind == MapKind::Yuletide {
            at = yule_clamp_hex_bounds_inset(at.0, at.1, 1.0);
        } else if layout.kind == MapKind::CrownTrain {
            at = (
                at.0.clamp(-(TRAIN_HALF_X - 1.0), TRAIN_HALF_X - 1.0),
                at.1.clamp(-(TRAIN_HALF_Z - 1.0), TRAIN_HALF_Z - 1.0),
            );
        } else if layout.short {
            let (hx, hz) = (self.short_half_length(), self.short_half_width());
            at = (
                at.0.clamp(-(hx - 1.0), hx - 1.0),
                at.1.clamp(-(hz - 1.0), hz - 1.0),
            );
        } else {
            let radius = at.0.hypot(at.1);
            if radius > ARENA_RADIUS - 1.0 {
                at = (at.0 * (ARENA_RADIUS - 1.0) / radius, at.1 * (ARENA_RADIUS - 1.0) / radius);
            }
        }
        if layout.in_wall(at.0, at.1, 0.0) { at = layout.walk_target(at); }
        let (seat, team) = (p.seat, p.team);
        let out = self.beacons.iter().filter(|beacon| beacon.owner == seat).count();
        if out >= BEACON_LIMIT {
            if let Some(oldest) = self.beacons.iter().position(|beacon| beacon.owner == seat) {
                self.beacons.remove(oldest);
            }
        }
        let id = self.next_beacon_id;
        self.next_beacon_id = self.next_beacon_id.wrapping_add(1);
        self.beacons.push(Beacon { id, team, owner: seat, x: at.0, z: at.1,
            left: BEACON_SECONDS, hits: BEACON_HITS, planting: BEACON_CAST, sees: 0 });
        let p = &mut self.players[index];
        p.beacon_charges -= 1;
        if p.beacon_charges == 0 {
            for slot in &mut p.items {
                if usize::from(*slot) == SIGHT_BEACON + 1 {
                    *slot = 0;
                }
            }
        }
        p.recall = 0.0;
        self.reveal_actor(index);
        events.push(json!({"kind":"crownfall_beacon","seat":seat,"team":team,"id":id,
            "x":at.0,"z":at.1}));
        true
    }
    /// One basic attack on a Beacon. The champion who breaks it is paid.
    pub(super) fn hit_beacon(&mut self, id: u32, by: usize, events: &mut Vec<Value>) {
        let Some(at) = self.beacons.iter().position(|beacon| beacon.id == id) else { return };
        let beacon = &mut self.beacons[at];
        beacon.hits = beacon.hits.saturating_sub(1);
        let (x, z, hits, team) = (beacon.x, beacon.z, beacon.hits, beacon.team);
        if hits == 0 {
            self.beacons.remove(at);
            self.players[by].earn(BEACON_GOLD);
        }
        events.push(json!({"kind":"crownfall_beacon_hit","seat":self.players[by].seat,
            "id":id,"team":team,"hits":hits,"gold":if hits == 0 { BEACON_GOLD } else { 0 },
            "x":x,"z":z}));
    }
    pub(super) fn step_beacons(&mut self, dt: f32) {
        if self.kind != 1 { return; }
        for beacon in &mut self.beacons {
            beacon.left -= dt;
            beacon.planting = (beacon.planting - dt).max(0.0);
        }
        self.beacons.retain(|beacon| beacon.left > 0.0);
        let players = &mut self.players;
        for beacon in self.beacons.iter_mut().filter(|beacon| beacon.planting <= 0.0) {
            let mut sees = 0u16;
            for (index, p) in players.iter().enumerate().take(16) {
                if p.team != beacon.team && p.in_play()
                    && (p.runner.x - beacon.x).hypot(p.runner.z - beacon.z) < BEACON_SIGHT {
                    sees |= 1 << index;
                }
            }
            let fresh = (sees & !beacon.sees).count_ones() as u16;
            beacon.sees = sees;
            if fresh > 0 {
                if let Some(owner) = players.iter_mut().find(|p| p.seat == beacon.owner) {
                    owner.tally.spotted += fresh;
                }
            }
        }
        // Beacons are purchased as Sight Beacon items in an inventory slot rather than
        // auto-recharging for free into bushes.
        for p in self.players.iter_mut() {
            p.beacon_timer = 0.0;
        }
    }
}
