//! Signature Snowdrift MOBA mechanics:
//! 1. Fresh Snow Tracks (fog-of-war & stealth counterplay)
//! 2. Live Summit / Arena Weather & Freeze-Thaw Cycles
//! 3. Elemental & Environmental Reactions (Melt, Chain Zap, Brittle Shatter, Ignite, Wall Shatter)
//! 4. Skillshot Wall-Ricochet & Projectile Deflect / Parry
//! 5. Level 6 / 11 / 16 Kit Augments (2-choice evolutions)
use super::*;

// ---------------------------------------------------------------------------
// 1. FRESH SNOW TRACKS
// ---------------------------------------------------------------------------

/// Minimum distance moved before dropping a new footprint in the snow.
pub const TRACK_STEP: f32 = 1.65;
pub const TRACK_MAX_COUNT: usize = 160;
pub const TRACK_LIFE_CLEAR: f32 = 4.5;
pub const TRACK_LIFE_FREEZE: f32 = 6.5;
pub const TRACK_LIFE_WHITEOUT: f32 = 2.2;
pub const TRACK_LIFE_THAW: f32 = 3.8;

#[derive(Clone, Copy, Debug)]
pub(super) struct SnowTrack {
    pub(super) x: f32,
    pub(super) z: f32,
    pub(super) yaw: f32,
    pub(super) team: u8,
    pub(super) left: f32,
    pub(super) total: f32,
    /// True when made while hidden in a snow pile or veiled/stealthed.
    pub(super) stealth: bool,
}

// ---------------------------------------------------------------------------
// 2. LIVE WEATHER / FREEZE-THAW CYCLES
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeatherKind {
    Clear,
    DeepFreeze,
    Whiteout,
    Thaw,
}

impl WeatherKind {
    pub fn code(self) -> &'static str {
        match self {
            WeatherKind::Clear => "clear",
            WeatherKind::DeepFreeze => "deep_freeze",
            WeatherKind::Whiteout => "whiteout",
            WeatherKind::Thaw => "thaw",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            WeatherKind::Clear => "Clear Skies",
            WeatherKind::DeepFreeze => "Deep Freeze",
            WeatherKind::Whiteout => "Whiteout Flurry",
            WeatherKind::Thaw => "Spring Thaw",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            WeatherKind::Clear => "Standard Summit conditions.",
            WeatherKind::DeepFreeze => "River freezes fast (+18% glide), ice walls last +30%, snow tracks hold longer.",
            WeatherKind::Whiteout => "Sight narrows (-18%), cross-wind bends shots, tracks fade fast.",
            WeatherKind::Thaw => "River currents surge (+24% speed, +25% regen on river).",
        }
    }
}

pub const WEATHER_FORECAST_SECONDS: f32 = 10.0;
pub const WEATHER_WHITEOUT_SIGHT_SCALE: f32 = 0.82;
pub const WEATHER_FREEZE_WALL_SCALE: f32 = 1.30;
pub const WEATHER_FREEZE_GLIDE_HASTE: f32 = 0.18;
pub const WEATHER_THAW_RIVER_HASTE: f32 = 0.24;
pub const WEATHER_THAW_REGEN_BONUS: f32 = 0.25;
pub const WEATHER_WIND_SHOT_DRIFT: f32 = 0.45;
pub const WEATHER_WIND_MOVE_BONUS: f32 = 0.04;

#[derive(Clone, Copy, Debug)]
pub(super) struct WeatherState {
    pub(super) kind: WeatherKind,
    pub(super) next: WeatherKind,
    pub(super) left: f32,
    pub(super) total: f32,
    pub(super) cycle: u32,
    pub(super) forecast_sent: bool,
    pub(super) wind: (f32, f32),
}

impl WeatherState {
    pub(super) fn new(seed: u64, short: bool) -> Self {
        let initial_clear = if short { 55.0 } else { 95.0 };
        let next = Self::pick_storm(seed, 0);
        Self {
            kind: WeatherKind::Clear,
            next,
            left: initial_clear,
            total: initial_clear,
            cycle: 0,
            forecast_sent: false,
            wind: (0.0, 0.0),
        }
    }
    fn pick_storm(seed: u64, cycle: u32) -> WeatherKind {
        let order = [WeatherKind::DeepFreeze, WeatherKind::Whiteout, WeatherKind::Thaw];
        let start = (seed as usize) % order.len();
        order[(start + cycle as usize) % order.len()]
    }
    fn duration_for(kind: WeatherKind, short: bool) -> f32 {
        match (kind, short) {
            (WeatherKind::Clear, true) => 45.0,
            (WeatherKind::Clear, false) => 75.0,
            (WeatherKind::DeepFreeze, true) => 30.0,
            (WeatherKind::DeepFreeze, false) => 45.0,
            (WeatherKind::Whiteout, true) => 28.0,
            (WeatherKind::Whiteout, false) => 40.0,
            (WeatherKind::Thaw, true) => 30.0,
            (WeatherKind::Thaw, false) => 45.0,
        }
    }
    fn wind_for(seed: u64, cycle: u32) -> (f32, f32) {
        let h = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(u64::from(cycle).wrapping_mul(0xBF58_476D_1CE4_E5B9));
        let angle = ((h >> 24) as f32 / (1u64 << 24) as f32) * std::f32::consts::TAU;
        (angle.sin(), angle.cos())
    }
    pub(super) fn track_life(self) -> f32 {
        match self.kind {
            WeatherKind::Clear => TRACK_LIFE_CLEAR,
            WeatherKind::DeepFreeze => TRACK_LIFE_FREEZE,
            WeatherKind::Whiteout => TRACK_LIFE_WHITEOUT,
            WeatherKind::Thaw => TRACK_LIFE_THAW,
        }
    }
}

// ---------------------------------------------------------------------------
// 3. ELEMENTAL & ENVIRONMENTAL REACTIONS
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Frost,
    Fire,
    Water,
    Electric,
    Venom,
}

impl Element {
    pub fn code(self) -> &'static str {
        match self {
            Element::Frost => "frost",
            Element::Fire => "fire",
            Element::Water => "water",
            Element::Electric => "electric",
            Element::Venom => "venom",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionKind {
    /// Frost + Fire: Thermal Melt burst + Armor/MR shred.
    Melt,
    /// Water + Electric: Conductive Chain Zap arcing to nearby enemies.
    ChainZap,
    /// Frost + Venom: Brittle Shatter physical crunch + slow.
    Brittle,
    /// Fire + Venom: Volatile Ignite AoE blast.
    Ignite,
    /// Knockback into player/frozen wall: Ice Shatter AoE + extra stun.
    WallShatter,
}

impl ReactionKind {
    pub fn code(self) -> &'static str {
        match self {
            ReactionKind::Melt => "melt",
            ReactionKind::ChainZap => "chain_zap",
            ReactionKind::Brittle => "brittle",
            ReactionKind::Ignite => "ignite",
            ReactionKind::WallShatter => "wall_shatter",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ReactionKind::Melt => "MELT!",
            ReactionKind::ChainZap => "CHAIN ZAP!",
            ReactionKind::Brittle => "SHATTER!",
            ReactionKind::Ignite => "IGNITE!",
            ReactionKind::WallShatter => "WALL SHATTER!",
        }
    }
}

pub const ELEMENT_PRIME_SECONDS: f32 = 4.5;
pub const REACTION_ICD_SECONDS: f32 = 3.5;

/// Primary elemental affinity of a champion's kit (if any).
pub fn champion_element(champ: usize) -> Option<Element> {
    match champ % CHAMPIONS.len() {
        6 | BOREALIS | RIMEBULL | CRAGBEAVER | TUSKRAM | SOOTBARREL => Some(Element::Frost),
        0 | 7 | CINDERCLAW | SOOTWHISKER | KETTLESHELL => Some(Element::Fire),
        4 | 8 | HOOKBILL | MIRETOAD | SPITJET | PUFFGUARD | AXLBLOOM => Some(Element::Water),
        2 | 5 | VESPERWING | ECHOJAY | SNAPCLAW | QUIRKYBILL => Some(Element::Electric),
        9 | HONEYGRIT | FLICKERFANG | GOSSAMER => Some(Element::Venom),
        _ => None,
    }
}

pub fn reaction_for(a: Element, b: Element) -> Option<ReactionKind> {
    use Element::*;
    match (a, b) {
        (Frost, Fire) | (Fire, Frost) => Some(ReactionKind::Melt),
        (Water, Electric) | (Electric, Water) => Some(ReactionKind::ChainZap),
        (Frost, Venom) | (Venom, Frost) => Some(ReactionKind::Brittle),
        (Fire, Venom) | (Venom, Fire) => Some(ReactionKind::Ignite),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 4. WALL-RICOCHET & PROJECTILE DEFLECT / PARRY
// ---------------------------------------------------------------------------

pub const RICOCHET_DAMAGE_BONUS: f32 = 1.15;
pub const RICOCHET_BONUS_RANGE: f32 = 2.5;
pub const DEFLECT_WINDOW: f32 = 0.60;
pub const DEFLECT_AUGMENT_WINDOW: f32 = 0.65;
pub const DEFLECT_AUGMENT_ICD: f32 = 6.0;
pub const DEFLECT_SPEED_SCALE: f32 = 1.18;

/// Inherent trick-shot linear skillshots that ricochet once off walls.
pub fn skillshot_has_ricochet(champ: usize, slot: u8, has_bank_shot: bool) -> bool {
    if slot >= 4 {
        return false;
    }
    if has_bank_shot {
        return true;
    }
    slot == 0
        && matches!(
            champ % CHAMPIONS.len(),
            0 | 2 | 5 | 6 | FLINTFINCH | KESTREL | ECHOJAY | SOOTBARREL | SPITJET | PEBBLEPOP
        )
}

/// Inherent guard/shield casts that open a crisp Projectile Deflect parry window.
pub fn cast_opens_deflect(champ: usize, slot: usize) -> bool {
    matches!(
        (champ % CHAMPIONS.len(), slot),
        (3, 1)
            | (4, 2)
            | (HOOKBILL, 1)
            | (IRONPAW, 1)
            | (RIMEBULL, 2)
            | (PUFFGUARD, 1)
            | (BUNKERCRAB, 2)
            | (CHINCHIME, 1)
            | (AXLBLOOM, 1)
    )
}

// ---------------------------------------------------------------------------
// 5. LEVEL 6 / 11 / 16 KIT AUGMENTS (2-CHOICE EVOLUTIONS)
// ---------------------------------------------------------------------------

pub const AUGMENT_LEVELS: [u8; 3] = [6, 11, 16];

#[derive(Clone, Copy, Debug)]
pub struct AugmentSpec {
    pub tier: u8,
    pub choice: u8,
    pub level: u8,
    pub code: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
}

pub const AUGMENTS: [[AugmentSpec; 2]; 3] = [
    [
        AugmentSpec {
            tier: 0,
            choice: 0,
            level: 6,
            code: "bank_shot",
            name: "Bank Shot",
            desc: "Linear skillshots bounce 1x off walls for +15% Trick-Shot damage and +2.5 range.",
        },
        AugmentSpec {
            tier: 0,
            choice: 1,
            level: 6,
            code: "frostbite_edge",
            name: "Frostbite Edge",
            desc: "Ability hits prime Frost for Elemental Reactions and chill foes by 15% for 1.2 s.",
        },
    ],
    [
        AugmentSpec {
            tier: 1,
            choice: 0,
            level: 11,
            code: "snowstep_mirage",
            name: "Snowstep Mirage",
            desc: "Dashing or blinking grants +20% Haste (1.5 s) and a Frost Shield (4 s CD).",
        },
        AugmentSpec {
            tier: 1,
            choice: 1,
            level: 11,
            code: "relentless_hunt",
            name: "Relentless Hunt",
            desc: "Takedowns refund 35% of basic ability cooldowns and grant +25% Haste (2.5 s).",
        },
    ],
    [
        AugmentSpec {
            tier: 2,
            choice: 0,
            level: 16,
            code: "deflectors_stance",
            name: "Deflector's Stance",
            desc: "Casting W or E opens a 0.55 s Projectile Deflect window to reflect enemy shots (6 s CD).",
        },
        AugmentSpec {
            tier: 2,
            choice: 1,
            level: 16,
            code: "apex_executioner",
            name: "Apex Executioner",
            desc: "Deal +10% bonus damage to foes below 45% HP and gain +0.6 basic attack range.",
        },
    ],
];

pub const AUGMENT_MIRAGE_ICD: f32 = 4.0;
pub const AUGMENT_EXECUTE_THRESHOLD: f32 = 0.45;
pub const AUGMENT_EXECUTE_BONUS: f32 = 1.10;
pub const AUGMENT_APEX_RANGE: f32 = 0.6;

impl Fighter {
    pub(super) fn has_augment(&self, tier: usize, choice: u8) -> bool {
        tier < 3 && self.augments[tier] == Some(choice)
    }
    pub(super) fn pending_augment_tier(&self) -> Option<usize> {
        let level = if self.preview { self.level.max(PREVIEW_LEVEL) } else { self.level };
        (0..3).find(|&tier| level >= AUGMENT_LEVELS[tier] && self.augments[tier].is_none())
    }
}

impl PetArena {
    /// Current champion sight radius, factoring in Whiteout Flurry weather.
    pub(super) fn champion_sight_radius(&self) -> f32 {
        if self.kind == 1 && self.time >= DRAFT && self.weather.kind == WeatherKind::Whiteout {
            CHAMPION_SIGHT * WEATHER_WHITEOUT_SIGHT_SCALE
        } else {
            CHAMPION_SIGHT
        }
    }

    /// True if `(x, z)` is on the river / stream / rift pond.
    pub(super) fn on_water_or_stream(&self, x: f32, z: f32) -> bool {
        if self.short {
            return false;
        }
        let layout = self.layout();
        layout.on_stream(x, z)
            || match self.map {
                MapKind::Yuletide => super::map::yule_on_rift_pond(x, z),
                MapKind::Summit => super::map::summit_on_rift_pond(x, z),
                MapKind::Clash | MapKind::Rush | MapKind::CrownTrain => false,
            }
    }

    /// Advances live Summit / Arena weather cycles and emits forecast / shift events.
    pub(super) fn step_weather(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 || self.time < DRAFT {
            return;
        }
        self.weather.left -= dt;
        if !self.weather.forecast_sent && self.weather.left <= WEATHER_FORECAST_SECONDS {
            self.weather.forecast_sent = true;
            events.push(json!({
                "kind": "crownfall_weather",
                "phase": "forecast",
                "weather": self.weather.kind.code(),
                "next": self.weather.next.code(),
                "next_label": self.weather.next.label(),
                "seconds": self.weather.left.max(0.0),
            }));
        }
        if self.weather.left > 0.0 {
            return;
        }
        let next_kind = self.weather.next;
        let next_cycle = if next_kind == WeatherKind::Clear {
            self.weather.cycle + 1
        } else {
            self.weather.cycle
        };
        let upcoming = if next_kind == WeatherKind::Clear {
            WeatherState::pick_storm(self.seed, next_cycle)
        } else {
            WeatherKind::Clear
        };
        let dur = WeatherState::duration_for(next_kind, self.short);
        let wind = if next_kind == WeatherKind::Whiteout {
            WeatherState::wind_for(self.seed, next_cycle)
        } else {
            (0.0, 0.0)
        };
        self.weather = WeatherState {
            kind: next_kind,
            next: upcoming,
            left: dur,
            total: dur,
            cycle: next_cycle,
            forecast_sent: false,
            wind,
        };
        events.push(json!({
            "kind": "crownfall_weather",
            "phase": "active",
            "weather": self.weather.kind.code(),
            "label": self.weather.kind.label(),
            "hint": self.weather.kind.hint(),
            "next": self.weather.next.code(),
            "seconds": self.weather.total,
            "wind_x": self.weather.wind.0,
            "wind_z": self.weather.wind.1,
        }));
    }

    /// Drops fading pawprints in the snow as champions move and ages existing tracks.
    pub(super) fn step_tracks(&mut self, dt: f32) {
        if self.kind != 1 || self.time < DRAFT {
            return;
        }
        for track in &mut self.tracks {
            track.left -= dt;
        }
        self.tracks.retain(|track| track.left > 0.0);
        let life = self.weather.track_life();
        let layout = self.layout();
        for index in 0..self.players.len() {
            let p = &self.players[index];
            if !p.in_play() || p.kit.travel.is_some() {
                continue;
            }
            let at = (p.runner.x, p.runner.z);
            if layout.at_hut(p.team, at.0, at.1) {
                self.players[index].track_last = Some(at);
                continue;
            }
            let prev = self.players[index].track_last.unwrap_or(at);
            let (dx, dz) = (at.0 - prev.0, at.1 - prev.1);
            let moved = dx.hypot(dz);
            if moved < TRACK_STEP {
                if self.players[index].track_last.is_none() {
                    self.players[index].track_last = Some(at);
                }
                continue;
            }
            let yaw = dx.atan2(dz);
            let stealth = self.pile_at(at.0, at.1).is_some()
                || self.players[index].kit.veiled > 0.0;
            let team = self.players[index].team;
            self.players[index].track_last = Some(at);
            if self.tracks.len() >= TRACK_MAX_COUNT {
                self.tracks.remove(0);
            }
            self.tracks.push(SnowTrack {
                x: at.0,
                z: at.1,
                yaw,
                team,
                left: life,
                total: life,
                stealth,
            });
        }
    }

    /// Primes an element on `victim` or detonates an Elemental Reaction if primed with a partner element.
    pub(super) fn apply_element_hit(
        &mut self,
        from: usize,
        to: usize,
        element: Element,
        events: &mut Vec<Value>,
    ) {
        if self.kind != 1 || !self.can_be_hit(to) || self.players[to].effects.untouchable() {
            return;
        }
        if self.players[from].team == self.players[to].team {
            return;
        }
        let now = self.time;
        let current = self.players[to]
            .element_prime
            .filter(|&(_, until, _)| until > now);
        if let Some((primed, _, _)) = current {
            if let Some(reaction) = reaction_for(primed, element) {
                if now >= self.players[to].reaction_ready_at {
                    self.players[to].element_prime = None;
                    self.players[to].reaction_ready_at = now + REACTION_ICD_SECONDS;
                    self.trigger_reaction(from, to, reaction, events);
                    return;
                }
            }
        }
        let seat = self.players[from].seat;
        self.players[to].element_prime = Some((element, now + ELEMENT_PRIME_SECONDS, seat));
    }

    /// Triggers an Elemental or Environmental Reaction on `to`, credited to `from`.
    pub(super) fn trigger_reaction(
        &mut self,
        from: usize,
        to: usize,
        reaction: ReactionKind,
        events: &mut Vec<Value>,
    ) {
        if !self.can_be_hit(to) {
            return;
        }
        let level = f32::from(self.players[from].level.max(1));
        let from_seat = self.players[from].seat;
        let from_team = self.players[from].team;
        let victim_seat = self.players[to].seat;
        let at = (self.players[to].runner.x, self.players[to].runner.z);
        let mut arcs: Vec<(f32, f32)> = Vec::new();
        let dmg = match reaction {
            ReactionKind::Melt => {
                let d = 40.0 + 5.0 * level;
                self.passive_hit(from, to, d, DamageType::Magic, events);
                if self.players[to].in_play() {
                    self.players[to].effects.apply(Effect::new(
                        EffectKind::Shred,
                        Some(from_seat),
                        TAG_PASSIVE,
                        3.0,
                        12.0,
                    ));
                }
                d
            }
            ReactionKind::ChainZap => {
                let d = 35.0 + 4.5 * level;
                self.passive_hit(from, to, d, DamageType::Magic, events);
                if self.players[to].in_play() {
                    self.apply_control(
                        to,
                        Some(from),
                        TAG_PASSIVE,
                        Control { kind: EffectKind::Slow, seconds: 1.0, strength: 0.30 },
                        (0.0, 0.0),
                        events,
                    );
                }
                let mut nearby: Vec<(usize, f32, (f32, f32))> = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| {
                        *i != to
                            && p.team != from_team
                            && p.in_play()
                            && !p.effects.untouchable()
                    })
                    .map(|(i, p)| {
                        let pos = (p.runner.x, p.runner.z);
                        (i, (pos.0 - at.0).hypot(pos.1 - at.1), pos)
                    })
                    .filter(|(_, dist, _)| *dist <= 4.5)
                    .collect();
                nearby.sort_by(|a, b| a.1.total_cmp(&b.1));
                for (other, _, pos) in nearby.into_iter().take(2) {
                    arcs.push(pos);
                    self.passive_hit(from, other, d * 0.75, DamageType::Magic, events);
                }
                d
            }
            ReactionKind::Brittle => {
                let d = 38.0 + 5.0 * level;
                self.passive_hit(from, to, d, DamageType::Physical, events);
                if self.players[to].in_play() {
                    self.apply_control(
                        to,
                        Some(from),
                        TAG_PASSIVE,
                        Control { kind: EffectKind::Slow, seconds: 1.5, strength: 0.35 },
                        (0.0, 0.0),
                        events,
                    );
                }
                d
            }
            ReactionKind::Ignite => {
                let d = 36.0 + 4.5 * level;
                for target in self.champions_near(from_team, true, at, 2.8) {
                    self.passive_hit(from, target, d, DamageType::Magic, events);
                }
                d
            }
            ReactionKind::WallShatter => {
                let d = 40.0 + 5.0 * level;
                for target in self.champions_near(from_team, true, at, 2.8) {
                    self.passive_hit(from, target, d, DamageType::Magic, events);
                }
                if self.players[to].in_play() {
                    self.apply_control(
                        to,
                        Some(from),
                        TAG_PASSIVE,
                        Control { kind: EffectKind::Stun, seconds: 0.45, strength: 0.0 },
                        (0.0, 0.0),
                        events,
                    );
                }
                d
            }
        };
        events.push(json!({
            "kind": "crownfall_reaction",
            "reaction": reaction.code(),
            "label": reaction.label(),
            "seat": from_seat,
            "victim": victim_seat,
            "x": at.0,
            "z": at.1,
            "damage": dmg,
            "arcs": arcs.into_iter().map(|(ax, az)| json!([ax, az])).collect::<Vec<_>>(),
        }));
    }

    /// Outward surface normal for wall ricochet at `(x, z)` coming from `(prev_x, prev_z)`.
    pub(super) fn wall_bounce_normal(
        &self,
        team: u8,
        prev: (f32, f32),
        at: (f32, f32),
    ) -> (f32, f32) {
        // Check player walls first.
        for wall in &self.walls {
            if wall.team != team && wall.left > 0.0
                && gap_to_segment((wall.x0, wall.z0), (wall.x1, wall.z1), at)
                    <= wall.half_thick + 0.35
            {
                let (wx, wz) = (wall.x1 - wall.x0, wall.z1 - wall.z0);
                let len = wx.hypot(wz).max(0.001);
                let (mut nx, mut nz) = (-wz / len, wx / len);
                let (dx, dz) = (prev.0 - at.0, prev.1 - at.1);
                if nx * dx + nz * dz < 0.0 {
                    nx = -nx;
                    nz = -nz;
                }
                return (nx, nz);
            }
        }
        // Finite-difference gradient of map wall_overlap (works for both AABB and rotated OBB walls).
        let layout = self.layout();
        let eps = 0.25;
        let gx = layout.wall_overlap(at.0 - eps, at.1, 0.35)
            - layout.wall_overlap(at.0 + eps, at.1, 0.35);
        let gz = layout.wall_overlap(at.0, at.1 - eps, 0.35)
            - layout.wall_overlap(at.0, at.1 + eps, 0.35);
        let len = gx.hypot(gz);
        if len > 1.0e-4 {
            let (mut nx, mut nz) = (gx / len, gz / len);
            let (dx, dz) = (prev.0 - at.0, prev.1 - at.1);
            if nx * dx + nz * dz < 0.0 {
                nx = -nx;
                nz = -nz;
            }
            return (nx, nz);
        }
        // Fallback: axis flip test.
        let hit_x = layout.in_wall(at.0, prev.1, 0.0);
        let hit_z = layout.in_wall(prev.0, at.1, 0.0);
        match (hit_x, hit_z) {
            (true, false) => (if prev.0 >= at.0 { 1.0 } else { -1.0 }, 0.0),
            (false, true) => (0.0, if prev.1 >= at.1 { 1.0 } else { -1.0 }),
            _ => {
                let (dx, dz) = (prev.0 - at.0, prev.1 - at.1);
                let l = dx.hypot(dz).max(0.001);
                (dx / l, dz / l)
            }
        }
    }

    /// Selects a Lv6 / Lv11 / Lv16 Kit Augment for a champion.
    pub(super) fn pick_augment(
        &mut self,
        index: usize,
        tier: usize,
        choice: u8,
        events: &mut Vec<Value>,
    ) -> bool {
        if self.kind != 1 || tier >= 3 || choice > 1 {
            return false;
        }
        let p = &mut self.players[index];
        let level = if p.preview { p.level.max(PREVIEW_LEVEL) } else { p.level };
        if level < AUGMENT_LEVELS[tier] || p.augments[tier].is_some() {
            return false;
        }
        p.augments[tier] = Some(choice);
        let spec = AUGMENTS[tier][usize::from(choice)];
        let (seat, champ, x, z) = (p.seat, p.champ, p.runner.x, p.runner.z);
        events.push(json!({
            "kind": "crownfall_augment",
            "seat": seat,
            "champ": champ,
            "tier": tier,
            "choice": choice,
            "code": spec.code,
            "name": spec.name,
            "x": x,
            "z": z,
        }));
        true
    }

    /// Bots pick a sensible augment at Lv6 / Lv11 / Lv16 based on class and match seed.
    pub(super) fn bot_pick_augment(&mut self, index: usize, events: &mut Vec<Value>) {
        let Some(tier) = self.players[index].pending_augment_tier() else { return };
        let champ = self.players[index].champ;
        let class = CHAMPION_STATS[champ % CHAMPIONS.len()].class;
        let mix = (self.seed ^ u64::from(self.players[index].seat) ^ (tier as u64 * 17)) % 4;
        let choice = match tier {
            0 => match class {
                Class::Carry | Class::Caster | Class::Control => if mix < 3 { 0 } else { 1 },
                _ => if mix < 3 { 1 } else { 0 },
            },
            1 => match class {
                Class::Assassin | Class::Skirmisher => if mix < 3 { 1 } else { 0 },
                _ => if mix < 3 { 0 } else { 1 },
            },
            _ => match class {
                Class::Frontline | Class::Support => if mix < 3 { 0 } else { 1 },
                _ => if mix < 3 { 1 } else { 0 },
            },
        };
        self.pick_augment(index, tier, choice, events);
    }

    /// Triggers Snowstep Mirage (Lv11 Augment choice 0) on dash or blink.
    pub(super) fn trigger_snowstep_mirage(&mut self, index: usize, events: &mut Vec<Value>) {
        if self.kind != 1 || !self.players[index].has_augment(1, 0) {
            return;
        }
        if self.time < self.players[index].mirage_ready_at {
            return;
        }
        self.players[index].mirage_ready_at = self.time + AUGMENT_MIRAGE_ICD;
        let seat = self.players[index].seat;
        let level = f32::from(self.players[index].level.max(1));
        let shield = 60.0 + 5.0 * level;
        let (x, z) = (self.players[index].runner.x, self.players[index].runner.z);
        self.players[index].effects.apply(Effect::new(
            EffectKind::Haste,
            Some(seat),
            TAG_PASSIVE,
            1.5,
            0.20,
        ));
        self.add_shield(index, shield, 2.0, Some(seat), TAG_PASSIVE);
        events.push(json!({
            "kind": "crownfall_passive",
            "passive": "snowstep_mirage",
            "seat": seat,
            "x": x,
            "z": z,
        }));
    }

    /// Snapshot JSON for the current live weather state.
    pub(super) fn weather_view(&self) -> Value {
        json!({
            "kind": self.weather.kind.code(),
            "label": self.weather.kind.label(),
            "hint": self.weather.kind.hint(),
            "left": (self.weather.left.max(0.0) * 10.0).round() / 10.0,
            "total": self.weather.total,
            "next": self.weather.next.code(),
            "next_label": self.weather.next.label(),
            "forecast": self.weather.left <= WEATHER_FORECAST_SECONDS,
            "wind_x": (self.weather.wind.0 * 100.0).round() / 100.0,
            "wind_z": (self.weather.wind.1 * 100.0).round() / 100.0,
        })
    }

    /// Snapshot JSON for a player's pending augment choice (if any).
    pub(super) fn pending_augment_view(&self, index: usize) -> Value {
        let Some(tier) = self.players[index].pending_augment_tier() else {
            return Value::Null;
        };
        let opts = AUGMENTS[tier]
            .iter()
            .map(|spec| {
                json!({
                    "tier": spec.tier,
                    "choice": spec.choice,
                    "code": spec.code,
                    "name": spec.name,
                    "desc": spec.desc,
                })
            })
            .collect::<Vec<_>>();
        json!({
            "tier": tier,
            "level": AUGMENT_LEVELS[tier],
            "options": opts,
        })
    }
}
