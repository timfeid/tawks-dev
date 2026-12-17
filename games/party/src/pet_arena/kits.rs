//! The ability table: every number a cast uses and a tooltip shows, per
//! rank, for every champion.
use super::*;

pub const STUN_SHORT: f32 = 0.75;
pub const STUN_STANDARD: f32 = 1.25;
pub const STUN_HEAVY: f32 = 1.5;
pub const ROAR_SHIELD_HITS: usize = 3;
/// A shield can hold this share of its wearer's maximum health.
pub const SHIELD_CAP_SHARE: f32 = 0.5;
pub const ITEM_HASTE_SPEED: f32 = 0.35;

/// Thornhide. What a basic attack on him costs the attacker; pets and
/// creatures take double.
pub const BRAMBLE_BASE: f32 = 6.0;
pub const BRAMBLE_PER_LEVEL: f32 = 1.5;
pub const BRAMBLE_PET_SHARE: f32 = 2.0;
/// Bramble Coat answers one champion at most this often, so it does not
/// grow with the attack speed the attacker buys.
pub const BRAMBLE_CHAMPION_INTERVAL: f32 = 1.0;
/// Sunhound.
pub const SUNMARK_SECONDS: f32 = 5.0;
pub const SUNMARK_BASE: f32 = 20.0;
pub const SUNMARK_PER_LEVEL: f32 = 6.0;
pub const SUNMARK_ATTACK: f32 = 0.22;
pub const SUN_BITE_SECONDS: f32 = 4.0;
pub const SUN_BITE_REACH: f32 = 1.0;
pub const FRENZY_SECONDS: f32 = 7.0;
pub const FRENZY_SPEED: f32 = 0.15;
pub const FRENZY_SPLASH: f32 = 0.4;
pub const FRENZY_SPLASH_RADIUS: f32 = 2.0;
pub const FRENZY_EXTENSION: f32 = 3.0;
/// Frostmole.
pub const CHILL_SLOW: f32 = 0.25;
pub const CHILL_SECONDS: f32 = 2.0;
pub const FROSTBITE_BASE: f32 = 15.0;
pub const FROSTBITE_PER_LEVEL: f32 = 4.0;
pub const FROSTBITE_SPELL: f32 = 0.25;
pub const FROST_SHATTER_BONUS: f32 = 1.55;
pub const WHITEOUT_STUN_AFTER: f32 = 2.0;
/// Shadepaw.
pub const UNSEEN_SECONDS: f32 = 1.5;
pub const UNSEEN_BASE: f32 = 42.0;
pub const UNSEEN_PER_LEVEL: f32 = 14.0;
pub const UNSEEN_HASTE: f32 = 0.32;
pub const UNSEEN_HASTE_SECONDS: f32 = 2.0;
pub const UNSEEN_COOLDOWN: f32 = 4.0;
pub const FANG_REFUND: f32 = 0.4;
pub const BLINK_SECONDS: f32 = 3.0;
pub const BLINK_REACH: f32 = 1.5;
pub const FINAL_CUT_SECONDS: f32 = 0.25;
pub const FINAL_CUT_WINDOW: f32 = 3.0;
pub const FINAL_CUT_REFUND: f32 = 0.6;
/// Voltkit.
pub const STATIC_MAX: u8 = 5;
pub const STATIC_SECONDS: f32 = 4.0;
pub const STATIC_SPEED: f32 = 0.06;
pub const STATIC_SPARK: f32 = 0.3;
pub const STATIC_SPARK_RANGE: f32 = 3.0;
pub const SNARE_ARM: f32 = 0.8;
pub const SNARE_SECONDS: f32 = 40.0;
pub const SNARE_LIMIT: usize = 2;
pub const SNARE_TRIGGER: f32 = 1.2;
pub const SNARE_REVEAL: f32 = 3.0;
pub const ROLL_SECONDS: f32 = 2.0;
pub const RAIL_FALLOFF: f32 = 0.1;
pub const RAIL_FLOOR: f32 = 0.6;
/// Enemies see a trap or a pod only from this near.
pub const TRAP_SIGHT: f32 = 3.0;
/// Flintfinch.
pub const RICOCHET_SHARE: f32 = 0.35;
pub const RICOCHET_RANGE: f32 = 3.0;
pub const UPDRAFT_SECONDS: f32 = 2.5;
pub const UPDRAFT_ARMED: f32 = 4.0;
pub const UPDRAFT_SLOW: f32 = 0.3;
pub const UPDRAFT_SLOW_SECONDS: f32 = 1.5;
pub const ROOST_RANGE: f32 = 18.0;
pub const ROOST_MINIMUM: f32 = 1.0;
pub const SIEGE_SHELL_RADIUS: f32 = 2.8;
pub const SIEGE_SHELL_DELAY: f32 = 0.50;
pub const SIEGE_SHELL_SHRED: f32 = 15.0;
/// Prismink.
pub const PAINT_SECONDS: f32 = 5.0;
pub const PAINT_MIX_STUN: f32 = 1.10;
pub const PAINT_MIX_HASTE: f32 = 0.28;
pub const PAINT_POOL_RADIUS: f32 = 2.5;
pub const PAINT_POOL_SECONDS: f32 = 5.0;
/// Jolthare.
pub const STORM_CHARGE_SECONDS: f32 = 6.0;
pub const STORM_CHARGE_STUN: f32 = 1.25;
pub const STORM_CHARGE_MANA: f32 = 25.0;
pub const TESLA_SPIKE_SECONDS: f32 = 60.0;
pub const TESLA_SPIKE_LIMIT: usize = 5;
pub const TESLA_ARC_RANGE: f32 = 11.5;
pub const ARC_NODE_PULSE: f32 = 6.0;
pub const VOLT_ZIP_LOCKOUT: f32 = 0.22;
pub const BALL_LIGHTNING_BOUNCE: f32 = 0.75;
/// Cinderfox.
pub const KINDLING_SECONDS: f32 = 4.0;
pub const KINDLING_BASE: f32 = 30.0;
pub const KINDLING_PER_LEVEL: f32 = 8.0;
pub const KINDLING_SPELL: f32 = 0.2;
pub const HEARTH_RING_HASTE: f32 = 0.25;
pub const HEARTH_RING_HASTE_SECONDS: f32 = 0.8;
pub const CINDERFALL_CORE: f32 = 1.2;
pub const CINDERFALL_CORE_SHARE: f32 = 0.25;
/// Runewisp.
pub const RUNE_MARK_SECONDS: f32 = 3.5;
pub const RUNE_FLOW_MANA: f32 = 15.0;
pub const RUNE_FLOW_COOLDOWN: f32 = 1.0;
pub const LEY_CONDUIT_MANA: f32 = 12.0;
pub const LEY_CONDUIT_MANA_RANGE: f32 = 3.2;
pub const LEY_CONDUIT_REFRACT_RANGE: f32 = 2.5;
pub const ARC_STORM_SILENCE: f32 = 1.5;
/// Sporeling.
pub const MYCELIUM_SIGHT: f32 = 4.0;
pub const MYCELIUM_REGEN: f32 = 0.02;
pub const AMBUSH_SPORES_COOLDOWN: f32 = 5.0;
pub const SPORE_BURN_SECONDS: f32 = 4.0;
pub const SPORE_BURN_SPELL: f32 = 0.05;
pub const POD_ARM: f32 = 1.0;
pub const POD_SECONDS: f32 = 60.0;
pub const POD_LIMIT: usize = 3;
pub const POD_CHARGES: u8 = 2;
pub const POD_TRIGGER: f32 = 1.5;
/// Seconds between planting two pods.
pub const POD_BETWEEN: f32 = 0.5;
pub const SPORE_BURST_POD_RANGE: f32 = 13.2;
pub const THICKET_SECONDS: f32 = 8.0;
/// Misttail.
pub const SECOND_WIND: f32 = 0.3;
pub const BREEZE_HASTE: f32 = 0.35;
pub const BREEZE_HASTE_SECONDS: f32 = 2.5;
pub const SANCTUARY_DEFENCE: f32 = 20.0;
/// An ally this near the pointer takes a heal or a shield aimed beside it.
pub const ALLY_POINTER_REACH: f32 = 2.0;
/// Tidemink.
pub const SOAK_SECONDS: f32 = 3.0;
pub const SOAK_BASE: f32 = 15.0;
pub const SOAK_PER_LEVEL: f32 = 5.0;
pub const WHIRLPOOL_PULL_SPEED: f32 = 3.2;
pub const HIGH_TIDE_LENGTH: f32 = 12.0;
pub const HIGH_TIDE_CARRY: f32 = 4.0;
/// Hookbill.
pub const CATCH_BASE: f32 = 15.0;
pub const CATCH_PER_LEVEL: f32 = 2.0;
pub const CATCH_SECONDS: f32 = 4.0;
pub const CATCH_ALLY_RANGE: f32 = 8.0;
pub const CATCH_ALLY_SHARE: f32 = 0.5;
pub const REEL_SHIELD_SECONDS: f32 = 2.0;
/// Bobber Toss: the float is caught this near Hookbill, and is lost if it
/// is still out this long after the throw.
pub const BOBBER_CATCH: f32 = 0.5;
pub const BOBBER_LIFETIME: f32 = 3.0;
pub const NET_REVEAL: f32 = 4.0;
/// Beak Slam throws champions in its cone into the air for this long.
pub const BEAK_SLAM_LIFT: f32 = 0.6;
/// Sleetjaw.
pub const NEVER_FULL_BASE: f32 = 30.0;
pub const NEVER_FULL_PER_LEVEL: f32 = 8.0;
pub const KEEN_NOSE_RANGE: f32 = 13.0;
pub const KEEN_NOSE_HEALTH: f32 = 0.5;
pub const KEEN_NOSE_ATTACK_SPEED_BONUS: f32 = 0.15;
pub const TEAR_HALF_WIDTH: f32 = 1.1;
pub const GORGE_HEALTH: f32 = 0.5;
/// Duskquill.
pub const QUILL_MAX: u8 = 6;
pub const QUILL_SECONDS: f32 = 6.0;
pub const QUILL_ATTACK: f32 = 0.2;
pub const QUILL_STORM: u8 = 3;
/// Pluck's damage a quill on a lane pet, against a champion or camp creature's
/// full share: camps are hers to clear, waves are not.
pub const QUILL_LANE_PET_SHARE: f32 = 0.5;
pub const GLIDE_SECONDS: f32 = 0.3;
pub const GLIDE_ARMED: f32 = 3.0;
/// The cast time of an ability that does not state one.
pub const CAST_TIME: f32 = 0.2;
/// A cast this long holds its caster in place.
pub const CAST_HOLDS_FROM: f32 = 0.5;

pub const PRISMINK: usize = 9;
pub const FLINTFINCH: usize = 10;
pub const HOOKBILL: usize = 11;
pub const SLEETJAW: usize = 12;
pub const DUSKQUILL: usize = 13;
pub const JOLTHARE: usize = 14;
pub const VOLTRAM: usize = JOLTHARE;
pub const BRAMBLEBACK: usize = JOLTHARE;
pub const GLIMMERBELL: usize = 15;
pub const CINDERCLAW: usize = 16;
pub const TINKERTUSK: usize = 17;
pub const MIRETOAD: usize = 18;
pub const STARWEAVER: usize = 19;
pub const KESTREL: usize = 20;
pub const RUMBLEHORN: usize = 21;
pub const SOOTWHISKER: usize = 22;
pub const BOREALIS: usize = 23;
pub const NIGHTLYNX: usize = 24;
pub const IRONPAW: usize = 25;
pub const RIMEBULL: usize = 26;
pub const GRITFANG: usize = 27;
pub const CRAGBEAVER: usize = 28;
pub const VESPERWING: usize = 29;
pub const KETTLESHELL: usize = 30;
pub const SNAPJAWS: usize = 31;
pub const HONEYGRIT: usize = 32;
pub const QUILLSTRIDE: usize = 33;
pub const GLASSVEIL: usize = 34;
pub const ECHOJAY: usize = 35;
pub const FLICKERFANG: usize = 36;
pub const SOOTBARREL: usize = 37;
pub const GOSSAMER: usize = 38;
pub const LOOMMOTH: usize = 39;
pub const CLOCKOWL: usize = 40;
pub const SPITJET: usize = 41;
pub const PEBBLEPOP: usize = 42;
pub const SNAPCLAW: usize = 43;
pub const PUFFGUARD: usize = 44;
pub const BUNKERCRAB: usize = 45;
pub const SCRAPCLAW: usize = BUNKERCRAB;
pub const TUSKRAM: usize = 46;

/// Scrapclaw (#45, Junkyard Juggernaut): Scrap Salvage & Arcade Crane Drop constants.
pub const SCRAP_HP_PER_STACK: f32 = 6.0;
pub const SCRAP_ARMOR_PER_STACK: f32 = 0.55;
pub const SCRAP_RESIST_PER_STACK: f32 = 0.45;
pub const SCRAP_ATTACK_PER_STACK: f32 = 0.65;
pub const SCRAP_PILE_SECONDS: f32 = 18.0;
pub const SCRAP_PILE_MAX: usize = 6;
pub const SCRAP_PICKUP_RADIUS: f32 = 2.35;
pub const SCRAP_MAGNET_RADIUS: f32 = 8.5;
pub const SCRAP_COMBAT_INTERVAL: f32 = 9.0;
pub const CRANE_DROP_DELAY: f32 = 0.35;
pub const CRANE_CARRY_SECONDS: f32 = 2.50;
pub const CRANE_STUN_SECONDS: f32 = 0.50;
pub const CRANE_DRAG_SPEED: f32 = 3.4;
pub const CRANE_LEASH: f32 = 11.5;
pub const CHINCHIME: usize = 47;
pub const AXLBLOOM: usize = 48;
pub const QUIRKYBILL: usize = 49;

/// Brambleback.
pub const ALPINE_BELL_RANGE: f32 = 6.0;
pub const ALPINE_BELL_HASTE: f32 = 0.15;
pub const ALPINE_BELL_SECONDS: f32 = 2.0;
pub const RATTLED_SECONDS: f32 = 4.0;
pub const WOOL_GUARD_FORTIFY: f32 = 15.0;
/// Glimmerbell.
pub const LUMINOUS_SECONDS: f32 = 4.0;
pub const MOTH_DUST_BASE: f32 = 15.0;
pub const MOTH_DUST_PER_LEVEL: f32 = 2.0;
/// Cinderclaw.
pub const VENT_STEAM_BASE: f32 = 12.0;
pub const VENT_STEAM_PER_LEVEL: f32 = 2.0;
/// Tinkertusk.
pub const SALVAGE_STEP: f32 = 0.08;
pub const SALVAGE_MAX: u8 = 3;
pub const SALVAGE_SECONDS: f32 = 4.0;
pub const TURRET_RANGE: f32 = 7.0;
pub const TURRET_INTERVAL: f32 = 1.25;
pub const TURRET_OVERCLOCK_INTERVAL: f32 = 0.85;
pub const TURRET_LIMIT: usize = 2;
/// Miretoad.
pub const MUCUS_BASE: f32 = 55.0;
pub const MUCUS_PER_LEVEL: f32 = 6.0;
pub const MUCUS_SECONDS: f32 = 3.0;
pub const MUCUS_COOLDOWN: f32 = 10.0;
pub const SOGGY_SECONDS: f32 = 4.0;
pub const TONGUE_PULL: f32 = 2.2;
pub const TONGUE_PULL_SECONDS: f32 = 0.24;
/// Starweaver.
pub const ASTRAL_ECHO_MANA: f32 = 25.0;
pub const ASTRAL_ECHO_COOLDOWN: f32 = 1.5;
pub const ORBITING_STARS_COUNT: usize = 4;
pub const ORBITING_STARS_RADIUS: f32 = 2.65;
pub const ORBITING_STARS_DURATION: f32 = 4.5;
pub const ORBITING_STARS_SPEED: f32 = 3.1;
/// Kestrel.
pub const HUNTED_SECONDS: f32 = 4.5;
pub const FALCONS_EYE_SHARE: f32 = 0.35;
pub const FALCONS_EYE_RADIUS: f32 = 2.4;
/// Rumblehorn.
pub const CARAPACE_BASE: f32 = 40.0;
pub const CARAPACE_PER_LEVEL: f32 = 5.0;
pub const CARAPACE_SECONDS: f32 = 2.5;
pub const CARAPACE_COOLDOWN: f32 = 5.0;
/// Sootwhisker.
pub const VOLATILE_MIX_HASTE: f32 = 0.25;
pub const VOLATILE_MIX_SECONDS: f32 = 2.5;
pub const CATALYST_CHAIN_RANGE: f32 = 4.8;
/// Borealis.
pub const WINTERS_GRACE_RANGE: f32 = 6.5;
pub const WINTERS_GRACE_FORTIFY: f32 = 14.0;
pub const WINTERS_GRACE_SECONDS: f32 = 3.0;
pub const WINTERS_GRACE_HASTE: f32 = 0.15;
pub const WINTERS_GRACE_HASTE_SECONDS: f32 = 2.5;
pub const AURORA_VEIL_RALLIED: f32 = 0.15;
pub const STARLIT_SECONDS: f32 = 4.5;
/// Nightlynx.
pub const VEIL_MARK_SECONDS: f32 = 4.5;
pub const VEIL_RESONANCE_BASE: f32 = 22.0;
pub const VEIL_RESONANCE_PER_LEVEL: f32 = 7.0;
pub const VEIL_RESONANCE_ATTACK: f32 = 0.30;
pub const VEIL_BASIC_MANA: f32 = 12.0;
pub const VEIL_BASIC_HASTE: f32 = 0.20;
pub const VEIL_BASIC_HASTE_SECONDS: f32 = 1.5;
pub const VEIL_HASTE: f32 = 0.28;
pub const VEIL_RALLIED: f32 = 0.30;
pub const VEIL_RESONANCE_SECONDS: f32 = 2.5;
pub const VEIL_MANA_REFUND: f32 = 18.0;
pub const VEIL_W_REFUND: f32 = 2.5;
pub const VEIL_RESET_COOLDOWN: f32 = 8.0;
pub const GUARDIAN_ALLY_REACH: f32 = ALLY_POINTER_REACH + 1.2;
pub const GUARDIAN_UNIT_REACH: f32 = 2.6;
pub const GUARDIAN_HASTE: f32 = 0.22;
pub const GUARDIAN_HASTE_SECONDS: f32 = 1.5;
pub const PHANTOM_LUNGE_MISSING: f32 = 0.10;
pub const PHANTOM_LUNGE_PET_CAP: f32 = 200.0;
pub const ECLIPSE_SEVER_BONUS: f32 = 0.35;
pub const ECLIPSE_SEVER_HALF_WIDTH: f32 = 1.5;
/// Ironpaw.
pub const ANVIL_LEASH: f32 = 12.5;
pub const HAMMER_ANVIL_BASE: f32 = 18.0;
pub const HAMMER_ANVIL_PER_LEVEL: f32 = 3.0;
pub const HAMMER_ANVIL_SPELL: f32 = 0.10;
pub const HAMMER_ANVIL_FORTIFY: f32 = 12.0;
pub const HAMMER_ANVIL_FORTIFY_SECONDS: f32 = 2.5;
pub const ANVIL_HASTE: f32 = 0.15;
pub const ANVIL_HASTE_SECONDS: f32 = 0.25;
pub const FORGED_SECONDS: f32 = 3.5;
pub const FORGED_POP_BASE: f32 = 30.0;
pub const FORGED_POP_HP: f32 = 0.06;
pub const FORGED_HEAL_BASE: f32 = 35.0;
pub const FORGED_HEAL_HP: f32 = 0.04;
/// Rimebull.
pub const SHRINE_BELL_COOLDOWN: f32 = 6.0;
pub const SHRINE_BELL_RANGE: f32 = 6.5;
pub const SHRINE_BELL_BASE: f32 = 28.0;
pub const SHRINE_BELL_PER_LEVEL: f32 = 5.0;
pub const SHRINE_BELL_HP: f32 = 0.03;
pub const HORN_RUSH_WINDOW: f32 = 0.30;
pub const HORN_RUSH_WQ_REFUND: f32 = 0.30;
pub const RIME_BELLOW_PULSE_INTERVAL: f32 = 0.8;
pub const RIMEBOUND_SECONDS: f32 = 3.0;
pub const RIMEBOUND_ROOT_SECONDS: f32 = 0.80;
/// Gritfang.
pub const BATTLE_GRIT_WAIT: f32 = 6.0;
pub const BATTLE_GRIT_REGEN: f32 = 0.02;
pub const BLEED_SECONDS: f32 = 4.0;
pub const BLEED_MAX_STACKS: u8 = 5;
pub const CYCLONE_SHRED_INTERVAL: f32 = 0.35;
pub const GUILLOTINE_WINDOW: f32 = 1.5;
pub const GUILLOTINE_REFUND: f32 = 0.60;
/// Cragbeaver.
pub const WALL_HALF_THICK: f32 = 0.55;
pub const WALL_MAX_ACTIVE: usize = 3;
pub const TIMBER_MASON_HASTE: f32 = 0.20;
pub const TIMBER_MASON_HASTE_SECONDS: f32 = 1.8;
pub const TIMBER_MASON_SHIELD_SECONDS: f32 = 2.0;
pub const TIMBER_MASON_COOLDOWN: f32 = 4.0;
pub const WALL_SLAM_STUN: f32 = 1.5;
/// Vesperwing.
pub const TEMPEST_WINGS_HASTE: f32 = 0.22;
pub const TEMPEST_WINGS_SECONDS: f32 = 2.5;
pub const TEMPEST_WINGS_MANA: f32 = 18.0;
pub const RAVEN_ATTACK_RANGE: f32 = 2.8;
pub const RAVEN_MOVE_BONUS: f32 = 0.25;
pub const RAVEN_ATTACK_SPEED_BASE: f32 = 0.45;
pub const RAVEN_ATTACK_SPEED_STEP: f32 = 0.15;
pub const RAVEN_ONHIT_BASE: f32 = 16.0;
pub const RAVEN_ONHIT_PER_LEVEL: f32 = 4.5;
pub const RAVEN_ONHIT_SPELL: f32 = 0.26;
pub const RAVEN_DEFENSE_BASE: f32 = 8.0;
pub const RAVEN_DEFENSE_PER_LEVEL: f32 = 1.2;
pub const TEMPEST_BEACON_HASTE: f32 = 0.24;
pub const THUNDER_DIVE_OVERCHARGE: f32 = 0.35;

pub fn raven_attack_speed(rank: u8) -> f32 {
    RAVEN_ATTACK_SPEED_BASE + RAVEN_ATTACK_SPEED_STEP * f32::from(rank.saturating_sub(1))
}
pub fn raven_onhit_magic(level: u8, stats: &Stats) -> f32 {
    RAVEN_ONHIT_BASE + RAVEN_ONHIT_PER_LEVEL * f32::from(level) + RAVEN_ONHIT_SPELL * stats.spell
}

/// The abilities that alter or empower the caster's next basic attack, as
/// (champion, slot): Blink, Roll, Sun Bite, Updraft, Glide, Snap Jab,
/// Piston Uppercut and Riptide Blast. Each one resets the attack.
pub const ATTACK_RESETS: [(usize, usize); 7] =
    [(1, 2), (5, 2), (7, 0), (FLINTFINCH, 1), (DUSKQUILL, 2), (SNAPJAWS, 0), (SPITJET, 2)];
pub fn resets_attack(champion: usize, slot: usize) -> bool {
    ATTACK_RESETS.contains(&(champion, slot))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    pub kind: EffectKind,
    pub seconds: f32,
    /// The share a Slow takes off walking speed; how far a Knock moves.
    pub strength: f32,
}

/// How an ability is aimed and what it covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A shot along a line. It stops at the first enemy unit, or at the
    /// first champion when it passes through pets.
    Line { width: f32, speed: f32, first_champion: bool },
    /// An instant strike along a short line.
    Strike { width: f32 },
    Cone { degrees: f32 },
    /// Lands on a circle at a point after `delay`.
    Circle { radius: f32, delay: f32 },
    /// A circle that stays for `seconds`.
    Zone { radius: f32, seconds: f32 },
    /// Left on the ground until something sets it off.
    Trap,
    /// Cast on the champion itself.
    Own,
    Ally,
    Enemy,
    /// Thrown along a line to its range, or to the first wall, then reeled
    /// back to the caster. It passes through every unit both ways.
    Toss { width: f32, speed: f32 },
    /// Movement toward the aim: a dash stops at walls, a leap and a blink
    /// cross them.
    Dash,
    Leap,
    Blink,
    Beam { width: f32 },
    Wave { width: f32, speed: f32 },
}
impl Shape {
    /// Movement a Root forbids.
    pub fn moves(self) -> bool {
        matches!(self, Shape::Dash | Shape::Leap | Shape::Blink)
    }
    pub fn crosses_walls(self) -> bool {
        matches!(self, Shape::Leap | Shape::Blink)
    }
    /// Hits everything inside it rather than one target.
    pub fn area(self) -> bool {
        matches!(self, Shape::Cone { .. } | Shape::Circle { .. } | Shape::Zone { .. }
            | Shape::Trap | Shape::Beam { .. } | Shape::Wave { .. } | Shape::Toss { .. })
    }
    /// The radius of the circle it covers at the aim point, if it has one.
    pub fn radius(self) -> f32 {
        match self {
            Shape::Circle { radius, .. } | Shape::Zone { radius, .. } => radius,
            _ => 0.0,
        }
    }
}

/// One ability at every rank. Ultimates use the first three values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbilitySpec {
    pub shape: Shape,
    pub cast_time: f32,
    pub damage: [f32; 5],
    pub attack_ratio: f32,
    pub spell_ratio: f32,
    /// Share of the caster's maximum health added to the damage.
    pub health_ratio: f32,
    pub damage_type: DamageType,
    pub control: Option<Control>,
    pub heal: [f32; 5],
    pub shield: [f32; 5],
    /// Share of the caster's Spell added to a heal or a shield.
    pub support_ratio: f32,
    /// Share of the wearer's maximum health added to a shield.
    pub shield_health_share: f32,
    /// Share of the caster's maximum health added to a shield.
    pub shield_caster_share: f32,
    pub shield_seconds: f32,
    pub untouchable: f32,
    /// How far a movement ability travels.
    pub dash: f32,
    /// The radius of what happens where the ability lands or bursts.
    pub blast: f32,
    /// A second figure by rank; each ability's card says what it is.
    pub power: [f32; 5],
    /// How long the ability's own state lasts, by rank.
    pub seconds: [f32; 5],
    pub cooldown: [f32; 5],
    pub mana: f32,
    pub mana_per_rank: f32,
    pub range: f32,
}

const NONE: [f32; 5] = [0.0; 5];
const fn steps(first: f32, step: f32) -> [f32; 5] {
    [first, first + step, first + step * 2.0, first + step * 3.0, first + step * 4.0]
}
const fn three(first: f32, second: f32, third: f32) -> [f32; 5] {
    [first, second, third, third, third]
}
const BLANK: AbilitySpec = AbilitySpec {
    shape: Shape::Own, cast_time: CAST_TIME,
    damage: NONE, attack_ratio: 0.0, spell_ratio: 0.0, health_ratio: 0.0,
    damage_type: DamageType::Magic,
    control: None, heal: NONE, shield: NONE, support_ratio: 0.0, shield_health_share: 0.0,
    shield_caster_share: 0.0, shield_seconds: 0.0, untouchable: 0.0, dash: 0.0, blast: 0.0,
    power: NONE, seconds: NONE,
    cooldown: NONE, mana: 0.0, mana_per_rank: 0.0, range: 0.0,
};
const PHYSICAL: AbilitySpec = AbilitySpec { damage_type: DamageType::Physical, ..BLANK };
const fn stun(seconds: f32) -> Option<Control> {
    Some(Control { kind: EffectKind::Stun, seconds, strength: 0.0 })
}
const fn root(seconds: f32) -> Option<Control> {
    Some(Control { kind: EffectKind::Root, seconds, strength: 0.0 })
}
const fn slow(strength: f32, seconds: f32) -> Option<Control> {
    Some(Control { kind: EffectKind::Slow, seconds, strength })
}
const fn knock(distance: f32, seconds: f32) -> Option<Control> {
    Some(Control { kind: EffectKind::Knock, seconds, strength: distance })
}
const fn line(width: f32, speed: f32) -> Shape {
    Shape::Line { width, speed, first_champion: false }
}
const fn champion_line(width: f32, speed: f32) -> Shape {
    Shape::Line { width, speed, first_champion: true }
}

fn cinderfox(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 22.5), damage: steps(80.0, 39.0), spell_ratio: 0.72,
            cooldown: steps(5.0, -0.3), mana: 35.0, range: 10.0, ..BLANK },
        1 => AbilitySpec { shape: champion_line(1.05, 20.0), damage: steps(54.0, 26.0),
            spell_ratio: 0.40, control: stun(STUN_STANDARD), cooldown: steps(12.2, -0.85),
            mana: 55.0, range: 8.2, ..BLANK },
        2 => AbilitySpec { shape: Shape::Zone { radius: 3.1, seconds: 3.0 }, cast_time: 0.22,
            damage: steps(28.0, 13.0), spell_ratio: 0.23, blast: 3.1, seconds: [3.0; 5],
            cooldown: steps(13.2, -0.9), mana: 45.0, range: 6.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Circle { radius: 3.0, delay: 0.8 },
            damage: three(240.0, 368.0, 496.0), spell_ratio: 0.86, blast: 3.0,
            cooldown: three(76.0, 66.0, 56.0), mana: 100.0, range: 9.4, ..BLANK },
    }
}
/// Maximum range at which Shadepaw's active Living Shadow fires a ranged bolt
/// at Shadepaw's basic-attack target.
pub const SHADE_SHADOW_AUTO_RANGE: f32 = 8.5;
/// Physical AD scaling of Shadepaw's Living Shadow ranged auto-attack bolt.
pub const SHADE_SHADOW_AUTO_RATIO: f32 = 0.45;

fn shadepaw(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 1.0 }, cast_time: 0.0,
            damage: steps(86.0, 32.0), attack_ratio: 0.82, cooldown: steps(6.0, -0.45),
            mana: 30.0, range: 7.6, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Zone { radius: 1.35, seconds: 5.0 }, cast_time: 0.0,
            untouchable: 0.55, seconds: [5.0; 5],
            cooldown: steps(14.0, -1.0), mana: 44.0, range: 6.2, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Own, cast_time: 0.0,
            damage: steps(82.0, 30.0), attack_ratio: 0.72, blast: 3.2,
            power: steps(48.0, 22.0), control: slow(0.40, 1.8),
            cooldown: steps(6.4, -0.5), mana: 34.0, range: 3.0, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Enemy, cast_time: 0.0,
            damage: three(195.0, 280.0, 365.0), attack_ratio: 0.82,
            power: three(0.26, 0.30, 0.34), cooldown: three(60.0, 50.0, 40.0), mana: 90.0,
            range: 6.8, ..PHYSICAL },
    }
}
fn runewisp(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.05, 27.5), damage: steps(80.0, 30.0), spell_ratio: 0.66,
            power: steps(32.0, 13.0), cooldown: steps(3.75, -0.22), mana: 25.0, range: 9.0,
            ..BLANK },
        1 => AbilitySpec { shape: champion_line(1.05, 20.0), damage: steps(76.0, 30.0),
            spell_ratio: 0.50, control: root(STUN_STANDARD), cooldown: steps(12.0, -0.5),
            mana: 52.0, range: 8.2, ..BLANK },
        2 => AbilitySpec { shape: Shape::Zone { radius: 2.8, seconds: 5.0 }, cast_time: 0.22,
            damage: steps(60.0, 22.0), spell_ratio: 0.46, blast: 3.6, seconds: [5.0; 5],
            cooldown: steps(12.5, -0.8), mana: 42.0, range: 7.4, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 3.7, seconds: 5.0 },
            damage: three(56.0, 86.0, 116.0), spell_ratio: 0.25, blast: 3.8,
            control: Some(Control { kind: EffectKind::Silence, seconds: ARC_STORM_SILENCE,
                strength: 0.0 }),
            seconds: [5.0; 5], cooldown: three(86.0, 76.0, 66.0), mana: 100.0, range: 9.4,
            ..BLANK },
    }
}
fn thornhide(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Cone { degrees: 95.0 }, cast_time: 0.22,
            damage: steps(78.0, 34.0), attack_ratio: 0.62, health_ratio: 0.052,
            cooldown: steps(4.8, -0.35), mana: 26.0, range: 5.0, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, shield: steps(124.0, 44.0), shield_seconds: 3.0,
            control: Some(Control { kind: EffectKind::Taunt, seconds: 1.45, strength: 0.0 }),
            blast: 4.4, range: 4.4, cooldown: steps(13.5, -0.9), mana: 48.0, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(74.0, 32.0),
            attack_ratio: 0.54, control: knock(1.5, 0.4), dash: 6.0,
            cooldown: steps(9.5, -0.7), mana: 42.0, range: 6.0, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.5, delay: 0.65 }, cast_time: 0.30,
            damage: three(185.0, 295.0, 405.0), attack_ratio: 0.72, health_ratio: 0.06,
            control: stun(STUN_HEAVY), blast: 4.5,
            cooldown: three(94.0, 84.0, 74.0), mana: 100.0, range: 7.4, ..PHYSICAL },
    }
}
fn misttail(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.05, 25.0), damage: steps(72.0, 34.0), spell_ratio: 0.62,
            control: slow(0.2, 1.5), cooldown: [5.4, 5.05, 4.7, 4.35, 4.0], mana: 30.0,
            range: 8.8, ..BLANK },
        1 => AbilitySpec { shape: Shape::Ally, heal: steps(148.0, 56.0), support_ratio: 0.80,
            cooldown: steps(7.8, -0.5), mana: 60.0, mana_per_rank: 5.0, range: 8.8, ..BLANK },
        2 => AbilitySpec { shape: Shape::Wave { width: 3.4, speed: 12.0 }, cast_time: 0.22,
            damage: steps(64.0, 28.0), spell_ratio: 0.30, heal: steps(94.0, 36.0),
            support_ratio: 0.44, control: knock(2.2, 0.30),
            cooldown: steps(10.0, -0.75), mana: 50.0, range: 7.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.0, seconds: 5.0 },
            heal: three(70.0, 108.0, 146.0), shield: three(138.0, 205.0, 272.0),
            shield_seconds: 3.5, support_ratio: 0.38, blast: 4.0, seconds: [5.0; 5],
            cooldown: three(96.0, 84.0, 72.0), mana: 100.0, range: 7.5, ..BLANK },
    }
}
fn voltkit(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.05, 27.5), damage: steps(80.0, 36.0), attack_ratio: 1.02,
            cooldown: steps(5.4, -0.4), mana: 35.0, range: 10.2, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Trap, damage: steps(40.0, 25.0), spell_ratio: 0.4,
            control: stun(STUN_SHORT), blast: SNARE_TRIGGER, seconds: [SNARE_SECONDS; 5],
            cooldown: steps(15.5, -1.0), mana: 50.0, range: 8.1, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, dash: 3.5,
            seconds: [ROLL_SECONDS; 5], cooldown: steps(9.6, -0.85), mana: 40.0, range: 3.5,
            ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Beam { width: 1.4 }, cast_time: 0.5,
            damage: three(250.0, 375.0, 500.0), attack_ratio: 1.02,
            cooldown: three(82.0, 70.0, 58.0), mana: 100.0, range: 16.0, ..PHYSICAL },
    }
}
fn frostmole(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.35, 22.0), cast_time: 0.18, damage: steps(48.0, 36.0),
            attack_ratio: 0.58, spell_ratio: 0.38, control: slow(0.35, 1.8), blast: 2.6,
            cooldown: steps(6.6, -0.40), mana: 35.0, range: 9.2, ..PHYSICAL },
        1 => AbilitySpec { shape: line(1.85, 20.0), cast_time: 0.16, damage: steps(62.0, 28.0),
            spell_ratio: 0.55, control: slow(0.30, 1.8),
            shield: steps(72.0, 32.0), support_ratio: 0.45, shield_caster_share: 0.055,
            shield_seconds: 3.0, heal: steps(32.0, 16.0), power: steps(0.20, 0.03),
            blast: 3.4, seconds: [2.5; 5], cooldown: steps(11.0, -0.65), mana: 45.0,
            range: 9.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.0, damage: steps(52.0, 38.0),
            attack_ratio: 0.62, health_ratio: 0.05, control: knock(2.4, 0.35),
            dash: 7.5, blast: 3.4, seconds: [0.30; 5],
            cooldown: steps(12.0, -0.70), mana: 45.0, range: 7.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Leap, cast_time: 0.22,
            damage: three(150.0, 248.0, 345.0), attack_ratio: 0.58, spell_ratio: 0.55,
            control: stun(1.35), dash: 8.2, blast: 4.4, power: three(0.36, 0.44, 0.52),
            seconds: [0.45; 5], cooldown: three(90.0, 80.0, 70.0), mana: 100.0, range: 8.2,
            ..BLANK },
    }
}
fn sunhound(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 1.7 }, cast_time: 0.0,
            power: steps(66.0, 46.0), attack_ratio: 0.76,
            dash: 3.4, seconds: [SUN_BITE_SECONDS; 5], cooldown: steps(4.4, -0.35), mana: 30.0,
            range: 4.5, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Cone { degrees: 95.0 }, damage: steps(72.0, 48.0),
            attack_ratio: 0.74, control: slow(0.3, 1.5), shield: steps(88.0, 46.0),
            shield_seconds: 3.0, cooldown: steps(8.2, -0.45), mana: 48.0, range: 4.8,
            ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.22, damage: steps(78.0, 48.0),
            attack_ratio: 0.74, dash: 6.8, blast: 2.4, seconds: [0.35; 5],
            cooldown: steps(9.6, -0.7), mana: 45.0, range: 6.8, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Leap, cast_time: 0.45,
            damage: three(215.0, 340.0, 465.0), attack_ratio: 0.90,
            dash: 9.2, blast: 3.4, power: three(0.42, 0.56, 0.70),
            seconds: [FRENZY_SECONDS; 5], cooldown: three(84.0, 70.0, 56.0), mana: 100.0,
            range: 9.2, ..PHYSICAL },
    }
}
fn tidemink(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 25.0), damage: steps(70.0, 32.0), spell_ratio: 0.62,
            cooldown: [5.0, 4.6, 4.2, 3.8, 3.5], mana: 28.0, range: 8.8, ..BLANK },
        1 => AbilitySpec { shape: Shape::Ally,
            shield: steps(155.0, 58.0), support_ratio: 0.74,
            shield_seconds: 3.8, cooldown: steps(8.4, -0.5), mana: 55.0, range: 8.8, ..BLANK },
        2 => AbilitySpec { shape: Shape::Zone { radius: 3.3, seconds: 2.5 }, cast_time: 0.22,
            damage: steps(74.0, 34.0), spell_ratio: 0.52, blast: 3.3, seconds: [2.5; 5],
            cooldown: steps(11.6, -0.80), mana: 46.0, range: 6.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Wave { width: 5.0, speed: 13.0 },
            damage: three(130.0, 210.0, 290.0), spell_ratio: 0.58,
            control: knock(HIGH_TIDE_CARRY, HIGH_TIDE_CARRY / 13.0),
            shield: three(155.0, 235.0, 315.0), support_ratio: 0.58, shield_seconds: 3.6,
            cooldown: three(86.0, 74.0, 62.0), mana: 100.0, range: HIGH_TIDE_LENGTH, ..BLANK },
    }
}
fn prismink(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 26.0), cast_time: 0.20, damage: steps(80.0, 28.0),
            spell_ratio: 0.54, control: slow(0.25, 1.5), seconds: [PAINT_POOL_SECONDS; 5],
            cooldown: steps(5.0, -0.3), mana: 30.0, range: 9.2, ..BLANK },
        1 => AbilitySpec { shape: Shape::Circle { radius: 2.6, delay: 0.45 }, cast_time: 0.20,
            damage: steps(80.0, 28.0), spell_ratio: 0.50, control: root(0.85), blast: 2.6,
            seconds: [4.5; 5], cooldown: steps(10.0, -0.7), mana: 45.0, range: 8.6, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(72.0, 26.0),
            spell_ratio: 0.46, control: root(1.25), dash: 5.2, blast: 3.4,
            shield: steps(78.0, 26.0), support_ratio: 0.28, shield_seconds: 2.6,
            cooldown: steps(10.5, -0.7), mana: 45.0, range: 5.2, ..BLANK },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.5, delay: 0.60 }, cast_time: 0.25,
            damage: three(155.0, 235.0, 315.0), spell_ratio: 0.58, control: root(1.5),
            blast: 4.5, seconds: [5.0; 5], cooldown: three(90.0, 78.0, 66.0),
            mana: 100.0, range: 8.8, ..BLANK },
    }
}
fn flintfinch(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 25.0), cast_time: 0.20,
            damage: steps(88.0, 40.0), attack_ratio: 1.02, cooldown: steps(5.8, -0.4),
            mana: 38.0, range: 8.8, ..PHYSICAL },
        1 => AbilitySpec { cast_time: 0.0, power: steps(0.48, 0.08),
            control: slow(UPDRAFT_SLOW, UPDRAFT_SLOW_SECONDS), seconds: [UPDRAFT_SECONDS; 5],
            cooldown: steps(12.8, -0.85), mana: 40.0, ..PHYSICAL },
        2 => AbilitySpec { shape: line(1.1, 25.0), damage: steps(68.0, 32.0), attack_ratio: 0.68,
            control: knock(2.0, 0.35), cooldown: steps(13.0, -0.9), mana: 45.0, range: 7.5,
            ..PHYSICAL },
        _ => AbilitySpec { cast_time: 0.0, power: three(0.58, 0.78, 0.98),
            seconds: three(7.5, 8.5, 9.5), cooldown: three(86.0, 76.0, 66.0), mana: 100.0,
            range: ROOST_RANGE, ..PHYSICAL },
    }
}
fn hookbill(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.05, 23.5), cast_time: 0.25, damage: steps(138.0, 64.0),
            attack_ratio: 0.65, spell_ratio: 0.96, health_ratio: 0.07, control: knock(4.0, 0.5),
            shield: steps(135.0, 56.0), shield_caster_share: 0.07,
            shield_seconds: REEL_SHIELD_SECONDS, cooldown: steps(6.4, -0.45), mana: 40.0,
            range: 8.8, ..PHYSICAL },
        1 => AbilitySpec { shape: line(1.15, 22.0), cast_time: 0.20, damage: steps(134.0, 60.0),
            attack_ratio: 0.65, spell_ratio: 0.92, health_ratio: 0.07, control: knock(6.8, 0.48),
            seconds: [1.30; 5], cooldown: steps(6.8, -0.45), mana: 40.0,
            range: 6.8, ..PHYSICAL },
        2 => AbilitySpec { shape: line(1.15, 24.0), cast_time: 0.18, damage: steps(106.0, 50.0),
            attack_ratio: 0.58, spell_ratio: 0.85, health_ratio: 0.06, control: knock(1.6, 0.25),
            shield: steps(160.0, 64.0), shield_caster_share: 0.09, shield_seconds: 3.8,
            seconds: [4.5; 5], cooldown: steps(7.4, -0.50), mana: 38.0,
            range: 8.2, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.5, delay: 0.50 },
            damage: three(345.0, 525.0, 705.0), attack_ratio: 0.84, spell_ratio: 1.25,
            health_ratio: 0.12, control: root(1.90),
            blast: 4.5, seconds: three(1.90, 2.10, 2.30), cooldown: three(50.0, 42.0, 34.0),
            mana: 100.0, range: 8.0, ..BLANK },
    }
}
fn sleetjaw(slot: usize) -> AbilitySpec {
    // Velor, the Inkblade (#12): Living Calligraphy ink-puddle assassin.
    match slot {
        0 => AbilitySpec { shape: Shape::Zone { radius: 3.4, seconds: 10.0 }, cast_time: 0.20,
            damage: steps(50.0, 20.0), attack_ratio: 0.42, spell_ratio: 0.42, blast: 3.4,
            seconds: [10.0; 5], cooldown: steps(10.4, -0.65), mana: 45.0, range: 8.4,
            ..PHYSICAL },
        1 => AbilitySpec { shape: line(2.2, 24.0), cast_time: 0.16, damage: steps(64.0, 22.0),
            attack_ratio: 0.58, spell_ratio: 0.45, control: slow(0.35, 2.0),
            blast: 2.3, seconds: [6.5; 5], cooldown: steps(11.5, -0.70),
            mana: 45.0, range: 8.8, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(54.0, 22.0),
            attack_ratio: 0.58, dash: 5.8, cooldown: steps(7.0, -0.45), mana: 30.0, range: 5.8,
            ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Enemy, cast_time: 0.0, damage: three(140.0, 210.0, 280.0),
            attack_ratio: 0.70, power: three(0.46, 0.56, 0.66), blast: 3.0, seconds: [8.0; 5],
            cooldown: three(80.0, 68.0, 56.0), mana: 100.0, range: 7.5, ..PHYSICAL },
    }
}
fn duskquill(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.10, 28.0), damage: steps(80.0, 33.0), attack_ratio: 0.84,
            cooldown: steps(5.0, -0.32), mana: 28.0, range: 9.6, ..PHYSICAL },
        1 => AbilitySpec { cast_time: 0.0, power: steps(34.0, 13.0), attack_ratio: QUILL_ATTACK,
            cooldown: steps(7.2, -0.48), mana: 42.0, range: 11.4, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.0, dash: 4.8,
            seconds: [GLIDE_ARMED; 5], cooldown: steps(11.4, -0.8), mana: 42.0, range: 4.8,
            ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Cone { degrees: 36.0 }, cast_time: 0.35,
            damage: three(195.0, 285.0, 375.0), attack_ratio: 0.90,
            cooldown: three(70.0, 60.0, 50.0), mana: 100.0, range: 9.2, ..PHYSICAL },
    }
}
fn voltram(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 29.0), cast_time: 0.16,
            damage: steps(68.0, 15.0), spell_ratio: 0.32, control: slow(0.25, 1.2),
            seconds: [TESLA_SPIKE_SECONDS; 5],
            cooldown: steps(5.6, -0.35), mana: 30.0, range: 9.2, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.16, damage: steps(66.0, 15.0),
            spell_ratio: 0.28, control: slow(0.28, 1.3), blast: 9.5,
            shield: steps(64.0, 14.0), support_ratio: 0.14, shield_seconds: 2.5,
            cooldown: steps(10.2, -0.60), mana: 45.0, range: 9.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Enemy, cast_time: 0.0, damage: steps(46.0, 10.0),
            spell_ratio: 0.18, dash: 6.4, power: [4.0, 5.0, 5.0, 6.0, 7.0],
            cooldown: [3.4, 3.2, 3.0, 2.8, 2.6], mana: 18.0, range: 6.4, ..BLANK },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.8, delay: 0.45 }, cast_time: 0.22,
            damage: three(84.0, 112.0, 140.0), spell_ratio: 0.24, control: stun(1.0),
            blast: 4.8, seconds: [1.20; 5], cooldown: three(90.0, 78.0, 66.0),
            mana: 100.0, range: 9.5, ..BLANK },
    }
}
fn glimmerbell(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.20, 21.0), damage: steps(60.0, 26.0), spell_ratio: 0.66,
            control: slow(0.20, 1.5), cooldown: steps(5.6, -0.3), mana: 30.0, range: 7.8, ..BLANK },
        1 => AbilitySpec { shape: Shape::Ally, cast_time: 0.22, heal: steps(88.0, 34.0),
            support_ratio: 0.58, shield: steps(96.0, 36.0), shield_seconds: 3.5,
            cooldown: steps(8.8, -0.5), mana: 52.0, range: 7.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Zone { radius: 3.4, seconds: 4.5 }, cast_time: 0.22,
            damage: steps(44.0, 21.0), spell_ratio: 0.48, heal: steps(36.0, 15.0),
            support_ratio: 0.25, blast: 3.4, seconds: [4.5; 5],
            cooldown: steps(13.2, -0.75), mana: 50.0, range: 7.0, ..BLANK },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.4, delay: 0.55 }, cast_time: 0.22,
            damage: three(135.0, 215.0, 295.0), spell_ratio: 0.78, control: stun(1.35),
            heal: three(105.0, 165.0, 225.0), support_ratio: 0.48, blast: 4.4,
            cooldown: three(94.0, 84.0, 74.0), mana: 100.0, range: 6.5, ..BLANK },
    }
}
fn cinderclaw(slot: usize) -> AbilitySpec {
    match slot {
        // Ignis, the Ashen Forgemaster:
        // Q Pyre Strike (wide 100° crescent glaive sweep + outer sweet spot + Smoldering Cinders)
        0 => AbilitySpec { shape: Shape::Cone { degrees: 100.0 }, cast_time: 0.22,
            damage: steps(52.0, 24.0), attack_ratio: 0.50, spell_ratio: 0.28,
            control: slow(0.30, 1.5), blast: 2.2, seconds: [3.0; 5],
            cooldown: steps(6.4, -0.40), mana: 35.0, range: 5.8, ..PHYSICAL },
        // W Blast Furnace (max-HP shield burning foes every 0.5s; recast after 1.5s to detonate & knock back!)
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(42.0, 20.0),
            spell_ratio: 0.32, health_ratio: 0.025, shield: steps(74.0, 28.0),
            shield_caster_share: 0.06, shield_seconds: 3.5, blast: 3.6, seconds: [3.5; 5],
            cooldown: steps(13.0, -0.75), mana: 45.0, range: 3.6, ..BLANK },
        // E Molten Surge (magma dash knocking foes aside, leaving a 3s slowing molten trail + 30% haste)
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0,
            damage: steps(48.0, 22.0), spell_ratio: 0.40, attack_ratio: 0.20,
            control: knock(2.0, 0.32), dash: 6.2, blast: 2.6, seconds: [3.0; 5],
            cooldown: steps(12.0, -0.70), mana: 45.0, range: 6.2, ..BLANK },
        // R Cataclysmic Inferno (skyward leap & glaive slam knocking up foes + 6s Inferno Field + Max Heat & armor!)
        _ => AbilitySpec { shape: Shape::Leap, cast_time: 0.25,
            damage: three(135.0, 210.0, 285.0), spell_ratio: 0.62, attack_ratio: 0.24,
            control: stun(1.10), dash: 7.5, blast: 4.8, seconds: [6.0; 5],
            cooldown: three(96.0, 86.0, 76.0), mana: 100.0, range: 7.5, ..BLANK },
    }
}
fn tinkertusk(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 22.0), damage: steps(54.0, 26.0), attack_ratio: 0.76,
            cooldown: steps(5.8, -0.4), mana: 32.0, range: 7.8, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Zone { radius: TURRET_RANGE, seconds: 8.0 }, cast_time: 0.22,
            damage: steps(17.0, 8.5), attack_ratio: 0.26, blast: TURRET_RANGE, seconds: [8.0; 5],
            cooldown: steps(12.6, -0.75), mana: 42.0, range: 5.8, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, power: steps(0.16, 0.03),
            seconds: [3.2; 5], blast: 6.5, cooldown: steps(15.5, -0.75), mana: 42.0, range: 6.5,
            ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.2, delay: 0.60 }, cast_time: 0.22,
            damage: three(148.0, 240.0, 330.0), attack_ratio: 0.84, control: slow(0.30, 2.0),
            blast: 4.2, cooldown: three(86.0, 76.0, 66.0), mana: 100.0, range: 10.5, ..PHYSICAL },
    }
}
fn miretoad(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.20, 24.0), cast_time: 0.22, damage: steps(72.0, 38.0),
            spell_ratio: 0.60, health_ratio: 0.056, control: slow(0.35, 2.2),
            cooldown: steps(5.4, -0.38), mana: 35.0, range: 7.4, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.22, damage: steps(68.0, 35.0),
            spell_ratio: 0.50, health_ratio: 0.052,
            control: Some(Control { kind: EffectKind::Silence, seconds: 1.5, strength: 0.0 }),
            blast: 4.2, cooldown: steps(11.4, -0.72), mana: 48.0, range: 4.2, ..BLANK },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.22, damage: steps(72.0, 36.0),
            health_ratio: 0.068, dash: 7.0, blast: 2.8, seconds: [0.44; 5],
            cooldown: steps(9.5, -0.68), mana: 45.0, range: 7.0, ..BLANK },
        _ => AbilitySpec { shape: Shape::Enemy, cast_time: 0.22,
            damage: three(175.0, 275.0, 375.0), health_ratio: 0.095,
            control: knock(3.8, 0.55), shield: three(195.0, 295.0, 395.0),
            shield_caster_share: 0.095, shield_seconds: 3.8, blast: 3.2,
            cooldown: three(86.0, 76.0, 66.0), mana: 100.0, range: 2.1, ..BLANK },
    }
}
fn starweaver(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Zone { radius: 3.1, seconds: 999.0 }, cast_time: 0.18,
            damage: steps(50.0, 20.0), spell_ratio: 0.40, control: slow(0.20, 1.2), blast: 3.1,
            seconds: [999.0; 5], cooldown: steps(5.0, -0.35), mana: 30.0, range: 8.5, ..BLANK },
        1 => AbilitySpec { shape: Shape::Zone { radius: 2.5, seconds: 999.0 }, cast_time: 0.14,
            damage: steps(54.0, 21.0), spell_ratio: 0.42, blast: 2.5,
            seconds: [999.0; 5], cooldown: steps(9.2, -0.5), mana: 45.0,
            range: 9.2, ..BLANK },
        2 => AbilitySpec { shape: Shape::Own, cast_time: 0.22, damage: steps(52.0, 20.0),
            spell_ratio: 0.34, blast: 4.2,
            cooldown: steps(14.5, -0.75), mana: 50.0, range: 8.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.6, delay: 0.45 }, cast_time: 0.20,
            damage: three(145.0, 215.0, 285.0), spell_ratio: 0.52, control: stun(0.45),
            blast: 4.6, cooldown: three(90.0, 80.0, 70.0), mana: 100.0, range: 8.5, ..BLANK },
    }
}
fn kestrel(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.25, 18.0), cast_time: 0.16,
            damage: steps(74.0, 32.0), attack_ratio: 0.78, cooldown: steps(5.8, -0.35), mana: 35.0,
            range: 13.5, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Zone { radius: 1.55, seconds: 10.0 }, cast_time: 0.12,
            damage: steps(52.0, 24.0), attack_ratio: 0.50,
            shield: steps(72.0, 26.0), shield_seconds: 2.5,
            blast: 2.8, seconds: [10.0; 5], cooldown: steps(9.0, -0.50), mana: 40.0, range: 7.5,
            ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(64.0, 28.0),
            attack_ratio: 0.68, control: knock(2.2, 0.35), dash: 5.8, blast: 2.2,
            cooldown: steps(11.0, -0.65), mana: 45.0, range: 5.8, ..PHYSICAL },
        _ => AbilitySpec { shape: line(1.45, 22.0), cast_time: 0.18,
            damage: three(115.0, 175.0, 235.0), attack_ratio: 0.72, control: stun(1.0),
            blast: 5.2, seconds: [6.0; 5], cooldown: three(76.0, 66.0, 56.0), mana: 100.0,
            range: 13.5, ..PHYSICAL },
    }
}
fn rumblehorn(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Zone { radius: 2.3, seconds: 45.0 }, cast_time: 0.14,
            damage: steps(72.0, 32.0), attack_ratio: 0.72, control: stun(1.0),
            blast: 2.7, seconds: [45.0; 5], cooldown: steps(7.0, -0.45), mana: 35.0,
            range: 6.5, ..PHYSICAL },
        1 => AbilitySpec { shape: line(1.25, 24.0), cast_time: 0.16, damage: steps(64.0, 28.0),
            attack_ratio: 0.65, control: slow(0.50, 1.8), blast: 2.2, seconds: [4.5; 5],
            cooldown: steps(10.5, -0.60), mana: 45.0, range: 9.2, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(62.0, 26.0),
            attack_ratio: 0.60, control: slow(0.35, 1.75), dash: 5.4, blast: 2.2,
            seconds: [1.75; 5], cooldown: steps(12.0, -0.65), mana: 50.0, range: 5.4,
            ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Zone { radius: 5.8, seconds: 8.0 }, cast_time: 0.22,
            damage: three(150.0, 235.0, 320.0), attack_ratio: 0.75, control: stun(0.9),
            blast: 5.8, seconds: [8.0; 5], cooldown: three(86.0, 76.0, 66.0), mana: 100.0,
            range: 5.8, ..PHYSICAL },
    }
}
fn sootwhisker(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 22.0), cast_time: 0.22,
            damage: steps(32.0, 15.0), spell_ratio: 0.33, blast: 2.8, seconds: [4.5; 5],
            cooldown: steps(7.2, -0.35), mana: 35.0, range: 7.8, ..BLANK },
        1 => AbilitySpec { shape: Shape::Zone { radius: 3.2, seconds: 4.0 }, cast_time: 0.22,
            damage: steps(28.0, 14.0), spell_ratio: 0.24, control: slow(0.28, 1.5), blast: 3.2,
            seconds: [4.0; 5], cooldown: steps(13.8, -0.75), mana: 45.0, range: 7.0, ..BLANK },
        2 => AbilitySpec { shape: line(1.05, 27.0), cast_time: 0.22,
            damage: steps(34.0, 16.0), spell_ratio: 0.35, blast: 3.8,
            cooldown: steps(11.6, -0.55), mana: 45.0, range: 9.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.8, seconds: 4.5 }, cast_time: 0.25,
            damage: three(16.0, 24.0, 32.0), spell_ratio: 0.11, heal: three(11.0, 17.0, 23.0),
            support_ratio: 0.10, control: slow(0.25, 1.0), blast: 4.8, seconds: [4.5; 5],
            cooldown: three(96.0, 84.0, 72.0), mana: 100.0, range: 7.5, ..BLANK },
    }
}
fn borealis(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Cone { degrees: 110.0 }, cast_time: 0.22,
            damage: steps(54.0, 24.0), spell_ratio: 0.40, health_ratio: 0.038,
            control: slow(0.25, 1.8), cooldown: steps(5.9, -0.35), mana: 32.0, range: 5.4,
            ..BLANK },
        1 => AbilitySpec { shape: Shape::Zone { radius: 3.6, seconds: 4.0 }, cast_time: 0.22,
            shield: steps(58.0, 23.0), support_ratio: 0.36, shield_caster_share: 0.052,
            shield_seconds: 3.2, blast: 3.6, seconds: [4.0; 5],
            cooldown: steps(12.5, -0.75), mana: 48.0, range: 6.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(54.0, 23.0),
            spell_ratio: 0.46, health_ratio: 0.040, heal: steps(22.0, 10.0), support_ratio: 0.24,
            dash: 5.0, blast: 2.6, cooldown: steps(11.2, -0.7), mana: 45.0, range: 5.0,
            ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.4, seconds: 4.0 }, cast_time: 0.25,
            damage: three(36.0, 48.0, 60.0), spell_ratio: 0.20, heal: three(20.0, 28.0, 35.0),
            support_ratio: 0.13, control: slow(0.30, 1.0), blast: 4.4, seconds: [4.0; 5],
            cooldown: three(96.0, 86.0, 76.0), mana: 100.0, range: 11.5, ..BLANK },
    }
}
fn nightlynx(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.35, 27.0), cast_time: 0.22, damage: steps(58.0, 34.0),
            attack_ratio: 0.80, cooldown: steps(7.4, -0.45), mana: 35.0, range: 10.5, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Ally, cast_time: 0.0, shield: steps(64.0, 26.0),
            attack_ratio: 0.55, shield_seconds: 2.5, cooldown: steps(13.5, -0.8), mana: 45.0,
            range: 7.5, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(72.0, 33.0),
            attack_ratio: 0.82, cooldown: steps(10.4, -0.55), mana: 40.0, range: 13.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Dash, cast_time: 0.22, damage: steps(155.0, 92.0),
            attack_ratio: 1.05, dash: 6.5, blast: 1.6, cooldown: steps(80.0, -10.0), mana: 80.0,
            range: 6.5, ..PHYSICAL },
    }
}
fn ironpaw(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 2.1 }, cast_time: 0.22,
            damage: steps(64.0, 28.0), spell_ratio: 0.20, attack_ratio: 0.35,
            control: slow(0.25, 1.5), cooldown: steps(4.2, -0.35), mana: 30.0, range: 8.2,
            ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.22, damage: steps(62.0, 28.0),
            spell_ratio: 0.18, health_ratio: 0.035, control: slow(0.30, 1.5),
            shield: steps(78.0, 28.0), shield_caster_share: 0.05, shield_seconds: 2.8,
            blast: 3.4, cooldown: steps(8.0, -0.5), mana: 45.0, range: 3.4, ..BLANK },
        2 => AbilitySpec { shape: Shape::Own, cast_time: 0.22, damage: steps(54.0, 24.0),
            attack_ratio: 0.40, spell_ratio: 0.18, control: knock(2.4, 0.28),
            shield: steps(62.0, 22.0), shield_caster_share: 0.04, shield_seconds: 2.5,
            blast: 3.2, cooldown: steps(9.5, -0.5), mana: 45.0, range: 8.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.4, delay: 0.55 }, cast_time: 0.22,
            damage: three(150.0, 240.0, 330.0), spell_ratio: 0.34, health_ratio: 0.05,
            control: stun(STUN_STANDARD), blast: 4.4, cooldown: three(90.0, 80.0, 70.0),
            mana: 100.0, range: ANVIL_LEASH, ..BLANK },
    }
}
fn rimebull(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.4, 19.5), cast_time: 0.22, damage: steps(68.0, 30.0),
            spell_ratio: 0.68, health_ratio: 0.035, control: slow(0.30, 1.8), blast: 2.6,
            cooldown: steps(6.2, -0.4), mana: 38.0, range: 8.2, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(46.0, 20.0),
            spell_ratio: 0.65, health_ratio: 0.025, control: knock(2.4, 0.35),
            shield: steps(92.0, 34.0), support_ratio: 0.48, shield_caster_share: 0.055,
            shield_seconds: 3.0, blast: 5.5, power: steps(0.20, 0.03),
            cooldown: steps(12.2, -0.75), mana: 50.0, range: 5.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Circle { radius: 2.9, delay: 0.45 }, cast_time: 0.22,
            damage: steps(64.0, 28.0), spell_ratio: 0.65, health_ratio: 0.03,
            control: root(1.25), blast: 2.9, cooldown: steps(11.6, -0.7), mana: 46.0,
            range: 7.4, ..BLANK },
        _ => AbilitySpec { shape: Shape::Wave { width: 5.0, speed: 13.5 }, cast_time: 0.22,
            damage: three(145.0, 225.0, 305.0), spell_ratio: 0.92, health_ratio: 0.04,
            control: stun(1.25), cooldown: three(96.0, 84.0, 72.0), mana: 100.0,
            range: 10.5, ..BLANK },
    }
}
fn gritfang(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 1.4 }, cast_time: 0.22,
            damage: steps(68.0, 34.0), attack_ratio: 0.86, control: slow(0.25, 1.4),
            cooldown: steps(5.8, -0.4), mana: 30.0, range: 4.0, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0,
            damage: steps(56.0, 28.0), attack_ratio: 0.55, health_ratio: 0.05,
            control: slow(0.30, 1.5), shield: steps(96.0, 38.0), shield_caster_share: 0.09,
            shield_seconds: 2.8, blast: 3.6, power: steps(14.0, 4.0),
            cooldown: steps(12.5, -0.75), mana: 40.0, range: 3.6, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0,
            damage: steps(70.0, 34.0), attack_ratio: 0.80, control: knock(2.2, 0.35),
            dash: 5.5, blast: 2.2, cooldown: steps(10.5, -0.65), mana: 42.0,
            range: 5.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Leap, cast_time: 0.22,
            damage: three(185.0, 295.0, 405.0), attack_ratio: 0.90, health_ratio: 0.08,
            control: stun(1.15), dash: 6.5, blast: 3.4, seconds: [0.38; 5],
            cooldown: three(86.0, 76.0, 66.0), mana: 100.0, range: 6.5, ..PHYSICAL },
    }
}
fn cragbeaver(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 1.4 }, cast_time: 0.22,
            damage: steps(66.0, 30.0), spell_ratio: 0.52, health_ratio: 0.04,
            control: slow(0.25, 1.5), seconds: [5.5; 5],
            cooldown: steps(4.6, -0.35), mana: 32.0, range: 10.5, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.22,
            damage: steps(84.0, 38.0), spell_ratio: 0.65, health_ratio: 0.045,
            control: slow(0.35, 2.0), blast: 3.8,
            cooldown: steps(9.5, -0.5), mana: 42.0, range: 11.0, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0,
            damage: steps(70.0, 32.0), attack_ratio: 0.62, health_ratio: 0.05,
            control: knock(3.4, 0.40), dash: 5.4, blast: 2.0,
            cooldown: steps(9.8, -0.65), mana: 42.0, range: 5.4, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Circle { radius: 4.5, delay: 0.35 }, cast_time: 0.22,
            damage: three(180.0, 285.0, 390.0), spell_ratio: 0.70, health_ratio: 0.065,
            control: slow(0.45, 2.5), blast: 4.5, seconds: [6.0; 5],
            cooldown: three(86.0, 76.0, 66.0), mana: 100.0, range: 8.5, ..BLANK },
    }
}
fn vesperwing(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.35, 21.0), cast_time: 0.22,
            damage: steps(88.0, 20.0), spell_ratio: 0.50, control: slow(0.25, 1.5),
            cooldown: steps(6.8, -0.4), mana: 35.0, range: 9.0, ..BLANK },
        1 => AbilitySpec { shape: Shape::Zone { radius: 3.4, seconds: 4.5 }, cast_time: 0.22,
            damage: steps(74.0, 16.0), spell_ratio: 0.36, blast: 3.4, seconds: [4.5; 5],
            cooldown: steps(10.6, -0.65), mana: 45.0, range: 7.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Cone { degrees: 75.0 }, cast_time: 0.22,
            damage: steps(82.0, 18.0), spell_ratio: 0.44, control: knock(2.4, 0.25),
            shield: steps(92.0, 22.0), shield_caster_share: 0.05, shield_seconds: 2.2,
            cooldown: steps(10.6, -0.6), mana: 45.0, range: 6.2, ..BLANK },
        _ => AbilitySpec { shape: Shape::Own, cast_time: 0.0,
            cooldown: three(5.0, 4.4, 3.8), mana: 0.0, ..BLANK },
    }
}
pub fn vesperwing_feral_spec(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0,
            damage: steps(78.0, 22.0), spell_ratio: 0.46, attack_ratio: 0.36,
            control: slow(0.30, 1.5), dash: 6.5, blast: 1.4,
            cooldown: steps(7.6, -0.4), mana: 35.0, range: 6.5, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0,
            damage: steps(74.0, 20.0), spell_ratio: 0.42, control: knock(1.6, 0.25),
            blast: 3.8, cooldown: steps(8.6, -0.5), mana: 45.0, range: 3.8, ..BLANK },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.0,
            damage: steps(88.0, 24.0), spell_ratio: 0.52, control: stun(0.95),
            dash: 6.0, blast: 3.2, seconds: [0.35; 5],
            cooldown: steps(10.0, -0.5), mana: 50.0, range: 6.0, ..BLANK },
        _ => vesperwing(3),
    }
}
/// Timed countdown fuse for Steampango R (Overpressure Meltdown) so pressing R,
/// firing Q (Boiler Grapple), and zipping onto a target detonates right on arrival.
pub const BOILER_DETONATE_FUSE: f32 = 1.35;

fn kettleshell(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 25.0), cast_time: 0.18, damage: steps(78.0, 34.0),
            attack_ratio: 0.68, spell_ratio: 0.45, control: stun(0.95),
            cooldown: steps(10.0, -0.7), mana: 42.0, range: 10.2, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(52.0, 22.0),
            attack_ratio: 0.40, shield: steps(112.0, 42.0), shield_caster_share: 0.07,
            shield_seconds: 3.0, control: slow(0.25, 1.0), blast: 3.4, seconds: [3.0; 5],
            cooldown: steps(11.5, -0.7), mana: 42.0, range: 3.4, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(82.0, 36.0),
            attack_ratio: 0.78, control: knock(2.2, 0.35), dash: 5.4, blast: 2.6,
            cooldown: steps(9.8, -0.65), mana: 38.0, range: 5.4, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Own, cast_time: 0.0,
            damage: three(220.0, 330.0, 440.0), attack_ratio: 0.65, spell_ratio: 0.85,
            health_ratio: 0.06, control: stun(STUN_HEAVY), blast: 4.8,
            seconds: [BOILER_DETONATE_FUSE; 5],
            cooldown: three(78.0, 68.0, 58.0), mana: 100.0, range: 4.8, ..BLANK },
    }
}
fn snapjaws(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 1.2 }, cast_time: 0.0,
            damage: steps(64.0, 28.0), attack_ratio: 0.76, cooldown: steps(5.4, -0.4),
            mana: 30.0, range: 3.6, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Wave { width: 2.6, speed: 15.0 }, cast_time: 0.22,
            damage: steps(72.0, 32.0), attack_ratio: 0.68, control: slow(0.32, 1.8),
            cooldown: steps(10.4, -0.65), mana: 45.0, range: 7.0, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, dash: 4.2,
            shield: steps(76.0, 28.0), shield_caster_share: 0.045, shield_seconds: 2.4,
            power: steps(0.20, 0.04), seconds: [2.8; 5], cooldown: steps(11.4, -0.75),
            mana: 40.0, range: 4.2, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Cone { degrees: 75.0 }, cast_time: 0.25,
            damage: three(165.0, 260.0, 355.0), attack_ratio: 0.86,
            control: knock(0.0, 1.15), cooldown: three(80.0, 70.0, 60.0), mana: 100.0,
            range: 4.2, ..PHYSICAL },
    }
}
fn honeygrit(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Cone { degrees: 95.0 }, cast_time: 0.22,
            damage: steps(68.0, 30.0), attack_ratio: 0.56, health_ratio: 0.035,
            control: slow(0.25, 1.5), cooldown: steps(5.6, -0.38), mana: 30.0, range: 3.8,
            ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, shield: steps(92.0, 33.0),
            shield_caster_share: 0.055, shield_seconds: 3.0, power: steps(16.0, 4.0),
            cooldown: steps(12.2, -0.70), mana: 45.0, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Zone { radius: 3.0, seconds: 4.0 }, cast_time: 0.22,
            damage: steps(56.0, 25.0), attack_ratio: 0.45, control: slow(0.30, 1.5),
            blast: 3.0, seconds: [4.0; 5], cooldown: steps(12.4, -0.75), mana: 45.0,
            range: 6.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Zone { radius: 3.0, seconds: 15.0 }, cast_time: 0.22,
            damage: three(155.0, 240.0, 325.0), attack_ratio: 0.58, health_ratio: 0.045,
            control: stun(1.2), blast: 3.0, seconds: [15.0; 5],
            cooldown: three(94.0, 84.0, 74.0), mana: 100.0, range: 6.5, ..PHYSICAL },
    }
}
fn quillstride(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Strike { width: 1.4 }, cast_time: 0.22,
            damage: steps(56.0, 32.0), attack_ratio: 0.78, cooldown: steps(5.6, -0.35),
            mana: 30.0, range: 4.2, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Cone { degrees: 80.0 }, cast_time: 0.22,
            damage: steps(48.0, 28.0), attack_ratio: 0.56, control: slow(0.28, 1.5),
            power: steps(0.22, 0.04), seconds: [2.5; 5], cooldown: steps(12.0, -0.75),
            mana: 40.0, range: 5.0, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(58.0, 34.0),
            attack_ratio: 0.72, control: root(1.0), dash: 5.5, cooldown: steps(12.5, -0.75),
            mana: 45.0, range: 5.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Leap, cast_time: 0.22,
            damage: three(165.0, 275.0, 395.0), attack_ratio: 0.85, control: stun(1.15),
            dash: 7.0, blast: 3.4, seconds: [0.40; 5], cooldown: three(90.0, 80.0, 70.0),
            mana: 100.0, range: 7.0, ..PHYSICAL },
    }
}
fn glassveil(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.10, 26.0), cast_time: 0.22, damage: steps(74.0, 32.0),
            attack_ratio: 0.67, spell_ratio: 0.64, control: slow(0.25, 1.5),
            cooldown: steps(8.5, -0.45), mana: 35.0, range: 8.0, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(56.0, 24.0),
            attack_ratio: 0.48, spell_ratio: 0.42, blast: 3.1, seconds: [4.0; 5],
            cooldown: steps(13.0, -0.7), mana: 44.0, range: 3.1, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(50.0, 22.0),
            spell_ratio: 0.40, untouchable: 0.45, dash: 4.8, blast: 2.6, seconds: [5.0; 5],
            cooldown: steps(7.0, -0.5), mana: 48.0, range: 4.8, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 3.2, seconds: 6.0 }, cast_time: 0.0,
            damage: three(175.0, 265.0, 355.0), attack_ratio: 0.72, spell_ratio: 0.68,
            control: slow(0.30, 1.2), untouchable: 0.4, blast: 3.2, seconds: three(5.0, 6.0, 7.0),
            cooldown: three(94.0, 84.0, 74.0), mana: 100.0, range: 7.5, ..BLANK },
    }
}
fn echojay(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.25, 27.0), cast_time: 0.22, damage: steps(104.0, 41.0),
            spell_ratio: 0.82, cooldown: steps(6.1, -0.42), mana: 30.0, range: 9.6, ..BLANK },
        1 => AbilitySpec { shape: Shape::Leap, cast_time: 0.0, dash: 5.8,
            shield: steps(92.0, 34.0), support_ratio: 0.35, shield_seconds: 2.2,
            power: steps(0.28, 0.04), seconds: [3.0; 5], cooldown: steps(11.4, -0.75),
            mana: 40.0, range: 5.8, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.22, damage: steps(104.0, 40.0),
            spell_ratio: 0.76,
            control: Some(Control { kind: EffectKind::Silence, seconds: 1.25, strength: 0.0 }),
            dash: 6.2, blast: 2.5, cooldown: steps(10.4, -0.65), mana: 42.0, range: 6.2,
            ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 3.0, seconds: 6.0 }, cast_time: 0.0,
            damage: three(170.0, 255.0, 340.0), spell_ratio: 0.68,
            control: Some(Control { kind: EffectKind::Silence, seconds: 1.0, strength: 0.0 }),
            untouchable: 0.45, blast: 3.0, seconds: three(5.0, 6.0, 7.0), cooldown: three(76.0, 66.0, 56.0),
            mana: 100.0, range: 7.5, ..BLANK },
    }
}
fn flickerfang(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: champion_line(1.05, 25.0), cast_time: 0.22,
            damage: steps(72.0, 36.0), attack_ratio: 0.80, control: root(1.15),
            cooldown: steps(5.6, -0.4), mana: 35.0, range: 8.5, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, shield: steps(115.0, 46.0),
            shield_caster_share: 0.065, shield_seconds: 2.8, power: steps(0.18, 0.04),
            seconds: [2.8; 5], cooldown: steps(10.8, -0.75), mana: 40.0, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.0, damage: steps(80.0, 38.0),
            attack_ratio: 0.86, dash: 6.5, blast: 2.6, cooldown: steps(8.4, -0.65),
            mana: 45.0, range: 6.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.2, seconds: 4.5 }, cast_time: 0.22,
            damage: three(195.0, 305.0, 415.0), attack_ratio: 0.96, control: stun(1.0),
            power: three(0.20, 0.24, 0.28), blast: 3.2, seconds: [4.5; 5],
            cooldown: three(78.0, 68.0, 58.0), mana: 100.0, range: 7.0, ..PHYSICAL },
    }
}
fn sootbarrel(slot: usize) -> AbilitySpec {
    // Gordie, the Frozen Snipe (#37): Hockey-themed blue-line Marksman with One-Timer passes!
    match slot {
        0 => AbilitySpec { shape: line(1.25, 30.0), cast_time: 0.16, damage: steps(78.0, 32.0),
            attack_ratio: 0.85, blast: 4.2, seconds: [4.0; 5], cooldown: steps(5.8, -0.35),
            mana: 30.0, range: 10.5, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.10,
            power: steps(0.30, 0.03), seconds: [6.0; 5], blast: 8.5,
            cooldown: steps(10.0, -0.60), mana: 40.0, range: 8.5, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(58.0, 24.0),
            attack_ratio: 0.60, dash: 5.8, blast: 2.2, cooldown: steps(11.0, -0.65),
            mana: 40.0, range: 5.8, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Own, cast_time: 0.18, damage: three(130.0, 210.0, 290.0),
            attack_ratio: 0.80, power: three(0.40, 0.50, 0.60), blast: 4.5, seconds: [8.0; 5],
            cooldown: three(80.0, 68.0, 56.0), mana: 100.0, range: 5.0, ..PHYSICAL },
    }
}
fn gossamer(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Cone { degrees: 55.0 }, cast_time: 0.22,
            damage: steps(50.0, 23.0), spell_ratio: 0.50, control: slow(0.26, 1.7),
            cooldown: steps(6.5, -0.35), mana: 32.0, range: 7.6, ..BLANK },
        1 => AbilitySpec { shape: Shape::Circle { radius: 2.8, delay: 0.38 }, cast_time: 0.22,
            damage: steps(52.0, 23.0), spell_ratio: 0.42, control: root(1.00), blast: 2.8,
            cooldown: steps(13.2, -0.75), mana: 48.0, range: 8.0, ..BLANK },
        2 => AbilitySpec { shape: Shape::Toss { width: 1.4, speed: 18.0 }, cast_time: 0.22,
            damage: steps(48.0, 20.0), spell_ratio: 0.40, control: knock(2.2, 0.4),
            cooldown: steps(13.0, -0.75), mana: 45.0, range: 8.0, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.6, seconds: 5.0 }, cast_time: 0.25,
            damage: three(82.0, 130.0, 178.0), spell_ratio: 0.40, control: slow(0.24, 1.4),
            blast: 4.6, seconds: [5.0; 5], cooldown: three(98.0, 88.0, 78.0), mana: 100.0,
            range: 8.5, ..BLANK },
    }
}
fn loommoth(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 16.5), cast_time: 0.22, damage: steps(60.0, 27.0),
            spell_ratio: 0.56, cooldown: steps(5.3, -0.30), mana: 34.0, range: 14.5, ..BLANK },
        1 => AbilitySpec { shape: Shape::Circle { radius: 2.7, delay: 0.42 }, cast_time: 0.22,
            damage: steps(62.0, 27.0), spell_ratio: 0.57, control: root(1.20), blast: 2.7,
            cooldown: steps(11.8, -0.70), mana: 44.0, range: 8.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(60.0, 26.0),
            spell_ratio: 0.52, shield: steps(60.0, 23.0), support_ratio: 0.26,
            shield_seconds: 2.2, control: slow(0.35, 1.5), dash: 4.8, blast: 3.2,
            cooldown: steps(10.8, -0.60), mana: 40.0, range: 4.8, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.4, seconds: 4.0 }, cast_time: 0.22,
            damage: three(148.0, 228.0, 308.0), spell_ratio: 0.62, control: slow(0.35, 1.2),
            blast: 4.4, seconds: [4.0; 5], cooldown: three(86.0, 76.0, 66.0), mana: 100.0,
            range: 9.5, ..BLANK },
    }
}
fn clockowl(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Toss { width: 1.2, speed: 22.0 }, cast_time: 0.22,
            damage: steps(54.0, 24.0), spell_ratio: 0.54, cooldown: steps(5.6, -0.35),
            mana: 32.0, range: 9.0, ..BLANK },
        1 => AbilitySpec { shape: Shape::Circle { radius: 2.6, delay: 0.4 }, cast_time: 0.22,
            damage: steps(54.0, 23.0), spell_ratio: 0.48, control: slow(0.32, 1.8), blast: 2.6,
            seconds: [3.5; 5], cooldown: steps(12.2, -0.75), mana: 50.0, range: 8.2, ..BLANK },
        2 => AbilitySpec { shape: Shape::Blink, cast_time: 0.0, damage: steps(52.0, 22.0),
            spell_ratio: 0.42, dash: 5.2, blast: 2.5, seconds: [3.0; 5],
            cooldown: steps(14.0, -0.8), mana: 50.0, range: 5.2, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 4.0, seconds: 2.0 }, cast_time: 0.22,
            damage: three(150.0, 230.0, 310.0), spell_ratio: 0.62, control: stun(1.05),
            blast: 4.0, seconds: [2.0; 5], cooldown: three(98.0, 88.0, 78.0), mana: 100.0,
            range: 8.5, ..BLANK },
    }
}
fn spitjet(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.05, 28.0), cast_time: 0.22, damage: steps(55.0, 25.0),
            attack_ratio: 0.80, cooldown: steps(5.8, -0.38), mana: 32.0, range: 10.5,
            ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Zone { radius: 2.8, seconds: 4.0 }, cast_time: 0.22,
            damage: steps(38.0, 16.0), attack_ratio: 0.38, control: slow(0.30, 1.8),
            blast: 2.8, seconds: [4.0; 5], cooldown: steps(13.6, -0.75), mana: 45.0,
            range: 8.5, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Cone { degrees: 70.0 }, cast_time: 0.16,
            damage: steps(58.0, 26.0), attack_ratio: 0.60,
            control: knock(2.6, 0.35),
            power: steps(0.26, 0.045), seconds: [3.0; 5], cooldown: steps(12.0, -0.8),
            mana: 40.0, range: 5.6, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Beam { width: 1.5 }, cast_time: 0.4,
            damage: three(150.0, 240.0, 330.0), attack_ratio: 0.74,
            control: knock(2.2, 0.35), cooldown: three(92.0, 80.0, 68.0), mana: 100.0,
            range: 14.5, ..PHYSICAL },
    }
}
fn pebblepop(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.10, 26.0), cast_time: 0.22, damage: steps(64.0, 32.0),
            attack_ratio: 0.96, cooldown: steps(5.2, -0.35), mana: 32.0, range: 9.8,
            ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Cone { degrees: 60.0 }, cast_time: 0.36,
            damage: steps(66.0, 32.0), attack_ratio: 0.78, control: slow(0.30, 1.8),
            cooldown: steps(10.4, -0.7), mana: 40.0, range: 7.5, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(46.0, 22.0),
            attack_ratio: 0.50, dash: 4.5, power: steps(0.24, 0.042), seconds: [2.8; 5],
            cooldown: steps(11.2, -0.75), mana: 40.0, range: 4.5, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Circle { radius: 3.2, delay: 0.0 }, cast_time: 0.45,
            damage: three(205.0, 325.0, 445.0), attack_ratio: 1.05, control: stun(1.15),
            blast: 3.2, cooldown: three(84.0, 74.0, 64.0), mana: 100.0, range: 9.5,
            ..PHYSICAL },
    }
}
fn snapclaw(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.10, 27.0), cast_time: 0.22, damage: steps(50.0, 28.0),
            attack_ratio: 0.58, spell_ratio: 0.34, cooldown: steps(5.6, -0.35), mana: 30.0,
            range: 10.0, ..BLANK },
        1 => AbilitySpec { shape: Shape::Zone { radius: 3.6, seconds: 4.5 }, cast_time: 0.22,
            damage: steps(40.0, 18.0), spell_ratio: 0.34, blast: 3.6, seconds: [4.5; 5],
            cooldown: steps(13.6, -0.75), mana: 42.0, range: 8.5, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: steps(48.0, 20.0),
            attack_ratio: 0.42, control: slow(0.25, 1.5), dash: 4.0, blast: 2.5,
            cooldown: steps(12.2, -0.8), mana: 38.0, range: 4.0, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Cone { degrees: 45.0 }, cast_time: 0.3,
            damage: three(165.0, 255.0, 345.0), attack_ratio: 0.64, spell_ratio: 0.48,
            control: stun(1.0), cooldown: three(86.0, 76.0, 66.0), mana: 100.0, range: 9.5,
            ..BLANK },
    }
}
fn puffguard(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Cone { degrees: 44.0 }, cast_time: 0.14,
            damage: steps(62.0, 28.0), spell_ratio: 0.44, health_ratio: 0.03,
            control: slow(0.25, 1.5), seconds: [3.0; 5], cooldown: steps(7.5, -0.45),
            mana: 35.0, range: 5.8, ..BLANK },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(48.0, 22.0),
            health_ratio: 0.04, control: knock(2.2, 0.35), shield: steps(100.0, 36.0),
            shield_caster_share: 0.06, shield_seconds: 3.0, blast: 3.4,
            cooldown: steps(13.0, -0.75), mana: 50.0, range: 3.4, ..BLANK },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.0, damage: steps(56.0, 26.0),
            spell_ratio: 0.42, health_ratio: 0.04, control: stun(0.95), dash: 5.5, blast: 2.3,
            cooldown: steps(12.5, -0.70), mana: 45.0, range: 5.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Own, cast_time: 0.22,
            damage: three(148.0, 232.0, 315.0), spell_ratio: 0.48, health_ratio: 0.06,
            control: knock(3.2, 0.5), shield: three(150.0, 225.0, 300.0),
            shield_caster_share: 0.09, shield_seconds: 4.0, blast: 4.8,
            cooldown: three(95.0, 85.0, 75.0), mana: 100.0, range: 4.8, ..BLANK },
    }
}
fn bunkercrab(slot: usize) -> AbilitySpec {
    match slot {
        // Q: Right-Arm Scrap Cleave (huge heavy right-arm swing shredding Armor & dropping Soda Cans)
        0 => AbilitySpec { shape: Shape::Cone { degrees: 120.0 }, cast_time: 0.20,
            damage: steps(58.0, 38.0), attack_ratio: 0.78, health_ratio: 0.05,
            control: knock(1.6, 0.28), cooldown: steps(5.9, -0.35), mana: 32.0, range: 4.8,
            ..PHYSICAL },
        // W: Trash Barrage (hurls ALL collected soda cans / trash at target for massive scaling damage)
        1 => AbilitySpec { shape: line(1.50, 24.0), cast_time: 0.18,
            damage: steps(56.0, 28.0), attack_ratio: 0.62, control: slow(0.30, 1.8),
            cooldown: steps(9.0, -0.55), mana: 40.0, range: 8.8, ..PHYSICAL },
        // E: Scrap Shield (magnetically vacuums nearby soda cans & gains a massive shield scaling with trash!)
        2 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, shield: steps(78.0, 30.0),
            shield_caster_share: 0.055, shield_seconds: 3.0, power: steps(12.0, 4.0),
            cooldown: steps(13.5, -0.65), mana: 45.0, ..PHYSICAL },
        // R: Crane Drop (arcade toy-machine claw drops from above, hoists an enemy champion,
        // follows your mouse slowly for 2.5 s, then drops & stuns them for 0.5 s!)
        _ => AbilitySpec { shape: Shape::Circle { radius: 2.8, delay: CRANE_DROP_DELAY }, cast_time: 0.22,
            damage: three(175.0, 270.0, 365.0), attack_ratio: 0.76, health_ratio: 0.068,
            control: stun(CRANE_STUN_SECONDS), blast: 2.8, seconds: [CRANE_CARRY_SECONDS; 5],
            cooldown: three(88.0, 78.0, 68.0), mana: 100.0, range: 9.0, ..PHYSICAL },
    }
}
fn tuskram(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: Shape::Cone { degrees: 105.0 }, cast_time: 0.22,
            damage: steps(64.0, 28.0), attack_ratio: 0.66, health_ratio: 0.034,
            cooldown: steps(5.3, -0.35), mana: 32.0, range: 4.2, ..PHYSICAL },
        1 => AbilitySpec { shape: Shape::Own, cast_time: 0.0, damage: steps(64.0, 29.0),
            health_ratio: 0.045, control: knock(4.8, 0.48), shield: steps(84.0, 30.0),
            shield_caster_share: 0.042, shield_seconds: 3.1, blast: 2.8,
            cooldown: steps(13.4, -0.75), mana: 45.0, range: 2.8, ..PHYSICAL },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.22, damage: steps(70.0, 31.0),
            attack_ratio: 0.50, health_ratio: 0.055, control: knock(2.0, 0.45), dash: 5.8,
            blast: 3.0, seconds: [0.42; 5], cooldown: steps(12.2, -0.75), mana: 45.0,
            range: 5.8, ..PHYSICAL },
        _ => AbilitySpec { shape: Shape::Dash, cast_time: 0.22,
            damage: three(160.0, 250.0, 340.0), attack_ratio: 0.74, health_ratio: 0.065,
            control: stun(1.45), dash: 10.0, blast: 3.0, seconds: [3.2; 5],
            cooldown: three(88.0, 78.0, 68.0), mana: 100.0, range: 10.0, ..PHYSICAL },
    }
}
fn chinchime(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 23.0), cast_time: 0.22, damage: steps(48.0, 22.0),
            spell_ratio: 0.42, control: slow(0.28, 1.6), cooldown: steps(6.2, -0.35),
            mana: 30.0, range: 8.5, ..BLANK },
        1 => AbilitySpec { shape: Shape::Ally, cast_time: 0.0, heal: steps(44.0, 18.0),
            shield: steps(42.0, 18.0), support_ratio: 0.42, shield_seconds: 3.2,
            cooldown: steps(12.4, -0.55), mana: 55.0, range: 8.0, ..BLANK },
        2 => AbilitySpec { shape: Shape::Zone { radius: 3.4, seconds: 3.5 }, cast_time: 0.22,
            damage: steps(48.0, 22.0), spell_ratio: 0.42, control: root(1.20), blast: 3.4,
            seconds: [3.5; 5], cooldown: steps(13.8, -0.75), mana: 48.0, range: 7.5, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 2.8, seconds: 5.0 }, cast_time: 0.22,
            damage: three(115.0, 180.0, 245.0), spell_ratio: 0.50,
            shield: three(175.0, 250.0, 325.0), support_ratio: 0.40, shield_seconds: 5.0,
            blast: 2.8, seconds: [5.0; 5], cooldown: three(86.0, 74.0, 62.0), mana: 100.0,
            range: 8.5, ..BLANK },
    }
}
fn axlbloom(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.15, 24.0), cast_time: 0.22, damage: steps(74.0, 33.0),
            spell_ratio: 0.74, control: root(1.08), cooldown: steps(6.5, -0.4), mana: 34.0,
            range: 8.4, ..BLANK },
        1 => AbilitySpec { shape: Shape::Zone { radius: 3.8, seconds: 0.0 }, cast_time: 0.0,
            damage: [0.0; 5], spell_ratio: 0.72, heal: steps(128.0, 56.0),
            support_ratio: 0.88, power: steps(0.22, 0.045), blast: 3.8, seconds: [3.1; 5],
            cooldown: steps(8.2, -0.45), mana: 54.0, range: 8.6, ..BLANK },
        2 => AbilitySpec { shape: Shape::Dash, cast_time: 0.0, damage: [0.0; 5],
            spell_ratio: 0.65, heal: steps(80.0, 32.0),
            support_ratio: 0.48, dash: 5.1, blast: 2.9, seconds: [2.5; 5],
            cooldown: steps(12.0, -0.72), mana: 44.0, range: 5.1, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 3.0, seconds: 4.0 }, cast_time: 0.22,
            damage: [0.0; 5], spell_ratio: 0.90,
            heal: three(130.0, 200.0, 270.0), support_ratio: 0.52,
            shield: three(110.0, 175.0, 240.0), shield_seconds: 4.0, blast: 3.0,
            seconds: [4.0; 5], cooldown: three(96.0, 84.0, 72.0), mana: 100.0, range: 8.5,
            ..BLANK },
    }
}
fn quirkybill(slot: usize) -> AbilitySpec {
    match slot {
        0 => AbilitySpec { shape: line(1.10, 24.0), cast_time: 0.22, damage: steps(96.0, 43.0),
            spell_ratio: 0.80, power: steps(12.0, 5.0), seconds: [3.5; 5],
            cooldown: steps(4.7, -0.34), mana: 32.0, range: 8.6, ..BLANK },
        1 => AbilitySpec { shape: Shape::Cone { degrees: 75.0 }, cast_time: 0.22,
            damage: steps(82.0, 36.0), spell_ratio: 0.64, control: stun(1.15),
            cooldown: steps(10.8, -0.72), mana: 40.0, range: 6.0, ..BLANK },
        2 => AbilitySpec { shape: Shape::Leap, cast_time: 0.22, damage: steps(72.0, 32.0),
            spell_ratio: 0.56, control: knock(1.8, 0.4), dash: 5.8, blast: 2.6,
            seconds: [0.38; 5], cooldown: steps(11.8, -0.75), mana: 44.0, range: 5.8, ..BLANK },
        _ => AbilitySpec { shape: Shape::Zone { radius: 1.65, seconds: 0.0 }, cast_time: 0.22,
            blast: 1.65, cooldown: three(18.0, 14.0, 10.0), mana: 50.0, range: 10.5, ..BLANK },
    }
}
/// Archetype-tuned ability range multiplier so every champion reaches farther with
/// distinct sniper / artillery / mid-range / skirmisher / frontline reach variety.
fn ability_range_mult(champion: usize) -> f32 {
    match champion % CHAMPIONS.len() {
        // Snipers & long-range artillery
        CLOCKOWL | SPITJET | LOOMMOTH => 1.42,
        FLINTFINCH | 5 | 2 | SOOTBARREL => 1.38,
        // Mid-long casters, carries & controllers
        0 | GOSSAMER | SNAPCLAW | QUIRKYBILL | PEBBLEPOP | TINKERTUSK => 1.33,
        9 | STARWEAVER | KESTREL | CHINCHIME | AXLBLOOM | VESPERWING => 1.29,
        // Short-mid ranged battlemages, enchanters & catchers
        4 | 6 | SOOTWHISKER | DUSKQUILL | GLIMMERBELL | 8 | HOOKBILL => 1.24,
        // Extended-reach melee & high-mobility assassins/skirmishers
        MIRETOAD | BOREALIS | QUILLSTRIDE | GLASSVEIL => 1.26,
        1 | NIGHTLYNX | ECHOJAY | FLICKERFANG | SLEETJAW | 7 | CINDERCLAW
        | RUMBLEHORN | IRONPAW | GRITFANG | KETTLESHELL | SNAPJAWS => 1.20,
        // Heavy frontline tanks
        _ => 1.18,
    }
}

fn scale_ability_reach(champion: usize, slot: usize, mut spec: AbilitySpec) -> AbilitySpec {
    let champ = champion % CHAMPIONS.len();
    // Slots whose range is already bound directly to bumped named constants stay exact.
    if (champ == FLINTFINCH && slot == 3)
        || (champ == 8 && slot == 3)
    {
        return spec;
    }
    let mult = ability_range_mult(champ);
    let round1 = |v: f32| (v * 10.0).round() / 10.0;
    match &mut spec.shape {
        Shape::Line { speed, .. } | Shape::Toss { speed, .. } => {
            if spec.range > 0.0 {
                let new_range = round1(spec.range * mult);
                let ratio = new_range / spec.range;
                spec.range = new_range;
                *speed *= ratio;
            }
        }
        Shape::Circle { .. }
        | Shape::Zone { .. }
        | Shape::Ally
        | Shape::Enemy
        | Shape::Trap
        | Shape::Beam { .. }
        | Shape::Strike { .. } => {
            if spec.range > 0.0 {
                spec.range = round1(spec.range * mult);
            }
        }
        Shape::Cone { .. } => {
            if spec.range > 0.0 {
                let cone_mult = 1.0 + (mult - 1.0) * 0.78;
                spec.range = round1(spec.range * cone_mult);
            }
        }
        Shape::Dash | Shape::Leap | Shape::Blink => {
            let mob_mult = 1.0 + (mult - 1.0) * 0.55;
            if spec.dash > 0.0 {
                spec.dash = round1(spec.dash * mob_mult);
            }
            if spec.range > 0.0 {
                spec.range = round1(spec.range * mob_mult);
            }
            if spec.blast > 0.0 {
                spec.blast = round1(spec.blast * mob_mult);
            }
        }
        Shape::Own => {}
        _ => {
            if spec.range > 0.0 {
                spec.range = round1(spec.range * mult);
            }
        }
    }
    spec
}

pub fn active_ability_spec(champion: usize, feral: bool, slot: usize) -> AbilitySpec {
    let slot = slot.min(3);
    if champion % CHAMPIONS.len() == VESPERWING && feral && slot < 3 {
        scale_ability_reach(champion, slot, vesperwing_feral_spec(slot))
    } else {
        ability_spec(champion, slot)
    }
}

pub fn ability_spec(champion: usize, slot: usize) -> AbilitySpec {
    let slot = slot.min(3);
    let base = match champion % CHAMPIONS.len() {
        0 => cinderfox(slot),
        1 => shadepaw(slot),
        2 => runewisp(slot),
        3 => thornhide(slot),
        4 => misttail(slot),
        5 => voltkit(slot),
        6 => frostmole(slot),
        7 => sunhound(slot),
        8 => tidemink(slot),
        PRISMINK => prismink(slot),
        FLINTFINCH => flintfinch(slot),
        HOOKBILL => hookbill(slot),
        SLEETJAW => sleetjaw(slot),
        DUSKQUILL => duskquill(slot),
        VOLTRAM => voltram(slot),
        GLIMMERBELL => glimmerbell(slot),
        CINDERCLAW => cinderclaw(slot),
        TINKERTUSK => tinkertusk(slot),
        MIRETOAD => miretoad(slot),
        STARWEAVER => starweaver(slot),
        KESTREL => kestrel(slot),
        RUMBLEHORN => rumblehorn(slot),
        SOOTWHISKER => sootwhisker(slot),
        BOREALIS => borealis(slot),
        NIGHTLYNX => nightlynx(slot),
        IRONPAW => ironpaw(slot),
        RIMEBULL => rimebull(slot),
        GRITFANG => gritfang(slot),
        CRAGBEAVER => cragbeaver(slot),
        VESPERWING => vesperwing(slot),
        KETTLESHELL => kettleshell(slot),
        SNAPJAWS => snapjaws(slot),
        HONEYGRIT => honeygrit(slot),
        QUILLSTRIDE => quillstride(slot),
        GLASSVEIL => glassveil(slot),
        ECHOJAY => echojay(slot),
        FLICKERFANG => flickerfang(slot),
        SOOTBARREL => sootbarrel(slot),
        GOSSAMER => gossamer(slot),
        LOOMMOTH => loommoth(slot),
        CLOCKOWL => clockowl(slot),
        SPITJET => spitjet(slot),
        PEBBLEPOP => pebblepop(slot),
        SNAPCLAW => snapclaw(slot),
        PUFFGUARD => puffguard(slot),
        BUNKERCRAB => bunkercrab(slot),
        TUSKRAM => tuskram(slot),
        CHINCHIME => chinchime(slot),
        AXLBLOOM => axlbloom(slot),
        _ => quirkybill(slot),
    };
    scale_ability_reach(champion, slot, base)
}

fn at_rank(values: &[f32; 5], slot: usize, rank: u8) -> f32 {
    values[usize::from(rank.clamp(1, MAX_ABILITY_RANK[slot.min(3)])) - 1]
}
impl AbilitySpec {
    /// Damage before the target's defence.
    pub fn damage_at(&self, slot: usize, rank: u8, caster: &Stats) -> f32 {
        let base = at_rank(&self.damage, slot, rank);
        if base <= 0.0 && self.spell_ratio <= 0.0 { return 0.0; }
        base + self.attack_ratio * caster.attack + self.spell_ratio * caster.spell
            + self.health_ratio * caster.health
    }
    pub fn heal_at(&self, slot: usize, rank: u8, caster: &Stats) -> f32 {
        let base = at_rank(&self.heal, slot, rank);
        if base <= 0.0 { return 0.0; }
        base + self.support_ratio * caster.spell
    }
    /// A shield before the cap; `wearer_health` is the wearer's maximum.
    pub fn shield_at(&self, slot: usize, rank: u8, caster: &Stats, wearer_health: f32) -> f32 {
        let base = at_rank(&self.shield, slot, rank);
        if base <= 0.0 { return 0.0; }
        let attack_bonus = if self.damage == NONE { self.attack_ratio * caster.attack } else { 0.0 };
        base + attack_bonus + self.support_ratio * caster.spell
            + self.shield_health_share * wearer_health + self.shield_caster_share * caster.health
    }
    pub fn power_at(&self, slot: usize, rank: u8) -> f32 {
        at_rank(&self.power, slot, rank)
    }
    pub fn seconds_at(&self, slot: usize, rank: u8) -> f32 {
        at_rank(&self.seconds, slot, rank)
    }
    pub fn mana_at(&self, rank: u8) -> f32 {
        self.mana + self.mana_per_rank * f32::from(rank.max(1) - 1)
    }
    pub fn cooldown_at(&self, slot: usize, rank: u8, haste: f32) -> f32 {
        hasted(at_rank(&self.cooldown, slot, rank), haste)
    }
    pub fn stun_seconds(&self) -> f32 {
        self.control.filter(|control| control.kind == EffectKind::Stun)
            .map_or(0.0, |control| control.seconds)
    }
}

pub fn aimed_range(champion: usize, slot: usize) -> f32 {
    ability_spec(champion, slot.min(3)).range
}

/// The damage an empowered basic attack adds: Sun Bite and Blink.
pub fn empowered_bonus(champion: usize, rank: u8, stats: &Stats) -> f32 {
    let slot = match champion { 7 => 0, 1 => 2, _ => return 0.0 };
    let spec = ability_spec(champion, slot);
    spec.power_at(slot, rank) + spec.attack_ratio * stats.attack
}
pub fn sunmark_bonus(level: u8, stats: &Stats) -> f32 {
    SUNMARK_BASE + SUNMARK_PER_LEVEL * f32::from(level) + SUNMARK_ATTACK * stats.attack
}
pub fn frostbite_bonus(level: u8, stats: &Stats) -> f32 {
    FROSTBITE_BASE + FROSTBITE_PER_LEVEL * f32::from(level) + FROSTBITE_SPELL * stats.spell
}
pub fn unseen_bonus(level: u8) -> f32 {
    UNSEEN_BASE + UNSEEN_PER_LEVEL * f32::from(level)
}
pub fn kindling_bonus(level: u8, stats: &Stats) -> f32 {
    KINDLING_BASE + KINDLING_PER_LEVEL * f32::from(level) + KINDLING_SPELL * stats.spell
}
pub fn soak_bonus(level: u8) -> f32 {
    SOAK_BASE + SOAK_PER_LEVEL * f32::from(level)
}
pub fn bramble_damage(level: u8) -> f32 {
    BRAMBLE_BASE + BRAMBLE_PER_LEVEL * f32::from(level)
}
pub fn catch_defence(level: u8) -> f32 {
    CATCH_BASE + CATCH_PER_LEVEL * f32::from(level)
}
pub fn never_full_heal(level: u8) -> f32 {
    NEVER_FULL_BASE + NEVER_FULL_PER_LEVEL * f32::from(level)
}
/// What Pluck deals for each quill it pulls.
pub fn quill_damage(rank: u8, stats: &Stats) -> f32 {
    let spec = ability_spec(DUSKQUILL, 1);
    spec.power_at(1, rank) + spec.attack_ratio * stats.attack
}
/// Nightlynx's Veil Resonance bonus physical damage.
pub fn veil_bonus(level: u8, stats: &Stats) -> f32 {
    VEIL_RESONANCE_BASE + VEIL_RESONANCE_PER_LEVEL * f32::from(level.saturating_sub(1))
        + VEIL_RESONANCE_ATTACK * stats.attack
}
/// Ironpaw's Hammer & Anvil held basic-attack bonus magic damage.
pub fn hammer_anvil_bonus(level: u8, stats: &Stats) -> f32 {
    HAMMER_ANVIL_BASE + HAMMER_ANVIL_PER_LEVEL * f32::from(level) + HAMMER_ANVIL_SPELL * stats.spell
}
/// Rimebull's Shrine Bell heal.
pub fn shrine_bell_heal(level: u8, stats: &Stats) -> f32 {
    SHRINE_BELL_BASE + SHRINE_BELL_PER_LEVEL * f32::from(level) + SHRINE_BELL_HP * stats.health
}

pub const PASSIVES: &[&str] = &[
    "Tinder", "Unseen Claw", "Circuit Flow", "Shardplate", "Auto-Repair", "Static Build",
    "Snow Accumulation", "Sunmark", "Soaked", "Chroma Palette", "Meat Bounce", "Catch of the Day",
    "Living Calligraphy", "Barbed Arrows",
    "Arc Relay", "Fairy Dust", "Hearth-Fire Fuel", "Scrap Overclock", "Thick Mucus",
    "Biolume Echo", "Kinetic Ricochet", "Bloodhound's Scent", "Toxic Aerosol", "Winter's Grace",
    "Origami Fold", "Hammer & Anvil", "Permafrost Coat",
    "Hardened Shell", "Case Closed", "Tempest Blade",
    "Pressure Gauge", "Brass Knuckle Pop", "Caffeine Buzz", "Rhythm Cluck", "Color Shift",
    "Haunting Echo", "Scythe Tension", "One-Timer", "Venom Trail", "Moonlit Orbit",
    "Silent Feather", "Splash Shot", "Lucky Pebble", "Bioluminescent Core", "Overheat Plating",
    "Trash Salvage", "Mammoth Momentum", "Fluff Chime", "Regrow", "Quack-Sense",
];
pub const PASSIVE_TEXT: [&str; 50] = [
    "Your abilities leave Tinder on champions. Igniting Tinder with a different ability deals bonus damage, trims Ember Orb's cooldown, restores mana, and spreads Tinder nearby.",
    "When the enemy team has not seen you for a moment, your next hit on a champion deals extra damage and speeds you up.",
    "Stasis Beam (W) and Orbital Singularity (R) apply a Circuit Mark. Hitting a marked champion with an ability restores mana and trims Pulse Bolt (Q)'s cooldown (Q also consumes the mark for bonus damage).",
    "Anything that hits you with a basic attack takes magic damage (double from pets). While Monolith Shell holds, Shardplate deals double damage and marks attackers Cracked.",
    "When you heal an ally you heal yourself for a share of it.",
    "Each basic attack gives a charge of Attack Speed. At five charges your basic attacks spark to another enemy and Q and R deal bonus magic shock damage.",
    "Moving and casting abilities build Snow Mass (up to 100), growing Sno larger with bonus Armor, Magic Resist, and frost attack power. Taking heavy damage melts Mass, dropping slippery Slush Patches that slow enemies.",
    "Your abilities brand enemies with Sunmark. Popping Sunmark with a basic attack or E deals bonus damage, heals you, trims E's cooldown by 1.5 seconds, and bursts your Movement Speed.",
    "Your abilities Soak champions. When an ally pops Soaked (or you self-pop with an empowered Tide Chomp), you gain Movement Speed and trim Plasma Bubble's cooldown.",
    "Your abilities coat enemies in Cyan, Magenta, or Gold paint for 5 seconds. Applying a different color triggers a Color-Mix Reaction for bonus magic damage, a 1.1 second stun, and burst Movement Speed.",
    "Your basic attacks bounce once to another enemy near the target.",
    "When you Knock, knock up or Root an enemy champion, you and the nearest ally gain Armor and Magic Resist.",
    "Abilities paint 10 s Ink Puddles (up to 8). Stepping onto an Ink Puddle grants +25% Movement Speed and camouflages Velor after 1 s.",
    "Your basic attacks and abilities lodge barbed arrows in champions, pets and camp creatures. Arrow Recall rips them all back at once.",
    "Landing Q leaves a live Arc Node for 60 seconds (up to 5 active). Every 6 seconds, Arc Nodes bounce crackling lightning between each other (up to 11.5 units), damaging enemies caught in the beams or beside nodes. W, E, and R all trigger and supercharge your Arc Node network.",
    "Your abilities mark enemies with Luminous dust. Allied hits consume Luminous to heal the attacker.",
    "Your abilities ignite targets with Smoldering Ash (magic burn + 20% armor shred over 4 s). Damaging ignited targets builds Heat; at 100 Heat you Overheat for 6 s (+45% Attack Speed, bonus true damage on hits, and a continuous fire aura).",
    "Hitting enemies with abilities or turret shots stacks Attack Speed up to three times.",
    "Taking hard control or stunning or chomping a Soggy enemy champion grants a mucus shield on a short cooldown.",
    "Hitting two or more enemy champions with one ability restores mana and trims Q and E cooldowns.",
    "Your abilities launch brass Kinetic Spheres that rebound off walls, Flipper Barriers, and Spring Bumpers. Each bounce increases sphere speed by 20% and adds +10% physical damage (up to 5x) as they pierce enemies.",
    "Enemies leave spectral Scent Trails for 12 s. You sense trails through fog and brush, gaining up to +35% Movement Speed pursuing enemies and revealing camouflaged targets within 4.5 units.",
    "Detonating Acid Spray, Fume Spray, or Toxic Spraydown grants burst Movement Speed; dual Acid + Fume detonations also restore mana and trim Aerosol Spark.",
    "Shielding or rooting a champion grants you and the nearest ally Armor, Resist, and Movement Speed.",
    "Origami Star and Origami Sever leave Origami Mark. Basic attacks on an Origami-Marked enemy deal bonus damage, grant Movement Speed, restore mana and reset Crimson Lunge once every 8 s; Crimson Lunge consumes the mark for Origami Fold.",
    "While holding the Anvil, basic attacks deal bonus magic damage and grant Armor and Magic Resist; while deployed, moving toward it grants you bonus Movement Speed. Basic attacks and abilities apply opposite halves of Forged, popping for magic damage and a self-heal.",
    "Every 8 s (trimmed 1.5 s per ability hit), hitting an enemy champion freezes the ground beneath them for bonus magic damage and Slow while granting you a Frost Shield.",
    "Hitting enemy champions builds up to 5 Hardened Shell stacks for 5 s, granting Armor and Magic Resist per stack and healing you on every basic attack.",
    "Building an ice wall grants burst Movement Speed and a shield on a short cooldown. Enemies slammed into any map or ice wall take bonus physical damage and a heavy stun.",
    "Shifting stance with Storm Shift grants a Tempest Shield, Movement Speed, and mana. Leaping into your Tempest Beacon in Storm-Blade stance overcharges the slam and resets Storm Shift.",
    "Abilities build boiler pressure; at full gauge, your next hit vents Steam for bonus physical damage and Movement Speed.",
    "Every third hit or ability strike triggers a shockwave pop in a small radius for bonus physical damage.",
    "Taking heavy damage grants a brief Braced guard and bonus Armor and Magic Resist on a short cooldown.",
    "Each ability cast grants a stack of Rhythm Cluck, boosting Movement Speed and Attack Speed for a short duration.",
    "Abilities shift your camo tint, granting burst Movement Speed and bonus mixed damage on your next basic attack.",
    "Hitting a champion with two different abilities within 4 s triggers a Haunting Echo burst for bonus magic damage and mana.",
    "Landing Root or Leap primes Scythe Tension, giving bonus Attack Speed and extra damage on Sticky foes.",
    "Basic attacks apply Frost Burn. Catching a Pass from W Give & Go, linked allies, or R Overtime primes a One-Timer (180% critical slap shot that explodes to slow foes; stuns during Overtime).",
    "Abilities leave a tacky Venom mark that slows foes; hitting marked foes trims Scale Harden cooldown.",
    "Orbiting luna dust builds on cast; at three stacks, your next ability fires a bonus moon bolt.",
    "Casting an ability from fog or after a blink empowers your next strike and extends Hourglass marks.",
    "Water abilities leave puddles or mark wet foes so basic attacks reach farther and splash nearby.",
    "Picking up skipped stones or landing basic attacks charges your lucky pebble for bonus physical damage.",
    "Abilities and attacks heat your filament and siphon enemy cooldown momentum, ticking their active cooldowns backward for 2 s while trimming your own Q/W/E cooldowns.",
    "Taking damage or casting Recoil Shockwave bolsters your overheat plating, granting bonus Armor, Resist, and a brief shield.",
    "Abilities, takedowns, and extended brawls scatter collectible soda cans onto the ground. Walking over cans collects them to heal you, fuel Trash Barrage and Can Shield, and permanently grant bonus Max Health, Armor, Magic Resist, and Attack.",
    "Moving continuously builds Mammoth Momentum, adding Movement Speed and bonus health damage on your next collision.",
    "Abilities leave Fluff Chime on allies and Fluff on foes; popping Fluff shields nearby allies and slows foes.",
    "Missing health boosts your passive regeneration, and healing allies restores a share of your own health.",
    "Abilities reveal nearby hidden enemies and coat targets in Venom that ticks for magic damage.",
];

/// One or two plain sentences per ability, matching what the cast does.
pub const ABILITY_TEXT: [[&str; 4]; 50] = [
    [
        "Throw an orb in a line. Passing through Hearth Ring superheats it into a Flare Orb that hits harder and splashes on impact.",
        "Throw a flash in a line. It passes through pets and stuns the first champion it touches.",
        "Raise a ring of fire on a circle. It burns enemies every half second, igniting Tinder, and speeds allies inside.",
        "Call a star down on a circle. It lands after a moment and hits hardest in the middle or on Tinder-marked targets.",
    ],
    [
        "A razor strike in a line echoed by your Living Shadow. Hits champions and pets, and refunds cooldown on a target below half health or slain.",
        "Throw out a stationary Living Shadow for 5 seconds that mimics your Q, E, and R, and fires ranged shadow bolts at your basic-attack target within range. Re-press W anytime to swap positions with your shadow, slicing every enemy along your path for scaling physical damage.",
        "Spin-slash around yourself and your Living Shadow, then swap places with your shadow, slicing everyone between you, resetting your basic attack, shaving W cooldown, and firing a homing kunai.",
        "Dash onto an enemy champion for a missing-health execute. If your Living Shadow is active, it converges with a Shadow Final Cut for +45% bonus damage.",
    ],
    [
        "Fire a plasma pulse bolt in a line. On a marked champion it hits harder and consumes the mark.",
        "Fire a stasis beam in a line. It passes through pets, roots the first champion it touches, and marks them.",
        "Deploy a prism relay on a circle, dealing area damage and granting Movement Speed on arrival. It restores mana to nearby allies each second and refracts your Pulse Bolt and Stasis Beam in an area burst.",
        "Drop a spinning Orbital Singularity that silences on arrival, captures nearby enemies and enemy projectiles into circular orbit, and flings everything outward at tangent speed when it collapses.",
    ],
    [
        "Overhead stone slam that marks enemies Cracked and tears open a glowing Fault Line that erupts 0.85 s later for a knock-up. Taunt foes with W to hold them on the fault.",
        "Raise a carved stone shield and taunt nearby enemies into attacking you (holding them over your Fault Lines), doubling Shardplate and marking attackers Cracked. When it breaks or ends, stone shards pulse outward for bonus damage and healing.",
        "Vault-dash toward your aim. Landing on an active Fault Line detonates it early in a wider AoE knock-up, shredding Armor & Magic Resist and refunding Fault Slam's cooldown. On a Cracked foe, also stuns and shreds. Walls stop the vault.",
        "Tear two giant stone ridges on either side of an area while growing into a Stone Colossus; 0.65 s later they slam together, crushing everyone between them into the center for a heavy stun and leaving a Fault Line you can detonate with E.",
    ],
    [
        "Fire a plasma dart in a line. It hits the first enemy, slows and marks it Charged, and trims Mag-Heal's cooldown on champion hit.",
        "Heal and shield the ally under your pointer (or yourself) and stamp them as your Magnetic Anchor (shown on HUD). After landing Plasma Dart, Mag-Heal also boosts Movement Speed and bounces a Pulse Echo heal.",
        "Send a ribbon wave forward, cleansing Slows and boosting Movement Speed for you and allies while healing allies. Enemies are hurt, nudged aside, and rooted if Charged.",
        "Unleash Magnetic Polarity around your Magnetic Anchor ally, violently repelling enemies away and slamming grouped enemies together for a stun while raising a healing Sanctuary.",
    ],
    [
        "A long shot in a line. It hits the first enemy it touches. On a held champion, lightning chains to two nearby enemies.",
        "Set a snare on the ground. Once armed, the first enemy champion to step on it is stunned, hurt and revealed.",
        "Roll toward your aim, gaining two Static charges. It resets your attack, and your next basic attack fires at once. Walls stop the roll.",
        "Charge up, standing still, then fire a rail through every enemy in a line. Each enemy after the first takes a little less. Walls stop it.",
    ],
    [
        "Hurl a jagged rock-and-ice-studded snowball that explodes on impact for AoE physical and frost damage, slowing by 35%, shredding 15 Armor, and dropping a collectible Snow Pile (+20 Snow Mass).",
        "Vent freezing air around you for 3 seconds, draining body heat from nearby enemies. For each enemy caught, convert melted frost into a temporary Ice Shield and regenerate missing health.",
        "Dissolve into a freezing blizzard blink and reassemble at your target spot (or snap onto a Snow Pile within 2.8 u to consume it for +35% burst, +20 Snow Mass, and 40% E cooldown refund), knocking enemies back and leaving Frozen Ground.",
        "Leap skyward and collapse into a cataclysmic blizzard avalanche at your target, crushing enemies and freezing them solid for 1.5 seconds while dispersing into a swirling storm (-50% incoming damage) and spawning a 4.5 s winter storm.",
    ],
    [
        "Lunge forward into a ferocious solar bite that heals you, brands Sunmark, and resets your basic attack. Against already-Sunmarked enemies, the bite detonates for +35% bonus True Damage.",
        "Unleash a blazing solar roar cone that damages, slows, brands Sunmark, and grants a stacking shield per champion hit. Already-Sunmarked foes are stunned for 0.85 seconds and yanked inward.",
        "Leap across walls to slam down in a solar crater. Landing on a Sunmarked enemy triggers a blazing Solar Nova splash, shields you, and refunds 45% of Comet Pounce's cooldown.",
        "Soar skyward and crash down across walls as a Supernova Meteor, knocking up and stunning enemies in a wide crater while branding every foe with Sunmark. Immediately enters Solar Frenzy for 7 seconds with splashing solar attacks, slow immunity, and takedown extensions.",
    ],
    [
        "Launch a hydro-jaw splash in a line that hurts and soaks. Firing into Turbine Whirlpool triggers a Riptide Surge that splashes and stuns enemies inside.",
        "Shield the ally under your pointer (or yourself) and empower your next Tide Chomp to self-pop Soaked for bonus damage and a heavy slow.",
        "Spin up a turbine whirlpool on a circle. It pulls enemies toward the middle, damaging and soaking them every half second.",
        "Send a wide wave rolling out from you. Enemies are hurt and carried along (harder if Soaked); allies gain a stronger shield when a Soaked foe is swept.",
    ],
    [
        "Blast a Cyan inkjet in a line that hurts, slows, coats Cyan paint, and leaves a 5 second Paint Pool speeding allies and slowing enemies.",
        "Lob a Magenta splat bomb onto a circle that roots, coats Magenta paint, leaves a Paint Pool, and pops Color-Mix stun on Cyan or Gold painted foes.",
        "Ink-hop in your aim direction with a Gold Ink Shield while splashing Gold Ink at takeoff to root, leave a Paint Pool, and detonate Color-Mix on painted foes.",
        "Drop a giant Turf Canvas that roots and blasts on impact, then pulses cycling paint colors for 5 seconds while doubling your Q and W cooldown speed inside.",
    ],
    [
        "Stretch your elastic meat arm forward in a straight skillshot that ricochets off Shoved foes. While anchored in Salami Siege, Q transforms into an 18 unit Italian Salami Siege Shell that shreds Armor and executes low-health foes on a 40% faster cooldown.",
        "Burst forward in a frantic meat rush: you move faster, reset your basic attack, and your next strike slows and marks the target Shoved.",
        "Hurl a heavy meatball in a line that shoves and marks the first enemy. While anchored in Salami Siege, Meatball Lob reaches the full 18 unit siege range.",
        "Anchor stationary in Salami Siege with 18 unit cross-screen range, instant Q/W/E cooldown resets, Italian Salami Siege Q shells, faster attacks, and double Meat Bounce. Q and E extend Salami Siege; press again or take a Knock to hop down.",
    ],
    [
        "Cast your pirate hook. Pulls an enemy 50% of the way toward you and slows them by 35% for 2.5 s; if they are Taunted (W -> Q), skips the pull to continue the Taunt for +1.25 s and restores 65 Mana. Hitting an ally reels you to them and shields you both. Cannot be used while your hook is out.",
        "Hurl a heavy anchor hook that pulls an enemy 50% of the way (completing a full pull right onto your feet if already Hooked by Q). Stuns for 1.15 s if they are Slowed (Q -> W), or briefly Taunts for 0.6 s after the pull if not slowed (just enough time to chain W -> Q). Cannot be used while your hook is out.",
        "Fire a rescue hook. Hitting an ally shields you both and reels them straight back to you. Hitting an enemy or minion gives a small tug, shields nearby allies, and drops a 4.5 s Sea Buoy any ally can ride back to you. Cannot be used while your hook is out.",
        "Drop a cursed voodoo snare onto a circle that roots, reveals, and rips out a 4.5-second Soul Voodoo Effigy from the caught enemy. 55% of all damage and crowd control dealt to the effigy transfers straight to the real champion even if they dash away.",
    ],
    [
        "Hurl a spinning vial of black ink that splashes in an area, damaging foes, creating a large Ink Puddle, and near-sighting enemies inside for 1.5 s.",
        "Dive into an Ink Puddle to become untargetable and swim rapidly across linked Ink Puddles and terrain for up to 3 s before emerging with a sweeping cleave.",
        "Dash forward through a target enemy in a sharp calligraphy stroke, dealing physical damage and applying Blot. Striking a Blotted foe slashes Quill Lunge's cooldown by 60% and leaves a persistent Ink Puddle.",
        "Mark an enemy champion with a Death Warrant and blink behind them after 0.5 s, slashing in a cross pattern for burst damage scaling with missing health. Takedowns refresh Final Stroke for 8 s.",
    ],
    [
        "Fire a piercing arrow in a line. It hits the first enemy it touches and lodges inside.",
        "Rip every lodged arrow back out of nearby champions, pets and camp creatures. Each arrow hurts on the way out, half as much in a lane pet; recalling three or more slows the target and speeds you up. Requires at least one lodged arrow in reach.",
        "Vault to a point, across walls. It resets your attack, and your next basic attack fires at once and lodges a second arrow.",
        "Loose a narrow fan of arrows after a short wind-up that both teams see. Deals up to 75% more damage at max range and lodges 3 arrows in every enemy.",
    ],
    [
        "Fire a blazing lightning bolt that slows, marks the enemy Volt-Marked for 6 seconds, and leaves a 60-second Arc Node (max 5) at the impact spot that links into your electric grid.",
        "Zaps every Volt-Marked enemy within 9.5 units for magic damage, slow, and a Faraday Shield per champion hit, AND supercharges all Arc Nodes within 11.5 units to immediately bounce electric beams across your grid.",
        "Holds 4 to 7 charges by rank. Unit-targeted: select any enemy (6 s per-champion lockout) or Arc Node within 6.4 units to zip straight through them across walls. Zipping an enemy marks them Volt-Marked; zipping an Arc Node triggers an instant bounce arc and speeds up E recharge.",
        "Call down 3 massive sky-to-ground thunderbolts at a target area after 0.45 seconds, refunding 2 Volt Zip charges. Bolt 1 stuns for 1.25 seconds and leaves a fresh Arc Node, and every strike overloads all Arc Nodes within 14 units into a synchronized lightning surge.",
    ],
    [
        "Fire a bolt of fairy sparkles in a line that hurts, slows, and marks the target Luminous.",
        "Instantly heal and shield an ally, boosting Movement Speed for both of you and slowing foes between you.",
        "Toss a fairy Rescue Ribbon tethered straight to you. Allies can click the ribbon coil to zip straight to you with a shield, while foes inside take damage and pop Luminous.",
        "Bloom a radiant circle after a delay that stuns enemies while cleansing and healing allies.",
    ],
    [
        "Sweep your molten glaive in a wide 100° crescent. Outer blade-edge sweet-spot hits deal +50% bonus damage, slow by 30%, and leave Smoldering Cinders on the ground.",
        "Vent your back furnace for a max-health shield that burns nearby foes every 0.5 s. Recast after 1.5 s to detonate the furnace for burst fire damage and a knockback.",
        "Surge forward on liquid magma, knocking enemies aside, leaving a 3 s slowing Molten Trail that burns over time, and gaining +30% Movement Speed.",
        "Leap skyward and slam your glaive into the earth, dealing massive magic damage and knocking up enemies while scorching a 6 s Inferno Field and granting maximum Heat (Overheat) and bonus Armor.",
    ],
    [
        "Fire a spinning cogwheel that bounces to up to two nearby enemies, locks turrets onto the target, and extends turrets it passes.",
        "Deploy a Heliblade Sentry turret that shoots the nearest (or Target-Locked) enemy in range; up to two active.",
        "Overclock yourself and nearby allies for Attack Speed and Movement Speed, immediately firing and extending your active Heliblade Sentries.",
        "Call down a delayed artillery salvo and drop a 5-second Arc-Magnet Spotlight that bends and curves every nearby linear skillshot straight toward its center. At three Scrap Overclock stacks, sentries fire a bonus shot and the slow strengthens.",
    ],
    [
        "Lash your tongue in a line, slowing and soaking the target soggy while healing yourself on champion hit.",
        "Let out a deep croak around you, silencing nearby enemies (longer if Soggy, trimming Belly Bounce) and fortifying nearby allies.",
        "Leap across walls and belly-slam on landing, stunning Soggy enemies and triggering Thick Mucus.",
        "Swallow an allied champion to shield and carry them untargetable (35% self-slow; cannot Belly Bounce over walls while carrying), or devour an enemy into your belly and recast R to spit them out in a splashing bile blast.",
    ],
    [
        "Send your Jellyfish Orb in a straight line to a spot, damaging and slowing every enemy it glides through and on arrival. The orb stays put until you walk out of leash range; cast Q again to glide it to a new position.",
        "Crack a bioluminescent tentacle tether to whip your Jellyfish Orb along a wide curved crescent arc to your aim (or slingshot it past yourself if aimed on the orb), damaging, shredding, and sweeping enemies along the curve toward its landing spot while boosting your Movement Speed.",
        "Implode bioluminescent tentacles around your Jelly Orb or aim point, pulling enemies inward and dealing magic damage.",
        "Bloom bioluminescent tentacles around your Jelly Orb to grab every enemy inside for 2.4 seconds and immediately reset Q and W. Swing grabbed enemies around with Q and W, dealing bonus magic damage scaled by how far you drag them.",
    ],
    [
        "Launch a brass Kinetic Sphere that pierces minions and champions while rebounding off walls and Bumpers, gaining speed and damage on every bounce. Re-press Q mid-flight to swing your flipper, redirecting and supercharging your nearest sphere toward your cursor.",
        "Deploy a spring-loaded clockwork Bumper for 10 seconds (max 3) that knocks back colliding enemies. Kinetic Spheres hitting a Bumper ricochet at supercharged speed with an explosive area burst, refreshing travel and shielding Barnaby.",
        "Dash forward on spring-loaded boots, damaging and knocking back enemies. Passing through a Kinetic Sphere punts it forward like a pinball flipper to stun the first enemy hit; colliding with terrain or a Bumper resets the dash once.",
        "Launch 3 hyper-charged Kinetic Spheres in a fan and drop a dual-flipper barrier behind you. Spheres ricochet wildly off walls, Bumpers, and enemies, charging a JACKPOT meter that erupts in a massive stunning shockwave at 5 hits.",
    ],
    [
        "Bury a Cursed Femur ward-trap for 45 s (max 3) that reveals nearby foes. Re-press Q to frantically excavate the nearest buried bone for AoE physical damage, a 1 s knock-up stun, and a biting Bone Club basic attack.",
        "Hurl a detachable rib-bone that embeds in an enemy champion or sticks in the ground for 4.5 s. Re-press W to sprint straight to it, catching and destroying incoming enemy projectiles in your jaws and ripping it out for burst damage and a 50% Slow.",
        "Lunge forward and clamp your skeletal jaws onto an enemy champion for 1.75 s, grounding and dragging them as you move at reduced speed. Ending or breaking the leash snaps your jaws shut for heavy 3 s bleed damage.",
        "Mark a massive 8 s spectral bone-fenced territory around you. Inside, you gain +40% Attack Speed, Braced tenacity, and rapid Q Dig-Up resets; enemies trying to exit the outer fence are feared and knocked back toward the center.",
    ],
    [
        "Spray an overhead aerosol burst of acid onto a target spot, damaging, burning, and shredding enemy Armor and Magic Resist inside the Acid Pool.",
        "Spray a toxic fume cloud downward that slows and blunts enemies while speeding up allies. Aiming at your feet hops you backward out of danger.",
        "Fire a piercing aerosol spark that stuns enemies afflicted with Acid poisoning for 1.25 s, chain-detonates Acid and Fume zones, and superheats Toxic Spraydown.",
        "Summon four perimeter spray cans spraying an equalizer mist that averages every champion's health percentage inside (capped at ±28% max HP shift per target; Ranks 2 and 3 bias +6% / +12% toward allies), then pulses to heal allies and burn foes.",
    ],
    [
        "Sweep your antlers in a frost-aurora arc, slowing enemies and marking them Starlit.",
        "Raise a shimmering aurora curtain that shields allies once and grants them Attack Speed.",
        "Charge forward in a luminous dash, healing allies, consuming Starlit to root, heal in a Starburst, and trim Q, and refunding cooldown plus refreshing W shields through Aurora Veil or Northern Lights.",
        "Instantaneously swap positions with any targeted champion on screen (ally or enemy) in a flash of northern lights, shielding allies and unleashing a healing and slowing aurora around your arrival.",
    ],
    [
        "Hurl a razor crimson origami shuriken in a line that pierces through all enemies and terrain in its path, damaging and applying Origami Mark to every enemy struck and revealing champions.",
        "Requires an ally target. Leap across walls to an allied champion (shielding and boosting Movement Speed for both of you) or an allied pet or Beacon (shielding and boosting your Movement Speed).",
        "Lunge across walls to an Origami-Marked enemy, dealing missing-health damage and consuming the mark for Origami Fold.",
        "Dash in a line of crimson paper blades, slashing every enemy along the path, applying Origami Mark, and resetting Crimson Lunge on champion hit. Already Origami-Marked champions take bonus damage and trigger Origami Fold.",
    ],
    [
        "Hurl the Anvil from its current spot to your aim, damaging, slowing, and Forging every enemy along its path before planting it there.",
        "Strike the Anvil to unleash a seismic quake around it that damages, slows, shreds defences, and Forges enemies, shielding you if nearby.",
        "Snap a runic chain back to yourself from the Anvil (or lash forward if held), damaging and pulling enemies inward and shielding you.",
        "Leap onto your Anvil (if within range) and slam a molten crucible onto it, pulling nearby enemies inward and stunning them.",
    ],
    [
        "Hurl a heavy glacial boulder in a line that shatters on impact in an area, damaging and slowing nearby enemies.",
        "Ring your hearth bell to shield and hasten yourself and nearby allies while knocking adjacent enemies back.",
        "Crack the ice at a target circle after a brief delay, damaging, rooting, and shredding enemy Armor and Magic Resist.",
        "Unleash a wide rolling avalanche wave that boosts Movement Speed for allies in its path while damaging and stunning enemies.",
    ],
    [
        "Snap-bite forward along a short line, damaging, slowing, and shredding enemy Armor and Magic Resist while healing yourself on champion hit (doubled below half health).",
        "Harden your armored shell to gain Braced, bonus Armor and Magic Resist, and a shield while erupting spikes that damage and slow nearby enemies.",
        "Tuck and shell-charge forward, damaging and knocking enemies aside while gaining burst Attack Speed on champion hit.",
        "Leap across walls and slam your armored shell down in an area, dealing heavy physical damage, stunning enemies, and filling Hardened Shell to 5 stacks.",
    ],
    [
        "Draw a custom ice wall (or quick-tap perpendicular), damaging, slowing, and nudging enemies aside. Up to 3 walls active.",
        "Shatter all nearby active ice walls into frost shrapnel bursts that damage and slow enemies (overlapping blasts deal 50% extra per extra wall).",
        "Dash into the first enemy and knock them back. Slamming them into any map or ice wall stuns them and deals Case Closed bonus damage.",
        "Drop a glacial ring that pulls enemies inward, slows them, raises 3 horseshoe ice walls around them, and resets Ice Barricade.",
    ],
    [
        "Caster: fire a piercing storm-crescent wave that damages and slows all enemies in its path. Storm-Blade: sweep through enemies in a lightning dash, slowing them.",
        "Caster: call down a Tempest Beacon that pulses lightning to enemies and boosts allies' Movement Speed inside. Storm-Blade: spin a blade vortex that pulls enemies in, shreds defences, and heals you per champion hit.",
        "Caster: unleash a frontal twilight gale cone knocking enemies back while shielding yourself. Storm-Blade: soar and slam down over walls, stunning foes; landing inside your Tempest Beacon overcharges the blast and resets Storm Shift.",
        "Shift between ranged Storm Caster and fast-attacking Storm-Blade stance from Level 1, gaining rapid melee attacks with bonus on-hit magic damage, defenses, a Tempest Shield, and independent Q/W/E cooldowns.",
    ],
    [
        "Fire a pressurized brass grapple-chain in a line. On hitting any enemy champion or minion, stun them, mark them Steam, build Boiler Pressure, and zip straight to them, even while charging Overpressure Meltdown.",
        "Clamp into your armored pangolin shell to gain a heavy shield, Braced damage reduction, +30 Pressure, and a scalding steam ring that slows nearby foes.",
        "Rocket forward on twin boiler-jets, shoving enemies struck. Hitting a Steam-marked champion detonates Steam for bonus damage and a 1.0 s stun.",
        "Seal and pressurize your boiler for 1.35 seconds while gaining Movement Speed and filling Pressure to 100. You can move, cast Q Boiler Grapple to zip into the enemy team, and use W/E during the countdown before detonating in a massive stunning steam blast around yourself.",
    ],
    [
        "Reset your basic attack and snap a shockwave jab forward along a short line.",
        "Blast a sonic knuckle shockwave forward that damages, slows, shreds enemy Armor, and detonates shockwave orbs on hit.",
        "Bob and dash sideways to dodge danger, gaining a brawler shield and burst Attack Speed.",
        "Drive a colossal street-boss uppercut in a cone, launching enemies straight into the air to stun them and triggering Brass Knuckle Pop.",
    ],
    [
        "Maul enemies in a wide cone, slowing them and healing yourself on champion hit.",
        "Brace with an espresso rush to gain a heavy shield, bonus Armor and Magic Resist, and Braced.",
        "Toss a buzzing beehive onto a circle that bursts and slows enemies inside for several seconds.",
        "Slam Grizzle, a blazing honey-golem companion, onto a circle to stun enemies. Command Grizzle to move and maul foes with Alt+Right-Click or by re-pressing R.",
    ],
    [
        "Throw a razor feather to your aimed spot that ricochets across up to 4 enemies, Feather-Marking them and landing as a spinning pickup blade. Walking or dashing over a blade triggers a whirlwind slash and refunds 80% of both Q and E cooldowns.",
        "Fan your wings in a cone, damaging, slowing, and Feather-Marking enemies while boosting your Movement Speed.",
        "Dash forward with a pinning kick, rooting and dealing +25% bonus damage to enemies Feather-Marked by Bouncing Feathers (Q) or Wing Fan (W).",
        "Leap across walls into a target area, damaging and stunning nearby foes while scattering 3 spinning pickup blades around you for chained whirlwind resets.",
    ],
    [
        "Lash your tongue in a line, dealing mixed damage and slowing the first enemy hit. Active Ghost and Mirror Clone also lash toward your aim.",
        "Spin a razor ring of orbiting mirror shards around yourself and any active Ghost or Mirror Clone for 4 seconds, slicing nearby enemies every 0.4 seconds before shattering outward. Press W again early to pop it.",
        "Dash forward while leaving a Chameleon Ghost at your takeoff spot for 15 seconds that mirrors your Q, W, R, and nearby attacks. Press E again anytime to snap back to your Ghost.",
        "Vanish briefly and summon a controllable Mirror Clone for 5 to 7 seconds that fights foes, mirrors your Q and W, and explodes to stun when it expires (your E Ghost also echoes the burst). Steer it with Alt+Click (or re-press R).",
    ],
    [
        "Unleash a piercing Death Shriek in a line that damages and leaves a Haunted Echo mark on champions.",
        "Leave a haunting spectral totem behind and phase across walls to a vantage point, gaining burst Movement Speed and priming Haunting Echo.",
        "Swoop forward as a shrieking phantom, silencing enemies on arrival and detonating Haunted Echo marks.",
        "Vanish briefly and split into three identical Grimwails for 5 to 7 seconds: yourself, an autonomous Wild Haunt that scrambles around foes firing reduced-power Death Shrieks, and a Bound Wraith you control directly (Alt+Right-Click or re-press R) that mirrors your Q and erupts in a silencing shriek when it expires.",
    ],
    [
        "Shoot a silk snare that passes through pets, rooting and marking the first champion Sticky.",
        "Feint in place to gain a brief shield, burst Movement Speed, and Attack Speed.",
        "Leap across walls onto a target area, dealing bonus damage to Sticky enemies.",
        "Pull a targeted enemy into an isolated 1v1 Silk Thunderdome for 4.5 seconds where outsiders and neutral monsters are phased out (Braced/Unstoppable foes resist the pull).",
    ],
    [
        "Passive: attacks apply Frost Burn. Active: fire a high-velocity ice puck that pierces minions. With a One-Timer or Power Play active, deals +50% damage, knocks enemies back, and shatters into a cone of ice shards.",
        "Link with your nearest ally for 6 s (or bank-pass off the ice solo), granting +30% Movement Speed for 2 s and priming a One-Timer puck. While linked, your ally's attacks pass glowing pucks to Gordie.",
        "Slide rapidly in a bladed hockey stride, ignoring unit collision. Passing through an enemy slashes Power Skate's cooldown by 50% and empowers your next attack to shred 20% Armor.",
        "Enter Power Play for 8 s (+40% / +50% / +60% Attack Speed) and summon 3 spiraling One-Timer pucks. Auto-attack OR re-press R to slap-shoot each puck for 180% damage and a 1 s stunning ice shockwave.",
    ],
    [
        "Spray twin venom fang streams in a cone, damaging, slowing, and marking enemies Venomed.",
        "Scale-harden an area after a short delay, rooting enemies inside (longer on Venomed).",
        "Snap a coiled viper whip out and back along a line, yanking enemies inward.",
        "Bind two enemies together with a golden silk cord for 5 seconds, or tether a single enemy to a dropped Silk Beacon. Tethered targets cannot separate past the cord and echo 45% of all damage and crowd control onto each other.",
    ],
    [
        "Hurl a slow long-range lunar spear that deals up to 2.4x damage the farther it flies. Hitting a rooted, puppeted, or Puppet Strings-zone foe deals +25% bonus damage and halves cooldown.",
        "Weave a luminous silk snare at a target circle after a short delay, damaging and rooting enemies inside.",
        "Flutter swiftly in a short dash, shielding yourself and bursting slowing moth dust at your takeoff point.",
        "Latch lunar puppet strings onto an enemy champion for 2.5 seconds, forcing them to march toward your aim and auto-attack their own teammates while unfurling a lunar zone that amplifies Lunar Spindle.",
    ],
    [
        "Send a pendulum feather out and back along a line, striking enemies both ways and taunting any foe hit on the way back.",
        "Stamp an hourglass circle after a delay, slowing enemies and leaving an Hourglass mark.",
        "Blink across walls toward your aim, blasting arrival foes and priming a time anchor.",
        "Turn back time in a 16-unit radius around Vesper by 2 seconds in slow motion, rewinding living champions back to their prior position, health, and mana while ringing Midnight Toll. Does not revive dead champions or reset other players' cooldowns.",
    ],
    [
        "Fire a high-pressure water jet in a line, dealing heavy physical damage to the first target.",
        "Lob a water puddle zone that slows enemies inside and refracts your Pressure Jet.",
        "Skip quickly in a short dash, resetting your basic attack and boosting Attack Speed.",
        "Place angled Prism Mirrors for 6 seconds and fire a piercing hydro beam that ricochets up to 4 times off walls and mirrors (+25% damage per bounce). Your Pressure Jet also gains 4 ricochet bounces while active.",
    ],
    [
        "Skip a river stone in a line that hits the first enemy and bounces to a nearby foe (prioritizing champions for bonus damage). Killing the first target chains 3 bounces, with the final hit dealing boosted True Damage.",
        "Crack ice shards in a cone, damaging and slowing enemies while shredding Armor.",
        "Belly-slide forward in a dash, damaging brushed foes and gaining Attack Speed.",
        "Wind up an elastic Penguin Slingshot for 1 second, pulling ready allies onto the band before catapulting everyone across walls to slam down for heavy AoE impact damage and stun.",
    ],
    [
        "Refract a bright golden bioluminescent prism ray in a line, dealing magic damage with Attack and Spell and stacking Bioluminescent Core.",
        "Project a deep-sea azure reef floodlight beacon that reveals enemies and marks them with Sight.",
        "Flash crimson bioluminescence and jet backward in a short dash, scorching and slowing nearby enemies as you reposition.",
        "Cycle your reef crystal through a dazzling RGB prism spectrum to unleash a blinding high-beam cone, dealing mixed damage and stunning enemies.",
    ],
    [
        "Rev your weapon into a rapid-fire machine gun for 3 seconds before overheating, shredding and slowing enemies in a cone in front of you.",
        "Trigger a recoil shockwave around yourself, gaining a shield and knocking nearby enemies back.",
        "Leap forward in a skillshot spin-slam, damaging and stunning enemies in your path before flipping back.",
        "Split into 3 identical gunner-clones in a triangle for 6 seconds. Casting Q or W makes all surviving clones fire synchronized copies; re-press R to swap into the clone nearest your aim and knock nearby foes away.",
    ],
    [
        "Sweep your massive right scrap-arm in a crushing arc, dealing heavy physical damage, slowing enemies, shredding Armor, and shaking loose a collectible soda can.",
        "Hurl all of your collected soda cans in a pressurized trash barrage toward a target area, dealing scaling physical damage and slowing enemies hit.",
        "Weld your collected trash into an armored Can Shield scaling with every soda can carried, boosting Armor, Magic Resist, and Movement Speed.",
        "Drop a giant arcade claw from above onto a target spot. If it catches an enemy champion, it hoists them into the air, slowly follows your mouse cursor for 2.5 seconds, then slams them down for heavy damage and a 0.5-second stun.",
    ],
    [
        "Cleave enemies in a wide cone in front of you, scaling with your maximum health.",
        "Heft nearby enemies high over your head and fling them behind you with your tusks; time during Mammoth Stomp to land and fling them back.",
        "Leap across walls and mammoth-stomp onto enemies, knocking them away on landing.",
        "Roll forward as an unstoppable growing snowball that scoops up minions and enemy champions. Explodes and stuns on wall hit, champion collision, or when you press R again early.",
    ],
    [
        "Puff a hamster cheek-cloud in a line that slows enemies and marks them with Fluff.",
        "Ring a soothing bell bath on an ally, healing and shielding them while cleansing Slows.",
        "Drop a static fluff zone that damages enemies and roots Fluff-marked targets.",
        "Target-smart chime beam for 5 seconds: cast on an enemy to shrink them to 45% size (-35% damage, 2x knockback distance), or on an ally to grow them to 185% colossus size with a thick shield, cleave, and contact shove.",
    ],
    [
        "Fire a bubble tether in a line that damages and roots the first enemy hit.",
        "Pulse alchemical energy at a target area or ally: heals and hastes allies inside, and splashes enemies for pure Spell-scaling magic damage.",
        "Squirm forward in a slippery dash, healing nearby allies and knocking back enemies (dealing Spell-scaling magic damage on impact).",
        "Target-smart vial for 4 seconds: cast on an ally/self for Immortal Vial (cannot drop below 1 health; takedown clears debt and heals), or cast on an enemy for Mortal Vial (shreds Resist, deals Spell-scaling damage, and stores 30% of all damage taken to detonate when it ends).",
    ],
    [
        "Fire a warp-charged quack bolt in a line that damages and poisons the target over time.",
        "Scoop with your duck bill in a cone, damaging and stunning enemies in front of you.",
        "Duck-dive beneath walls and burst up at your aim, knocking nearby enemies aside.",
        "Open a permanent linked wormhole portal (up to 2 active; placing a third replaces the oldest). Champions and projectiles entering one portal warp straight out the paired portal.",
    ],
];

/// Everything a tooltip shows for one ability at one rank.
#[derive(Clone, Debug, PartialEq)]
pub struct AbilityCard {
    pub name: &'static str,
    pub text: &'static str,
    /// Numbered facts such as damage, healing and stun length.
    pub facts: Vec<String>,
    pub cooldown: f32,
    pub mana: f32,
    pub range: f32,
    pub cast_time: f32,
}
fn seconds(value: f32) -> String {
    format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_string()
}
fn percent(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}
fn scaling(attack: f32, spell: f32, health: f32) -> String {
    let mut parts = Vec::new();
    if attack > 0.0 { parts.push(format!("{:.0}% Attack", attack * 100.0)); }
    if spell > 0.0 { parts.push(format!("{:.0}% Spell", spell * 100.0)); }
    if health > 0.0 { parts.push(format!("{:.0}% of maximum health", health * 100.0)); }
    if parts.is_empty() { String::new() } else { format!(" ({} + {})", "base", parts.join(" + ")) }
}
fn control_fact(control: Control) -> String {
    match control.kind {
        EffectKind::Stun => format!("Stuns for {} s", seconds(control.seconds)),
        EffectKind::Slow => format!("Slows by {} for {} s", percent(control.strength),
            seconds(control.seconds)),
        EffectKind::Root => format!("Roots for {} s", seconds(control.seconds)),
        EffectKind::Silence => format!("Silences for {} s", seconds(control.seconds)),
        EffectKind::Taunt => format!("Taunts for {} s", seconds(control.seconds)),
        EffectKind::Knock => format!("Knocks {} away", seconds(control.strength)),
        kind => format!("{} for {} s", kind.label(), seconds(control.seconds)),
    }
}
/// The card for a champion with `stats`: totals first, then what they are
/// made of.
pub fn ability_card(champion: usize, slot: usize, rank: u8, stats: &Stats) -> AbilityCard {
    let champion = champion % CHAMPIONS.len();
    let slot = slot.min(3);
    let rank = rank.clamp(1, MAX_ABILITY_RANK[slot]);
    let spec = ability_spec(champion, slot);
    let power = spec.power_at(slot, rank);
    let lasts = spec.seconds_at(slot, rank);
    let mut facts = Vec::new();
    let damage = spec.damage_at(slot, rank, stats);
    let base_damage = at_rank(&spec.damage, slot, rank);
    if damage > 0.0 || (base_damage <= 0.0 && spec.spell_ratio > 0.0) {
        let made_of = if base_damage <= 0.0 && spec.spell_ratio > 0.0 {
            format!(" (0 base + {:.0}% Spell)", spec.spell_ratio * 100.0)
        } else {
            scaling(spec.attack_ratio, spec.spell_ratio, spec.health_ratio)
        };
        facts.push(match (champion, slot) {
            (0, 2) => format!("{damage:.0} magic damage every 0.5 s for {} s{made_of}",
                seconds(lasts)),
            (2, 2) => format!("{damage:.0} magic damage on placement and Q refraction (70% on W){made_of}"),
            (2, 3) => format!("{damage:.0} magic damage a second for {} s{made_of}",
                seconds(lasts)),
            (8, 2) => format!("{:.0} magic damage every 0.5 s for {} s{made_of}",
                damage * 0.4, seconds(lasts)),
            _ => format!("{damage:.0} {} damage{made_of}", spec.damage_type.name()),
        });
    }
    match (champion, slot) {
        (0, 0) => facts.push("Flare Orb through Hearth Ring: +20% damage and 2.2 splash".to_string()),
        (0, 2) => facts.push(format!("Allies inside gain {} Movement Speed for {} s",
            percent(HEARTH_RING_HASTE), seconds(HEARTH_RING_HASTE_SECONDS))),
        (0, 3) => facts.push(format!("{} more within {} of the middle or on Tinder targets",
            percent(CINDERFALL_CORE_SHARE), seconds(CINDERFALL_CORE))),
        (1, 0) => {
            facts.push("+18% damage while Blink-empowered".to_string());
            facts.push(format!("{} of the cooldown back on a champion below half health",
                percent(FANG_REFUND)));
        }
        (1, 2) => {
            facts.push("-1.5 s Living Shadow cooldown per enemy champion hit; resets your basic attack".to_string());
            facts.push(format!("With W active: slashes & swaps places with Living Shadow (slicing foes between, 40% Slow, 0.75 s Root on overlap) + fires a {:.0} homing kunai",
                empowered_bonus(1, rank, stats)));
        }
        (1, 3) => {
            facts.push(format!("+{} of the health the target has lost", percent(power)));
            facts.push("Active Living Shadow converges with a Shadow Final Cut (+45% damage)".to_string());
            facts.push(format!("{} of the cooldown back if it goes down within {} s",
                percent(FINAL_CUT_REFUND), seconds(FINAL_CUT_WINDOW)));
        }
        (2, 0) => facts.push(format!("Marked champion: +{:.0} magic damage",
            power + 0.2 * stats.spell)),
        (2, 1) => facts.push(format!("Mark lasts {} s", seconds(RUNE_MARK_SECONDS))),
        (2, 2) => {
            facts.push("Grants +25% Movement Speed for 2 s on cast".to_string());
            facts.push(format!("Restores {LEY_CONDUIT_MANA:.0} mana a second to nearby allies for {} s",
                seconds(lasts)));
            facts.push("W refraction also roots for 1 s".to_string());
        }
        (3, 0) => facts.push("Marks Cracked (4 s) and leaves a 0.85 s Fault Line that erupts for +58% damage & 0.55 s stun (+35% vs Cracked)".to_string()),
        (3, 1) => facts.push(format!(
            "Taunts nearby enemies within 4.4 for 1.45 s, doubles Shardplate and Cracks attackers; shatter pulse consumes Cracked for +{:.0} magic damage and {:.0} heal",
            0.04 * stats.health, 40.0 + 0.04 * stats.health)),
        (3, 2) => facts.push("Landing on a Fault Line detonates it early in a +1.15 wider AoE knock-up (0.85 s stun, 15 Armor/Resist shred, -30% Q CD); also stuns & shreds Cracked foes".to_string()),
        (3, 3) => {
            facts.push("Two stone ridges slam together after 0.65 s, crushing foes into the center for 1.5 s stun (+20% vs Cracked) and leaving a detonatable Fault Line".to_string());
            facts.push("Grows into a +30% Stone Colossus (+25 Armor/Resist, +20% Movement Speed) for 4.5 s".to_string());
        }
        (4, 0) => facts.push("Marks Charged for 4 s and trims Mag-Heal cooldown by 1.5 s on champion hit".to_string()),
        (4, 1) => facts.push("After Q hit: +20% Movement Speed for 1.5 s and 40% Pulse Echo heal to a nearby ally".to_string()),
        (4, 2) => {
            facts.push(format!("Cleanses Slows and grants {} Movement Speed for {} s",
                percent(BREEZE_HASTE), seconds(BREEZE_HASTE_SECONDS)));
            facts.push("Consumes Charged to root for 0.85 s".to_string());
        }
        (4, 3) => facts.push(format!("+{SANCTUARY_DEFENCE:.0} Armor and Magic Resist inside, for {} s",
            seconds(lasts))),
        (5, 0) => facts.push("On Stunned or Rooted target: chains 65% magic damage to 2 enemies within 3.8".to_string()),
        (5, 1) => facts.push(format!("Arms in {} s, lasts {} s, {SNARE_LIMIT} at most; reveals for {} s",
            seconds(SNARE_ARM), seconds(lasts), seconds(SNARE_REVEAL))),
        (5, 2) => facts.push(format!("Grants +2 Static charges; next basic attack within {} s fires at once",
            seconds(lasts))),
        (5, 3) => facts.push(format!("{} less for each enemy after the first, down to {}",
            percent(RAIL_FALLOFF), percent(RAIL_FLOOR))),
        (6, 0) => facts.push("Explodes in 2.6 radius for 35% Slow, 15 Armor shred (3.5 s), and drops a 12 s Snow Pile (+20 Snow Mass on pickup)".to_string()),
        (6, 1) => facts.push(format!(
            "Pierces in a line: shields & hastens allies (+{} MS for 2.5 s), damages & slows foes, and detonates Snow Piles into an ally heal/shield burst",
            percent(power)
        )),
        (6, 2) => facts.push("Tucks into a steerable rolling snowball (+60% MS, slow-immune, +18 Mass/s); collision or E recast knocks up & leaves 3.8 s Frozen Ground".to_string()),
        (6, 3) => facts.push("Leaps across walls to freeze enemies for 1.5 s, leaves a 4.5 s winter storm, grants +30 Mass & -50% damage taken for 2.5 s".to_string()),
        (7, 0) => facts.push(format!("Lunges forward and bites (heals 30% of damage; +35% True Damage vs Sunmarked) and resets next basic attack (+{:.0} damage)",
            empowered_bonus(7, rank, stats))),
        (7, 1) => facts.push("Already-Sunmarked enemies hit by the roar are stunned for 0.85 s and pulled inward".to_string()),
        (7, 2) => facts.push(format!(
            "Landing on a Sunmarked foe triggers Solar Nova splash within 2.6, shields for {:.0}, and refunds 45% of E cooldown",
            25.0 + 0.025 * stats.health)),
        (7, 3) => {
            facts.push("Slams down across walls for a 1.15 s knock-up stun in a 3.4 crater and brands all foes with Sunmark".to_string());
            facts.push(format!("Solar Frenzy: +{} Attack Speed, +25% Movement Speed, slow immunity, and {} splashing attacks for {} s",
                percent(power), percent(FRENZY_SPLASH), seconds(lasts)));
        }
        (8, 0) => facts.push("Into Turbine Whirlpool: Riptide Surge splashes and stuns for 1.25 s".to_string()),
        (8, 1) => facts.push("Empowers next Q within 4 s to self-pop Soaked and slow by 30% for 1.5 s".to_string()),
        (8, 2) => facts.push(format!("Pulls enemies inward within {} at {WHIRLPOOL_PULL_SPEED:.1}/s",
            seconds(spec.blast))),
        (8, 3) => facts.push("Sweeping a Soaked foe deals +20% damage and boosts ally shields by +25%".to_string()),
        (PRISMINK, 0) => facts.push(format!("Coats Cyan paint ({} s) and leaves a {} s Paint Pool (+25% ally / -25% enemy Movement Speed)",
            seconds(PAINT_SECONDS), seconds(lasts))),
        (PRISMINK, 1) => facts.push(format!("Coats Magenta paint ({} s) and leaves a {} s Paint Pool; pops Color-Mix stun on Cyan or Gold paint",
            seconds(PAINT_SECONDS), seconds(lasts))),
        (PRISMINK, 2) => facts.push(format!("Dashes {} with Gold Paint Shield; takeoff burst ({}) coats Gold paint and pops Color-Mix stun",
            seconds(spec.dash), seconds(spec.blast))),
        (PRISMINK, 3) => facts.push(format!("Stays {} s pulsing paint every 1 s; standing on Canvas grants +30% Movement Speed and 2x Q/W recharge",
            seconds(lasts))),
        (FLINTFINCH, 0) => facts.push(format!("Ground: ricochets off Shoved foes. In Salami Siege: {} range Italian Salami Shell (+40% execute, -{SIEGE_SHELL_SHRED:.0} Armor/Resist, 40% faster CD)",
            seconds(ROOST_RANGE))),
        (FLINTFINCH, 1) => facts.push(format!("+{} Movement Speed, fading over {} s; empowered attack marks Shoved for 3 s",
            percent(power), seconds(lasts))),
        (FLINTFINCH, 2) => facts.push(format!("Reaches full {} siege range while anchored in Salami Siege",
            seconds(ROOST_RANGE))),
        (FLINTFINCH, 3) => facts.push(format!("{} s stationary siege: reach {}, resets Q/W/E cooldowns, Italian Salami Q, +{} Attack Speed, +12% allied Attack Speed; Q/E extends +1 s",
            seconds(lasts), seconds(ROOST_RANGE), percent(power))),
        (HOOKBILL, 0) => facts.push("Pulls 50% + slows 35% (2.5 s) + marks Hooked; if Taunted, skips pull to extend Taunt +1.25 s & +65 Mana".to_string()),
        (HOOKBILL, 1) => {}
        (HOOKBILL, 2) => facts.push("Allies hit ride straight back with shield; enemies/minions take a small tug and drop a 4.5 s rideable Sea Buoy".to_string()),
        (HOOKBILL, 3) => facts.push(format!("Reveals for {} s", seconds(NET_REVEAL))),
        (SLEETJAW, 0) => facts.push("Throws a spinning ink vial that splashes a 10 s Ink Puddle, Blotting and near-sighting enemies inside for 1.5 s".to_string()),
        (SLEETJAW, 1) => facts.push(
            "Sweeps a piercing ink skillshot that damages, slows (35%), Blots enemies (5 s), and paints slowing Ink Puddles along its path".to_string()
        ),
        (SLEETJAW, 2) => facts.push("Dashes through foes, applying Blot (5 s) and painting Ink; hitting a Blotted foe refunds 60% cooldown and paints a trail".to_string()),
        (SLEETJAW, 3) => facts.push(format!("Brands an enemy with a Death Warrant, blinking behind after 0.5 s for a cross-slash (+{} max missing-HP dmg); takedowns refresh R for 8 s",
            percent(power))),
        (DUSKQUILL, 0) => facts.push("Lodges 1 arrow".to_string()),
        (DUSKQUILL, 1) => {
            facts.push(format!("{:.0} physical damage per arrow, up to {QUILL_MAX} arrows",
                quill_damage(rank, stats)));
            facts.push(format!("{} in a lane pet", percent(QUILL_LANE_PET_SHARE)));
            facts.push("Recalling 3+ arrows: 30% Slow for 1.2 s and +20% Movement Speed for 2 s".to_string());
        }
        (DUSKQUILL, 2) => facts.push(format!(
            "Next basic attack within {} s fires at once and lodges 2 arrows", seconds(lasts))),
        (DUSKQUILL, 3) => facts.push(format!("Scales up to +75% damage at max range and lodges {QUILL_STORM} arrows in each enemy")),
        (VOLTRAM, 0) => facts.push(format!("Marks enemy for {} s and leaves a {} s Arc Node (max {TESLA_SPIKE_LIMIT}) on hit",
            seconds(STORM_CHARGE_SECONDS), seconds(TESLA_SPIKE_SECONDS))),
        (VOLTRAM, 1) => facts.push(format!("Zaps all Volt-Marked enemies within {} + shields per champ hit, and triggers every Arc Node within {} to bounce immediately",
            seconds(spec.range), seconds(TESLA_ARC_RANGE))),
        (VOLTRAM, 2) => facts.push(format!("Holds {:.0} charges (4 to 7 by rank, recharges 1 per {:.1} s); targets any enemy (marks them) or Arc Node (instant bounce + 40% recharge refund)",
            power, spec.cooldown_at(2, rank, stats.haste))),
        (VOLTRAM, 3) => facts.push(format!("3 skybolts in {} after 0.45 s; Bolt 1 stuns 1.25 s + drops an Arc Node; all bolts overload Arc Nodes within 14 u and refund 2 E charges",
            seconds(spec.blast))),
        (GLIMMERBELL, 0) => facts.push(format!("Marks Luminous for {} s",
            seconds(LUMINOUS_SECONDS))),
        (GLIMMERBELL, 1) => facts.push(
            "Grants both +18% Movement Speed for 3.5 s; slows midpoint foes by 25% for 1.5 s".to_string()),
        (GLIMMERBELL, 2) => facts.push(format!(
            "Tosses a tethered fairy Rescue Ribbon (4.5 s): allies clicking the ribbon zip straight to Flutterbell with a shield; heals every 0.5 s and detonates Luminous for {:.0} bonus magic damage",
            55.0 + 0.40 * stats.spell)),
        (GLIMMERBELL, 3) => facts.push(
            "Cleanses Slow, Root and Silence on allies inside".to_string().replace("allies inside", "allies within 4.4")),
        (CINDERCLAW, 0) => facts.push("Outer crescent sweet spot deals +50% damage, slows 30%, and leaves a 3 s Smoldering Cinders patch".to_string()),
        (CINDERCLAW, 1) => facts.push("Burns foes within 3.6 every 0.5 s for 3.5 s; re-press W after 1.5 s to detonate for 145% burst + knockback".to_string()),
        (CINDERCLAW, 2) => facts.push("Knocks foes aside, leaves a 3 s Molten Trail (40% slow + fire DoT), and grants +30% Movement Speed for 2.5 s".to_string()),
        (CINDERCLAW, 3) => facts.push("Leaps over terrain, knocks up foes (1.1 s), creates a 6 s Inferno Field, and grants 100 Heat (Overheat) + 25 Armor".to_string()),
        (TINKERTUSK, 0) => facts.push("Bounces to 2 enemies within 4.2 for 48% damage; Target-Locks primary champion for 4 s and extends passed turrets +2 s".to_string()),
        (TINKERTUSK, 1) => facts.push(format!(
            "Fires every {} s ({} s overclocked) within {}; {TURRET_LIMIT} max; destroyed in {TURRET_HITS} enemy attacks; +25% damage to Target-Locked foes",
            seconds(TURRET_INTERVAL), seconds(TURRET_OVERCLOCK_INTERVAL), seconds(TURRET_RANGE))),
        (TINKERTUSK, 2) => facts.push(format!(
            "+{} Attack Speed and +15% Movement Speed within {} for {} s; active turrets fire immediately and last +3 s",
            percent(power), seconds(spec.blast), seconds(lasts))),
        (TINKERTUSK, 3) => facts.push("At 3 Scrap Overclock stacks: Overcharged Salvo fires all sentries and strengthens slow to 40%".to_string()),
        (MIRETOAD, 0) => facts.push(format!(
            "Tugs target {} closer; heals {:.0} on champion hit; marks Soggy for {} s",
            seconds(TONGUE_PULL), 25.0 + 0.025 * stats.health, seconds(SOGGY_SECONDS))),
        (MIRETOAD, 1) => facts.push("Fortifies nearby allies within 5 by 22 for 3.5 s; on Soggy foes +0.4 s silence and -2.5 s E".to_string()),
        (MIRETOAD, 2) => facts.push("Stuns Soggy enemies for 1 s and triggers Thick Mucus".to_string()),
        (MIRETOAD, 3) => facts.push("Swallows an ally (2.2 s untargetable + shield + +15% Movement Speed) or enemy (1.4 s suppressed in belly); recast R to spit them out with 60% bile splash".to_string()),
        (STARWEAVER, 0) => facts.push("Deals 65%–160% damage based on distance traveled along its path (max at 12 u), slowing enemies; stays put until you walk >15 u away and pulses 35% damage".to_string()),
        (STARWEAVER, 1) => facts.push("Whips your Jelly Orb along a wide curved arc (or slingshots past you if aimed on the orb), damaging, shredding 14 Armor and Magic Resist for 3.5 s, and sweeping enemies 1.65 u toward landing; +22% Movement Speed for 2.2 s".to_string()),
        (STARWEAVER, 2) => facts.push("Pulls enemies within 4.2 into the center".to_string()),
        (STARWEAVER, 3) => facts.push("Always detonates at your active Jelly Orb and slows all enemies, cooldowns, attacks, and enemy projectiles map-wide by 55% / 65% / 75% for 6 / 8 / 10 s".to_string()),
        (KESTREL, 0) => facts.push("Rebounds up to 5 times (+20% speed & +10% damage per bounce); re-press Q to flipper-redirect mid-flight".to_string()),
        (KESTREL, 1) => facts.push(format!("Lasts {} s (max 3); knocks foes back, supercharges spheres with AoE burst & grants {:.0} shield",
            seconds(lasts), spec.shield_at(1, rank, stats, stats.health))),
        (KESTREL, 2) => facts.push("Punts spheres along dash to stun (1.15 s); colliding with a wall or Bumper resets E once".to_string()),
        (KESTREL, 3) => facts.push("Fires 10 bouncing spheres in a row toward your aim + 5.5 s Flipper Barrier behind you; every 5 hits triggers a 5.2-radius JACKPOT stun blast".to_string()),
        (RUMBLEHORN, 0) => facts.push("Buries a 45 s Cursed Femur ward-trap (max 3); free recast DIG! excavates for 135% AoE physical damage, 1.0 s Stun, and an empowered Bone Club basic attack".to_string()),
        (RUMBLEHORN, 1) => facts.push("Embeds rib-bone for 4.5 s; free recast FETCH! sprints to retrieve it, catching & destroying enemy projectiles in your jaws and ripping for 140% burst + 50% Slow".to_string()),
        (RUMBLEHORN, 2) => facts.push(format!(
            "Clamps skeletal jaws for 1.75 s, grounding & dragging victim; ending or breaking leash snaps for {:.0} bleed damage over 3 s",
            48.0 + 0.45 * stats.attack)),
        (RUMBLEHORN, 3) => facts.push("8 s spectral bone-fenced territory: +40% Attack Speed, Braced tenacity, rapid Q resets inside; foes crossing the outer fence are feared & knocked back inward".to_string()),
        (SOOTWHISKER, 0) => facts.push("Shatters into an Acid Pool (4.5 s); direct hit shreds 16 Armor and Magic Resist".to_string()),
        (SOOTWHISKER, 1) => facts.push("Blunts Attack Speed by 30%; allies inside gain 18% Movement Speed; aim < 2.2 hops back 2.6".to_string()),
        (SOOTWHISKER, 2) => facts.push(
            "Pierces and stuns Acid-poisoned enemies for 1.25 s; chain-detonates Acid/Smoke along bolt (dual chain: 1.3 s stun, +30% dmg, +25 mana, -2.5 s E); superheats Grand Elixir".to_string()),
        (SOOTWHISKER, 3) => facts.push(format!(
            "Averages HP% of champions inside (capped at ±28% max HP shift; Rank 2: +6% ally / -6% enemy, Rank 3: +12% ally / -12% enemy), then pulses for {} s",
            seconds(lasts))),
        (BOREALIS, 0) => facts.push(format!("Marks enemies Starlit for {} s", seconds(STARLIT_SECONDS))),
        (BOREALIS, 1) => facts.push(format!("Grants +{} Attack Speed inside; shields each ally once",
            percent(AURORA_VEIL_RALLIED))),
        (BOREALIS, 2) => facts.push(format!(
            "Starlit: 1.25 s root, {:.0} Starburst heal on self + ally, -2 s Q; crossing Aurora Veil/Northern Lights refunds 35% E and refreshes W shield",
            35.0 + 0.30 * stats.spell)),
        (BOREALIS, 3) => facts.push(format!("Marks enemies Starlit on cast; +22% Movement Speed and pulses every 0.5 s for {} s",
            seconds(lasts))),
        (NIGHTLYNX, 0) => facts.push(format!(
            "Pierces through all enemies and terrain in its path, damaging and applying Origami Mark to every enemy struck and revealing champions for {} s; kills reset cooldown to 1 s",
            seconds(VEIL_MARK_SECONDS))),
        (NIGHTLYNX, 1) => facts.push(format!(
            "Requires an ally target within {}; leaps across walls and grants +{} Movement Speed for {} s (allied champion: shields both; allied pet or Beacon: shields you); champion takedowns reset cooldown and restore {VEIL_MANA_REFUND:.0} mana",
            seconds(spec.range), percent(GUARDIAN_HASTE), seconds(GUARDIAN_HASTE_SECONDS))),
        (NIGHTLYNX, 2) => facts.push(format!(
            "+{} missing health ({PHANTOM_LUNGE_PET_CAP:.0} cap vs pets); kills reset cooldown to 1 s; Origami Fold adds {:.0} physical damage, +{VEIL_MANA_REFUND:.0} mana and -{} s Bamboo Leap",
            percent(PHANTOM_LUNGE_MISSING), veil_bonus(rank, stats), seconds(VEIL_W_REFUND))),
        (NIGHTLYNX, 3) => facts.push(format!(
            "Applies Origami Mark and resets Crimson Lunge on champion hit; already-marked champions take +{} damage and trigger Origami Fold",
            percent(ECLIPSE_SEVER_BONUS))),
        (IRONPAW, 0) => facts.push(format!(
            "Sweeps from the Anvil's spot to your aim ({} max reach, {ANVIL_LEASH:.1} leash) and applies Forged ({} s)",
            seconds(spec.range), seconds(FORGED_SECONDS))),
        (IRONPAW, 1) => facts.push(format!(
            "Centers on the Anvil; shreds 12 Armor and Magic Resist for 3 s, applies Forged, and shields you if within {}",
            seconds(spec.blast))),
        (IRONPAW, 2) => facts.push(format!(
            "Sweeps back from the Anvil to recall it (or {} forward if held), applying Forged and shielding on hit or in melee",
            seconds(spec.blast))),
        (IRONPAW, 3) => facts.push(format!(
            "Drops on the Anvil after 0.55 s (leaping if within {}), pulling enemies inward and applying Forged",
            seconds(spec.range))),
        (RIMEBULL, 0) => facts.push(format!(
            "Shatters on impact in radius {} for 65% splash damage and Slow", seconds(spec.blast))),
        (RIMEBULL, 1) => facts.push(format!(
            "Shields and speeds up allies (+{} for 2.5 s) within {} while knocking adjacent foes back within 3.6",
            percent(power), seconds(spec.blast))),
        (RIMEBULL, 2) => facts.push("Shreds 15 Armor and Magic Resist for 3.5 s on hit".to_string()),
        (RIMEBULL, 3) => facts.push("Hastens allies (+35% for 3.5 s) and stuns enemies across the avalanche wave".to_string()),
        (GRITFANG, 0) => facts.push("Shreds 14 Armor/Resist (3.5 s), +1 Grit, and heals 30 + 3% max HP on champion hit (2x below 50% HP)".to_string()),
        (GRITFANG, 1) => facts.push(format!("Grants Braced and +{:.0} Armor/Resist (2.5 s) while blasting spikes in radius {}", power, seconds(spec.blast))),
        (GRITFANG, 2) => facts.push("Dashes 5.5 knocking foes aside; grants +25% Attack Speed (2.5 s) and +1 Grit on champion hit".to_string()),
        (GRITFANG, 3) => facts.push(format!("Leaps {} over walls, stunning in radius {} and filling Hardened Shell to 5 stacks", seconds(spec.dash), seconds(spec.blast))),
        (CRAGBEAVER, 0) => facts.push(format!(
            "Raises a custom ice wall (2.4 to 6 units, or 4.8 perpendicular) for {} s; max {WALL_MAX_ACTIVE} active",
            seconds(lasts))),
        (CRAGBEAVER, 1) => facts.push(format!(
            "Explodes active walls within {} (+50% per extra wall) or frost-stomps within 3.2",
            seconds(spec.blast))),
        (CRAGBEAVER, 2) => facts.push(format!(
            "Wall slam stuns for {} s and deals {:.0} bonus physical damage",
            seconds(WALL_SLAM_STUN), 40.0)),
        (CRAGBEAVER, 3) => facts.push("Pulls inward, raises 3 horseshoe ice walls for 6 s, and resets Ice Barricade".to_string()),
        (VESPERWING, 0) => facts.push("Pierces all enemies & minions in a line and slows 25% (1.5 s); Storm-Blade Lightning Swoop dashes 6.5 and slows 30%".to_string()),
        (VESPERWING, 1) => facts.push(format!(
            "Pulses 40% lightning every 0.9 s and grants allies +{} Movement Speed; Storm-Blade Vortex pulls 1.6, shreds 14, and heals 35 + 15% AP per champion",
            percent(TEMPEST_BEACON_HASTE))),
        (VESPERWING, 2) => facts.push("Knocks back 2.4 in a 75° cone and shields you; Storm-Blade Thunder Dive leaps over walls, stuns 0.95 s, and overcharges inside Tempest Beacon (+35% damage + R reset)".to_string()),
        (VESPERWING, 3) => facts.push(format!(
            "Available from level 1: swaps Q/W/E between ranged Storm Caster and fast-attacking Storm-Blade ({RAVEN_ATTACK_RANGE:.1} range, +{} Attack Speed, +{:.0} magic damage on-hit, +{RAVEN_MOVE_BONUS:.2} speed, +{:.0} Armor/Resist), shields 45 + 7/lv, and restores {TEMPEST_WINGS_MANA:.0} mana",
            percent(raven_attack_speed(rank)),
            raven_onhit_magic(1, stats),
            RAVEN_DEFENSE_BASE,
            )),
        (KETTLESHELL, 0) => facts.push("Stuns the target (0.95 s), zips you straight to them (works on minions too), marks Steam for 4 s, and adds +30 Pressure".to_string()),
        (KETTLESHELL, 1) => facts.push(format!("Grants Braced (2.5 s), +30 Pressure, and a {} s boiling aura in radius {}",
            seconds(lasts), seconds(spec.blast))),
        (KETTLESHELL, 2) => facts.push(format!("Dashes {} and shoves enemies; consumes Steam for +20% damage and a 1.0 s stun",
            seconds(spec.dash))),
        (KETTLESHELL, 3) => facts.push(format!("Charges for {} s while you can move and cast Q/W/E, then explodes around you in radius {} for AoE damage and a 1.5 s stun",
            seconds(BOILER_DETONATE_FUSE), seconds(spec.blast))),
        (SNAPJAWS, 0) => facts.push("Resets basic attack timer and reaches 3.6".to_string()),
        (SNAPJAWS, 1) => facts.push("Shreds 12 Armor for 3.5 s".to_string()),
        (SNAPJAWS, 2) => facts.push(format!("Dashes {}; grants +{} Attack Speed for {} s",
            seconds(spec.dash), percent(power), seconds(lasts))),
        (SNAPJAWS, 3) => facts.push("Knocks enemies straight into the air for 1.05 s and triggers Brass Knuckle Pop (+54% splash)".to_string()),
        (HONEYGRIT, 0) => facts.push("Heals 30 (+3% max health) per enemy champion hit".to_string()),
        (HONEYGRIT, 1) => facts.push(format!("Grants +{:.0} Armor and Magic Resist and Braced for 2.5 s", power)),
        (HONEYGRIT, 2) => facts.push(format!("Hive zone lasts {} s in radius {}", seconds(lasts),
            seconds(spec.blast))),
        (HONEYGRIT, 3) => facts.push(format!("Summons Grizzle for {} s (killable & stunnable companion that burns nearby foes and mauls targets); command with Alt+Right-Click or re-press R",
            seconds(lasts))),
        (QUILLSTRIDE, 0) => facts.push("Place up to range 4.2; ricochets, applies Feather-Mark for 4 s, and drops a SpinBlade pickup (walk over for 360 spin + 80% Q and E cooldown refund)".to_string()),
        (QUILLSTRIDE, 1) => facts.push(format!("Grants +{} Movement Speed for {} s and applies Feather-Mark for 4 s", percent(power),
            seconds(lasts))),
        (QUILLSTRIDE, 2) => facts.push("Dashes 5.5 and consumes Feather-Mark (from Q or W) to root and deal +25% damage".to_string()),
        (QUILLSTRIDE, 3) => facts.push(format!("Leaps {} across walls in radius {}",
            seconds(spec.dash), seconds(spec.blast))),
        (GLASSVEIL, 0) => facts.push("Tugs first target 1.6 closer".to_string()),
        (GLASSVEIL, 1) => facts.push(format!("Orbiting mirror shards slice within {} for {} s; re-press W early to shatter", seconds(spec.blast), seconds(lasts))),
        (GLASSVEIL, 2) => facts.push(format!(
            "Dashes {}, leaving a controllable {} s shadow (Alt+Right-Click to move; mirrors Q, W, R); re-press E to snap back",
            seconds(spec.dash), seconds(lasts)
        )),
        (GLASSVEIL, 3) => facts.push(format!("Mirror Clone fights for {} s and detonates on expiry for stun; command with Alt+Right-Click or re-press R",
            seconds(lasts))),
        (ECHOJAY, 0) => facts.push("Applies Echo mark for 4 s".to_string()),
        (ECHOJAY, 1) => facts.push(format!("Leaps {} across walls and grants +{} Movement Speed for {} s",
            seconds(spec.dash), percent(power), seconds(lasts))),
        (ECHOJAY, 2) => facts.push("Consumes Echo for +35% magic damage".to_string()),
        (ECHOJAY, 3) => facts.push(format!("Vanishes briefly and splits into 3 for {} s: Wild Haunt scrambles & fires 45% Q shrieks; Bound Wraith obeys Alt+Right-Click / R recast, mirrors Q at 55%, and silences on expiry",
            seconds(lasts))),
        (FLICKERFANG, 0) => facts.push("Marks champion Sticky for 4 s".to_string()),
        (FLICKERFANG, 1) => facts.push(format!("Grants +{} Attack Speed and +25% Movement Speed for {} s",
            percent(power), seconds(lasts))),
        (FLICKERFANG, 2) => facts.push("Leaps 6.5 across walls; +35% damage to Sticky foes".to_string()),
        (FLICKERFANG, 3) => {
            facts.push(format!("+{:.0}% of target missing health as physical damage",
                power * 100.0));
            facts.push("Leaves a 4.5 s web canopy that slows enemies and speeds up Mantisnip".to_string());
        }
        (SOOTBARREL, 0) => facts.push("Pierces minions and applies Frost Burn; with a One-Timer or against Frost-Burned foes, deals +50% damage, knocks back, and shatters an ice cone".to_string()),
        (SOOTBARREL, 1) => facts.push("Forms a 6 s Pass Link with an ally (or bank-passes solo), firing a Pass Puck that primes a One-Timer and grants +30% Movement Speed for 2 s".to_string()),
        (SOOTBARREL, 2) => facts.push("Skates 5.8 units ignoring unit collision; hitting a foe or catching a Puck refunds 50% cooldown and arms 20% Armor Shred on your next attack".to_string()),
        (SOOTBARREL, 3) => facts.push(format!("8 s Power Play: +{} Attack Speed, 3 instant One-Timer Pucks, and every One-Timer triggers a stunning ice shockwave",
            percent(power))),
        (GOSSAMER, 0) => facts.push("Marks hit enemies Venomed for 4 s".to_string()),
        (GOSSAMER, 1) => facts.push("Venomed enemies are rooted +0.5 s longer".to_string()),
        (GOSSAMER, 2) => facts.push("Passes through all units out and back across 8 units".to_string()),
        (GOSSAMER, 3) => facts.push(format!("Tethers 2 enemies (or 1 enemy to a Silk Beacon) for {} s; echoes 45% damage and CC", seconds(lasts))),
        (LOOMMOTH, 0) => facts.push("Deals 1.0x to 2.4x damage with flight distance; +25% bonus damage and 50% cooldown refund vs rooted, puppeted, or Puppet Strings-zone foes".to_string()),
        (LOOMMOTH, 1) => facts.push(format!("Delayed lunar snare roots enemies in radius {}", seconds(spec.blast))),
        (LOOMMOTH, 2) => facts.push(format!("Dashes {}, shields yourself, and bursts slowing moth dust in radius {} at takeoff", seconds(spec.dash), seconds(spec.blast))),
        (LOOMMOTH, 3) => facts.push(format!("Lunar zone lasts {} s, pulsing ramping damage and amplifying Lunar Spindle hits", seconds(lasts))),
        (CLOCKOWL, 0) => facts.push("Strikes enemies out and back (75% return) and taunts for 1.15 s on the return hit".to_string()),
        (CLOCKOWL, 1) => facts.push(format!("Marks Hourglass for {} s and pops for 40% burst",
            seconds(lasts))),
        (CLOCKOWL, 2) => facts.push(format!("Blinks {} across walls; anchor lasts {} s",
            seconds(spec.dash), seconds(lasts))),
        (CLOCKOWL, 3) => facts.push(format!("Rewinds living champions within 16 units back 2.0 s in slow motion (restoring positions, HP, and mana; does not revive dead champions or reset other players' cooldowns) and drops a {} s Midnight Toll zone", seconds(lasts))),
        (SPITJET, 0) => facts.push("Passes through lane pets (50% damage) to champions".to_string()),
        (SPITJET, 1) => facts.push(format!("Puddle lasts {} s; Q through puddle splashes +2.2",
            seconds(lasts))),
        (SPITJET, 2) => facts.push(format!("Blasts a water cone knocking enemies back & slowing 35% for 1.5 s; resets auto, +{} Attack Speed for {} s, 40% CD refund in water",
            percent(power), seconds(lasts))),
        (SPITJET, 3) => facts.push("Pierces all enemies up to 14.5".to_string()),
        (PEBBLEPOP, 0) => facts.push("Bounces once (115% damage, prioritizing champions); killing the first target chains 3 bounces with 145% True Damage on the final hit".to_string()),
        (PEBBLEPOP, 1) => facts.push("Shreds 14 Armor for 3.5 s".to_string()),
        (PEBBLEPOP, 2) => facts.push(format!("Slides {}; grants +{} Attack Speed for {} s",
            seconds(spec.dash), percent(power), seconds(lasts))),
        (PEBBLEPOP, 3) => facts.push(format!(
            "1.0 s wind-up: pulls back a 3.8-unit slingshot pocket around you, then catapults you and everyone inside to the target zone (slams radius {})",
            seconds(spec.blast)
        )),
        (SNAPCLAW, 0) => facts.push("Builds 1 Bioluminescent Core stack on hit".to_string()),
        (SNAPCLAW, 1) => facts.push(format!("Reveals and marks Sight for {} s in radius {}",
            seconds(lasts), seconds(spec.blast))),
        (SNAPCLAW, 2) => facts.push(format!("Jets {} and scorches radius {}", seconds(spec.dash),
            seconds(spec.blast))),
        (SNAPCLAW, 3) => facts.push("Deals +25% damage to Sight-marked targets".to_string()),
        (PUFFGUARD, 0) => facts.push("Turns gun into a rapid-fire machine gun for 3.0 s before overheating; adds Inflate on hit".to_string()),
        (PUFFGUARD, 1) => facts.push(format!("Knocks nearby enemies within {}", seconds(spec.blast))),
        (PUFFGUARD, 2) => facts.push(format!("Skillshot leap to target, whirlwind spin stunning in radius {}, then jumps back", seconds(spec.blast))),
        (PUFFGUARD, 3) => facts.push(format!("Expands to radius {} for 4 s", seconds(spec.blast))),
        (BUNKERCRAB, 0) => facts.push("Heavy right-arm swing shredding 12 Armor (3 s) and spilling collectible Soda Cans".to_string()),
        (BUNKERCRAB, 1) => facts.push("Hurls all collected Soda Cans (+18 damage per can) in a heavy volley that slows foes".to_string()),
        (BUNKERCRAB, 2) => facts.push(format!("Vacuums Soda Cans within {:.1}, gaining +{:.0} Armor/MR, +22% Haste, and +24 bonus shield per can collected", SCRAP_MAGNET_RADIUS, power)),
        (BUNKERCRAB, 3) => facts.push(format!(
            "Hoists a caught enemy champion for {} s following your mouse at {:.1} u/s, then slams and stuns for {} s (+2 Scrap); refunds 35% CD on miss",
            seconds(lasts), CRANE_DRAG_SPEED, seconds(CRANE_STUN_SECONDS))),
        (TUSKRAM, 0) => facts.push("Cleaves in a 105-degree arc".to_string()),
        (TUSKRAM, 1) => facts.push(format!("Flings enemies within {} behind you; cast during E to cancel knock-away into a backward fling", seconds(spec.blast))),
        (TUSKRAM, 2) => facts.push(format!("Leaps {} across walls in radius {}", seconds(spec.dash),
            seconds(spec.blast))),
        (TUSKRAM, 3) => facts.push("Rolls up to 3.2 s scooping minions and champions; press R early or slam a wall/foe to explode and stun".to_string()),
        (CHINCHIME, 0) => facts.push("Marks hit enemies Fluff for 4 s".to_string()),
        (CHINCHIME, 1) => facts.push("Cleanses Slows and grants +15% Movement Speed for 2 s".to_string()),
        (CHINCHIME, 2) => facts.push(format!("Zone lasts {} s; roots Fluff-marked foes",
            seconds(lasts))),
        (CHINCHIME, 3) => facts.push(format!(
            "Enemy: 45% scale, -35% damage, 2x knockback for {} s; Ally: 185% colossus scale, shield, and shove",
            seconds(lasts))),
        (AXLBLOOM, 0) => facts.push("Heals self for 23 (+16% Spell) on champion hit".to_string()),
        (AXLBLOOM, 1) => facts.push(format!("Allies in {}: heal & +{} Movement Speed for {} s; Enemies take 0 base + 72% Spell magic damage",
            seconds(spec.blast), percent(power), seconds(lasts))),
        (AXLBLOOM, 2) => facts.push(format!("Dashes {}, heals allies & knocks back enemies in {} (0 base + 65% Spell magic damage)",
            seconds(spec.dash), seconds(spec.blast))),
        (AXLBLOOM, 3) => facts.push(format!(
            "Ally: prevents dropping below 1 HP for {} s (takedown clears debt & heals, else {:.0}% debt drops); Enemy: shreds 20 Resist, slows 30% (2 s), and pops for {:.0}% of all damage taken over {} s",
            seconds(lasts),
            (95.0 - 10.0 * f32::from(rank)).clamp(65.0, 85.0),
            ((0.30 + 0.08 * (stats.spell / 100.0)).min(0.65)) * 100.0,
            seconds(lasts))),
        (QUIRKYBILL, 0) => facts.push(format!("Applies Venom burn ({:.0} magic/s) for {} s",
            power + 0.15 * stats.spell, seconds(lasts))),
        (QUIRKYBILL, 1) => facts.push("Reveals hidden enemies in cone for 3 s".to_string()),
        (QUIRKYBILL, 2) => facts.push(format!("Burrows {} across walls in radius {}",
            seconds(spec.dash), seconds(spec.blast))),
        (QUIRKYBILL, 3) => facts.push(format!(
            "Permanent linked portal pair (radius {}); warps champions and projectiles between portals",
            seconds(spec.blast))),
        _ => {}
    }
    let heal = spec.heal_at(slot, rank, stats);
    if heal > 0.0 {
        let made_of = scaling(0.0, spec.support_ratio, 0.0);
        facts.push(if champion == 4 && slot == 3 {
            format!("Heals {heal:.0} a second{made_of}")
        } else {
            format!("Heals {heal:.0}{made_of}")
        });
    }
    let shield = spec.shield_at(slot, rank, stats, stats.health);
    if shield > 0.0 {
        let attack_shield = if spec.damage == NONE { spec.attack_ratio } else { 0.0 };
        let made_of = scaling(attack_shield, spec.support_ratio,
            spec.shield_health_share + spec.shield_caster_share);
        facts.push(match (champion, slot) {
            (7, 1) => format!("{shield:.0} shield for {} s per champion hit, up to {ROAR_SHIELD_HITS}",
                seconds(spec.shield_seconds)),
            (HOOKBILL, 0) => format!("On an ally: {shield:.0} shield for {} s for both of you",
                seconds(spec.shield_seconds)),
            (HOOKBILL, 2) => format!("{shield:.0} shield for {} s (base + {} of your maximum health) for you and rescued allies",
                seconds(spec.shield_seconds), percent(spec.shield_caster_share)),
            (8, 3) => format!("Allies: {shield:.0} shield for {} s{made_of}",
                seconds(spec.shield_seconds)),
            _ => format!("{shield:.0} shield for {} s{made_of}", seconds(spec.shield_seconds)),
        });
    }
    if let Some(control) = spec.control {
        let fact = match (champion, slot) {
            (HOOKBILL, 0) => None,
            (HOOKBILL, 1) => Some(format!("Pulls 50% (100% if Hooked); stuns {} s if Slowed, else Taunts 0.6 s after pull", seconds(lasts))),
            (HOOKBILL, 2) => None,
            (HOOKBILL, 3) => Some(format!("Roots for {} s", seconds(lasts))),
            (8, 3) => Some(format!("Carries enemies up to {}", seconds(control.strength))),
            (FLINTFINCH, 1) => Some(format!("Next basic attack within {} s slows by {} for {} s",
                seconds(UPDRAFT_ARMED), percent(control.strength), seconds(control.seconds))),
            (6, 0) => Some(format!("Chills: slows by {} for {} s",
                percent(control.strength), seconds(control.seconds))),
            (9, 2) => None,
            // Whiteout's stun is in its own line above.
            (6, 3) => None,
            (IRONPAW, 2) => Some(format!("Pulls enemies up to {} toward you", seconds(control.strength))),
            _ => Some(control_fact(control)),
        };
        facts.extend(fact);
    }
    if spec.untouchable > 0.0 {
        facts.push(format!("Untouchable for {} s", seconds(spec.untouchable)));
    }
    AbilityCard {
        name: ABILITIES[champion][slot],
        text: ABILITY_TEXT[champion][slot],
        facts,
        cooldown: spec.cooldown_at(slot, rank, stats.haste),
        mana: spec.mana_at(rank),
        range: spec.range,
        cast_time: spec.cast_time,
    }
}
/// A champion's passive, with the numbers it has at a level.
pub fn passive_card(champion: usize, level: u8, stats: &Stats) -> AbilityCard {
    let champion = champion % CHAMPIONS.len();
    let facts = match champion {
        0 => vec![format!("Ignite: {:.0} magic damage, -1.5 s Q, +15 mana, spreads Tinder", kindling_bonus(level, stats)),
            format!("Tinder lasts {} s", seconds(KINDLING_SECONDS))],
        1 => vec![format!("+{:.0} physical damage after {} s unseen", unseen_bonus(level),
                seconds(UNSEEN_SECONDS)),
            format!("{} Movement Speed for {} s; once every {} s", percent(UNSEEN_HASTE),
                seconds(UNSEEN_HASTE_SECONDS), seconds(UNSEEN_COOLDOWN))],
        2 => vec![format!("+{RUNE_FLOW_MANA:.0} mana and {} s off Pulse Bolt",
            seconds(RUNE_FLOW_COOLDOWN))],
        3 => vec![format!("{:.0} magic damage to the attacker (2x and Cracks during Monolith Shell)", bramble_damage(level))],
        4 => vec![format!("Heals you for {} of the amount", percent(SECOND_WIND))],
        5 => vec![format!("+{} Attack Speed a charge, up to {STATIC_MAX}, for {} s",
                percent(STATIC_SPEED), seconds(STATIC_SECONDS)),
            format!("At {STATIC_MAX}: autos spark for {}; Q/R deal +15% magic shock", percent(STATIC_SPARK))],
        6 => vec!["Up to 100 Snow Mass: grows up to +36% larger, +28 Armor/MR, +35 frost damage on hits; taking hits drops 3.5 s slowing Slush Patches".to_string()],
        7 => vec![format!("+{:.0} physical damage, healed to you", sunmark_bonus(level, stats)),
            format!("The mark lasts {} s", seconds(SUNMARK_SECONDS))],
        8 => vec![format!("+{:.0} magic damage on pop; grants +15% Movement Speed (2 s) and -1.5 s Plasma Bubble", soak_bonus(level)),
            format!("Soaked lasts {} s", seconds(SOAK_SECONDS))],
        PRISMINK => vec![
            format!("Color-Mix Reaction: +{:.0} magic damage, {} s Stun, and +{} Movement Speed for 2 s",
                35.0 + 8.0 * f32::from(level.saturating_sub(1)) + 0.30 * stats.spell,
                seconds(PAINT_MIX_STUN), percent(PAINT_MIX_HASTE)),
            format!("Paint coat lasts {} s (Cyan, Magenta, Gold)", seconds(PAINT_SECONDS)),
        ],
        FLINTFINCH => vec![format!("Bounces for {} within {}", percent(RICOCHET_SHARE),
            seconds(RICOCHET_RANGE))],
        HOOKBILL => vec![format!("+{:.0} Armor and Magic Resist for {} s", catch_defence(level),
                seconds(CATCH_SECONDS)),
            format!("The nearest ally within {} gains half", seconds(CATCH_ALLY_RANGE))],
        SLEETJAW => vec!["Ink Puddles last 10 s (max 8), grant +25% Movement Speed, and camouflage Velor after 1 s".to_string()],
        DUSKQUILL => vec![format!("Up to {QUILL_MAX} arrows in each enemy; they last {} s",
            seconds(QUILL_SECONDS))],
        VOLTRAM => vec![
            format!("Arc Nodes last {} s (max {TESLA_SPIKE_LIMIT}) and bounce electricity every {} s up to {} for {:.0} magic damage",
                seconds(TESLA_SPIKE_SECONDS), seconds(ARC_NODE_PULSE), seconds(TESLA_ARC_RANGE),
                32.0 + 6.0 * f32::from(level.saturating_sub(1)) + 0.25 * stats.spell),
            "W triggers all nodes at once; E can zip onto nodes for an instant bounce; R overloads the entire grid".to_string(),
        ],
        GLIMMERBELL => vec![format!("Allies consume Luminous on hit to heal {:.0}; mark lasts {} s",
            MOTH_DUST_BASE + MOTH_DUST_PER_LEVEL * f32::from(level), seconds(LUMINOUS_SECONDS))],
        CINDERCLAW => vec![format!("Smoldering Ash burns & shreds 20% Armor for 4 s; 100 Heat triggers 6 s Overheat (+45% AS, +{:.0} true dmg on hit, 3.2-radius burn aura)",
            18.0 + 3.0 * f32::from(level))],
        TINKERTUSK => vec![format!("+{} Attack Speed a stack, up to {SALVAGE_MAX}, for {} s",
            percent(SALVAGE_STEP), seconds(SALVAGE_SECONDS))],
        MIRETOAD => vec![format!("{:.0} shield for {} s; once every {} s",
            MUCUS_BASE + MUCUS_PER_LEVEL * f32::from(level), seconds(MUCUS_SECONDS),
            seconds(MUCUS_COOLDOWN))],
        STARWEAVER => vec![format!("+{ASTRAL_ECHO_MANA:.0} mana and {} s off Q and E on 2+ champion hits",
            seconds(ASTRAL_ECHO_COOLDOWN))],
        KESTREL => vec!["Kinetic Spheres gain +20% speed and +10% physical damage per bounce (up to 5x) off walls, Barriers, and Bumpers".to_string()],
        RUMBLEHORN => vec!["Up to +35% Movement Speed pursuing enemies within 18 u; reveals camouflaged targets within 4.5 u".to_string()],
        SOOTWHISKER => vec![format!("+{} Haste for {} s on detonation; dual reaction adds +25 mana and -2.5 s E",
            percent(VOLATILE_MIX_HASTE), seconds(VOLATILE_MIX_SECONDS))],
        BOREALIS => vec![format!("+{WINTERS_GRACE_FORTIFY:.0} Armor and Magic Resist ({} s) and +{} Haste ({} s) within {}",
            seconds(WINTERS_GRACE_SECONDS), percent(WINTERS_GRACE_HASTE),
            seconds(WINTERS_GRACE_HASTE_SECONDS), seconds(WINTERS_GRACE_RANGE))],
        NIGHTLYNX => vec![
            format!("Basic attacks on Origami-Marked champions deal +{:.0} physical damage, restore {VEIL_BASIC_MANA:.0} mana, grant +{} Haste for {} s and reset Crimson Lunge (once every {} s)",
                veil_bonus(level, stats), percent(VEIL_BASIC_HASTE), seconds(VEIL_BASIC_HASTE_SECONDS), seconds(VEIL_RESET_COOLDOWN)),
            format!("Origami Fold grants +{} Haste and +{} Rallied for {} s, +{VEIL_MANA_REFUND:.0} mana and -{} s Bamboo Leap",
                percent(VEIL_HASTE), percent(VEIL_RALLIED), seconds(VEIL_RESONANCE_SECONDS), seconds(VEIL_W_REFUND)),
        ],
        IRONPAW => vec![
            format!("Held Anvil: basic attacks deal +{:.0} magic damage and grant +{HAMMER_ANVIL_FORTIFY:.0} Armor and Magic Resist for {} s; deployed: +{} Haste moving toward it",
                hammer_anvil_bonus(level, stats), seconds(HAMMER_ANVIL_FORTIFY_SECONDS), percent(ANVIL_HASTE)),
            format!("Forged ({} s): popping opposite halves deals {:.0} ({FORGED_POP_BASE:.0} + {} target max HP) magic damage and heals {:.0} ({FORGED_HEAL_BASE:.0} + {} max HP)",
                seconds(FORGED_SECONDS), FORGED_POP_BASE, percent(FORGED_POP_HP), FORGED_HEAL_BASE + FORGED_HEAL_HP * stats.health, percent(FORGED_HEAL_HP)),
        ],
        RIMEBULL => vec![
            format!("Permafrost Coat (8 s CD, -1.5 s/ability hit): {:.0} magic damage (22 + 5/lv + 3% max HP), 25% Slow, and {:.0} Frost Shield",
                22.0 + 5.0 * f32::from(level) + 0.03 * stats.health, 45.0 + 6.0 * f32::from(level)),
        ],
        GRITFANG => vec![
            format!("Hardened Shell (1..=5 stacks, 5 s): +4 Armor & Resist per stack; basic attacks heal {:.0} (+1.5/stack)",
                6.0 + 1.5 * f32::from(level)),
        ],
        CRAGBEAVER => vec![
            format!("Building a wall grants +{} Haste ({} s) and {:.0} shield ({} s, {TIMBER_MASON_COOLDOWN:.0} s CD)",
                percent(TIMBER_MASON_HASTE), seconds(TIMBER_MASON_HASTE_SECONDS), 35.0 + 6.0 * f32::from(level), seconds(TIMBER_MASON_SHIELD_SECONDS)),
            format!("Wall slams deal {:.0} (40 + 8/lv) bonus damage", 40.0 + 8.0 * f32::from(level)),
        ],
        VESPERWING => vec![
            format!("Tempest Blade: Storm Shift grants +{:.0} shield (45 + 7/lv), +{} Movement Speed ({} s), and +{TEMPEST_WINGS_MANA:.0} mana; Storm-Blade attacks +45/60/75% faster and deals +{:.0} bonus magic damage on-hit; Thunder Dive inside Tempest Beacon deals +{} damage and resets R",
                45.0 + 7.0 * f32::from(level), percent(TEMPEST_WINGS_HASTE),
                seconds(TEMPEST_WINGS_SECONDS), raven_onhit_magic(level, stats),
                percent(THUNDER_DIVE_OVERCHARGE)),
        ],
        KETTLESHELL => vec![
            format!("Full Pressure Gauge (4 casts): +{:.0} physical damage and +20% Haste for 2 s",
                25.0 + 4.0 * f32::from(level) + 0.25 * stats.attack),
        ],
        SNAPJAWS => vec![
            format!("Every 3rd hit triggers Brass Knuckle Pop for +{:.0} physical damage in radius 2.2",
                29.0 + 6.0 * f32::from(level) + 0.36 * stats.attack),
        ],
        HONEYGRIT => vec![
            format!("Caffeine Buzz (8 s CD): grants Braced (1.5 s) and +{:.0} Armor/Resist for 3 s",
                14.0 + 2.0 * f32::from(level)),
        ],
        QUILLSTRIDE => vec![
            format!("Rhythm Cluck: +7.2% Movement Speed and +9.6% Attack Speed per stack (up to 3, 4 s)"),
        ],
        GLASSVEIL => vec![
            format!("Color Shift: +20% Haste (1.5 s) and +{:.0} mixed damage on next attack",
                20.0 + 4.0 * f32::from(level) + 0.20 * stats.attack + 0.20 * stats.spell),
        ],
        ECHOJAY => vec![
            format!("Haunting Echo: hitting 2 abilities within 4 s deals +{:.0} magic damage and restores 20 mana",
                28.0 + 6.0 * f32::from(level) + 0.30 * stats.spell),
        ],
        FLICKERFANG => vec![
            format!("Scythe Tension: +29% Attack Speed (2.5 s) and +{:.0} physical damage on Sticky foes",
                21.0 + 4.6 * f32::from(level) + 0.29 * stats.attack),
        ],
        SOOTBARREL => vec![
            "One-Timer: 180% critical physical blast in radius 2.8 slowing enemies by 35% (1.0 s Stun during R Overtime)".to_string(),
        ],
        GOSSAMER => vec![
            format!("Venom Trail (4 s): slows by 15% and trims W cooldown by 1.5 s when hit"),
        ],
        LOOMMOTH => vec![
            format!("Moonlit Orbit (3 stacks): bonus moon bolt deals +{:.0} magic damage",
                25.0 + 5.0 * f32::from(level) + 0.29 * stats.spell),
        ],
        CLOCKOWL => vec![
            format!("Silent Feather: +15% ability damage from fog/blink and +1 s Hourglass duration"),
        ],
        SPITJET => vec![
            format!("Splash Shot: +1.2 attack range and 35% splash within 2.5 on wet foes"),
        ],
        PEBBLEPOP => vec![
            format!("Lucky Pebble (3 hits): +{:.0} bonus physical damage on next attack",
                28.0 + 5.0 * f32::from(level) + 0.35 * stats.attack),
        ],
        SNAPCLAW => vec![
            format!("Bioluminescent Core (4 stacks): +{:.0} magic burn over 2 s on next hit",
                24.0 + 5.0 * f32::from(level) + 0.25 * stats.spell),
        ],
        PUFFGUARD => vec![
            format!("Overheat Plating (up to 3 stacks): +{:.0} Armor/Resist and {:.0} shield for 2.5 s",
                7.2 + 1.35 * f32::from(level), 27.0 + 4.5 * f32::from(level)),
        ],
        BUNKERCRAB => vec![
            format!("Each Scrap collected heals 24 (+2.5% max HP) and permanently adds +{SCRAP_HP_PER_STACK:.0} Max HP, +{SCRAP_ARMOR_PER_STACK:.1} Armor, +{SCRAP_RESIST_PER_STACK:.1} MR, and +{SCRAP_ATTACK_PER_STACK:.1} Attack"),
        ],
        TUSKRAM => vec![
            format!("Mammoth Momentum: up to +18% Movement Speed and +{:.0} (+3% max HP) bonus hit damage",
                15.0 + 3.0 * f32::from(level) + 0.03 * stats.health),
        ],
        CHINCHIME => vec![
            format!("Fluff Chime: popping Fluff (4 s) shields allies within 4 for {:.0} and slows by 20%",
                35.0 + 6.0 * f32::from(level) + 0.25 * stats.spell),
        ],
        AXLBLOOM => vec![
            format!("Regrow: up to +32% regen at low health and 20% self-heal on ally heals"),
        ],
        _ => vec![
            format!("Quack-Sense: reveals foes within 5.5 and Venom burns for {:.0} magic/s (3.5 s)",
                10.0 + 2.0 * f32::from(level) + 0.15 * stats.spell),
        ],
    };
    AbilityCard { name: PASSIVES[champion], text: PASSIVE_TEXT[champion], facts, cooldown: 0.0,
        mana: 0.0, range: 0.0, cast_time: 0.0 }
}

pub const MAIN_COMBOS: [&str; 50] = [
    "W Stun -> E Hearth Ring -> Q Flare Orb -> R Cinderfall",
    "W Living Shadow -> Q Double Fang -> W Swap -> E Blink -> R Final Cut",
    "E Prism Relay -> W Stasis Beam -> Q Pulse Bolt -> R Orbital Singularity",
    "Q Fault Slam -> W Monolith Shell Taunt -> E Tremor Vault Detonate -> R Continental Clamp",
    "Q Plasma Dart -> W Mag-Heal Anchor -> E Pulse Ribbon -> R Magnetic Polarity",
    "W Snare -> E Roll (+2 Static) -> Q/Auto (5 Static) -> R Rail",
    "E Blizzard Blink -> Q Packed Slag -> W Glacial Wave -> R Glacier Drop",
    "R Supernova Meteor -> E Comet Pounce (CD Refund) -> W Solar Flare Stun -> Q Sunfang Lunge",
    "E Turbine Whirlpool -> W Plasma Bubble -> Q Tide Chomp Root -> R Tidal Surge",
    "Q Cyan Inkjet -> W Magenta Splat Stun -> E Gold Ink-Hop -> R Turf Canvas",
    "R Salami Siege -> 18u Salami Shell Q -> 18u E Meatball Lob -> Double-Bounce Autos",
    "Q->W (Slow->Stun) or W->Q (Taunt->+65 Mana) -> E Sea Buoy -> R Soul Voodoo",
    "Q Ink Blot -> W Ink Trail -> E Quill Lunge -> R Final Stroke",
    "Q + Autos + E Fox Vault (3+ Arrows) -> W Arrow Recall -> R Volley",
    "Q Arc Bolt -> E Volt Zip -> R Gigavolt Skyfall -> W Chain Discharge",
    "Q Sparkle Bolt -> W Bell Tether -> E Rescue Ribbon -> R Golden Chime",
    "E Molten Surge -> Q Pyre Strike -> W Blast Furnace -> R Cataclysmic Inferno",
    "W Heliblade Sentry -> Q Cogwheel Lock -> E Overclock -> R Arc-Magnet Salvo",
    "Q Soggy -> W Croak (Trim E) -> E Belly Stun -> R Swallow Whole",
    "Q Jelly Orb -> W Tidal Whip Curve -> E Tentacle Pull -> R Abyssal Bloom",
    "Q Ball Launch -> W Spring Bumper -> E Flip & Tilt -> R Multiball!",
    "W Fetch! -> E Tug-of-War -> Q Dig Up -> R Mark Territory",
    "Q Acid Spray + W Fume Spray -> E Aerosol Spark -> R Toxic Spraydown -> E Superheat",
    "Q Starlit -> W Aurora Veil -> E Radiant Dash -> R Aurora Swap",
    "Q Mark -> E Lunge -> R Sever -> Auto (E Reset) -> E -> W Ally/Beacon",
    "Q Hurl Anvil -> W Ringing Quake -> Auto (Forged Pop) -> R Crucible Slam -> E Chain Yank",
    "Q Glacier Toss -> E Icebreaker Root -> W Hearth Bell Peel -> R Avalanche Stampede",
    "E Shell Charge -> Q Snap Bite -> W Shell Guard -> R Shell Slam",
    "Q Ice Barricade -> E Shoulder Check (Wall Slam) -> R Glacier Fortress -> W Crystal Shatter",
    "W Tempest Beacon -> Q Gale Crescent -> R Storm Shift -> E Thunder Dive -> W Vortex",
    "R Overpressure Meltdown (Charge) -> Q Boiler Grapple (Zip In!) -> R BOOM -> W Shell Clamp -> E Steam-Jet Roll",
    "Q Haymaker Flick -> Auto -> W Knuckle Rush -> E Alley Sidestep -> R Sonic Uppercut",
    "W Espresso Brace -> Q Snarl & Maul -> E Beehive Toss -> R Summon Grizzle",
    "Q Bouncing Feathers -> E Feather Pin -> Pickup Whirlwind -> R Rooster Tempest",
    "Q Lash & Reel -> E Ghost Step -> W Mirror Cyclone -> E Snapback -> R Mirror Clone",
    "Q Death Shriek -> W Haunting Wail -> E Spectral Swoop -> R Phantom Encore",
    "Q Web Snare -> W Mantis Feint -> E Ambush Pounce -> R Silk Thunderdome",
    "W Give & Go -> Q Slap Shot -> E Power Skate -> R Overtime Slapshot (One-Timers)",
    "Q Twin Fang Spray -> E Viper Lash -> R Twin Fate Tether -> W Scale Harden",
    "W Silk Snare -> R Puppet Strings -> Long-Range Q Lunar Spindle -> E Flutter Veil",
    "Q Pendulum Feather -> W Hourglass Mark -> E Swoop Rewind -> R Midnight Toll",
    "W Puddle Lob -> R Prism Ricochet -> Q Bounce Jet -> E Riptide Blast -> Auto",
    "Q Skip Stone -> E Belly-Slide -> W Ice Crack -> R Penguin Slingshot",
    "W Blue Floodlight -> Q Prism Flash -> Auto (Cooldown Drain) -> E Red Overdrive -> R Prism High-Beam",
    "R Squad Chorus -> Q Machine Gun Burst -> W Recoil Shockwave -> R Clone Swap -> E Spin-Leap Slam",
    "Q Scrap Swing -> W Trash Barrage -> E Can Shield -> R Crane Drop",
    "R Glacial Katamari (Roll & Re-press R) -> E Mammoth Stomp -> W Tusk Fling -> Q Tusk Cleave",
    "Q Cheek Puff -> E Static Fluff -> R Scale Chime (Shrink Foe / Grow Ally) -> W Bell Bath",
    "Q Bubble Tether -> R Immortal Vial (1 HP Save) -> W Gill Pulse -> E Slippery Dash",
    "R Wormhole Gate (Place Pair) -> Q Warp Quack (Portal Shot) -> E Duck Dive -> W Bill Scoop",
];

pub const CHAMPION_GUIDES: [&str; 50] = [
    "Stun with W, fire Q through E Flare Orb to ignite and spread Tinder, then finish with R Cinderfall.",
    "Place W Living Shadow, slow/root with double E Shadow Slash, mimic Q, swap with W, and double-execute with R.",
    "Drop E Prism Relay to refract spells, root with W Stasis Beam, strike with Q, and orbit foes with R Orbital Singularity.",
    "Tear open Fault Lines with Q, hold foes on top with W Taunt, vault onto the fault with E to detonate early, and crush teams into the middle with R Continental Clamp.",
    "Tag foes with Q Plasma Dart, anchor heals with W Mag-Heal, peel with E Pulse Ribbon, and slam foes with R Polarity.",
    "Build Static with autos and E (+2 stacks); at 5 stacks autos spark and Q/R deal bonus shock damage.",
    "Blink onto Snow Piles with E Blizzard Blink to build Mass, shred with Q, drain-heal with W, and freeze teams with R.",
    "Slam teams with R Supernova Meteor to Sunmark everyone, chain E Pounce refunds, stun with W Roar, and bite with Q.",
    "Soak foes, cast W Bubble to empower Q, fire Q into E Turbine Whirlpool to root, and sweep with R Tidal Surge.",
    "Coat foes in Cyan Q, pop Color-Mix stun with Magenta W or Gold E hop, and drop R Turf Canvas to double Q/W speed.",
    "Anchor in R Salami Siege to reset cooldowns and rain 18u Italian Salami shells, snipe with E, and hop down if jumped.",
    "Chain Q->W to pull & stun, or W->Q to pull, taunt & refill mana, save allies with E, and disrupt with R Soul Voodoo.",
    "Paint slowing Ink Trails with W and blind with Q, reset E Quill Lunge through Blotted foes, and execute with R.",
    "Stack 3+ arrows with Q, autos, and E Fox Vault, then rip them back with W Arrow Recall for burst, slow, and speed.",
    "Mark foes & plant Q Arc Nodes, zip through them with E, overload the grid with R, and snap W Chain Discharge.",
    "Heal with W Bell Tether, toss E Rescue Ribbon so allies zip to safety, mark foes with Q, and stun with R Golden Chime.",
    "Surge in with E, sweep Q's sweet spot to ignite Heat, detonate W Furnace, and drop R Inferno at Overheat.",
    "Deploy W Heliblade Sentries, lock targets with Q, boost with E Overclock, and bend skillshots with R Arc-Magnet Salvo.",
    "Tag Soggy with Q, silence with W, belly-stun with E, and swallow allies to safety or devour enemies with R.",
    "Place Q Jelly Orb, whip it with W Tidal Whip, pull groups with E Tentacle Pull, and slow time map-wide with R Bloom.",
    "Ricochet Q off walls & W Bumpers, redirect with Q recast or E punt stun, and unleash R Multiball! for JACKPOT.",
    "Track Scent Trails, catch shots with W Fetch!, drag foes with E Tug-of-War, and dig Q bones inside R Territory.",
    "Spray Q Acid and W Fume zones, pierce both with E Aerosol Spark to stun, and balance fight health with R Spraydown.",
    "Mark Starlit with Q, drop W Veil, dash through with E to root and heal, and swap positions with R Aurora Swap.",
    "Weave an auto on Veil-Marked foes to reset E, chain R into E bursts, and hop back out to an ally or Beacon with W.",
    "Hurl your 3D Anvil with Q, zone with W Ringing Quake, yank foes and Anvil back with E Chain Yank, and slam R Crucible.",
    "Poke with Q Glacier Toss, root with E Icebreaker Stomp, peel allies with W Hearth Bell, and initiate with R.",
    "Engage with E Shell Charge, sustain with Q Snap Bite and Hardened Shell, brace with W, and slam teams with R Shell Slam.",
    "Draw Q Ice Barricades behind foes, slam them with E Shoulder Check to stun, and explode walls with W Crystal Shatter.",
    "Poke from range with Q and W Tempest Beacon, then shift with R Storm Shift into melee storm-blade slashes and E dive.",
    "Prime R Overpressure Meltdown, zip in with Q Boiler Grapple right as R explodes, brace with W, and jet with E.",
    "Reset autos with Q Haymaker Flick, dodge with E Alley Sidestep, shred Armor with W, and finish with R Sonic Uppercut.",
    "Maul with Q, brace with W Espresso Brace, toss 3D Beehives with E Beehive Toss, and slam Grizzle into fights with R.",
    "Bounce Q Feathers and grab spinning blades for E whirlwind resets, slow with W Wing Fan, and dive with R Tempest.",
    "Lash with Q, dash in with E Ghost Step and snap back anytime, slice with W Mirror Cyclone, and send R Mirror Clone.",
    "Mark Echo with Q, place W Wail totem, silence with E Swoop, and unleash R's Wild Haunt & controllable Wraith.",
    "Snare through pets with Q Web Snare, buff with W Mantis Feint, pounce with E, and duel 1v1 inside R Silk Thunderdome.",
    "Link with W Give & Go to prime One-Timers, rip piercing Q Slap Shots, Power Skate E for Armor Shred, and stun with R.",
    "Slow with Q Twin Fang, yank with E Viper Lash, root with W Scale Harden, and link two foes with R Twin Fate Tether.",
    "Snipe from afar with Q, root with W, kite with E, and mind-control a foe to attack their own team with R Puppet Strings.",
    "Taunt on return with Q Pendulum Feather, mark with W, blink with E, and rewind the whole arena 2s with R Midnight Toll.",
    "Slow with W Puddle, place prism mirrors with R Prism Ricochet, bounce Q jets up to 4 times, and reset autos with E.",
    "Bounce Q Skip Stone, belly-slide with E, shred Armor with W Ice Crack, and launch allies or foes with R Slingshot.",
    "Reveal with blue W Floodlight, zap with yellow Q and autos to drain cooldowns, jet with red E, and stun with rainbow R.",
    "Split into 3 clones with R Squad Chorus to triple-fire Q Machine Gun and W Shockwave, swap clones, and stun with E.",
    "Swing Q Scrap Swing to drop cans, hurl them with W Trash Barrage, tank with E Can Shield, and hoist foes with R Crane.",
    "Roll a growing R Glacial Katamari through waves and foes, leap with E Stomp, fling foes back with W, and cleave with Q.",
    "Mark Fluff with Q Cheek Puff, heal and cleanse with W Bell Bath, root with E, and shrink foes or grow allies with R.",
    "Root picks with Q Bubble Tether, pulse heals with W Gill Pulse, dash-heal with E, and save allies at 1 HP with R Vial.",
    "Place paired R Wormhole Gates to warp yourself and Q Warp Quacks across fights, dive with E, and stun with W Scoop.",
];

/// How many abilities apply each kind of control, for the audit against
/// the design's table.
pub fn control_audit() -> [(EffectKind, usize); 5] {
    let mut counts = [(EffectKind::Stun, 0), (EffectKind::Knock, 0), (EffectKind::Root, 0),
        (EffectKind::Silence, 0), (EffectKind::Slow, 0)];
    for champion in 0..CHAMPIONS.len() {
        for slot in 0..4 {
            let spec = ability_spec(champion, slot);
            let Some(control) = spec.control else { continue };
            if let Some(row) = counts.iter_mut().find(|row| row.0 == control.kind) {
                row.1 += 1;
            }
        }
    }
    counts
}

/// Shared trajectory solver for Starjelly W (`Tidal Whip`) used by both the
/// authoritative server cast and the client's live aim preview so they stay
/// 100% synchronized.
///
/// Returns `(origin, landing, bulge, slingshot)`:
/// - When `existing_orb` is active and `aimed` lies within `1.8` units of it,
///   `slingshot` is `true` and `landing` mirrors the orb past `caster` along
///   `caster - orb_pos` (`dist` clamped to `[4.2, range]`).
/// - The quadratic Bezier `bulge` dynamically switches sides to curve toward
///   the nearest enemy champion / spar bot in `enemies` along the path; if no
///   enemy is nearby it falls back to bowing outward from `caster`.
pub fn starweaver_whip_arc(
    caster: (f32, f32),
    existing_orb: Option<(f32, f32)>,
    aimed: (f32, f32),
    yaw: f32,
    range: f32,
    enemies: &[(f32, f32)],
) -> ((f32, f32), (f32, f32), f32, bool) {
    let origin = existing_orb.unwrap_or(caster);
    let (landing, slingshot) = if let Some(orb_pos) = existing_orb {
        if (aimed.0 - orb_pos.0).hypot(aimed.1 - orb_pos.1) < 1.8 {
            let (vx, vz) = (caster.0 - orb_pos.0, caster.1 - orb_pos.1);
            let len = vx.hypot(vz);
            let (ux, uz) = if len > 0.25 {
                (vx / len, vz / len)
            } else {
                (yaw.sin(), yaw.cos())
            };
            let dist = len.clamp(4.2, range);
            ((caster.0 + ux * dist, caster.1 + uz * dist), true)
        } else {
            (aimed, false)
        }
    } else {
        (aimed, false)
    };
    let bulge = starweaver_whip_bulge(caster, origin, landing, enemies);
    (origin, landing, bulge, slingshot)
}

/// Computes the signed perpendicular Bezier `bulge` for Starjelly W between
/// `origin` and `landing`, dynamically switching sides to curve toward the
/// nearest enemy champion in `enemies` near the whip corridor.
pub fn starweaver_whip_bulge(
    caster: (f32, f32),
    origin: (f32, f32),
    landing: (f32, f32),
    enemies: &[(f32, f32)],
) -> f32 {
    let (dx, dz) = (landing.0 - origin.0, landing.1 - origin.1);
    let chord = dx.hypot(dz).max(0.01);
    let (px, pz) = (-dz / chord, dx / chord);
    let mid = ((origin.0 + landing.0) * 0.5, (origin.1 + landing.1) * 0.5);
    let search_r = (chord * 0.65 + 4.5).max(5.5);
    let enemy_sign = enemies
        .iter()
        .filter_map(|&(ex, ez)| {
            let dist = (ex - mid.0).hypot(ez - mid.1);
            let lat = (ex - mid.0) * px + (ez - mid.1) * pz;
            if dist <= search_r && lat.abs() > 0.25 {
                Some((dist, if lat >= 0.0 { 1.0f32 } else { -1.0f32 }))
            } else {
                None
            }
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, s)| s);
    let sign = enemy_sign.unwrap_or_else(|| {
        let side_dot = (mid.0 - caster.0) * px + (mid.1 - caster.1) * pz;
        if side_dot >= 0.0 { 1.0 } else { -1.0 }
    });
    sign * (chord * 0.44).clamp(2.2, 4.2)
}

#[cfg(test)]
mod kits_tests {
    use super::*;

    #[test]
    fn starweaver_whip_arc_switches_side_toward_champion_and_detects_slingshot() {
        let caster = (0.0, 0.0);
        let orb = Some((0.0, 6.0));
        // Aiming near the orb (< 1.8u) triggers slingshot behind Starjelly (-Z).
        let (origin, landing, _, slingshot) =
            starweaver_whip_arc(caster, orb, (0.4, 5.8), 0.0, 9.2, &[]);
        assert!(slingshot);
        assert_eq!(origin, (0.0, 6.0));
        assert!(landing.1 < -4.0, "slingshot should mirror behind caster, got {landing:?}");

        // With an enemy on the right (-X for chord +Z, since perp=(-dz,dx)=(-1,0)), arc bows toward +perp;
        // moving the enemy to the opposite side flips the sign of `bulge`.
        let (_, _, bulge_a, sling_a) =
            starweaver_whip_arc(caster, None, (0.0, 8.0), 0.0, 9.2, &[(-3.0, 4.0)]);
        let (_, _, bulge_b, sling_b) =
            starweaver_whip_arc(caster, None, (0.0, 8.0), 0.0, 9.2, &[(3.0, 4.0)]);
        assert!(!sling_a && !sling_b);
        assert!(bulge_a > 0.0, "expected arc toward (-3, 4), got {bulge_a}");
        assert!(bulge_b < 0.0, "expected arc to switch toward (+3, 4), got {bulge_b}");
    }

    #[test]
    fn every_champion_has_a_non_empty_main_combo_and_concise_ascii_guide() {
        for index in 0..CHAMPIONS.len() {
            let combo = MAIN_COMBOS[index];
            let guide = CHAMPION_GUIDES[index];
            assert!(!combo.trim().is_empty(), "empty combo for {index}");
            assert!(combo.is_ascii(), "non-ASCII combo for {index}: {combo}");
            assert!(!guide.trim().is_empty(), "empty guide for {index}");
            assert!(guide.is_ascii(), "non-ASCII guide for {index}: {guide}");
            assert!(guide.len() <= 120, "guide too long ({}) for {index}: {guide}", guide.len());
            assert!(!guide.contains("--"), "guide contains -- for {index}: {guide}");
        }
    }
}
