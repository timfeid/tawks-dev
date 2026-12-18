//! Neutral camps on the pond: Snowlings and the two buff creatures.
use super::*;

/// The team of a camp creature: neither side's.
pub const NEUTRAL: u8 = 2;
/// The `lane` a camp creature carries: none of the roads.
pub const NO_LANE: usize = 3;
pub const SNOWLING_CAMPS: [(f32, f32); 4] =
    [(-24.75, -11.5), (-24.75, 11.5), (24.75, -11.5), (24.75, 11.5)];
/// Emberhorn on the top lane's side of the pond, Tidecaller on the bottom's.
pub const BUFF_CAMPS: [(f32, f32); 2] = [(0.0, -17.5), (0.0, 17.5)];
pub const SNOWLINGS_FIRST: f32 = 30.0;
pub const SNOWLINGS_RETURN: f32 = 50.0;
pub const MARKET_SNOWLINGS_RETURN: f32 = 68.0;
pub const BUFF_CAMP_FIRST: f32 = 90.0;
pub const BUFF_CAMP_RETURN: f32 = 120.0;
pub const MARKET_BUFF_CAMP_RETURN: f32 = 135.0;
/// First spawn & respawn cadence (seconds) for Summit 5v5's bottom-river Glacier Drake ("Frostwyrm").
pub const DRAKE_FIRST: f32 = 210.0;
pub const DRAKE_RETURN: f32 = 210.0;
pub const DRAKE_GOLD: u16 = 150;
pub const DRAKE_TEAM_GOLD: u16 = 50;
pub const DRAKE_XP: u16 = 320;
/// Number of Glacier Drake slays required for a team to claim the permanent Summit Soul
/// (after which the next spawn becomes the Elder Frostwyrm).
pub const DRAKE_SOUL_STACKS: u8 = 4;
/// Duration (seconds) of the Elder Frostwyrm Aspect buff.
pub const ELDER_SECONDS: f32 = 150.0;
/// Execute HP threshold for Elder Frostwyrm Aspect (`15%` max HP).
pub const ELDER_EXECUTE_SHARE: f32 = 0.15;
/// Solid collision body radius for the Frostwyrm boss.
pub const FROSTWYRM_BODY: f32 = 1.55;
/// Extended leash radius for the Frostwyrm inside the SE Drake Pit.
pub const DRAKE_LEASH: f32 = 9.0;
pub const SNOWLING_GOLD: u16 = 55;
pub const SNOWLING_XP: u16 = 150;
pub const MARKET_SNOWLING_GOLD: u16 = 45;
pub const MARKET_SNOWLING_XP: u16 = 135;
pub const BUFF_CAMP_GOLD: u16 = 80;
pub const BUFF_CAMP_XP: u16 = 200;
pub const MARKET_BUFF_CAMP_GOLD: u16 = 68;
pub const MARKET_BUFF_CAMP_XP: u16 = 195;
/// Match minutes before neutral camp XP begins scaling for long games, matching
/// the point where lane waves begin bringing plows more frequently.
pub const CAMP_XP_SCALE_START_MIN: f32 = 6.0;
/// Additional camp XP multiplier per minute after `CAMP_XP_SCALE_START_MIN`.
pub const CAMP_XP_SCALE_PER_MIN: f32 = 0.04;
/// Maximum long-game camp XP multiplier (`1.60x` at 21+ minutes) so roamers
/// keep pace with laners throughout long matches.
pub const CAMP_XP_SCALE_MAX: f32 = 1.60;

/// Multiplier applied to neutral camp XP based on match duration in minutes.
pub fn camp_xp_scale(minutes: f32) -> f32 {
    let extra = (minutes - CAMP_XP_SCALE_START_MIN).max(0.0) * CAMP_XP_SCALE_PER_MIN;
    (1.0 + extra).min(CAMP_XP_SCALE_MAX)
}
/// A creature follows this far from its spot, then walks back and heals.
pub const CAMP_LEASH: f32 = 6.0;
/// Distance from the camp center within which an aggroed target holds full patience.
const CAMP_KEEP_RANGE: f32 = CAMP_LEASH + CREATURE_REACH + 1.3;
/// Grace seconds before a camp drops aggro and heals when a champion steps out
/// of its leash or ducks briefly behind a corner wall.
pub const CAMP_PATIENCE: f32 = 2.0;
pub const BUFF_SECONDS: f32 = 90.0;
/// Kindle burns for this much magic damage a second, plus a part for each
/// level of the holder.
pub const KINDLE_BASE: f32 = 6.0;
pub const KINDLE_PER_LEVEL: f32 = 2.0;
pub const KINDLE_SECONDS: f32 = 3.0;
pub const FLOW_HASTE: f32 = 20.0;
pub const FLOW_MANA_REGEN: f32 = 2.0;
/// Maximum team buff clear tier: each Emberhorn/Tidecaller clear permanently strengthens
/// that team's Kindle or Flow buff up to Tier 4.
pub const MAX_BUFF_TIER: u8 = 4;

/// Decodes a buff tier (`1..=MAX_BUFF_TIER`) from `Effect::strength` (legacy `0.0` maps to Tier 1).
pub fn buff_tier_from_strength(strength: f32) -> u8 {
    (strength.round() as u8).clamp(1, MAX_BUFF_TIER)
}
/// Kindle magic burn per second at `level` and buff `tier` (`1..=4`).
pub fn kindle_burn_for_tier(level: u8, tier: u8) -> f32 {
    let mult = match tier.clamp(1, MAX_BUFF_TIER) {
        1 => 1.00,
        2 => 1.30,
        3 => 1.60,
        _ => 2.00,
    };
    kindle_burn(level) * mult
}
/// Fractional bonus to Attack & Spell Power granted by higher-tier Kindle buffs (`0% / +6% / +11% / +16%`).
pub fn kindle_damage_bonus(tier: u8) -> f32 {
    match tier.clamp(1, MAX_BUFF_TIER) {
        1 => 0.00,
        2 => 0.06,
        3 => 0.11,
        _ => 0.16,
    }
}
/// Ability Haste granted by Flow at `tier` (`20 / 28 / 36 / 45`).
pub fn flow_haste_for_tier(tier: u8) -> f32 {
    match tier.clamp(1, MAX_BUFF_TIER) {
        1 => FLOW_HASTE,
        2 => 28.0,
        3 => 36.0,
        _ => 45.0,
    }
}
/// Mana regeneration multiplier granted by Flow at `tier` (`2.0x / 2.8x / 3.6x / 4.6x`).
pub fn flow_mana_regen_for_tier(tier: u8) -> f32 {
    match tier.clamp(1, MAX_BUFF_TIER) {
        1 => FLOW_MANA_REGEN,
        2 => 2.8,
        3 => 3.6,
        _ => 4.6,
    }
}
/// Fractional Move Speed bonus granted by higher-tier Flow buffs (`0% / +5% / +9% / +13%`).
pub fn flow_speed_bonus(tier: u8) -> f32 {
    match tier.clamp(1, MAX_BUFF_TIER) {
        1 => 0.00,
        2 => 0.05,
        3 => 0.09,
        _ => 0.13,
    }
}
/// Multiplier applied to neutral camp creature attack damage based on match
/// duration in minutes (`+10%/min`, capped at `2.60x` at 16+ minutes) so camps
/// stay threatening throughout the match.
pub fn camp_damage_scale(minutes: f32) -> f32 {
    (1.0 + minutes.max(0.0) * 0.10).min(2.60)
}
const CREATURE_SPEED: f32 = 4.1;
const CREATURE_REACH: f32 = 2.2;
/// The share of its health a creature gets back each second once it has
/// let go.
const CREATURE_RESET_HEAL: f32 = 0.35;
/// How far from its middle a camp creature is solid to a champion.
pub const SNOWLING_BODY: f32 = 0.6;
pub const BUFF_CREATURE_BODY: f32 = 1.0;
const SNOWLING_SPOTS: [(f32, f32); 3] = [(0.0, -1.3), (1.2, 0.8), (-1.2, 0.8)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrakeElement {
    Hearthfire = 0,
    Glacier = 1,
    Gale = 2,
    Aurora = 3,
}
impl DrakeElement {
    pub const ALL: [DrakeElement; 4] = [
        DrakeElement::Hearthfire,
        DrakeElement::Glacier,
        DrakeElement::Gale,
        DrakeElement::Aurora,
    ];
    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % 4]
    }
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn code(self) -> &'static str {
        match self {
            DrakeElement::Hearthfire => "hearthfire",
            DrakeElement::Glacier => "glacier",
            DrakeElement::Gale => "gale",
            DrakeElement::Aurora => "aurora",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            DrakeElement::Hearthfire => "Hearthfire",
            DrakeElement::Glacier => "Glacier",
            DrakeElement::Gale => "Gale",
            DrakeElement::Aurora => "Aurora",
        }
    }
}

/// Persistent match state for Summit 5v5's Bottom-River Glacier Drake ("Frostwyrm").
#[derive(Clone, Debug)]
pub struct DrakeState {
    pub element: DrakeElement,
    pub elder: bool,
    pub stacks: [[u8; 4]; 2],
    pub total: [u8; 2],
    pub soul: [Option<DrakeElement>; 2],
    pub elder_left: [f32; 2],
    pub slays: u8,
    pub strike_counter: u8,
}
impl DrakeState {
    pub fn new(seed: u64) -> Self {
        Self {
            element: DrakeElement::from_index((seed % 4) as usize),
            elder: false,
            stacks: [[0; 4]; 2],
            total: [0; 2],
            soul: [None; 2],
            elder_left: [0.0; 2],
            slays: 0,
            strike_counter: 0,
        }
    }
    pub fn advance_element(&mut self, seed: u64) {
        self.slays = self.slays.saturating_add(1);
        if self.total[0] >= DRAKE_SOUL_STACKS || self.total[1] >= DRAKE_SOUL_STACKS {
            self.elder = true;
            return;
        }
        // Pick a new element without repeating the previous one back-to-back.
        let step = 1 + ((seed.wrapping_add(u64::from(self.slays) * 7)) % 3) as usize;
        self.element = DrakeElement::from_index(self.element.index() + step);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampKind {
    Snowlings,
    Emberhorn,
    Tidecaller,
    Frostwyrm,
}
impl CampKind {
    pub fn code(self) -> &'static str {
        match self {
            CampKind::Snowlings => "snowlings",
            CampKind::Emberhorn => "emberhorn",
            CampKind::Tidecaller => "tidecaller",
            CampKind::Frostwyrm => "frostwyrm",
        }
    }
    fn creature(self) -> PetKind {
        match self {
            CampKind::Snowlings => PetKind::Snowling,
            CampKind::Emberhorn => PetKind::Emberhorn,
            CampKind::Tidecaller => PetKind::Tidecaller,
            CampKind::Frostwyrm => PetKind::Frostwyrm,
        }
    }
    fn spots(self) -> &'static [(f32, f32)] {
        if self == CampKind::Snowlings { &SNOWLING_SPOTS } else { &[(0.0, 0.0)] }
    }
    fn returns_after(self) -> f32 {
        match self {
            CampKind::Snowlings => SNOWLINGS_RETURN,
            CampKind::Frostwyrm => DRAKE_RETURN,
            CampKind::Emberhorn | CampKind::Tidecaller => BUFF_CAMP_RETURN,
        }
    }
    fn returns_after_for(self, camp_count: usize) -> f32 {
        if self == CampKind::Frostwyrm {
            return DRAKE_RETURN;
        }
        if camp_count >= 10 {
            if self == CampKind::Snowlings { MARKET_SNOWLINGS_RETURN } else { MARKET_BUFF_CAMP_RETURN }
        } else {
            self.returns_after()
        }
    }
    /// Gold to the champion who lands the last hit and experience shared
    /// by its team nearby, paid when the last creature falls.
    pub fn reward(self) -> (u16, u16) {
        match self {
            CampKind::Snowlings => (SNOWLING_GOLD, SNOWLING_XP),
            CampKind::Frostwyrm => (DRAKE_GOLD, DRAKE_XP),
            CampKind::Emberhorn | CampKind::Tidecaller => (BUFF_CAMP_GOLD, BUFF_CAMP_XP),
        }
    }
    pub fn reward_for(self, camp_count: usize) -> (u16, u16) {
        if self == CampKind::Frostwyrm {
            return (DRAKE_GOLD, DRAKE_XP);
        }
        if camp_count >= 10 {
            if self == CampKind::Snowlings { (MARKET_SNOWLING_GOLD, MARKET_SNOWLING_XP) }
                else { (MARKET_BUFF_CAMP_GOLD, MARKET_BUFF_CAMP_XP) }
        } else {
            self.reward()
        }
    }
    pub fn buff(self) -> Option<EffectKind> {
        match self {
            CampKind::Snowlings | CampKind::Frostwyrm => None,
            CampKind::Emberhorn => Some(EffectKind::Kindle),
            CampKind::Tidecaller => Some(EffectKind::Flow),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Camp {
    pub(super) kind: CampKind,
    pub(super) x: f32,
    pub(super) z: f32,
    /// Match time at which it next appears; none while it stands.
    pub(super) returns_at: Option<f32>,
    /// The champion its creatures are fighting.
    pub(super) target: Option<u8>,
    /// Seconds of leash patience remaining before the camp gives up and heals.
    pub(super) patience: f32,
}
/// A camp creature burning from a Kindle holder's hit.
#[derive(Clone, Copy, Debug)]
pub(super) struct CreatureBurn {
    id: u32,
    seat: u8,
    amount: f32,
    left: f32,
}

pub(super) fn initial_camps_for_map(live: bool, layout: &MapLayout) -> Vec<Camp> {
    if !live { return Vec::new(); }
    let camp = |kind, (x, z): (f32, f32), first: f32| Camp { kind, x, z,
        returns_at: Some(DRAFT + first), target: None, patience: CAMP_PATIENCE };
    let mut camps: Vec<Camp> = layout.snowling_camps.iter()
        .map(|at| camp(CampKind::Snowlings, *at, SNOWLINGS_FIRST))
        .chain(layout.buff_camps.iter().enumerate().map(|(i, at)| {
            let kind = if i % 2 == 0 { CampKind::Emberhorn } else { CampKind::Tidecaller };
            camp(kind, *at, BUFF_CAMP_FIRST)
        }))
        .collect();
    if layout.kind == MapKind::Summit {
        camps.push(camp(CampKind::Frostwyrm, SUMMIT_DRAKE_POS, DRAKE_FIRST));
    }
    camps
}
pub fn kindle_burn(level: u8) -> f32 {
    KINDLE_BASE + KINDLE_PER_LEVEL * f32::from(level)
}

impl PetArena {
    pub(super) fn camp_creatures(&self, camp: usize) -> usize {
        self.minions.iter().filter(|m| m.hp > 0.0
            && m.camp.is_some_and(|(of, _)| usize::from(of) == camp)).count()
    }
    /// Spawns any currently-empty neutral camps immediately (used after a 1v1
    /// portal duel finishes so roamers always have camps up—even if they
    /// triggered an early duel at the start of the match).
    pub(super) fn spawn_pending_camps(&mut self, events: &mut Vec<Value>) {
        if self.camps.is_empty() || self.time < DRAFT {
            return;
        }
        for index in 0..self.camps.len() {
            if self.camps[index].kind != CampKind::Frostwyrm
                && self.camps[index].returns_at.is_some()
                && self.camp_creatures(index) == 0
            {
                self.raise_camp(index, events);
            }
        }
    }
    pub(super) fn sync_team_drake_buffs(&mut self, team: usize) {
        let stacks = self.drake.stacks[team];
        let soul = self.drake.soul[team];
        let elder_left = self.drake.elder_left[team];
        for p in self.players.iter_mut().filter(|p| usize::from(p.team) == team) {
            let prev_max = p.stats().health;
            p.drake_stacks = stacks;
            p.drake_soul = soul;
            if elder_left > 0.0 && p.in_play() {
                p.elder_left = elder_left;
            }
            let new_max = p.stats().health;
            if new_max > prev_max && p.hp > 0.0 {
                p.hp = (p.hp + (new_max - prev_max)).min(new_max);
            }
        }
    }
    fn raise_camp(&mut self, index: usize, events: &mut Vec<Value>) {
        let minutes = (self.time - DRAFT) / 60.0;
        let elder = self.drake.elder;
        let element = self.drake.element;
        let camp = &mut self.camps[index];
        camp.returns_at = None;
        camp.target = None;
        camp.patience = CAMP_PATIENCE;
        let (kind, x, z) = (camp.kind, camp.x, camp.z);
        for (spot, (dx, dz)) in kind.spots().iter().enumerate() {
            let mut max_hp = kind.creature().max_health(minutes);
            if kind == CampKind::Frostwyrm && elder {
                max_hp *= 1.45;
            }
            self.minions.push(Minion { kind: kind.creature(), id: self.next_minion_id,
                team: NEUTRAL, lane: NO_LANE, x: x + dx, z: z + dz, hp: max_hp, max_hp,
                attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false,
                camp: Some((index as u8, spot as u8)) });
            self.next_minion_id = self.next_minion_id.wrapping_add(1);
        }
        if kind == CampKind::Frostwyrm {
            self.drake.strike_counter = 0;
            events.push(json!({
                "kind": "crownfall_drake_up",
                "element": element.code(),
                "elder": elder,
                "x": x,
                "z": z,
            }));
        }
        events.push(json!({"kind":"crownfall_camp_up","camp":index,"camp_kind":kind.code()}));
    }
    /// A champion's hit on a camp creature turns the whole camp on it, and
    /// a Kindle holder's hit sets the creature burning.
    pub(super) fn camp_struck(&mut self, minion: usize, by: usize) {
        let Some((camp, _)) = self.minions[minion].camp else { return };
        let attacker = &self.players[by];
        let seat = attacker.seat;
        let camp = &mut self.camps[usize::from(camp)];
        let held = camp.target.is_some_and(|seat| self.players.iter()
            .any(|p| p.seat == seat && p.in_play()));
        let dist = (attacker.runner.x - camp.x).hypot(attacker.runner.z - camp.z);
        let in_range = dist <= CAMP_KEEP_RANGE;
        // Any hit on a fresh idle camp creature (within 18m) wakes the whole camp so
        // every creature comes out toward the attacker; a resetting camp only re-aggros
        // if the attacker steps inside `CAMP_KEEP_RANGE` so camps can leash cleanly.
        let resetting = self.minions[minion].hp < self.minions[minion].max_hp;
        if !held && (in_range || (!resetting && dist <= 18.0)) {
            camp.target = Some(seat);
            camp.patience = CAMP_PATIENCE;
        } else if camp.target == Some(seat) && in_range {
            camp.patience = CAMP_PATIENCE;
        }
        if attacker.effects.has(EffectKind::Kindle) && !self.kindle_tick {
            let id = self.minions[minion].id;
            let tier = buff_tier_from_strength(attacker.effects.strongest(EffectKind::Kindle));
            let burn = CreatureBurn { id, seat, amount: kindle_burn_for_tier(attacker.level, tier),
                left: KINDLE_SECONDS };
            match self.creature_burns.iter_mut().find(|row| row.id == id && row.seat == seat) {
                Some(row) => *row = burn,
                None => self.creature_burns.push(burn),
            }
        }
    }
    /// The last creature of a camp fell to a champion: gold to it, shared
    /// experience to its team nearby, and the buff if the camp carries one.
    pub(super) fn camp_cleared(&mut self, camp: usize, by: usize, at: (f32, f32),
        events: &mut Vec<Value>) {
        let camp_count = self.camps.len();
        let kind = self.camps[camp].kind;
        self.camps[camp].returns_at = Some(self.time + kind.returns_after_for(camp_count));
        self.camps[camp].target = None;
        let (gold, base_xp) = kind.reward_for(camp_count);
        let minutes = ((self.time - DRAFT) / 60.0).max(0.0);
        let experience = (f32::from(base_xp) * camp_xp_scale(minutes)).round() as u16;
        let team = self.players[by].team;
        let slayer_seat = self.players[by].seat;
        self.players[by].earn(gold);
        self.share_xp(team, at, experience, events);
        if self.players[by].has_item(ItemEffect::TrailKnife) {
            let bonus_xp = (f32::from(experience) * KNIFE_CAMP_XP_BONUS).round() as u16;
            if bonus_xp > 0 {
                self.gain_xp(by, bonus_xp, events);
            }
            self.heal(by, KNIFE_CLEAR_HEAL);
            let max_mana = self.players[by].stats().mana;
            let p = &mut self.players[by];
            p.mana = (p.mana + KNIFE_CLEAR_MANA).min(max_mana);
        }
        let mut buff_tier = None;
        if kind == CampKind::Frostwyrm {
            let t = usize::from(team) % 2;
            let was_elder = self.drake.elder;
            let elem = self.drake.element;
            // Global team gold bonus for securing Glacier Drake.
            for p in self.players.iter_mut().filter(|p| p.team == team && p.seat != slayer_seat) {
                p.earn(DRAKE_TEAM_GOLD);
            }
            if was_elder {
                self.drake.elder_left[t] = ELDER_SECONDS;
            } else {
                self.drake.stacks[t][elem.index()] = self.drake.stacks[t][elem.index()].saturating_add(1);
                self.drake.total[t] = self.drake.total[t].saturating_add(1);
                if self.drake.total[t] >= DRAKE_SOUL_STACKS && self.drake.soul[t].is_none() {
                    self.drake.soul[t] = Some(elem);
                }
            }
            self.sync_team_drake_buffs(t);
            let total_stacks = self.drake.total[t];
            let soul_code = self.drake.soul[t].map(DrakeElement::code);
            self.drake.advance_element(self.seed);
            events.push(json!({
                "kind": "crownfall_drake_slain",
                "seat": slayer_seat,
                "team": team,
                "element": elem.code(),
                "elder": was_elder,
                "stacks": total_stacks,
                "soul": soul_code,
                "next_element": self.drake.element.code(),
                "next_elder": self.drake.elder,
                "x": at.0,
                "z": at.1,
            }));
        } else if let Some(buff) = kind.buff() {
            let slot = if buff == EffectKind::Kindle { 0 } else { 1 };
            let clears = &mut self.team_buff_clears[usize::from(team) % 2][slot];
            *clears = clears.saturating_add(1).min(MAX_BUFF_TIER);
            let tier = *clears;
            buff_tier = Some(tier);
            self.players[by].effects.apply(Effect::new(
                buff,
                None,
                TAG_MAP,
                BUFF_SECONDS,
                f32::from(tier),
            ));
        }
        events.push(json!({"kind":"crownfall_camp_taken","camp":camp,"camp_kind":kind.code(),
            "seat":slayer_seat,"team":team,"gold":gold,
            "buff":kind.buff().map(EffectKind::code),"buff_tier":buff_tier,"x":at.0,"z":at.1}));
        let shards = if kind == CampKind::Snowlings { 1 } else { 2 };
        self.award_party_shards(team, shards, events);
    }
    /// A buff holder knocked out by a champion hands the buff over with
    /// the time and tier it had left.
    pub(super) fn pass_buffs(&mut self, rows: &[Effect], killer: Option<usize>,
        events: &mut Vec<Value>) {
        let Some(killer) = killer else { return };
        for row in rows.iter().filter(|row| matches!(row.kind, EffectKind::Kindle | EffectKind::Flow)) {
            let p = &mut self.players[killer];
            let tier = buff_tier_from_strength(row.strength);
            p.effects.apply(Effect::new(row.kind, None, TAG_MAP, row.left, f32::from(tier)));
            events.push(json!({"kind":"crownfall_buff_passed","seat":p.seat,"team":p.team,
                "buff":row.kind.code(),"tier":tier,"seconds":row.left}));
        }
    }
    pub(super) fn step_camps(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.camps.is_empty() || self.time < DRAFT { return; }
        // Tick Elder Frostwyrm durations, Soul cooldowns, and Glacier Soul out-of-combat barrier.
        for left in &mut self.drake.elder_left {
            if *left > 0.0 {
                *left = (*left - dt).max(0.0);
            }
        }
        let now = self.time;
        for p in &mut self.players {
            if p.drake_soul_cd > 0.0 {
                p.drake_soul_cd = (p.drake_soul_cd - dt).max(0.0);
            }
            if p.elder_left > 0.0 {
                if p.respawn > 0.0 {
                    p.elder_left = 0.0;
                } else {
                    p.elder_left = (p.elder_left - dt).max(0.0);
                }
            }
            if p.in_play()
                && p.drake_soul == Some(DrakeElement::Glacier)
                && p.drake_soul_cd <= 0.0
                && now - p.hurt_at >= 6.0
            {
                let barrier = (p.stats().health * 0.12).max(60.0);
                p.effects.apply(Effect::new(EffectKind::Shield, None, TAG_MAP, 8.0, barrier));
                p.drake_soul_cd = 8.0;
            }
        }
        let camp_count = self.camps.len();
        for index in 0..camp_count {
            match self.camps[index].returns_at {
                Some(at) if self.time >= at => self.raise_camp(index, events),
                // Its creatures died to something that pays nobody.
                None if self.camp_creatures(index) == 0 => {
                    let camp = &mut self.camps[index];
                    camp.returns_at = Some(self.time + camp.kind.returns_after_for(camp_count));
                    camp.target = None;
                }
                _ => {}
            }
        }
        self.kindle_tick = true;
        for mut burn in std::mem::take(&mut self.creature_burns) {
            let step = dt.min(burn.left);
            burn.left -= step;
            let minion = self.minions.iter().position(|m| m.id == burn.id && m.hp > 0.0);
            let by = self.players.iter().position(|p| p.seat == burn.seat);
            let (Some(minion), Some(by)) = (minion, by) else { continue };
            self.damage_pet(minion, burn.amount * step, Some(by), events);
            if burn.left > 0.0 { self.creature_burns.push(burn); }
        }
        self.kindle_tick = false;
        let layout = self.layout();
        // A camp lets go immediately if its target is down/gone, or after its
        // patience grace window expires while out of leash range / line of sight.
        for index in 0..self.camps.len() {
            let camp = &self.camps[index];
            let Some(seat) = camp.target else { continue };
            let alive = self.players.iter().any(|p| p.seat == seat && p.in_play());
            if !alive {
                self.camps[index].target = None;
                self.camps[index].patience = 0.0;
                continue;
            }
            let keep_range = if camp.kind == CampKind::Frostwyrm {
                DRAKE_LEASH + 2.5
            } else {
                CAMP_KEEP_RANGE
            };
            let kept = self.players.iter().any(|p| p.seat == seat && p.in_play()
                && !p.effects.untouchable()
                && (p.runner.x - camp.x).hypot(p.runner.z - camp.z) <= keep_range
                && (layout.line_clear((camp.x, camp.z), (p.runner.x, p.runner.z))
                    || self.minions.iter().any(|m| m.hp > 0.0
                        && m.camp.is_some_and(|(of, _)| usize::from(of) == index)
                        && layout.line_clear((m.x, m.z), (p.runner.x, p.runner.z)))));
            if kept {
                self.camps[index].patience = CAMP_PATIENCE;
            } else {
                self.camps[index].patience = (self.camps[index].patience - dt).max(0.0);
                if self.camps[index].patience <= 0.0 {
                    self.camps[index].target = None;
                }
            }
        }
        let minutes = ((self.time - DRAFT) / 60.0).max(0.0);
        let dmg_scale = camp_damage_scale(minutes);
        let mut champion_damage = vec![0.0; self.players.len()];
        let mut ember_burn_targets: Vec<usize> = Vec::new();
        let mut tide_slow_targets: Vec<usize> = Vec::new();
        let mut pet_strikes = Vec::new();
        let paths = &self.paths;
        for m in self.minions.iter_mut().filter(|m| m.hp > 0.0) {
            let Some((camp, spot)) = m.camp else { continue };
            let camp = &self.camps[usize::from(camp)];
            let offset = camp.kind.spots()[usize::from(spot)];
            let home = (camp.x + offset.0, camp.z + offset.1);
            m.attack = (m.attack - dt).max(0.0);
            if m.held > 0.0 {
                m.held = (m.held - dt).max(0.0);
                continue;
            }
            let target = camp.target.and_then(|seat| self.players.iter()
                .position(|p| p.seat == seat));
            m.chase = camp.target;
            let Some(target) = target else {
                let goal = if layout.line_clear((m.x, m.z), home) {
                    home
                } else {
                    paths.route((m.x, m.z), home).points().first().copied().unwrap_or(home)
                };
                let (dx, dz) = (goal.0 - m.x, goal.1 - m.z);
                let gap = dx.hypot(dz);
                let step = (CREATURE_SPEED * 1.4 * dt).min(gap);
                if gap > 0.001 {
                    m.x += dx / gap * step;
                    m.z += dz / gap * step;
                }
                m.hp = (m.hp + m.max_hp * CREATURE_RESET_HEAL * dt).min(m.max_hp);
                continue;
            };
            let p = &self.players[target];
            let (pdx, pdz) = (p.runner.x - m.x, p.runner.z - m.z);
            let pgap = pdx.hypot(pdz);
            let stats = m.kind.stats();
            let throws_snowball = matches!(m.kind, PetKind::Emberhorn | PetKind::Tidecaller | PetKind::Frostwyrm);
            let in_reach = pgap <= stats.range
                && (!throws_snowball || layout.line_clear((m.x, m.z), (p.runner.x, p.runner.z)));
            if in_reach {
                if m.attack == 0.0 {
                    if m.kind == PetKind::Frostwyrm {
                        self.drake.strike_counter = self.drake.strike_counter.wrapping_add(1);
                        let breath = self.drake.strike_counter % 4 == 0;
                        let mult = if self.drake.elder { 1.35 } else { 1.0 };
                        if breath {
                            // Telegraphed Frost Breath AoE hits all champions in pit reach!
                            let breath_dmg = stats.pet_damage * 1.25 * dmg_scale * mult;
                            for (pi, champ_p) in self.players.iter().enumerate() {
                                if champ_p.in_play()
                                    && (champ_p.runner.x - m.x).hypot(champ_p.runner.z - m.z) <= 6.2
                                {
                                    champion_damage[pi] += breath_dmg;
                                    tide_slow_targets.push(pi);
                                }
                            }
                            events.push(json!({
                                "kind": "crownfall_drake_breath",
                                "element": self.drake.element.code(),
                                "elder": self.drake.elder,
                                "x": m.x,
                                "z": m.z,
                                "target_x": p.runner.x,
                                "target_z": p.runner.z,
                            }));
                        } else {
                            champion_damage[target] += stats.pet_damage * dmg_scale * mult;
                            if self.drake.element == DrakeElement::Hearthfire {
                                ember_burn_targets.push(target);
                            } else {
                                tide_slow_targets.push(target);
                            }
                        }
                        pet_strikes.push((m.id, target));
                        m.attack = stats.interval;
                        let flight = (pgap / 16.0).clamp(0.14, 0.38);
                        events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                            "victim":p.seat,"x":m.x,"z":m.z,
                            "target_x":p.runner.x,"target_z":p.runner.z,
                            "snowball":true,"buff_kind":m.kind.code(),"flight":flight}));
                    } else {
                        champion_damage[target] += stats.pet_damage * dmg_scale;
                        if m.kind == PetKind::Emberhorn {
                            ember_burn_targets.push(target);
                        } else if m.kind == PetKind::Tidecaller {
                            tide_slow_targets.push(target);
                        }
                        pet_strikes.push((m.id, target));
                        m.attack = stats.interval;
                        if throws_snowball {
                            let flight = (pgap / 14.0).clamp(0.16, 0.42);
                            events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                                "victim":p.seat,"x":m.x,"z":m.z,
                                "target_x":p.runner.x,"target_z":p.runner.z,
                                "snowball":true,"buff_kind":m.kind.code(),"flight":flight}));
                        } else {
                            events.push(json!({"kind":"pet_minion_attack","id":m.id,"team":m.team,
                                "victim":p.seat,"x":m.x,"z":m.z,
                                "target_x":p.runner.x,"target_z":p.runner.z}));
                        }
                    }
                }
                continue;
            }
            // Route around lean-to walls so creatures walk out of their clearing
            // when shot from outside or around a wall corner.
            let steer_goal = if layout.line_clear((m.x, m.z), (p.runner.x, p.runner.z)) {
                (p.runner.x, p.runner.z)
            } else {
                paths
                    .route((m.x, m.z), (p.runner.x, p.runner.z))
                    .points()
                    .first()
                    .copied()
                    .unwrap_or((p.runner.x, p.runner.z))
            };
            let (dx, dz) = (steer_goal.0 - m.x, steer_goal.1 - m.z);
            let gap = dx.hypot(dz).max(0.001);
            let step = (CREATURE_SPEED * dt).min(gap);
            let next = (m.x + dx / gap * step, m.z + dz / gap * step);
            // A creature stays inside its leash: it slides along a wall (including 45° lean-to walls)
            // rather than walk through it.
            let sdx = next.0 - m.x;
            let sdz = next.1 - m.z;
            let dp = (sdx + sdz) * 0.5;
            let dn = (sdx - sdz) * 0.5;
            let leash = if camp.kind == CampKind::Frostwyrm { DRAKE_LEASH } else { CAMP_LEASH };
            let open = [
                next,
                (next.0, m.z),
                (m.x, next.1),
                (m.x + dp, m.z + dp),
                (m.x + dn, m.z - dn),
            ]
            .into_iter()
            .find(|at| {
                (at.0 - home.0).hypot(at.1 - home.1) <= leash
                    && !layout.in_wall(at.0, at.1, 0.45)
            });
            if let Some(at) = open {
                m.x = at.0;
                m.z = at.1;
            }
        }
        let mut fallen = Vec::new();
        for (index, amount) in champion_damage.into_iter().enumerate() {
            if amount <= 0.0 { continue; }
            let hit = Hit::new(amount, DamageType::Physical, Origin::Pet, CAST_BASIC).deferred();
            if self.deal_damage(index, hit, events).killed { fallen.push(index); }
        }
        for index in fallen { self.knock_out(index, None, "minion", events); }
        let ember_burn_dps = 10.0 + 2.0 * minutes;
        for target in ember_burn_targets {
            if self.players[target].in_play() {
                self.players[target].effects.apply(Effect::new(
                    EffectKind::Burn, None, TAG_MAP, 2.5, ember_burn_dps,
                ));
            }
        }
        for target in tide_slow_targets {
            if self.players[target].in_play() {
                self.players[target].effects.apply(Effect::new(
                    EffectKind::Slow, None, TAG_MAP, 1.5, 0.22,
                ));
            }
        }
        self.bramble_pets(&pet_strikes, events);
        // The Trail Knife mends its holder while a camp is on it.
        for index in 0..self.players.len() {
            let p = &self.players[index];
            if p.in_play() && p.has_item(ItemEffect::TrailKnife)
                && self.camps.iter().any(|camp| camp.target == Some(p.seat)) {
                self.heal(index, KNIFE_CAMP_REGEN * dt);
            }
        }
        self.minions.retain(|m| m.hp > 0.0 || m.camp.is_none());
    }
    /// A living camp creature is solid: a champion cannot stand inside one
    /// and walks round it. One that walks straight at a creature is turned
    /// toward its own side of the map, so both teams pass it alike.
    pub(super) fn creatures_hold_ground(&mut self) {
        if self.camps.is_empty() || self.time < DRAFT { return; }
        let creatures = self.minions.iter().filter(|m| m.hp > 0.0 && m.camp.is_some())
            .map(|m| (m.x, m.z, match m.kind {
                PetKind::Snowling => SNOWLING_BODY,
                PetKind::Frostwyrm => FROSTWYRM_BODY,
                _ => BUFF_CREATURE_BODY,
            }))
            .collect::<Vec<_>>();
        if creatures.is_empty() { return; }
        let paths = &self.paths;
        for p in self.players.iter_mut().filter(|p| p.in_play()) {
            for _ in 0..2 {
                let at = (p.runner.x, p.runner.z);
                let Some(&(x, z, body)) = creatures.iter()
                    .filter(|(x, z, body)| (at.0 - x).hypot(at.1 - z) < body + CHAMPION_RADIUS)
                    .min_by(|a, b| (at.0 - a.0).hypot(at.1 - a.1)
                        .total_cmp(&(at.0 - b.0).hypot(at.1 - b.1))) else { break };
                let reach = body + CHAMPION_RADIUS;
                let own_side = if p.team == 0 { -1.0 } else { 1.0 };
                let (mut dx, mut dz) = (at.0 - x, at.1 - z);
                let mut gap = dx.hypot(dz);
                if gap < 0.001 { (dx, dz, gap) = (own_side, 0.0, 1.0); }
                let (nx, nz) = (dx / gap, dz / gap);
                let mut out = (x + nx * reach, z + nz * reach);
                let (vx, vz) = (p.runner.vx, p.runner.vz);
                let speed = vx.hypot(vz);
                let along = vx * -nz + vz * nx;
                if speed > 0.01 && vx * nx + vz * nz < 0.0 && along.abs() < speed * 0.2 {
                    let side = if (-nz * own_side).abs() > 0.001 { (-nz * own_side).signum() }
                        else { (nx * z.signum()).signum() };
                    out.0 += -nz * side * (reach - gap).max(0.05);
                    out.1 += nx * side * (reach - gap).max(0.05);
                }
                if paths.blocked(out) { break; }
                p.runner.x = out.0;
                p.runner.z = out.1;
            }
        }
    }
    pub(super) fn camps_view(&self) -> Value {
        json!(self.camps.iter().enumerate().map(|(index, camp)| {
            let mut row = json!({
                "kind": camp.kind.code(),
                "x": camp.x,
                "z": camp.z,
                "alive": self.camp_creatures(index),
                "returns_in": camp.returns_at.map(|at| (at - self.time).max(0.0)),
            });
            if camp.kind == CampKind::Frostwyrm {
                row["drake"] = json!({
                    "element": self.drake.element.code(),
                    "elder": self.drake.elder,
                    "stacks": self.drake.stacks,
                    "total": self.drake.total,
                    "soul": self.drake.soul.map(|s| s.map(DrakeElement::code)),
                    "elder_left": self.drake.elder_left,
                });
            }
            row
        }).collect::<Vec<_>>())
    }
}
