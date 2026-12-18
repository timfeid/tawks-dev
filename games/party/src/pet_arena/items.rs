//! The shop: every item, what it costs and builds from, the inventory
//! rules, and the one effect each finished item has.
use super::*;

pub const INVENTORY_SLOTS: usize = 8;
pub const MAX_BOOTS_SLOTS: usize = 1;
pub const MAX_ACTIVE_SLOTS: usize = 2;
pub const MAX_FLEX_SLOTS: usize = 5;
pub const FLASK_STACK: u8 = 3;
pub const BEACON_STACK: u8 = 2;
/// The share of its price an item sells for.
pub const SELL_SHARE: f32 = 0.6;
pub const START_GOLD: u16 = 400;
pub const SHORT_START_GOLD: u16 = 700;
/// Gold a second for every champion once the gates are open.
pub const PASSIVE_GOLD: f32 = 1.0;
pub const SHORT_PASSIVE_GOLD: f32 = 2.5;
pub const DUEL_PASSIVE_GOLD: f32 = 6.0;
/// The shop sells anywhere for this long after the draft, so the opening
/// purchase needs no walk back; after it, only at the fountain.
pub const OPENING_SHOP: f32 = FIRST_CLASH;

pub const FLASK_HEALTH: f32 = 120.0;
pub const FLASK_MANA: f32 = 60.0;
pub const FLASK_SECONDS: f32 = 8.0;
pub const MANA_VIAL_MANA: f32 = 160.0;
pub const MANA_VIAL_SECONDS: f32 = 10.0;
pub const ELIXIR_SECONDS: f32 = 180.0;
pub const ELIXIR_FURY_ATTACK: f32 = 28.0;
pub const ELIXIR_FURY_DRAIN: f32 = 0.12;
pub const ELIXIR_FURY_STRUCTURE: f32 = 0.15;
pub const ELIXIR_SORCERY_SPELL: f32 = 45.0;
pub const ELIXIR_SORCERY_HASTE: f32 = 12.0;
pub const ELIXIR_SORCERY_MANA_REGEN: f32 = 6.0;
pub const ELIXIR_IRON_HEALTH: f32 = 300.0;
pub const ELIXIR_IRON_ARMOR: f32 = 18.0;
pub const ELIXIR_IRON_RESIST: f32 = 18.0;
pub const ELIXIR_IRON_SPEED: f32 = 0.30;
pub const GALE_STEP_COOLDOWN: f32 = 45.0;
pub const GALE_STEP_DASH: f32 = 5.8;
pub const GALE_STEP_HASTE: f32 = 0.25;
pub const GALE_STEP_SECONDS: f32 = 2.0;
pub const GALE_STEP_RANGE: f32 = 5.5;
pub const GALE_STEP_BASE: f32 = 65.0;
pub const GALE_STEP_ATTACK: f32 = 0.45;
pub const GALE_STEP_SPELL: f32 = 0.30;
pub const MIRROR_AEGIS_COOLDOWN: f32 = 40.0;
pub const MIRROR_AEGIS_SECONDS: f32 = 2.0;
pub const MIRROR_AEGIS_SHIELD_BASE: f32 = 120.0;
pub const MIRROR_AEGIS_SHIELD_HP: f32 = 0.10;
pub const MIRROR_AEGIS_HASTE: f32 = 0.20;
pub const RIME_SIPHON_COOLDOWN: f32 = 35.0;
pub const RIME_SIPHON_RANGE: f32 = 8.5;
pub const RIME_SIPHON_BASE: f32 = 95.0;
pub const RIME_SIPHON_SPELL: f32 = 0.50;
pub const RIME_SIPHON_ATTACK: f32 = 0.75;
pub const RIME_SIPHON_SLOW: f32 = 0.45;
pub const RIME_SIPHON_HASTE: f32 = 0.25;
pub const RIME_SIPHON_SECONDS: f32 = 2.5;
pub const RIME_SIPHON_HEAL: f32 = 0.60;
pub const CHARM_GOLD: u16 = 8;
pub const CHARM_RANGE: f32 = 10.0;
/// A Sharing Charm holder who lands two last hits within this many seconds
/// earns nothing from the Charm for as long again.
pub const CHARM_QUIET: f32 = 20.0;
pub const KNIFE_CAMP_DAMAGE: f32 = 0.42;
pub const KNIFE_CAMP_REGEN: f32 = 13.5;
/// Instant health & mana restored when clearing a neutral camp while holding Trail Knife.
pub const KNIFE_CLEAR_HEAL: f32 = 60.0;
pub const KNIFE_CLEAR_MANA: f32 = 50.0;
/// Bonus neutral camp XP share granted to a Trail Knife holder (3 camps cleanly hits Level 3!).
pub const KNIFE_CAMP_XP_BONUS: f32 = 0.25;
pub const PIERCE_SHARE: f32 = 0.3;
pub const THIRD_SHOT_BASE: f32 = 30.0;
pub const THIRD_SHOT_PER_LEVEL: f32 = 4.0;
pub const AMBUSH_BASE: f32 = 60.0;
pub const AMBUSH_PER_LEVEL: f32 = 6.0;
pub const AMBUSH_SECONDS: f32 = 10.0;
pub const DRAIN_SHARE: f32 = 0.12;
pub const DRAIN_AREA_SHARE: f32 = 0.04;
pub const BREAKER_SHARE: f32 = 0.35;
pub const OVERFLOW_SHARE: f32 = 0.15;
pub const RIME_SLOW: f32 = 0.2;
pub const RIME_SECONDS: f32 = 1.0;
pub const ECHO_BASE: f32 = 30.0;
pub const ECHO_SPELL: f32 = 0.3;
pub const ECHO_ATTACK: f32 = 0.45;
pub const ECHO_WINDOW: f32 = 4.0;
pub const ECHO_COOLDOWN: f32 = 2.0;
pub const ITEM_STASIS: f32 = 1.8;
pub const AMBER_COOLDOWN: f32 = 75.0;
pub const QUICKENING_SHARE: f32 = 0.25;
pub const BLUNT_SHARE: f32 = 0.2;
pub const BLUNT_SECONDS: f32 = 2.0;
pub const VEIL_BASE: f32 = 100.0;
pub const VEIL_PER_LEVEL: f32 = 10.0;
pub const VEIL_REFILL: f32 = 10.0;
pub const SECOND_BREATH_WAIT: f32 = 6.0;
pub const SECOND_BREATH_SHARE: f32 = 0.025;
pub const EMBER_BELOW: f32 = 0.3;
pub const EMBER_SHARE: f32 = 0.15;
pub const EMBER_SECONDS: f32 = 4.0;
pub const EMBER_COOLDOWN: f32 = 90.0;
pub const KINDNESS_SHARE: f32 = 0.25;
pub const WIND_HASTE: f32 = 0.3;
pub const WIND_SECONDS: f32 = 3.0;
pub const WIND_RANGE: f32 = 6.0;
pub const WIND_COOLDOWN: f32 = 90.0;
pub const BANNER_DEFENCE: f32 = 10.0;
pub const BANNER_RANGE: f32 = 7.0;
pub const RALLY_SHARE: f32 = 0.2;
pub const RALLY_SECONDS: f32 = 3.0;
pub const WOUND_SECONDS: f32 = 3.0;
pub const CLEAVE_RADIUS: f32 = 2.6;
pub const CLEAVE_SHARE: f32 = 0.35;
pub const CLEAVE_SPELL_SHARE: f32 = 0.24;
pub const SHIELDBREAK_SHARE: f32 = 0.45;
pub const SHATTER_SHRED: f32 = 12.0;
pub const SHATTER_SHRED_SECONDS: f32 = 3.0;
pub const VOLLEY_CHARGES: u8 = 2;
pub const VOLLEY_SECONDS: f32 = 5.0;
pub const VOLLEY_RANGE: f32 = 4.5;
pub const VOLLEY_SHARE: f32 = 0.50;
pub const VOLLEY_SPELL_SHARE: f32 = 0.34;
pub const WILDFIRE_SECONDS: f32 = 3.0;
pub const WILDFIRE_BURN_BASE: f32 = 10.0;
pub const WILDFIRE_BURN_SPELL: f32 = 0.06;
pub const WILDFIRE_BURN_ATTACK: f32 = 0.09;
pub const WILDFIRE_BURST_RADIUS: f32 = 2.6;
pub const WILDFIRE_BURST_BASE: f32 = 24.0;
pub const WILDFIRE_BURST_SPELL: f32 = 0.20;
pub const WILDFIRE_BURST_ATTACK: f32 = 0.30;
pub const WILDFIRE_COOLDOWN: f32 = 3.0;
pub const RESONANCE_RADIUS: f32 = 3.2;
pub const RESONANCE_DAMAGE_BASE: f32 = 35.0;
pub const RESONANCE_SPELL: f32 = 0.20;
pub const RESONANCE_ATTACK: f32 = 0.30;
pub const RESONANCE_SLOW: f32 = 0.15;
pub const RESONANCE_SLOW_SECONDS: f32 = 1.5;
pub const RESONANCE_COOLDOWN: f32 = 4.0;
pub const CHRONO_COOLDOWN: f32 = 75.0;
pub const CHRONO_MANA_SHARE: f32 = 0.20;
pub const CHRONO_CD_REDUCE: f32 = 2.5;
pub const PERMAFROST_RANGE: f32 = 4.5;
pub const PERMAFROST_BLUNT: f32 = 0.20;
pub const PERMAFROST_BLUNT_SECONDS: f32 = 0.6;
pub const PERMAFROST_PULSE: f32 = 0.5;
pub const PERMAFROST_BURST_RANGE: f32 = 4.0;
pub const PERMAFROST_BASE: f32 = 40.0;
pub const PERMAFROST_HP: f32 = 0.04;
pub const PERMAFROST_COOLDOWN: f32 = 5.0;
pub const BASTION_COOLDOWN: f32 = 75.0;
pub const BASTION_RANGE: f32 = 5.5;
pub const BASTION_SHIELD_SHARE: f32 = 0.12;
pub const BASTION_SHIELD_SECONDS: f32 = 3.5;
pub const BASTION_SLOW: f32 = 0.30;
pub const BASTION_SLOW_SECONDS: f32 = 2.0;
pub const THORNS_SHARE: f32 = 0.15;
pub const THORNS_MIN: f32 = 12.0;
pub const SUNBELL_COOLDOWN: f32 = 60.0;
pub const SUNBELL_SECONDS: f32 = 5.0;
pub const SUNBELL_RADIUS: f32 = 6.0;
pub const SUNBELL_PULSE_SECONDS: f32 = 0.6;
pub const SUNBELL_RALLY: f32 = 0.18;
pub const SUNBELL_FORTIFY: f32 = 15.0;
pub const TETHER_SECONDS: f32 = 4.0;
pub const TETHER_HASTE: f32 = 0.12;
pub const TETHER_REDIRECT: f32 = 0.15;
pub const TETHER_RANGE: f32 = 9.0;
pub const TETHER_MIN_HP: f32 = 0.25;
pub const CHORUS_RANGE: f32 = 7.0;
pub const CHORUS_HEAL_BASE: f32 = 42.0;
pub const CHORUS_HEAL_SPELL: f32 = 0.28;
pub const CHORUS_HASTE: f32 = 0.12;
pub const CHORUS_HASTE_SECONDS: f32 = 3.0;
pub const CHORUS_COOLDOWN: f32 = 4.0;
pub const FROSTBREAK_COOLDOWN: f32 = 75.0;
pub const FROSTBREAK_HASTE: f32 = 0.30;
pub const FROSTBREAK_SECONDS: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemTier {
    Consumable,
    Starter,
    Component,
    Boots,
    Mid,
    Finished,
}

/// The one thing an item does beyond its stats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemEffect {
    Flask,
    SharingCharm,
    TrailKnife,
    PierceArmor,
    ThirdShot,
    Ambush,
    Drain,
    Breaker,
    Overflow,
    PierceResist,
    Rime,
    Echo,
    AmberShell,
    Quickening,
    Blunt,
    Veil,
    SecondBreath,
    Ember,
    Kindness,
    WindCharm,
    Banner,
    Rally,
    Wound,
    Cleave,
    Shieldbreak,
    Volley,
    Wildfire,
    Resonance,
    ChronoLocket,
    Permafrost,
    TitansHearth,
    Thorns,
    SunbellLantern,
    Tether,
    Chorus,
    Frostbreak,
    ManaVial,
    ElixirFury,
    ElixirSorcery,
    ElixirIron,
    GaleStep,
    MirrorAegis,
    RimeSiphon,
    SightBeacon,
}
impl ItemEffect {
    /// The word the shop prints in front of the effect's sentence.
    pub fn name(self) -> &'static str {
        match self {
            ItemEffect::Flask | ItemEffect::ManaVial => "Drink",
            ItemEffect::SightBeacon => "Plant",
            ItemEffect::ElixirFury | ItemEffect::ElixirSorcery | ItemEffect::ElixirIron => "Elixir",
            ItemEffect::SharingCharm => "Share",
            ItemEffect::TrailKnife => "Forage",
            ItemEffect::PierceArmor | ItemEffect::PierceResist => "Pierce",
            ItemEffect::ThirdShot => "Third Shot",
            ItemEffect::Ambush => "Ambush",
            ItemEffect::Drain => "Drain",
            ItemEffect::Breaker => "Breaker",
            ItemEffect::Overflow => "Overflow",
            ItemEffect::Rime => "Rime",
            ItemEffect::Echo => "Echo",
            ItemEffect::AmberShell | ItemEffect::WindCharm | ItemEffect::ChronoLocket
            | ItemEffect::TitansHearth | ItemEffect::SunbellLantern
            | ItemEffect::Frostbreak | ItemEffect::GaleStep | ItemEffect::MirrorAegis
            | ItemEffect::RimeSiphon => "Active",
            ItemEffect::Quickening => "Rush",
            ItemEffect::Blunt => "Blunt",
            ItemEffect::Veil => "Veil",
            ItemEffect::SecondBreath => "Second Breath",
            ItemEffect::Ember => "Ember",
            ItemEffect::Kindness => "Kindness",
            ItemEffect::Banner => "Banner",
            ItemEffect::Rally => "Rally",
            ItemEffect::Wound => "Wound",
            ItemEffect::Cleave => "Splash",
            ItemEffect::Shieldbreak => "Shieldbreak",
            ItemEffect::Volley => "Volley",
            ItemEffect::Wildfire => "Wildfire",
            ItemEffect::Resonance => "Chain",
            ItemEffect::Permafrost => "Permafrost",
            ItemEffect::Thorns => "Thorns",
            ItemEffect::Tether => "Tether",
            ItemEffect::Chorus => "Chorus",
        }
    }
    pub fn active(self) -> bool {
        matches!(self, ItemEffect::AmberShell | ItemEffect::WindCharm | ItemEffect::ChronoLocket
            | ItemEffect::TitansHearth | ItemEffect::SunbellLantern | ItemEffect::Frostbreak
            | ItemEffect::GaleStep | ItemEffect::MirrorAegis | ItemEffect::RimeSiphon)
    }
    pub fn elixir(self) -> bool {
        matches!(self, ItemEffect::ElixirFury | ItemEffect::ElixirSorcery | ItemEffect::ElixirIron)
    }
    pub fn elixir_code(self) -> Option<&'static str> {
        match self {
            ItemEffect::ElixirFury => Some("fury"),
            ItemEffect::ElixirSorcery => Some("sorcery"),
            ItemEffect::ElixirIron => Some("iron"),
            _ => None,
        }
    }
    pub fn elixir_bonus(self) -> StatBonus {
        match self {
            ItemEffect::ElixirFury => StatBonus { attack: ELIXIR_FURY_ATTACK, ..NO },
            ItemEffect::ElixirSorcery => StatBonus {
                spell: ELIXIR_SORCERY_SPELL,
                haste: ELIXIR_SORCERY_HASTE,
                ..NO
            },
            ItemEffect::ElixirIron => StatBonus {
                health: ELIXIR_IRON_HEALTH,
                armor: ELIXIR_IRON_ARMOR,
                resist: ELIXIR_IRON_RESIST,
                move_speed: ELIXIR_IRON_SPEED,
                ..NO
            },
            _ => NO,
        }
    }
    pub fn cooldown(self) -> f32 {
        match self {
            ItemEffect::AmberShell => AMBER_COOLDOWN,
            ItemEffect::WindCharm => WIND_COOLDOWN,
            ItemEffect::ChronoLocket => CHRONO_COOLDOWN,
            ItemEffect::TitansHearth => BASTION_COOLDOWN,
            ItemEffect::SunbellLantern => SUNBELL_COOLDOWN,
            ItemEffect::Frostbreak => FROSTBREAK_COOLDOWN,
            ItemEffect::GaleStep => GALE_STEP_COOLDOWN,
            ItemEffect::MirrorAegis => MIRROR_AEGIS_COOLDOWN,
            ItemEffect::RimeSiphon => RIME_SIPHON_COOLDOWN,
            _ => 0.0,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ItemTag {
    AntiHeal,
    Armor,
    MagicResist,
    AntiShield,
    Burst,
    Sustain,
    Waveclear,
    Active,
}

pub const ALL_ITEM_TAGS: &[ItemTag] = &[
    ItemTag::Active,
    ItemTag::AntiHeal,
    ItemTag::Armor,
    ItemTag::MagicResist,
    ItemTag::AntiShield,
    ItemTag::Burst,
    ItemTag::Sustain,
    ItemTag::Waveclear,
];

impl ItemTag {
    pub fn label(self) -> &'static str {
        match self {
            ItemTag::Active => "Active",
            ItemTag::AntiHeal => "Anti-Heal",
            ItemTag::Armor => "Armor",
            ItemTag::MagicResist => "Magic Resist",
            ItemTag::AntiShield => "Anti-Shield",
            ItemTag::Burst => "Burst",
            ItemTag::Sustain => "Sustain",
            ItemTag::Waveclear => "Waveclear",
        }
    }
}

/// One row of the shop. `class` is the tab a finished item sits under;
/// `builds_from` names the rows that combine into this one.
pub struct ItemSpec {
    pub name: &'static str,
    pub class: &'static str,
    pub tier: ItemTier,
    pub cost: u16,
    pub builds_from: &'static [usize],
    pub stats: StatBonus,
    pub effect: Option<ItemEffect>,
    pub tags: &'static [ItemTag],
}
impl ItemSpec {
    pub fn active(&self) -> bool {
        self.effect.is_some_and(ItemEffect::active)
    }
    pub fn elixir(&self) -> bool {
        self.effect.is_some_and(ItemEffect::elixir)
    }
    pub fn is_boots(&self) -> bool {
        self.tier == ItemTier::Boots
    }
    pub fn cooldown(&self) -> f32 {
        self.effect.map_or(0.0, ItemEffect::cooldown)
    }
    /// What is paid on top of the parts.
    pub fn fee(&self) -> u16 {
        self.cost - self.builds_from.iter().map(|part| ITEMS[*part].cost).sum::<u16>()
    }
    /// What the item gives back when sold.
    pub fn sells_for(&self) -> u16 {
        if matches!(self.effect, Some(ItemEffect::Flask | ItemEffect::ManaVial | ItemEffect::TrailKnife)) {
            self.cost
        } else {
            (f32::from(self.cost) * SELL_SHARE) as u16
        }
    }
}

const NO: StatBonus = StatBonus { health: 0.0, mana: 0.0, attack: 0.0, spell: 0.0, armor: 0.0,
    resist: 0.0, attack_speed: 0.0, haste: 0.0, move_speed: 0.0 };
const fn row(name: &'static str, class: &'static str, tier: ItemTier, cost: u16,
    builds_from: &'static [usize], stats: StatBonus, effect: Option<ItemEffect>,
    tags: &'static [ItemTag]) -> ItemSpec {
    ItemSpec { name, class, tier, cost, builds_from, stats, effect, tags }
}

pub fn item_tags(id: usize) -> &'static [ItemTag] {
    ITEMS[id % ITEMS.len()].tags
}

pub const FLASK: usize = 0;
pub const SHARING_CHARM: usize = 1;
pub const TRAIL_KNIFE: usize = 2;
pub const WHETSTONE: usize = 3;
pub const GLOWSHARD: usize = 4;
pub const HEARTWOOD: usize = 5;
pub const IRON_SCALE: usize = 6;
pub const WOVEN_WARD: usize = 7;
pub const QUICK_FEATHER: usize = 8;
pub const HOURGLASS_SAND: usize = 9;
pub const WELL_STONE: usize = 10;
pub const TRAIL_BOOTS: usize = 11;
pub const FLEET_SKATES: usize = 12;
pub const GUARD_SKATES: usize = 13;
pub const TWIN_FANG: usize = 14;
pub const QUICKFANG: usize = 15;
pub const SPELL_PRISM: usize = 16;
pub const SAGE_LOOP: usize = 17;
pub const BULWARK_PLATE: usize = 18;
pub const SPIRIT_MANTLE: usize = 19;
pub const THORNPIERCER: usize = 20;
pub const GALE_BOW: usize = 21;
pub const NIGHT_EDGE: usize = 22;
pub const LEECH_FANG: usize = 23;
pub const ICEBREAKER: usize = 24;
pub const STAR_CORE: usize = 25;
pub const VOID_NEEDLE: usize = 26;
pub const FROST_LENS: usize = 27;
pub const ECHO_BELL: usize = 28;
pub const AMBER_SHELL: usize = 29;
pub const QUICKENING_GLASS: usize = 30;
pub const STONEHIDE_PLATE: usize = 31;
pub const SPELLBREAK_SHROUD: usize = 32;
pub const HEARTOAK_CORE: usize = 33;
pub const POCKET_EMBER: usize = 34;
pub const GENTLE_CHIME: usize = 35;
pub const WIND_CHARM: usize = 36;
pub const WARDENS_BANNER: usize = 37;
pub const RALLY_HORN: usize = 38;
pub const BITTERROOT: usize = 39;
pub const CLEAVEHAMMER: usize = 40;
pub const SHATTERFANG: usize = 41;
pub const TEMPEST_QUIVER: usize = 42;
pub const CINDER_CENSER: usize = 43;
pub const RESONANCE_ROD: usize = 44;
pub const CHRONO_LOCKET: usize = 45;
pub const GLACIER_AEGIS: usize = 46;
pub const TITANS_HEARTH: usize = 47;
pub const BRAMBLE_CROWN: usize = 48;
pub const SUNBELL_LANTERN: usize = 49;
pub const BONDING_RIBBON: usize = 50;
pub const HARMONY_FLUTE: usize = 51;
pub const STRIKER_SKATES: usize = 52;
pub const CHRONO_SKATES: usize = 53;
pub const FROSTBREAK_EDGE: usize = 54;
pub const MANA_VIAL: usize = 55;
pub const ELIXIR_FURY: usize = 56;
pub const ELIXIR_SORCERY: usize = 57;
pub const ELIXIR_IRON: usize = 58;
pub const GALE_STEP: usize = 59;
pub const MIRROR_AEGIS: usize = 60;
pub const RIME_SIPHON: usize = 61;
pub const SIGHT_BEACON: usize = 62;
/// Base catalog rows shown as tiles in the main shop grid. Indices
/// `BASE_ITEM_COUNT..ITEMS.len()` are interchangeable Attack/Spell counterparts
/// selected via the shop's Attack (AD) / Spell (AP) toggle.
pub const BASE_ITEM_COUNT: usize = 63;
pub const QUICKFANG_AP: usize = 63;
pub const SAGE_LOOP_AD: usize = 64;
pub const GALE_BOW_AP: usize = 65;
pub const NIGHT_EDGE_AP: usize = 66;
pub const LEECH_FANG_AP: usize = 67;
pub const ICEBREAKER_AP: usize = 68;
pub const CLEAVEHAMMER_AP: usize = 69;
pub const SHATTERFANG_AP: usize = 70;
pub const TEMPEST_QUIVER_AP: usize = 71;
pub const FROSTBREAK_EDGE_AP: usize = 72;
pub const GALE_STEP_AP: usize = 73;
pub const STAR_CORE_AD: usize = 74;
pub const FROST_LENS_AD: usize = 75;
pub const ECHO_BELL_AD: usize = 76;
pub const AMBER_SHELL_AD: usize = 77;
pub const QUICKENING_GLASS_AD: usize = 78;
pub const CINDER_CENSER_AD: usize = 79;
pub const RESONANCE_ROD_AD: usize = 80;
pub const CHRONO_LOCKET_AD: usize = 81;
pub const RIME_SIPHON_AD: usize = 82;

use ItemEffect as E;
use ItemTag as Tag;
use ItemTier as T;
/// The whole shop. A snapshot names an item by its row plus one; zero is an
/// empty slot.
pub const ITEMS: [ItemSpec; 83] = [
    row("Renewal Flask", "Basics", T::Consumable, 40, &[], NO, Some(E::Flask), &[Tag::Sustain]),
    row("Sharing Charm", "Basics", T::Starter, 250, &[], StatBonus { health: 60.0, ..NO },
        Some(E::SharingCharm), &[]),
    row("Trail Knife", "Basics", T::Starter, 250, &[], NO, Some(E::TrailKnife), &[Tag::Sustain]),
    row("Whetstone", "Basics", T::Component, 300, &[], StatBonus { attack: 10.0, ..NO }, None, &[]),
    row("Glowshard", "Basics", T::Component, 320, &[], StatBonus { spell: 16.0, ..NO }, None, &[]),
    row("Heartwood", "Basics", T::Component, 300, &[], StatBonus { health: 130.0, ..NO }, None, &[]),
    row("Iron Scale", "Basics", T::Component, 270, &[], StatBonus { armor: 18.0, ..NO }, None,
        &[Tag::Armor]),
    row("Woven Ward", "Basics", T::Component, 270, &[], StatBonus { resist: 18.0, ..NO }, None,
        &[Tag::MagicResist]),
    row("Quick Feather", "Basics", T::Component, 270, &[],
        StatBonus { attack_speed: 0.15, ..NO }, None, &[]),
    row("Hourglass Sand", "Basics", T::Component, 250, &[], StatBonus { haste: 10.0, ..NO }, None, &[]),
    row("Well Stone", "Basics", T::Component, 280, &[], StatBonus { mana: 240.0, ..NO }, None, &[]),
    row("Trail Boots", "Boots", T::Boots, 300, &[], StatBonus { move_speed: 0.4, ..NO }, None, &[]),
    row("Fleet Skates", "Boots", T::Boots, 650, &[TRAIL_BOOTS],
        StatBonus { move_speed: 0.85, ..NO }, None, &[]),
    row("Guard Skates", "Boots", T::Boots, 700, &[TRAIL_BOOTS],
        StatBonus { move_speed: 0.6, armor: 15.0, resist: 15.0, ..NO }, None,
        &[Tag::Armor, Tag::MagicResist]),
    row("Twin Fang", "Attack", T::Mid, 750, &[WHETSTONE, WHETSTONE],
        StatBonus { attack: 24.0, ..NO }, None, &[]),
    row("Quickfang", "Attack", T::Mid, 720, &[WHETSTONE, QUICK_FEATHER],
        StatBonus { attack: 10.0, attack_speed: 0.22, ..NO }, None, &[]),
    row("Spell Prism", "Spell", T::Mid, 790, &[GLOWSHARD, GLOWSHARD],
        StatBonus { spell: 40.0, ..NO }, None, &[]),
    row("Sage Loop", "Spell", T::Mid, 700, &[GLOWSHARD, HOURGLASS_SAND],
        StatBonus { spell: 18.0, haste: 15.0, ..NO }, None, &[]),
    row("Bulwark Plate", "Defence", T::Mid, 700, &[HEARTWOOD, IRON_SCALE],
        StatBonus { health: 160.0, armor: 22.0, ..NO }, None, &[Tag::Armor]),
    row("Spirit Mantle", "Defence", T::Mid, 700, &[HEARTWOOD, WOVEN_WARD],
        StatBonus { health: 160.0, resist: 22.0, ..NO }, None, &[Tag::MagicResist]),
    row("Thornpiercer", "Attack", T::Finished, 1350, &[TWIN_FANG, HOURGLASS_SAND],
        StatBonus { attack: 38.0, haste: 10.0, ..NO }, Some(E::PierceArmor), &[Tag::Burst]),
    row("Gale Bow", "Attack", T::Finished, 1350, &[QUICKFANG, QUICK_FEATHER],
        StatBonus { attack: 18.0, attack_speed: 0.5, ..NO }, Some(E::ThirdShot), &[Tag::Burst]),
    row("Night Edge", "Attack", T::Finished, 1350, &[TWIN_FANG, WHETSTONE],
        StatBonus { attack: 50.0, ..NO }, Some(E::Ambush), &[Tag::Burst]),
    row("Leech Fang", "Attack", T::Finished, 1350, &[TWIN_FANG, HEARTWOOD],
        StatBonus { attack: 34.0, health: 180.0, ..NO }, Some(E::Drain), &[Tag::Sustain]),
    row("Icebreaker", "Attack", T::Finished, 1350, &[QUICKFANG, WHETSTONE],
        StatBonus { attack: 30.0, attack_speed: 0.30, ..NO }, Some(E::Breaker), &[]),
    row("Star Core", "Spell", T::Finished, 1450, &[SPELL_PRISM, GLOWSHARD],
        StatBonus { spell: 80.0, ..NO }, Some(E::Overflow), &[Tag::Burst]),
    row("Void Needle", "Spell", T::Finished, 1350, &[SPELL_PRISM, HOURGLASS_SAND],
        StatBonus { spell: 55.0, haste: 10.0, ..NO }, Some(E::PierceResist), &[Tag::Burst]),
    row("Frost Lens", "Spell", T::Finished, 1350, &[SPELL_PRISM, HEARTWOOD],
        StatBonus { spell: 50.0, health: 200.0, ..NO }, Some(E::Rime), &[]),
    row("Echo Bell", "Spell", T::Finished, 1250, &[SAGE_LOOP, WELL_STONE],
        StatBonus { spell: 35.0, haste: 18.0, mana: 240.0, ..NO }, Some(E::Echo), &[Tag::Burst]),
    row("Amber Shell", "Spell", T::Finished, 1300, &[SAGE_LOOP, IRON_SCALE],
        StatBonus { spell: 36.0, haste: 15.0, armor: 22.0, ..NO }, Some(E::AmberShell),
        &[Tag::Active, Tag::Armor]),
    row("Quickening Glass", "Spell", T::Finished, 1250, &[SAGE_LOOP, HOURGLASS_SAND],
        StatBonus { spell: 30.0, haste: 35.0, ..NO }, Some(E::Quickening), &[Tag::Burst]),
    row("Stonehide Plate", "Defence", T::Finished, 1250, &[BULWARK_PLATE, IRON_SCALE],
        StatBonus { health: 300.0, armor: 50.0, ..NO }, Some(E::Blunt), &[Tag::Armor]),
    row("Spellbreak Shroud", "Defence", T::Finished, 1250, &[SPIRIT_MANTLE, WOVEN_WARD],
        StatBonus { health: 280.0, resist: 46.0, ..NO }, Some(E::Veil), &[Tag::MagicResist]),
    row("Heartoak Core", "Defence", T::Finished, 1250, &[BULWARK_PLATE, HEARTWOOD],
        StatBonus { health: 420.0, armor: 22.0, ..NO }, Some(E::SecondBreath),
        &[Tag::Armor, Tag::Sustain]),
    row("Pocket Ember", "Defence", T::Finished, 1250, &[SPIRIT_MANTLE, HEARTWOOD],
        StatBonus { health: 460.0, resist: 26.0, ..NO }, Some(E::Ember), &[Tag::MagicResist]),
    row("Gentle Chime", "Support", T::Finished, 1200, &[SAGE_LOOP, GLOWSHARD],
        StatBonus { spell: 48.0, haste: 18.0, ..NO }, Some(E::Kindness), &[Tag::Sustain]),
    row("Wind Charm", "Support", T::Finished, 1150, &[BULWARK_PLATE, HOURGLASS_SAND],
        StatBonus { health: 260.0, armor: 22.0, haste: 16.0, ..NO }, Some(E::WindCharm),
        &[Tag::Active, Tag::Armor]),
    row("Warden's Banner", "Support", T::Finished, 1200, &[SPIRIT_MANTLE, IRON_SCALE],
        StatBonus { health: 220.0, armor: 25.0, resist: 23.0, ..NO }, Some(E::Banner),
        &[Tag::Armor, Tag::MagicResist]),
    row("Rally Horn", "Support", T::Finished, 1200, &[SAGE_LOOP, QUICK_FEATHER],
        StatBonus { spell: 40.0, haste: 15.0, attack_speed: 0.15, ..NO }, Some(E::Rally), &[]),
    row("Bitterroot", "Support", T::Finished, 950, &[WHETSTONE, GLOWSHARD],
        StatBonus { attack: 18.0, spell: 28.0, ..NO }, Some(E::Wound), &[Tag::AntiHeal]),
    row("Cleavehammer", "Attack", T::Finished, 1350, &[TWIN_FANG, HEARTWOOD],
        StatBonus { attack: 32.0, health: 220.0, ..NO }, Some(E::Cleave), &[Tag::Waveclear]),
    row("Shatterfang", "Attack", T::Finished, 1300, &[TWIN_FANG, IRON_SCALE],
        StatBonus { attack: 34.0, armor: 25.0, ..NO }, Some(E::Shieldbreak),
        &[Tag::AntiShield, Tag::Armor]),
    row("Tempest Quiver", "Attack", T::Finished, 1350, &[QUICKFANG, HOURGLASS_SAND],
        StatBonus { attack: 20.0, attack_speed: 0.30, haste: 15.0, ..NO }, Some(E::Volley),
        &[Tag::Waveclear, Tag::Burst]),
    row("Cinder Censer", "Spell", T::Finished, 1350, &[SPELL_PRISM, HEARTWOOD],
        StatBonus { spell: 52.0, health: 200.0, ..NO }, Some(E::Wildfire),
        &[Tag::Waveclear, Tag::Burst]),
    row("Resonance Rod", "Spell", T::Finished, 1300, &[SAGE_LOOP, GLOWSHARD],
        StatBonus { spell: 52.0, haste: 15.0, ..NO }, Some(E::Resonance),
        &[Tag::Waveclear, Tag::Burst]),
    row("Chrono Locket", "Spell", T::Finished, 1300, &[SAGE_LOOP, WELL_STONE],
        StatBonus { spell: 34.0, haste: 16.0, mana: 220.0, ..NO }, Some(E::ChronoLocket),
        &[Tag::Active, Tag::Sustain]),
    row("Glacier Aegis", "Defence", T::Finished, 1300, &[BULWARK_PLATE, WELL_STONE],
        StatBonus { health: 280.0, armor: 40.0, mana: 250.0, ..NO }, Some(E::Permafrost),
        &[Tag::Armor, Tag::Waveclear]),
    row("Titan's Hearth", "Defence", T::Finished, 1400, &[BULWARK_PLATE, SPIRIT_MANTLE],
        StatBonus { health: 400.0, armor: 26.0, resist: 26.0, ..NO }, Some(E::TitansHearth),
        &[Tag::Active, Tag::Armor, Tag::MagicResist]),
    row("Bramble Crown", "Defence", T::Finished, 1250, &[BULWARK_PLATE, IRON_SCALE],
        StatBonus { health: 240.0, armor: 50.0, ..NO }, Some(E::Thorns),
        &[Tag::Armor, Tag::AntiHeal]),
    row("Sunbell Lantern", "Support", T::Finished, 1200, &[SAGE_LOOP, HEARTWOOD],
        StatBonus { spell: 30.0, health: 190.0, haste: 15.0, ..NO }, Some(E::SunbellLantern),
        &[Tag::Active]),
    row("Bonding Ribbon", "Support", T::Finished, 1150, &[SPIRIT_MANTLE, HOURGLASS_SAND],
        StatBonus { health: 240.0, resist: 25.0, haste: 16.0, ..NO }, Some(E::Tether),
        &[Tag::MagicResist]),
    row("Harmony Flute", "Support", T::Finished, 1200, &[SAGE_LOOP, WOVEN_WARD],
        StatBonus { spell: 38.0, resist: 20.0, haste: 15.0, ..NO }, Some(E::Chorus),
        &[Tag::MagicResist, Tag::Sustain]),
    row("Striker Skates", "Boots", T::Boots, 720, &[TRAIL_BOOTS, QUICK_FEATHER],
        StatBonus { move_speed: 0.65, attack_speed: 0.22, ..NO }, None, &[Tag::Burst]),
    row("Chrono Skates", "Boots", T::Boots, 700, &[TRAIL_BOOTS, HOURGLASS_SAND],
        StatBonus { move_speed: 0.65, haste: 16.0, ..NO }, None, &[]),
    row("Frostbreak Edge", "Attack", T::Finished, 1300, &[TWIN_FANG, WOVEN_WARD],
        StatBonus { attack: 31.0, resist: 25.0, ..NO }, Some(E::Frostbreak),
        &[Tag::Active, Tag::MagicResist]),
    row("Mana Vial", "Basics", T::Consumable, 40, &[], NO, Some(E::ManaVial), &[Tag::Sustain]),
    row("Elixir of Fury", "Basics", T::Consumable, 450, &[], NO, Some(E::ElixirFury),
        &[Tag::Burst, Tag::Sustain]),
    row("Elixir of Sorcery", "Basics", T::Consumable, 450, &[], NO, Some(E::ElixirSorcery),
        &[Tag::Burst, Tag::Sustain]),
    row("Elixir of Iron", "Basics", T::Consumable, 450, &[], NO, Some(E::ElixirIron),
        &[Tag::Armor, Tag::MagicResist]),
    row("Gale Step", "Attack", T::Finished, 1250, &[QUICKFANG, HOURGLASS_SAND],
        StatBonus { attack: 20.0, attack_speed: 0.25, haste: 14.0, ..NO }, Some(E::GaleStep),
        &[Tag::Active, Tag::Burst]),
    row("Mirror Aegis", "Defence", T::Finished, 1280, &[SPIRIT_MANTLE, HOURGLASS_SAND],
        StatBonus { health: 240.0, resist: 34.0, haste: 14.0, ..NO }, Some(E::MirrorAegis),
        &[Tag::Active, Tag::MagicResist]),
    row("Rime Siphon", "Spell", T::Finished, 1260, &[SAGE_LOOP, HEARTWOOD],
        StatBonus { spell: 38.0, health: 180.0, haste: 10.0, ..NO }, Some(E::RimeSiphon),
        &[Tag::Active, Tag::Sustain]),
    row("Sight Beacon", "Basics", T::Consumable, 50, &[], NO, Some(E::SightBeacon), &[]),
    // Interchangeable Attack (AD) / Spell (AP) mid-tier and finished counterparts.
    row("Quickfang (AP)", "Spell", T::Mid, 720, &[GLOWSHARD, QUICK_FEATHER],
        StatBonus { spell: 15.0, attack_speed: 0.22, ..NO }, None, &[]),
    row("Sage Loop (AD)", "Attack", T::Mid, 700, &[WHETSTONE, HOURGLASS_SAND],
        StatBonus { attack: 12.0, haste: 15.0, ..NO }, None, &[]),
    row("Gale Bow (AP)", "Spell", T::Finished, 1350, &[QUICKFANG_AP, QUICK_FEATHER],
        StatBonus { spell: 27.0, attack_speed: 0.5, ..NO }, Some(E::ThirdShot), &[Tag::Burst]),
    row("Night Edge (AP)", "Spell", T::Finished, 1350, &[SPELL_PRISM, GLOWSHARD],
        StatBonus { spell: 75.0, ..NO }, Some(E::Ambush), &[Tag::Burst]),
    row("Leech Fang (AP)", "Spell", T::Finished, 1350, &[SPELL_PRISM, HEARTWOOD],
        StatBonus { spell: 51.0, health: 180.0, ..NO }, Some(E::Drain), &[Tag::Sustain]),
    row("Icebreaker (AP)", "Spell", T::Finished, 1350, &[QUICKFANG_AP, GLOWSHARD],
        StatBonus { spell: 45.0, attack_speed: 0.30, ..NO }, Some(E::Breaker), &[]),
    row("Cleavehammer (AP)", "Spell", T::Finished, 1350, &[SPELL_PRISM, HEARTWOOD],
        StatBonus { spell: 48.0, health: 220.0, ..NO }, Some(E::Cleave), &[Tag::Waveclear]),
    row("Shatterfang (AP)", "Spell", T::Finished, 1300, &[SPELL_PRISM, IRON_SCALE],
        StatBonus { spell: 51.0, armor: 25.0, ..NO }, Some(E::Shieldbreak),
        &[Tag::AntiShield, Tag::Armor]),
    row("Tempest Quiver (AP)", "Spell", T::Finished, 1350, &[QUICKFANG_AP, HOURGLASS_SAND],
        StatBonus { spell: 30.0, attack_speed: 0.30, haste: 15.0, ..NO }, Some(E::Volley),
        &[Tag::Waveclear, Tag::Burst]),
    row("Frostbreak Edge (AP)", "Spell", T::Finished, 1300, &[SPELL_PRISM, WOVEN_WARD],
        StatBonus { spell: 46.0, resist: 25.0, ..NO }, Some(E::Frostbreak),
        &[Tag::Active, Tag::MagicResist]),
    row("Gale Step (AP)", "Spell", T::Finished, 1250, &[QUICKFANG_AP, HOURGLASS_SAND],
        StatBonus { spell: 30.0, attack_speed: 0.25, haste: 14.0, ..NO }, Some(E::GaleStep),
        &[Tag::Active, Tag::Burst]),
    row("Star Core (AD)", "Attack", T::Finished, 1400, &[TWIN_FANG, WHETSTONE],
        StatBonus { attack: 52.0, ..NO }, Some(E::Overflow), &[Tag::Burst]),
    row("Frost Lens (AD)", "Attack", T::Finished, 1350, &[TWIN_FANG, HEARTWOOD],
        StatBonus { attack: 33.0, health: 200.0, ..NO }, Some(E::Rime), &[]),
    row("Echo Bell (AD)", "Attack", T::Finished, 1250, &[SAGE_LOOP_AD, WELL_STONE],
        StatBonus { attack: 23.0, haste: 18.0, mana: 240.0, ..NO }, Some(E::Echo), &[Tag::Burst]),
    row("Amber Shell (AD)", "Attack", T::Finished, 1300, &[SAGE_LOOP_AD, IRON_SCALE],
        StatBonus { attack: 24.0, haste: 15.0, armor: 22.0, ..NO }, Some(E::AmberShell),
        &[Tag::Active, Tag::Armor]),
    row("Quickening Glass (AD)", "Attack", T::Finished, 1250, &[SAGE_LOOP_AD, HOURGLASS_SAND],
        StatBonus { attack: 20.0, haste: 35.0, ..NO }, Some(E::Quickening), &[Tag::Burst]),
    row("Cinder Censer (AD)", "Attack", T::Finished, 1350, &[TWIN_FANG, HEARTWOOD],
        StatBonus { attack: 35.0, health: 200.0, ..NO }, Some(E::Wildfire),
        &[Tag::Waveclear, Tag::Burst]),
    row("Resonance Rod (AD)", "Attack", T::Finished, 1300, &[SAGE_LOOP_AD, WHETSTONE],
        StatBonus { attack: 35.0, haste: 15.0, ..NO }, Some(E::Resonance),
        &[Tag::Waveclear, Tag::Burst]),
    row("Chrono Locket (AD)", "Attack", T::Finished, 1300, &[SAGE_LOOP_AD, WELL_STONE],
        StatBonus { attack: 23.0, haste: 16.0, mana: 220.0, ..NO }, Some(E::ChronoLocket),
        &[Tag::Active, Tag::Sustain]),
    row("Rime Siphon (AD)", "Attack", T::Finished, 1260, &[SAGE_LOOP_AD, HEARTWOOD],
        StatBonus { attack: 25.0, health: 180.0, haste: 10.0, ..NO }, Some(E::RimeSiphon),
        &[Tag::Active, Tag::Sustain]),
];
/// `(Attack/AD row, Spell/AP row)` pairs for every interchangeable Attack/Spell
/// mid-tier and finished item.
pub const ASPECT_PAIRS: [(usize, usize); 22] = [
    (TWIN_FANG, SPELL_PRISM),
    (QUICKFANG, QUICKFANG_AP),
    (SAGE_LOOP_AD, SAGE_LOOP),
    (THORNPIERCER, VOID_NEEDLE),
    (GALE_BOW, GALE_BOW_AP),
    (NIGHT_EDGE, NIGHT_EDGE_AP),
    (LEECH_FANG, LEECH_FANG_AP),
    (ICEBREAKER, ICEBREAKER_AP),
    (CLEAVEHAMMER, CLEAVEHAMMER_AP),
    (SHATTERFANG, SHATTERFANG_AP),
    (TEMPEST_QUIVER, TEMPEST_QUIVER_AP),
    (FROSTBREAK_EDGE, FROSTBREAK_EDGE_AP),
    (GALE_STEP, GALE_STEP_AP),
    (STAR_CORE_AD, STAR_CORE),
    (FROST_LENS_AD, FROST_LENS),
    (ECHO_BELL_AD, ECHO_BELL),
    (AMBER_SHELL_AD, AMBER_SHELL),
    (QUICKENING_GLASS_AD, QUICKENING_GLASS),
    (CINDER_CENSER_AD, CINDER_CENSER),
    (RESONANCE_ROD_AD, RESONANCE_ROD),
    (CHRONO_LOCKET_AD, CHRONO_LOCKET),
    (RIME_SIPHON_AD, RIME_SIPHON),
];
/// True when `item` has an interchangeable Attack (AD) / Spell (AP) counterpart.
pub fn item_supports_toggle(item: usize) -> bool {
    let item = item % ITEMS.len();
    ASPECT_PAIRS.iter().any(|&(ad, ap)| ad == item || ap == item)
}
/// True when `item` is the Spell (AP) aspect (rather than Attack/AD).
pub fn item_is_spell(item: usize) -> bool {
    ITEMS[item % ITEMS.len()].class == "Spell"
}
/// Maps `item` to its Attack (AD) or Spell (AP) variant when one exists; returns
/// `item` unchanged for Defence, Support, Boots, Basics, and consumables.
pub fn item_variant(item: usize, want_spell: bool) -> usize {
    let item = item % ITEMS.len();
    for &(ad, ap) in &ASPECT_PAIRS {
        if item == ad || item == ap {
            return if want_spell { ap } else { ad };
        }
    }
    item
}
/// The main-grid row (`0..BASE_ITEM_COUNT`) that represents `item`.
pub fn base_item(item: usize) -> usize {
    let item = item % ITEMS.len();
    if item < BASE_ITEM_COUNT { return item; }
    for &(ad, ap) in &ASPECT_PAIRS {
        if item == ad { return ap; }
        if item == ap { return ad; }
    }
    item
}
/// True when `champion`'s abilities primarily scale with Spell (AP) rather than Attack (AD).
pub fn champion_prefers_spell(champion: usize) -> bool {
    let champ = champion % CHAMPIONS.len();
    let (mut atk, mut spl) = (0.0_f32, 0.0_f32);
    for slot in 0..4 {
        let ab = ability_spec(champ, slot);
        atk += ab.attack_ratio;
        spl += ab.spell_ratio;
    }
    if (spl - atk).abs() > 0.05 {
        spl > atk
    } else {
        matches!(CHAMPION_STATS[champ].class, Class::Caster | Class::Control | Class::Support)
    }
}
/// The shop's tabs after Recommended, in order.
pub const SHOP_TABS: [&str; 6] = ["Attack", "Spell", "Defence", "Support", "Boots", "Basics"];

/// What a point of each stat is priced at; components sit on this scale.
pub fn stat_value(stats: &StatBonus) -> f32 {
    stats.attack * 30.0 + stats.spell * 20.0 + stats.health * 2.3
        + (stats.armor + stats.resist) * 15.0 + stats.attack_speed * 100.0 * 18.0
        + stats.haste * 25.0 + stats.mana * 1.2
}
/// The stats an item gives, as the shop lists them.
pub fn item_stat_lines(item: usize) -> Vec<String> {
    let spec = &ITEMS[item % ITEMS.len()];
    let elixir = spec.effect.filter(|e| e.elixir()).map(ItemEffect::elixir_bonus);
    let stats = elixir.as_ref().unwrap_or(&spec.stats);
    let mut lines = Vec::new();
    let mut add = |value: f32, text: String| if value > 0.0 { lines.push(text); };
    add(stats.attack, format!("+{:.0} Attack", stats.attack));
    add(stats.spell, format!("+{:.0} Spell", stats.spell));
    add(stats.health, format!("+{:.0} Health", stats.health));
    add(stats.mana, format!("+{:.0} Mana", stats.mana));
    add(stats.armor, format!("+{:.0} Armor", stats.armor));
    add(stats.resist, format!("+{:.0} Resist", stats.resist));
    add(stats.attack_speed, format!("+{:.0}% Attack Speed", stats.attack_speed * 100.0));
    add(stats.haste, format!("+{:.0} Haste", stats.haste));
    add(stats.move_speed, format!("+{:.2} Move Speed", stats.move_speed));
    lines
}
/// An item's effect in a sentence, with its numbers for a champion of
/// `level` holding `spell` Spell. Empty for an item that is only stats.
pub fn item_text(item: usize, level: u8, spell: f32) -> String {
    item_text_for(item, level, 0.0, spell)
}
/// An item's effect in a sentence, with its numbers for a champion of
/// `level` holding `attack` Attack and `spell` Spell.
pub fn item_text_for(item: usize, level: u8, attack: f32, spell: f32) -> String {
    let level = f32::from(level.max(1));
    let spec = &ITEMS[item % ITEMS.len()];
    let Some(effect) = spec.effect else { return String::new() };
    let is_spell = spec.class == "Spell";
    match effect {
        E::Flask => format!("Restores {FLASK_HEALTH:.0} health and {FLASK_MANA:.0} mana over \
            {FLASK_SECONDS:.0} s. Carry up to {FLASK_STACK}. Being hit does not stop it."),
        E::SharingCharm => format!("When an ally within {CHARM_RANGE:.0} lands the last hit on a \
            pet, you gain {CHARM_GOLD} gold. Two last hits of your own within {CHARM_QUIET:.0} s \
            switch it off for {CHARM_QUIET:.0} s. One per team."),
        E::TrailKnife => format!("Deal {:.0}% more damage to camp creatures, restore \
            {KNIFE_CAMP_REGEN:.0} health/s while fighting them, heal {KNIFE_CLEAR_HEAL:.0} HP & \
            {KNIFE_CLEAR_MANA:.0} Mana and gain +{:.0}% XP on camp clears. Sells for its full price.",
            KNIFE_CAMP_DAMAGE * 100.0, KNIFE_CAMP_XP_BONUS * 100.0),
        E::PierceArmor => format!("Your physical damage ignores {:.0}% of the target's Armor.",
            PIERCE_SHARE * 100.0),
        E::PierceResist => format!("Your magic damage ignores {:.0}% of the target's Resist.",
            PIERCE_SHARE * 100.0),
        E::ThirdShot => format!("Every third basic attack on the same target deals {:.0} extra \
            magic damage.", THIRD_SHOT_BASE + THIRD_SHOT_PER_LEVEL * level),
        E::Ambush => format!("Your first hit on a champion you have not hit in the last \
            {AMBUSH_SECONDS:.0} s deals {:.0} extra {} damage.",
            AMBUSH_BASE + AMBUSH_PER_LEVEL * level,
            if is_spell { "magic" } else { "physical" }),
        E::Drain => format!("Heal for {:.0}% of the {} damage you deal ({:.0}% from area \
            damage).", DRAIN_SHARE * 100.0, if is_spell { "magic" } else { "physical" },
            DRAIN_AREA_SHARE * 100.0),
        E::Breaker => format!("Your basic attacks deal {:.0}% more damage to towers and the \
            Crown.", BREAKER_SHARE * 100.0),
        E::Overflow => format!("Your total {} is {:.0}% higher.",
            if is_spell { "Spell" } else { "Attack" }, OVERFLOW_SHARE * 100.0),
        E::Rime => format!("Your ability damage slows by {:.0}% for {RIME_SECONDS:.0} s.",
            RIME_SLOW * 100.0),
        E::Echo => {
            let bonus = if is_spell {
                ECHO_BASE + ECHO_SPELL * spell
            } else {
                ECHO_BASE + ECHO_ATTACK * attack
            };
            format!("After you cast an ability, your next basic attack within \
                {ECHO_WINDOW:.0} s deals {bonus:.0} extra {} damage. Once every \
                {ECHO_COOLDOWN:.0} s.", if is_spell { "magic" } else { "physical" })
        }
        E::AmberShell => format!("Use with F: untouchable and frozen in place for \
            {ITEM_STASIS:.1} s. {AMBER_COOLDOWN:.0} s cooldown."),
        E::Quickening => format!("A takedown or assist takes {:.0}% off what is left of your \
            basic abilities' cooldowns.", QUICKENING_SHARE * 100.0),
        E::Blunt => format!("A champion who hits you with a basic attack has {:.0}% less Attack \
            Speed for {BLUNT_SECONDS:.0} s.", BLUNT_SHARE * 100.0),
        E::Veil => format!("A shield of {:.0} that only absorbs magic damage. It refills after \
            {VEIL_REFILL:.0} s without magic damage.", VEIL_BASE + VEIL_PER_LEVEL * level),
        E::SecondBreath => format!("After {SECOND_BREATH_WAIT:.0} s without taking damage, \
            regenerate {:.0}% of your maximum health a second.", SECOND_BREATH_SHARE * 100.0),
        E::Ember => format!("When you drop below {:.0}% health, gain a shield of {:.0}% of your \
            maximum health for {EMBER_SECONDS:.0} s. Once every {EMBER_COOLDOWN:.0} s.",
            EMBER_BELOW * 100.0, EMBER_SHARE * 100.0),
        E::Kindness => format!("Your heals and shields are {:.0}% stronger.",
            KINDNESS_SHARE * 100.0),
        E::WindCharm => format!("Use with F: you and allies within {WIND_RANGE:.0} move {:.0}% \
            faster for {WIND_SECONDS:.0} s. {WIND_COOLDOWN:.0} s cooldown.", WIND_HASTE * 100.0),
        E::Banner => format!("Allies within {BANNER_RANGE:.0} (not you) gain {BANNER_DEFENCE:.0} \
            Armor and {BANNER_DEFENCE:.0} Resist. Two Banners do not add up."),
        E::Rally => format!("An ally you heal or shield gains {:.0}% Attack Speed for \
            {RALLY_SECONDS:.0} s.", RALLY_SHARE * 100.0),
        E::Wound => format!("Your damage to champions makes healing on them {:.0}% weaker for \
            {WOUND_SECONDS:.0} s.", (1.0 - WOUND_SHARE) * 100.0),
        E::Cleave => if is_spell {
            format!("Basic attacks cleave enemies within {CLEAVE_RADIUS:.1} of the \
                target for {:.0}% of Spell as magic damage.", CLEAVE_SPELL_SHARE * 100.0)
        } else {
            format!("Basic attacks cleave enemies within {CLEAVE_RADIUS:.1} of the \
                target for {:.0}% of Attack as physical damage.", CLEAVE_SHARE * 100.0)
        },
        E::Shieldbreak => format!("Attacks and {} abilities deal {:.0}% bonus damage \
            against shields and shred {SHATTER_SHRED:.0} Armor and Resist for \
            {SHATTER_SHRED_SECONDS:.0} s on champion hit.",
            if is_spell { "magic" } else { "physical" }, SHIELDBREAK_SHARE * 100.0),
        E::Volley => if is_spell {
            format!("Casting an ability grants {VOLLEY_CHARGES} Volley charges for \
                {VOLLEY_SECONDS:.0} s. Each basic attack consumes one to fire a twin bolt within \
                {VOLLEY_RANGE:.1} for {:.0}% of Spell as magic damage.",
                VOLLEY_SPELL_SHARE * 100.0)
        } else {
            format!("Casting an ability grants {VOLLEY_CHARGES} Volley charges for \
                {VOLLEY_SECONDS:.0} s. Each basic attack consumes one to fire a twin bolt within \
                {VOLLEY_RANGE:.1} for {:.0}% of Attack.", VOLLEY_SHARE * 100.0)
        },
        E::Wildfire => if is_spell {
            format!("Ability hits burn champions for {:.0} magic damage a second for \
                {WILDFIRE_SECONDS:.0} s. Hitting a burning champion detonates a {WILDFIRE_BURST_RADIUS:.1} \
                burst for {:.0} magic damage. Once every {WILDFIRE_COOLDOWN:.1} s.",
                WILDFIRE_BURN_BASE + WILDFIRE_BURN_SPELL * spell,
                WILDFIRE_BURST_BASE + WILDFIRE_BURST_SPELL * spell)
        } else {
            format!("Ability hits burn champions for {:.0} damage a second for \
                {WILDFIRE_SECONDS:.0} s. Hitting a burning champion detonates a {WILDFIRE_BURST_RADIUS:.1} \
                burst for {:.0} physical damage. Once every {WILDFIRE_COOLDOWN:.1} s.",
                WILDFIRE_BURN_BASE + WILDFIRE_BURN_ATTACK * attack,
                WILDFIRE_BURST_BASE + WILDFIRE_BURST_ATTACK * attack)
        },
        E::Resonance => {
            let dmg = if is_spell {
                RESONANCE_DAMAGE_BASE + RESONANCE_SPELL * spell
            } else {
                RESONANCE_DAMAGE_BASE + RESONANCE_ATTACK * attack
            };
            format!("Applying Slow, Root, Stun or Knock to a champion emits a \
                {RESONANCE_RADIUS:.1} wave dealing {dmg:.0} {} damage and slowing by {:.0}% for \
                {RESONANCE_SLOW_SECONDS:.1} s. Once every {RESONANCE_COOLDOWN:.0} s.",
                if is_spell { "magic" } else { "physical" }, RESONANCE_SLOW * 100.0)
        }
        E::ChronoLocket => format!("Use with F: restore {:.0}% of missing mana and shorten basic \
            ability cooldowns by {CHRONO_CD_REDUCE:.1} s. {CHRONO_COOLDOWN:.0} s cooldown.",
            CHRONO_MANA_SHARE * 100.0),
        E::Permafrost => format!("Enemies within {PERMAFROST_RANGE:.1} lose {:.0}% Attack Speed. \
            When hit by enemy hard control, emit a {PERMAFROST_BURST_RANGE:.0} frost burst for \
            {PERMAFROST_BASE:.0} plus {:.0}% max health magic damage. Once every \
            {PERMAFROST_COOLDOWN:.0} s.", PERMAFROST_BLUNT * 100.0, PERMAFROST_HP * 100.0),
        E::TitansHearth => format!("Use with F: shield yourself and allies within {BASTION_RANGE:.1} \
            for {:.0}% of your max health for {BASTION_SHIELD_SECONDS:.1} s, and slow enemies by \
            {:.0}% for {BASTION_SLOW_SECONDS:.0} s. {BASTION_COOLDOWN:.0} s cooldown.",
            BASTION_SHIELD_SHARE * 100.0, BASTION_SLOW * 100.0),
        E::Thorns => format!("When a champion hits you with a basic attack, reflect {:.0}% of the \
            pre-mitigation damage (minimum {THORNS_MIN:.0}) as magic damage and wound them for \
            {WOUND_SECONDS:.0} s.", THORNS_SHARE * 100.0),
        E::SunbellLantern => format!("Use with F: place a {SUNBELL_SECONDS:.0} s beacon of radius \
            {SUNBELL_RADIUS:.0} that reveals enemies inside and grants allies {:.0}% Attack Speed \
            and {SUNBELL_FORTIFY:.0} Armor and Resist. {SUNBELL_COOLDOWN:.0} s cooldown.",
            SUNBELL_RALLY * 100.0),
        E::Tether => format!("Healing or shielding an ally links you for {TETHER_SECONDS:.0} s: \
            both gain {:.0}% Move Speed and you absorb {:.0}% of champion damage dealt to them \
            while within {TETHER_RANGE:.0} and above {:.0}% health.",
            TETHER_HASTE * 100.0, TETHER_REDIRECT * 100.0, TETHER_MIN_HP * 100.0),
        E::Chorus => format!("Applying control to a champion heals the lowest-health ally within \
            {CHORUS_RANGE:.0} for {:.0} and grants nearby allies {:.0}% Haste for \
            {CHORUS_HASTE_SECONDS:.0} s. Once every {CHORUS_COOLDOWN:.0} s.",
            CHORUS_HEAL_BASE + CHORUS_HEAL_SPELL * spell, CHORUS_HASTE * 100.0),
        E::Frostbreak => format!("Use on its slot key (even while stunned): cleanse all Stun, \
            Knock, Root, Silence and Slow, gain Braced and {:.0}% Move Speed for \
            {FROSTBREAK_SECONDS:.1} s. {FROSTBREAK_COOLDOWN:.0} s cooldown.",
            FROSTBREAK_HASTE * 100.0),
        E::ManaVial => format!("Restores {MANA_VIAL_MANA:.0} mana over {MANA_VIAL_SECONDS:.0} s. \
            Carry up to {FLASK_STACK}. Being hit does not stop it."),
        E::ElixirFury => format!("Consumed immediately (needs no slot, lasts {ELIXIR_SECONDS:.0} s \
            through knock-outs): +{ELIXIR_FURY_ATTACK:.0} Attack, {:.0}% physical lifesteal, and \
            +{:.0}% damage to towers and the Crown.",
            ELIXIR_FURY_DRAIN * 100.0, ELIXIR_FURY_STRUCTURE * 100.0),
        E::ElixirSorcery => format!("Consumed immediately (needs no slot, lasts \
            {ELIXIR_SECONDS:.0} s through knock-outs): +{ELIXIR_SORCERY_SPELL:.0} Spell, \
            +{ELIXIR_SORCERY_HASTE:.0} Haste, and +{ELIXIR_SORCERY_MANA_REGEN:.0} mana a second."),
        E::ElixirIron => format!("Consumed immediately (needs no slot, lasts {ELIXIR_SECONDS:.0} s \
            through knock-outs): +{ELIXIR_IRON_HEALTH:.0} Health, +{ELIXIR_IRON_ARMOR:.0} Armor, \
            +{ELIXIR_IRON_RESIST:.0} Resist, and +{ELIXIR_IRON_SPEED:.2} Move Speed."),
        E::GaleStep => if is_spell {
            format!("Dash {GALE_STEP_DASH:.1} m toward the pointer, gain {:.0}% Move \
                Speed for {GALE_STEP_SECONDS:.1} s, and loose a gale bolt at the nearest enemy within \
                {GALE_STEP_RANGE:.1} m for {GALE_STEP_BASE:.0} plus {:.0}% Spell magic damage. \
                {GALE_STEP_COOLDOWN:.0} s cooldown.",
                GALE_STEP_HASTE * 100.0, GALE_STEP_SPELL * 100.0)
        } else {
            format!("Dash {GALE_STEP_DASH:.1} m toward the pointer, gain {:.0}% Move \
                Speed for {GALE_STEP_SECONDS:.1} s, and loose a gale bolt at the nearest enemy within \
                {GALE_STEP_RANGE:.1} m for {GALE_STEP_BASE:.0} plus {:.0}% Attack physical damage. \
                {GALE_STEP_COOLDOWN:.0} s cooldown.",
                GALE_STEP_HASTE * 100.0, GALE_STEP_ATTACK * 100.0)
        },
        E::MirrorAegis => format!("Raise a counter ward for {MIRROR_AEGIS_SECONDS:.1} s that \
            reflects the next enemy skillshot back at its caster, grants a \
            {MIRROR_AEGIS_SHIELD_BASE:.0} plus {:.0}% max health shield, Braced, and {:.0}% Move \
            Speed. {MIRROR_AEGIS_COOLDOWN:.0} s cooldown.",
            MIRROR_AEGIS_SHIELD_HP * 100.0, MIRROR_AEGIS_HASTE * 100.0),
        E::RimeSiphon => {
            let dmg = if is_spell {
                RIME_SIPHON_BASE + RIME_SIPHON_SPELL * spell
            } else {
                RIME_SIPHON_BASE + RIME_SIPHON_ATTACK * attack
            };
            format!("Siphon the nearest enemy champion within {RIME_SIPHON_RANGE:.1} m \
                for {dmg:.0} {} damage, slowing them by {:.0}% and stealing {:.0}% Move Speed for \
                {RIME_SIPHON_SECONDS:.1} s while healing for {:.0}% of damage dealt. \
                {RIME_SIPHON_COOLDOWN:.0} s cooldown.",
                if is_spell { "magic" } else { "physical" }, RIME_SIPHON_SLOW * 100.0,
                RIME_SIPHON_HASTE * 100.0, RIME_SIPHON_HEAL * 100.0)
        }
        E::SightBeacon => format!("Plant a vision lamp at the pointer, up to {BEACON_REACH:.0} m \
            away. Reveals everything within {BEACON_SIGHT:.0} m (including snow piles) for \
            {BEACON_SECONDS:.0} s. Carry up to {BEACON_STACK} in an active item slot."),
    }
}

/// What a purchase costs given what is held, and the slots it uses up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Purchase {
    pub cost: u16,
    pub consumed: Vec<usize>,
}
fn plan_part(item: usize, held: &[u8; INVENTORY_SLOTS], consumed: &mut Vec<usize>) -> u16 {
    let spec = &ITEMS[item];
    let mut cost = spec.fee();
    for &part in spec.builds_from {
        let slot = (0..INVENTORY_SLOTS)
            .find(|slot| usize::from(held[*slot]) == part + 1 && !consumed.contains(slot));
        match slot {
            Some(slot) => consumed.push(slot),
            None => cost += plan_part(part, held, consumed),
        }
    }
    cost
}
/// Buying an item with none of its parts buys the whole tree; held parts,
/// at any depth, come off the price and are used up.
pub fn purchase_plan(item: usize, held: &[u8; INVENTORY_SLOTS]) -> Purchase {
    let mut consumed = Vec::new();
    let cost = plan_part(item % ITEMS.len(), held, &mut consumed);
    Purchase { cost, consumed }
}
pub fn item_remaining_cost(item: usize, held: &[u8; INVENTORY_SLOTS]) -> u16 {
    purchase_plan(item, held).cost
}
/// The rows a held item can still become, nearest first.
pub fn builds_into(item: usize) -> Vec<usize> {
    (0..ITEMS.len()).filter(|other| ITEMS[*other].builds_from.contains(&item)).collect()
}
pub fn holds(held: &[u8; INVENTORY_SLOTS], item: usize) -> bool {
    held.iter().any(|slot| usize::from(*slot) == item + 1)
}
pub fn held_effect(held: &[u8; INVENTORY_SLOTS], effect: ItemEffect) -> bool {
    held.iter().any(|slot| *slot > 0 && ITEMS[usize::from(*slot) - 1].effect == Some(effect))
}
pub fn held_effect_class(held: &[u8; INVENTORY_SLOTS], effect: ItemEffect, class: &str) -> bool {
    held.iter().any(|slot| {
        if *slot == 0 { return false; }
        let spec = &ITEMS[usize::from(*slot) - 1];
        spec.effect == Some(effect) && spec.class == class
    })
}
/// The active item in an inventory, as a row.
pub fn active_item(held: &[u8; INVENTORY_SLOTS]) -> Option<usize> {
    held.iter().filter(|slot| **slot > 0).map(|slot| usize::from(*slot) - 1)
        .find(|item| ITEMS[*item].active())
}
pub fn finished_count(held: &[u8; INVENTORY_SLOTS]) -> usize {
    held.iter().filter(|slot| **slot > 0
        && ITEMS[usize::from(**slot) - 1].tier == ItemTier::Finished).count()
}
/// The bag holds the item or something built from it.
pub fn covers(held: &[u8; INVENTORY_SLOTS], item: usize) -> bool {
    fn within(root: usize, item: usize) -> bool {
        root == item || ITEMS[root].builds_from.iter().any(|part| within(*part, item))
    }
    held.iter().filter_map(|id| usize::from(*id).checked_sub(1)).any(|root| within(root, item))
}
/// Stackable bag consumables (Renewal Flask, Mana Vial, Sight Beacon). These occupy any
/// open bag slot and do not count against the 5-item Flex combat equipment cap.
pub fn is_bag_consumable(item: usize) -> bool {
    let item = item % ITEMS.len();
    item == FLASK || item == MANA_VIAL || item == SIGHT_BEACON
}
/// Counts `(boots, active, flex)` equipment slots occupied in an inventory.
pub fn slot_counts(held: &[u8; INVENTORY_SLOTS]) -> (usize, usize, usize) {
    let (mut boots, mut actives, mut flex) = (0usize, 0usize, 0usize);
    for &raw in held {
        if raw == 0 { continue; }
        let idx = usize::from(raw) - 1;
        if is_bag_consumable(idx) { continue; }
        let spec = &ITEMS[idx];
        if spec.is_boots() {
            boots += 1;
        } else if spec.active() {
            actives += 1;
        } else {
            flex += 1;
        }
    }
    (boots, actives, flex)
}
/// True for items that have a hotkeyed active/consumable action (active items, Renewal Flask,
/// Mana Vial, and Sight Beacon). These auto-place into the top usable item slots (`0..4`),
/// while passive items and boots auto-place into the bottom non-item slots (`4..8`).
pub fn is_usable_item(item: usize) -> bool {
    let item = item % ITEMS.len();
    ITEMS[item].active() || item == FLASK || item == MANA_VIAL || item == SIGHT_BEACON
}
/// Picks the preferred free inventory slot for `item`:
/// - Usable items (`active()`, Flask, Mana Vial, Sight Beacon) fill top slots `0, 1, 2, 3` first.
/// - Non-usable items (passives and boots) fill bottom slots `4, 5, 6, 7` first, spilling
///   backwards into `3, 2, 1, 0` only once all bottom slots are occupied.
pub fn preferred_slot(item: usize, bag: &[u8; INVENTORY_SLOTS]) -> Option<usize> {
    if is_usable_item(item) {
        (0..4).chain(4..INVENTORY_SLOTS).find(|&s| bag[s] == 0)
    } else {
        (4..INVENTORY_SLOTS).chain((0..4).rev()).find(|&s| bag[s] == 0)
    }
}
/// The bag as `buy` would leave it: the parts `purchase_plan` uses are gone
/// and the item sits in its preferred slot (usable items in `0..4`, passive
/// items and boots in `4..8`). Flasks, mana vials, and sight beacons join a
/// held stack, and elixirs are consumed immediately without taking a slot.
/// None when there is no valid slot for it.
pub fn bag_after(item: usize, held: &[u8; INVENTORY_SLOTS]) -> Option<[u8; INVENTORY_SLOTS]> {
    let item = item % ITEMS.len();
    if ITEMS[item].elixir() { return Some(*held); }
    if (item == FLASK && holds(held, FLASK))
        || (item == MANA_VIAL && holds(held, MANA_VIAL))
        || (item == SIGHT_BEACON && holds(held, SIGHT_BEACON))
    {
        return Some(*held);
    }
    let mut bag = *held;
    for slot in purchase_plan(item, held).consumed { bag[slot] = 0; }
    let slot = preferred_slot(item, &bag)?;
    bag[slot] = item as u8 + 1;
    let (boots, actives, flex) = slot_counts(&bag);
    if boots > MAX_BOOTS_SLOTS || actives > MAX_ACTIVE_SLOTS || flex > MAX_FLEX_SLOTS {
        return None;
    }
    Some(bag)
}
/// The parts of `item`, at any depth, that a purchase would still have to
/// pay for. A held part covers everything under it.
pub fn missing_parts(item: usize, held: &[u8; INVENTORY_SLOTS]) -> Vec<usize> {
    let item = item % ITEMS.len();
    let mut pool = purchase_plan(item, held).consumed.iter()
        .map(|slot| usize::from(held[*slot]) - 1).collect::<Vec<_>>();
    fn walk(item: usize, pool: &mut Vec<usize>, missing: &mut Vec<usize>) {
        for &part in ITEMS[item].builds_from {
            if let Some(at) = pool.iter().position(|held| *held == part) {
                pool.remove(at);
            } else {
                missing.push(part);
                walk(part, pool, missing);
            }
        }
    }
    let mut missing = Vec::new();
    walk(item, &mut pool, &mut missing);
    missing
}
/// What one press of "buy next" buys on the way to `goal`: the goal when its
/// remaining price is within the gold, otherwise its dearest missing part
/// that can be bought (a mid-tier part before a component), otherwise
/// nothing. A full bag only takes a purchase that uses up parts.
pub fn next_purchase(goal: usize, held: &[u8; INVENTORY_SLOTS], gold: u32) -> Option<usize> {
    let goal = goal % ITEMS.len();
    let in_reach = |item: usize| buy_block(item, held, 0, gold, false).is_none();
    if in_reach(goal) { return Some(goal); }
    let mut parts = missing_parts(goal, held);
    parts.sort_by(|a, b| ITEMS[*b].cost.cmp(&ITEMS[*a].cost));
    parts.into_iter().find(|part| in_reach(*part))
}

/// Why the shop will not sell an item right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyBlock {
    Gold,
    Room,
    Boots,
    Active,
    Flex,
    Charm,
    Flasks,
    ManaVials,
    Beacons,
    /// A second copy of an opening item, which would add nothing.
    Held,
}
impl BuyBlock {
    pub fn label(self) -> &'static str {
        match self {
            BuyBlock::Gold => "Not enough gold",
            BuyBlock::Room => "No free slot",
            BuyBlock::Boots => "You already carry boots",
            BuyBlock::Active => "You already carry two active items",
            BuyBlock::Flex => "All 5 flex slots are full (reserve 1 boots + 2 active)",
            BuyBlock::Charm => "Your team already has a Sharing Charm",
            BuyBlock::Flasks => "Flasks are full",
            BuyBlock::ManaVials => "Mana Vials are full",
            BuyBlock::Beacons => "Sight Beacons are full",
            BuyBlock::Held => "You already carry one",
        }
    }
}
/// The shop's answer for one item, from what a champion holds. Being at
/// the fountain is the caller's to check.
pub fn buy_block(item: usize, held: &[u8; INVENTORY_SLOTS], flasks: u8, gold: u32,
    team_has_charm: bool) -> Option<BuyBlock> {
    buy_block_with_beacons(item, held, flasks, 0, 0, gold, team_has_charm)
}
/// Full slot-aware shop check including Mana Vial stacks and 8-slot composition
/// (1 Boots + 2 Active + 5 Flex; Elixirs consume immediately without a slot).
pub fn buy_block_full(item: usize, held: &[u8; INVENTORY_SLOTS], flasks: u8, mana_vials: u8,
    gold: u32, team_has_charm: bool) -> Option<BuyBlock> {
    buy_block_with_beacons(item, held, flasks, mana_vials, 0, gold, team_has_charm)
}
/// Full slot-aware shop check including Flask, Mana Vial, and Sight Beacon stacks.
pub fn buy_block_with_beacons(item: usize, held: &[u8; INVENTORY_SLOTS], flasks: u8,
    mana_vials: u8, beacons: u8, gold: u32, team_has_charm: bool) -> Option<BuyBlock> {
    let item = item % ITEMS.len();
    let spec = &ITEMS[item];
    if spec.elixir() {
        return (gold < u32::from(spec.cost)).then_some(BuyBlock::Gold);
    }
    let plan = purchase_plan(item, held);
    if item == FLASK {
        if holds(held, FLASK) && flasks >= FLASK_STACK { return Some(BuyBlock::Flasks); }
    } else if item == MANA_VIAL {
        if holds(held, MANA_VIAL) && mana_vials >= FLASK_STACK { return Some(BuyBlock::ManaVials); }
    } else if item == SIGHT_BEACON {
        if holds(held, SIGHT_BEACON) && beacons >= BEACON_STACK { return Some(BuyBlock::Beacons); }
    } else {
        if item == SHARING_CHARM && team_has_charm { return Some(BuyBlock::Charm); }
        if (spec.tier == ItemTier::Starter && holds(held, item))
            || (spec.active() && spec.effect.is_some_and(|e| held_effect(held, e)))
        {
            return Some(BuyBlock::Held);
        }
    }
    let stacks = (item == FLASK && holds(held, FLASK))
        || (item == MANA_VIAL && holds(held, MANA_VIAL))
        || (item == SIGHT_BEACON && holds(held, SIGHT_BEACON));
    if !stacks {
        let mut after = *held;
        for slot in &plan.consumed { after[*slot] = 0; }
        let Some(slot) = preferred_slot(item, &after) else {
            return Some(BuyBlock::Room);
        };
        after[slot] = item as u8 + 1;
        let (boots, actives, flex) = slot_counts(&after);
        if spec.is_boots() && boots > MAX_BOOTS_SLOTS { return Some(BuyBlock::Boots); }
        if spec.active() && actives > MAX_ACTIVE_SLOTS { return Some(BuyBlock::Active); }
        if !spec.is_boots() && !spec.active() && !is_bag_consumable(item) && flex > MAX_FLEX_SLOTS {
            return Some(BuyBlock::Flex);
        }
    }
    (gold < u32::from(plan.cost)).then_some(BuyBlock::Gold)
}

/// What the items in an inventory add to a champion. Only the faster pair
/// of boots counts.
pub fn inventory_bonus(held: &[u8; INVENTORY_SLOTS]) -> StatBonus {
    let mut bonus = StatBonus::default();
    let mut boots: Option<&StatBonus> = None;
    for item in held.iter().filter(|slot| **slot > 0).map(|slot| &ITEMS[usize::from(*slot) - 1]) {
        if item.tier == ItemTier::Boots {
            if boots.is_none_or(|worn| item.stats.move_speed > worn.move_speed) {
                boots = Some(&item.stats);
            }
            continue;
        }
        bonus.add(&item.stats);
    }
    if let Some(boots) = boots { bonus.add(boots); }
    if held_effect_class(held, ItemEffect::Overflow, "Spell") {
        bonus.spell *= 1.0 + OVERFLOW_SHARE;
    }
    if held_effect_class(held, ItemEffect::Overflow, "Attack") {
        bonus.attack *= 1.0 + OVERFLOW_SHARE;
    }
    bonus
}

/// One stat a purchase changes: the champion's total before and after.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatChange {
    pub stat: &'static str,
    pub before: f32,
    pub after: f32,
}
/// What buying `item` does to a champion's totals at `level`, from
/// `inventory_bonus` on the bag as it is and as `bag_after` leaves it: the
/// parts used up come off and the bag's multipliers apply. Only the stats
/// that change are listed. Empty when the bag has no slot for the item.
pub fn purchase_stats(champion: usize, level: u8, item: usize, held: &[u8; INVENTORY_SLOTS])
    -> Vec<StatChange> {
    bag_after(item, held).map_or_else(Vec::new, |bag| stat_changes(champion, level, held, &bag))
}
/// The totals a champion has with one bag and with another, for every stat
/// that differs.
pub fn stat_changes(champion: usize, level: u8, before: &[u8; INVENTORY_SLOTS],
    after: &[u8; INVENTORY_SLOTS]) -> Vec<StatChange> {
    let before = champion_stats(champion, level, &inventory_bonus(before));
    let after = champion_stats(champion, level, &inventory_bonus(after));
    [("Attack", before.attack, after.attack), ("Spell", before.spell, after.spell),
        ("Health", before.health, after.health), ("Mana", before.mana, after.mana),
        ("Armor", before.armor, after.armor), ("Resist", before.resist, after.resist),
        ("Attack Speed", before.attack_speed, after.attack_speed),
        ("Haste", before.haste, after.haste),
        ("Move Speed", before.move_speed, after.move_speed)].into_iter()
        .filter(|(_, before, after)| (after - before).abs() > 1e-3)
        .map(|(stat, before, after)| StatChange { stat, before, after }).collect()
}

/// The inventory as it stood before the last purchase or sale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Undo {
    items: [u8; INVENTORY_SLOTS],
    item_cds: [f32; INVENTORY_SLOTS],
    flasks: u8,
    mana_vials: u8,
    beacons: u8,
    elixir: Option<ItemEffect>,
    elixir_left: f32,
    /// Gold to hand back; negative after a sale.
    refund: i32,
}

/// What a recommended build tells a beginner: the opening purchase, the
/// items to finish in order, and what to swap in against a given enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    pub start: usize,
    pub flasks: u8,
    /// First, second and third item, then the fourth and fifth.
    pub core: [usize; 5],
    pub boots: usize,
    pub situational: &'static [(usize, &'static str)],
}
impl Build {
    /// The order the finished pieces are bought in: light boots after the
    /// first parts, their upgrade after the second item.
    pub fn order(&self) -> [usize; 7] {
        [TRAIL_BOOTS, self.core[0], self.core[1], self.boots, self.core[2], self.core[3],
            self.core[4]]
    }
}
/// The build the shop recommends and bots follow: by class and seat, with
/// a page of its own for the champions whose kit asks for one.
pub fn recommended_build(champion: usize, position: Option<usize>) -> Build {
    let class = CHAMPION_STATS[champion % CHAMPIONS.len()].class;
    let roamer = position == Some(3);
    let build = match class {
        Class::Frontline => Build { start: HEARTWOOD, flasks: 2,
            core: [HEARTOAK_CORE, GLACIER_AEGIS, TITANS_HEARTH, SPELLBREAK_SHROUD,
                BRAMBLE_CROWN],
            boots: GUARD_SKATES,
            situational: &[(SPELLBREAK_SHROUD, "They cast more than they swing"),
                (BRAMBLE_CROWN, "Their Carry hits too hard"),
                (WIND_CHARM, "Your team needs an opener")] },
        Class::Skirmisher => Build { start: WHETSTONE,
            flasks: 2,
            core: [CLEAVEHAMMER, LEECH_FANG, THORNPIERCER, STONEHIDE_PLATE, SHATTERFANG],
            boots: GUARD_SKATES,
            situational: &[(SHATTERFANG, "They stack heavy shields"),
                (FROSTBREAK_EDGE, "They chain control"),
                (ICEBREAKER, "You are ahead: end it")] },
        Class::Assassin => Build { start: WHETSTONE,
            flasks: if roamer { 3 } else { 2 },
            core: [NIGHT_EDGE, SHATTERFANG, SPELLBREAK_SHROUD, LEECH_FANG, POCKET_EMBER],
            boots: FLEET_SKATES,
            situational: &[(BITTERROOT, "They have a healer"),
                (FROSTBREAK_EDGE, "They chain control"),
                (ICEBREAKER, "You are ahead: end it")] },
        Class::Carry => Build { start: WHETSTONE, flasks: 2,
            core: [GALE_BOW, TEMPEST_QUIVER, THORNPIERCER, SHATTERFANG, FROSTBREAK_EDGE],
            boots: STRIKER_SKATES,
            situational: &[(LEECH_FANG, "You keep getting poked"),
                (SHATTERFANG, "They stack heavy shields"),
                (FROSTBREAK_EDGE, "They chain control")] },
        Class::Caster => Build { start: GLOWSHARD, flasks: 2,
            core: [STAR_CORE, VOID_NEEDLE, FROST_LENS, CINDER_CENSER, CHRONO_LOCKET],
            boots: FLEET_SKATES,
            situational: &[(AMBER_SHELL, "They keep diving you"),
                (CINDER_CENSER, "Fights drag on long"),
                (BITTERROOT, "They have a healer")] },
        Class::Control => Build { start: GLOWSHARD, flasks: 2,
            core: [FROST_LENS, RESONANCE_ROD, ECHO_BELL, SPELLBREAK_SHROUD, STAR_CORE],
            boots: GUARD_SKATES,
            situational: &[(AMBER_SHELL, "They keep diving you"),
                (STONEHIDE_PLATE, "Their Carry is ahead"),
                (BITTERROOT, "They have a healer")] },
        Class::Support => Build {
            start: if position.is_none_or(|seat| seat == 2) { SHARING_CHARM } else { GLOWSHARD },
            flasks: if position.is_none_or(|seat| seat == 2) { 3 } else { 2 },
            core: [HARMONY_FLUTE, SUNBELL_LANTERN, BONDING_RIBBON, GENTLE_CHIME, WARDENS_BANNER],
            boots: FLEET_SKATES,
            situational: &[(AMBER_SHELL, "You are the one being dived"),
                (BITTERROOT, "They have a healer"),
                (WIND_CHARM, "Your team needs speed")] },
    };
    let support_seat = position.is_none_or(|seat| seat == 2);
    let champ = champion % CHAMPIONS.len();
    let build = match champ {
        2 => Build { boots: CHRONO_SKATES,
            core: [ECHO_BELL, QUICKENING_GLASS, STAR_CORE, RESONANCE_ROD, VOID_NEEDLE],
            ..build },
        3 => Build { core: [HEARTOAK_CORE, POCKET_EMBER, GLACIER_AEGIS, BRAMBLE_CROWN,
            SPELLBREAK_SHROUD], ..build },
        4 => Build { core: [GENTLE_CHIME, RALLY_HORN, HARMONY_FLUTE, SUNBELL_LANTERN,
            WARDENS_BANNER], ..build },
        6 => Build { core: [FROST_LENS, AMBER_SHELL, RESONANCE_ROD, ECHO_BELL, STAR_CORE],
            ..build },
        8 => Build { boots: GUARD_SKATES,
            core: [HARMONY_FLUTE, GENTLE_CHIME, WIND_CHARM, RALLY_HORN, BONDING_RIBBON],
            ..build },
        9 => Build { core: [FROST_LENS, QUICKENING_GLASS, CINDER_CENSER, STAR_CORE, VOID_NEEDLE],
            ..build },
        FLINTFINCH => Build { boots: GUARD_SKATES,
            core: [GALE_BOW, ICEBREAKER, TEMPEST_QUIVER, THORNPIERCER, LEECH_FANG], ..build },
        HOOKBILL => Build { start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [SUNBELL_LANTERN, HARMONY_FLUTE, FROST_LENS, WARDENS_BANNER,
                HEARTOAK_CORE],
            situational: &[(HEARTOAK_CORE, "You are the only front line"),
                (SPELLBREAK_SHROUD, "They cast more than they swing"),
                (POCKET_EMBER, "You fall too fast")], ..build },
        SLEETJAW => Build {
            core: [NIGHT_EDGE, SHATTERFANG, FROSTBREAK_EDGE, LEECH_FANG, STONEHIDE_PLATE],
            ..build },
        DUSKQUILL => Build {
            core: [NIGHT_EDGE, SHATTERFANG, FROSTBREAK_EDGE, THORNPIERCER, LEECH_FANG],
            ..build },
        VOLTRAM => Build {
            start: GLOWSHARD,
            flasks: 2,
            boots: CHRONO_SKATES,
            core: [RESONANCE_ROD, CINDER_CENSER, FROST_LENS, STAR_CORE, VOID_NEEDLE],
            ..build },
        GLIMMERBELL => Build { boots: CHRONO_SKATES,
            core: [SUNBELL_LANTERN, HARMONY_FLUTE, GENTLE_CHIME, BONDING_RIBBON, WARDENS_BANNER],
            ..build },
        CINDERCLAW => Build {
            core: [CLEAVEHAMMER, BRAMBLE_CROWN, LEECH_FANG, SPELLBREAK_SHROUD, SHATTERFANG],
            ..build },
        TINKERTUSK => Build {
            core: [TEMPEST_QUIVER, GALE_BOW, SHATTERFANG, THORNPIERCER, FROSTBREAK_EDGE],
            ..build },
        MIRETOAD => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [GLACIER_AEGIS, TITANS_HEARTH, HEARTOAK_CORE, WARDENS_BANNER, BRAMBLE_CROWN],
            ..build },
        STARWEAVER => Build {
            core: [RESONANCE_ROD, CHRONO_LOCKET, FROST_LENS, STAR_CORE, VOID_NEEDLE],
            ..build },
        KESTREL => Build {
            core: [SHATTERFANG, TEMPEST_QUIVER, GALE_BOW, THORNPIERCER, FROSTBREAK_EDGE],
            ..build },
        RUMBLEHORN => Build {
            core: [CLEAVEHAMMER, SHATTERFANG, GLACIER_AEGIS, STONEHIDE_PLATE, LEECH_FANG],
            ..build },
        SOOTWHISKER => Build {
            core: [CINDER_CENSER, BITTERROOT, FROST_LENS, VOID_NEEDLE, STAR_CORE],
            ..build },
        BOREALIS => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [WIND_CHARM, BONDING_RIBBON, GLACIER_AEGIS, WARDENS_BANNER, HEARTOAK_CORE],
            ..build },
        NIGHTLYNX => Build {
            core: [NIGHT_EDGE, SHATTERFANG, FROSTBREAK_EDGE, LEECH_FANG, ICEBREAKER],
            ..build },
        IRONPAW => Build {
            start: HEARTWOOD,
            flasks: 2,
            core: [FROST_LENS, GLACIER_AEGIS, TITANS_HEARTH, HEARTOAK_CORE, STONEHIDE_PLATE],
            ..build },
        RIMEBULL => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [WIND_CHARM, GLACIER_AEGIS, WARDENS_BANNER, HEARTOAK_CORE, BRAMBLE_CROWN],
            ..build },
        GRITFANG => Build {
            start: HEARTWOOD,
            flasks: 2,
            core: [CLEAVEHAMMER, GLACIER_AEGIS, LEECH_FANG, HEARTOAK_CORE, STONEHIDE_PLATE],
            ..build },
        CRAGBEAVER => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [WIND_CHARM, GLACIER_AEGIS, WARDENS_BANNER, HEARTOAK_CORE, BRAMBLE_CROWN],
            ..build },
        VESPERWING => Build {
            start: GLOWSHARD,
            flasks: if roamer { 3 } else { 2 },
            core: [FROST_LENS, STAR_CORE, RESONANCE_ROD, VOID_NEEDLE, CHRONO_LOCKET],
            ..build },
        KETTLESHELL => Build {
            core: [CLEAVEHAMMER, LEECH_FANG, GLACIER_AEGIS, SHATTERFANG, FROSTBREAK_EDGE],
            ..build },
        SNAPJAWS => Build {
            core: [CLEAVEHAMMER, GALE_BOW, LEECH_FANG, SHATTERFANG, FROSTBREAK_EDGE],
            ..build },
        HONEYGRIT => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [HEARTOAK_CORE, TITANS_HEARTH, GLACIER_AEGIS, BRAMBLE_CROWN, SPELLBREAK_SHROUD],
            ..build },
        QUILLSTRIDE => Build {
            core: [CLEAVEHAMMER, NIGHT_EDGE, LEECH_FANG, FROSTBREAK_EDGE, STONEHIDE_PLATE],
            ..build },
        GLASSVEIL => Build {
            core: [NIGHT_EDGE, ECHO_BELL, SHATTERFANG, FROST_LENS, FROSTBREAK_EDGE],
            ..build },
        ECHOJAY => Build {
            start: GLOWSHARD,
            flasks: if roamer { 3 } else { 2 },
            core: [ECHO_BELL, STAR_CORE, VOID_NEEDLE, QUICKENING_GLASS, AMBER_SHELL],
            ..build },
        FLICKERFANG => Build {
            core: [NIGHT_EDGE, SHATTERFANG, FROSTBREAK_EDGE, THORNPIERCER, LEECH_FANG],
            ..build },
        SOOTBARREL => Build {
            core: [TEMPEST_QUIVER, GALE_BOW, SHATTERFANG, THORNPIERCER, LEECH_FANG],
            ..build },
        GOSSAMER => Build {
            core: [FROST_LENS, RESONANCE_ROD, CHRONO_LOCKET, STAR_CORE, VOID_NEEDLE],
            ..build },
        LOOMMOTH => Build { boots: CHRONO_SKATES,
            core: [STAR_CORE, ECHO_BELL, QUICKENING_GLASS, VOID_NEEDLE, CHRONO_LOCKET],
            ..build },
        CLOCKOWL => Build { boots: CHRONO_SKATES,
            core: [ECHO_BELL, CINDER_CENSER, VOID_NEEDLE, STAR_CORE, CHRONO_LOCKET],
            ..build },
        SPITJET => Build {
            core: [TEMPEST_QUIVER, GALE_BOW, THORNPIERCER, FROSTBREAK_EDGE, LEECH_FANG],
            ..build },
        PEBBLEPOP => Build {
            core: [GALE_BOW, TEMPEST_QUIVER, SHATTERFANG, THORNPIERCER, FROSTBREAK_EDGE],
            ..build },
        SNAPCLAW => Build {
            core: [TEMPEST_QUIVER, ECHO_BELL, GALE_BOW, VOID_NEEDLE, STAR_CORE],
            ..build },
        PUFFGUARD => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [GLACIER_AEGIS, TITANS_HEARTH, FROST_LENS, HEARTOAK_CORE, BRAMBLE_CROWN],
            ..build },
        BUNKERCRAB => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [HEARTOAK_CORE, STONEHIDE_PLATE, TITANS_HEARTH, GLACIER_AEGIS, BRAMBLE_CROWN],
            ..build },
        TUSKRAM => Build {
            start: if support_seat { SHARING_CHARM } else { HEARTWOOD },
            flasks: if support_seat { 3 } else { 2 },
            core: [TITANS_HEARTH, GLACIER_AEGIS, HEARTOAK_CORE, CLEAVEHAMMER, BRAMBLE_CROWN],
            ..build },
        CHINCHIME => Build {
            core: [SUNBELL_LANTERN, HARMONY_FLUTE, GENTLE_CHIME, BONDING_RIBBON, WARDENS_BANNER],
            ..build },
        AXLBLOOM => Build { boots: CHRONO_SKATES,
            core: [HARMONY_FLUTE, GENTLE_CHIME, BONDING_RIBBON, SUNBELL_LANTERN, RALLY_HORN],
            ..build },
        QUIRKYBILL => Build {
            start: if support_seat { SHARING_CHARM } else { GLOWSHARD },
            flasks: if support_seat { 3 } else { 2 },
            core: [RESONANCE_ROD, FROST_LENS, CINDER_CENSER, SPELLBREAK_SHROUD, STAR_CORE],
            ..build },
        _ => build,
    };
    // Role-tailored flex builds so every champion thrives in both of their roles.
    let build = match (champ, position) {
        // Enchanter Supports flexing Mid -> AP waveclear & spellblade burst build
        (4 | 8 | GLIMMERBELL | CHINCHIME | AXLBLOOM, Some(4)) => Build {
            start: GLOWSHARD,
            flasks: 2,
            boots: CHRONO_SKATES,
            core: [CINDER_CENSER, ECHO_BELL, FROST_LENS, STAR_CORE, VOID_NEEDLE],
            situational: &[(AMBER_SHELL, "They keep diving you"),
                (BITTERROOT, "They have a healer"),
                (GENTLE_CHIME, "Your team needs healing")],
        },
        // Control Mages flexing Support -> Control Support aura/heal build
        (6 | 9 | GOSSAMER | QUIRKYBILL, Some(2)) => Build {
            start: SHARING_CHARM,
            flasks: 3,
            boots: CHRONO_SKATES,
            core: [FROST_LENS, HARMONY_FLUTE, RESONANCE_ROD, SUNBELL_LANTERN, WARDENS_BANNER],
            situational: &[(AMBER_SHELL, "They keep diving you"),
                (BITTERROOT, "They have a healer"),
                (WIND_CHARM, "Your team needs speed")],
        },
        // Ranged Hookbill flexing Mid -> Battlemage AP/bruiser pick & waveclear
        (HOOKBILL, Some(4)) => Build {
            start: GLOWSHARD,
            flasks: 2,
            boots: CHRONO_SKATES,
            core: [CINDER_CENSER, RESONANCE_ROD, FROST_LENS, STAR_CORE, HEARTOAK_CORE],
            ..build
        },
        // Physical Tank Supports flexing Top -> Cleavehammer solo-lane bruiser tank
        (HOOKBILL, Some(0)) => Build {
            start: HEARTWOOD,
            flasks: 2,
            boots: GUARD_SKATES,
            core: [CLEAVEHAMMER, GLACIER_AEGIS, HEARTOAK_CORE, BRAMBLE_CROWN, TITANS_HEARTH],
            ..build
        },
        // Magic Tank Supports flexing Top -> AP-tank waveclear & sustain
        (MIRETOAD | BOREALIS, Some(0)) => Build {
            start: HEARTWOOD,
            flasks: 2,
            boots: GUARD_SKATES,
            core: [FROST_LENS, CINDER_CENSER, GLACIER_AEGIS, HEARTOAK_CORE, TITANS_HEARTH],
            ..build
        },
        // Top Frontlines flexing Support -> Support peel & team shield build
        (3 | CRAGBEAVER | HONEYGRIT | PUFFGUARD | BUNKERCRAB, Some(2)) => Build {
            start: SHARING_CHARM,
            flasks: 3,
            boots: GUARD_SKATES,
            core: [TITANS_HEARTH, BONDING_RIBBON, WARDENS_BANNER, GLACIER_AEGIS, HEARTOAK_CORE],
            ..build
        },
        // Duskquill flexing Bottom Carry -> Marksman attack-speed & quill carry
        (DUSKQUILL, Some(1)) => Build {
            start: WHETSTONE,
            flasks: 2,
            boots: STRIKER_SKATES,
            core: [GALE_BOW, TEMPEST_QUIVER, THORNPIERCER, FROSTBREAK_EDGE, LEECH_FANG],
            ..build
        },
        // Flintfinch flexing Top -> Ranged bruiser kite & sustain
        (FLINTFINCH, Some(0)) => Build {
            start: WHETSTONE,
            flasks: 2,
            boots: GUARD_SKATES,
            core: [LEECH_FANG, GALE_BOW, FROSTBREAK_EDGE, THORNPIERCER, ICEBREAKER],
            ..build
        },
        // Marksmen flexing Mid -> Solo-lane burst + CC cleanse safety
        (5 | TINKERTUSK | SPITJET, Some(4)) => Build {
            start: WHETSTONE,
            flasks: 2,
            boots: STRIKER_SKATES,
            core: [TEMPEST_QUIVER, FROSTBREAK_EDGE, GALE_BOW, THORNPIERCER, LEECH_FANG],
            ..build
        },
        // Cinderfox flexing Bottom Carry -> sustained waveclear + spellblade APC
        (0, Some(1)) => Build {
            start: GLOWSHARD,
            flasks: 2,
            boots: CHRONO_SKATES,
            core: [CINDER_CENSER, ECHO_BELL, VOID_NEEDLE, STAR_CORE, CHRONO_LOCKET],
            ..build
        },
        // Roamer Assassins flexing Top -> Cleave waveclear + burst & sustain
        (SLEETJAW | FLICKERFANG, Some(0)) => Build {
            start: WHETSTONE,
            flasks: 2,
            boots: GUARD_SKATES,
            core: [CLEAVEHAMMER, NIGHT_EDGE, LEECH_FANG, FROSTBREAK_EDGE, STONEHIDE_PLATE],
            ..build
        },
        _ => build,
    };
    // The Roamer seat lives on the camps, whatever its class.
    if roamer { Build { start: TRAIL_KNIFE, flasks: 3, ..build } } else { build }
}

/// The item a champion is working toward and what one press buys now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextStep {
    pub goal: usize,
    /// None while nothing on the way to the goal can be paid for.
    pub buy: Option<usize>,
}
/// The goal of `next_purchase`: the pinned item until it is held, the start
/// item while the bag holds nothing but flasks, then the first step of the
/// build's order the bag does not cover.
pub fn build_goal(build: &Build, start: usize, pinned: Option<usize>,
    held: &[u8; INVENTORY_SLOTS]) -> Option<usize> {
    goal_in(&build.order(), start, pinned, held)
}
/// `build_goal` for any buying order, such as one a player chose.
pub fn goal_in(order: &[usize], start: usize, pinned: Option<usize>,
    held: &[u8; INVENTORY_SLOTS]) -> Option<usize> {
    if let Some(pin) = pinned.filter(|pin| !holds(held, *pin)) { return Some(pin); }
    if held.iter().all(|id| *id == 0 || usize::from(*id) == FLASK + 1) { return Some(start); }
    order.iter().copied().find(|item| *item < ITEMS.len() && !covers(held, *item))
}
/// The goal and the next purchase toward it. A Flask is offered when
/// nothing else can be paid for, to a champion with fewer than two flasks
/// and fewer than two finished items.
pub fn next_step(build: &Build, start: usize, pinned: Option<usize>,
    held: &[u8; INVENTORY_SLOTS], flasks: u8, gold: u32) -> Option<NextStep> {
    next_step_in(&build.order(), start, pinned, held, flasks, gold)
}
/// `next_step` for any buying order.
pub fn next_step_in(order: &[usize], start: usize, pinned: Option<usize>,
    held: &[u8; INVENTORY_SLOTS], flasks: u8, gold: u32) -> Option<NextStep> {
    let goal = goal_in(order, start, pinned, held);
    let buy = goal.and_then(|goal| next_purchase(goal, held, gold));
    if buy.is_none() && flasks < 2 && finished_count(held) < 2
        && buy_block(FLASK, held, flasks, gold, false).is_none() {
        return Some(NextStep { goal: goal.unwrap_or(FLASK), buy: Some(FLASK) });
    }
    goal.map(|goal| NextStep { goal, buy })
}

/// One sentence and recommended counter item id for a champion who just went down,
/// from what hurt it and what it holds. Nothing when no item would have changed much.
pub fn recap_advice_with_item(physical: f32, magic: f32, healed_enemy: bool,
    held: &[u8; INVENTORY_SLOTS]) -> Option<(usize, &'static str)> {
    let total = physical + magic;
    if total <= 0.0 { return None; }
    let has = |item: usize| holds(held, item);
    if magic / total >= 0.6 && !has(SPELLBREAK_SHROUD) && !has(SPIRIT_MANTLE) {
        Some((SPIRIT_MANTLE, "Most of that was magic damage. A Spirit Mantle builds into Resist."))
    } else if physical / total >= 0.6 && !has(STONEHIDE_PLATE) && !has(BULWARK_PLATE) {
        Some((BULWARK_PLATE, "Most of that was physical damage. A Bulwark Plate builds into Armor."))
    } else if healed_enemy && !has(BITTERROOT) {
        Some((BITTERROOT, "They kept healing through it. Bitterroot weakens healing."))
    } else {
        None
    }
}

/// One sentence for a champion who just went down, from what hurt it and
/// what it holds. Nothing when no item would have changed much.
pub fn recap_advice(physical: f32, magic: f32, healed_enemy: bool,
    held: &[u8; INVENTORY_SLOTS]) -> Option<&'static str> {
    recap_advice_with_item(physical, magic, healed_enemy, held).map(|(_, text)| text)
}

impl Fighter {
    pub(super) fn has_item(&self, effect: ItemEffect) -> bool {
        held_effect(&self.items, effect)
    }
    pub(super) fn has_item_class(&self, effect: ItemEffect, class: &str) -> bool {
        held_effect_class(&self.items, effect, class)
    }
    /// Gold that counts toward the total a champion has earned.
    pub(super) fn earn(&mut self, gold: u16) {
        self.gold = self.gold.saturating_add(gold);
        self.earned += u32::from(gold);
    }
    /// Refits the stats to the inventory and active elixir. Health gained by a
    /// purchase is added to current health, as a level's is.
    pub(super) fn refit(&mut self) {
        let before = self.stats();
        let mut bonus = inventory_bonus(&self.items);
        if let Some(elixir) = self.elixir.filter(|_| self.elixir_left > 0.0) {
            bonus.add(&elixir.elixir_bonus());
        }
        self.bonus = bonus;
        let after = self.stats();
        if self.respawn <= 0.0 && self.hp > 0.0 {
            self.hp = (self.hp + (after.health - before.health).max(0.0)).min(after.health);
        }
        self.mana = (self.mana + (after.mana - before.mana).max(0.0)).min(after.mana);
        if !self.has_item(ItemEffect::Veil) { self.veil = 0.0; }
    }
    pub(super) fn has_boots(&self) -> bool {
        self.items
            .iter()
            .any(|&slot| slot > 0 && ITEMS[usize::from(slot) - 1].is_boots())
    }
    pub(super) fn active_cd(&self) -> f32 {
        (0..INVENTORY_SLOTS)
            .filter(|&s| self.items[s] > 0 && ITEMS[usize::from(self.items[s]) - 1].active())
            .map(|s| self.item_cds[s])
            .fold(0.0_f32, |acc, cd| if acc <= 0.0 { cd } else { acc.min(cd) })
    }
    fn veil_size(&self) -> f32 {
        VEIL_BASE + VEIL_PER_LEVEL * f32::from(self.level)
    }
    /// Puts items straight into the first free slots: the opening purchase
    /// and staged matches.
    pub(super) fn grant(&mut self, items: &[usize]) {
        for &item in items {
            if ITEMS[item].elixir() {
                self.elixir = ITEMS[item].effect;
                self.elixir_left = ELIXIR_SECONDS;
            } else if item == FLASK && holds(&self.items, FLASK) {
                self.flasks = (self.flasks + 1).min(FLASK_STACK);
            } else if item == MANA_VIAL && holds(&self.items, MANA_VIAL) {
                self.mana_vials = (self.mana_vials + 1).min(FLASK_STACK);
            } else if let Some(slot) = self.items.iter().position(|slot| *slot == 0) {
                self.items[slot] = item as u8 + 1;
                if item == FLASK { self.flasks = 1; }
                if item == MANA_VIAL { self.mana_vials = 1; }
            }
        }
        self.refit();
        if self.has_item(ItemEffect::Veil) { self.veil = self.veil_size(); }
    }
}

impl PetArena {
    fn can_shop(&self, index: usize) -> bool {
        let p = &self.players[index];
        // A person shops from the moment they confirm a champion.
        self.kind == 1 && (self.time >= DRAFT || !p.is_bot) && p.selected && !p.busy
            && (p.respawn > 0.0 || self.layout().at_hut(p.team, p.runner.x, p.runner.z)
                || self.time < DRAFT + OPENING_SHOP)
    }
    pub(super) fn shop_open(&self, index: usize) -> bool {
        self.can_shop(index)
    }
    fn team_has_charm(&self, index: usize) -> bool {
        let team = self.players[index].team;
        self.players.iter().enumerate().any(|(other, p)| other != index && p.team == team
            && holds(&p.items, SHARING_CHARM))
    }
    pub(super) fn buy_block_for(&self, index: usize, item: usize) -> Option<BuyBlock> {
        let p = &self.players[index];
        buy_block_with_beacons(
            item,
            &p.items,
            p.flasks,
            p.mana_vials,
            p.beacon_charges,
            u32::from(p.gold),
            self.team_has_charm(index),
        )
    }
    /// Buys an item at the fountain. Held parts are used up and come off
    /// the price.
    pub(super) fn buy(&mut self, index: usize, item: usize, events: &mut Vec<Value>) -> bool {
        if item >= ITEMS.len() || !self.can_shop(index) || self.buy_block_for(index, item).is_some() {
            return false;
        }
        let p = &mut self.players[index];
        let plan = purchase_plan(item, &p.items);
        p.undo = Some(Undo {
            items: p.items,
            item_cds: p.item_cds,
            flasks: p.flasks,
            mana_vials: p.mana_vials,
            beacons: p.beacon_charges,
            elixir: p.elixir,
            elixir_left: p.elixir_left,
            refund: i32::from(plan.cost),
        });
        let consumed_elixir = ITEMS[item].elixir();
        if consumed_elixir {
            p.elixir = ITEMS[item].effect;
            p.elixir_left = ELIXIR_SECONDS;
        } else if item == FLASK && holds(&p.items, FLASK) {
            p.flasks += 1;
        } else if item == MANA_VIAL && holds(&p.items, MANA_VIAL) {
            p.mana_vials += 1;
        } else if item == SIGHT_BEACON && holds(&p.items, SIGHT_BEACON) {
            p.beacon_charges = (p.beacon_charges + 1).min(BEACON_STACK);
        } else {
            for &slot in &plan.consumed { p.items[slot] = 0; }
            let Some(slot) = preferred_slot(item, &p.items) else { return false };
            p.items[slot] = item as u8 + 1;
            if item == FLASK { p.flasks = 1; }
            if item == MANA_VIAL { p.mana_vials = 1; }
            if item == SIGHT_BEACON { p.beacon_charges = (p.beacon_charges + 1).min(BEACON_STACK).max(1); }
        }
        p.gold -= plan.cost;
        p.shopped = true;
        p.refit();
        if ITEMS[item].effect == Some(ItemEffect::Veil) { p.veil = p.veil_size(); }
        if ITEMS[item].tier == ItemTier::Finished {
            let at = self.time - DRAFT;
            self.players[index].finished_at.push(at);
        }
        let p = &self.players[index];
        events.push(json!({"kind":"crownfall_buy","seat":p.seat,"item":item + 1,
            "cost":plan.cost,"gold":p.gold}));
        if consumed_elixir {
            events.push(json!({"kind":"crownfall_item","seat":p.seat,"item":item + 1,
                "x":p.runner.x,"z":p.runner.z}));
        }
        true
    }
    /// Sells what is in a slot; one flask, mana vial, or sight beacon at a time.
    pub(super) fn sell(&mut self, index: usize, slot: usize, events: &mut Vec<Value>) -> bool {
        if slot >= INVENTORY_SLOTS || !self.can_shop(index) || self.players[index].items[slot] == 0 {
            return false;
        }
        let p = &mut self.players[index];
        let item = usize::from(p.items[slot]) - 1;
        let gold = ITEMS[item].sells_for();
        p.undo = Some(Undo {
            items: p.items,
            item_cds: p.item_cds,
            flasks: p.flasks,
            mana_vials: p.mana_vials,
            beacons: p.beacon_charges,
            elixir: p.elixir,
            elixir_left: p.elixir_left,
            refund: -i32::from(gold),
        });
        if item == FLASK && p.flasks > 1 {
            p.flasks -= 1;
        } else if item == MANA_VIAL && p.mana_vials > 1 {
            p.mana_vials -= 1;
        } else if item == SIGHT_BEACON && p.beacon_charges > 1 {
            p.beacon_charges -= 1;
        } else {
            p.items[slot] = 0;
            if item == FLASK { p.flasks = 0; }
            if item == MANA_VIAL { p.mana_vials = 0; }
            if item == SIGHT_BEACON { p.beacon_charges = 0; }
        }
        p.gold = p.gold.saturating_add(gold);
        p.refit();
        events.push(json!({"kind":"crownfall_sell","seat":p.seat,"item":item + 1,
            "gold":p.gold,"refund":gold}));
        true
    }
    /// Takes back the last purchase or sale for the full amount.
    pub(super) fn undo(&mut self, index: usize, events: &mut Vec<Value>) -> bool {
        if !self.can_shop(index) { return false; }
        let p = &mut self.players[index];
        let Some(undo) = p.undo.take() else { return false };
        let finished = finished_count(&p.items);
        p.items = undo.items;
        p.item_cds = undo.item_cds;
        p.flasks = undo.flasks;
        p.mana_vials = undo.mana_vials;
        p.beacon_charges = undo.beacons;
        p.elixir = undo.elixir;
        p.elixir_left = undo.elixir_left;
        p.gold = (i32::from(p.gold) + undo.refund).clamp(0, i32::from(u16::MAX)) as u16;
        p.refit();
        if finished_count(&p.items) < finished { p.finished_at.pop(); }
        events.push(json!({"kind":"crownfall_undo","seat":p.seat,"gold":p.gold}));
        true
    }
    pub(super) fn swap_slots(&mut self, index: usize, from: usize, to: usize) {
        if from >= INVENTORY_SLOTS || to >= INVENTORY_SLOTS { return; }
        let p = &mut self.players[index];
        p.items.swap(from, to);
        p.item_cds.swap(from, to);
        if let Some(undo) = &mut p.undo {
            undo.items.swap(from, to);
            undo.item_cds.swap(from, to);
        }
    }
    /// Triggers whatever usable item sits in `slot` (0..INVENTORY_SLOTS): a Renewal Flask,
    /// a Mana Vial, a Sight Beacon, or an active item.
    pub(super) fn use_slot(
        &mut self,
        index: usize,
        slot: usize,
        yaw: f32,
        reach: f32,
        events: &mut Vec<Value>,
    ) -> bool {
        if slot >= INVENTORY_SLOTS { return false; }
        let raw = self.players[index].items[slot];
        if raw == 0 { return false; }
        let item = usize::from(raw) - 1;
        if item == FLASK {
            self.use_flask(index, events)
        } else if item == MANA_VIAL {
            self.use_mana_vial(index, events)
        } else if item == SIGHT_BEACON {
            let p = &self.players[index];
            let aim = if yaw.is_finite() { yaw } else { p.facing };
            let dist = if reach > 0.1 { reach.min(BEACON_REACH) } else { BEACON_REACH * 0.65 };
            let x = p.runner.x + aim.sin() * dist;
            let z = p.runner.z + aim.cos() * dist;
            self.place_beacon(index, x, z, events)
        } else if ITEMS[item].active() {
            self.use_active_slot(index, slot, yaw, reach, events)
        } else {
            false
        }
    }
    /// Legacy active trigger: fires the first ready active item in the bag.
    pub(super) fn use_active(&mut self, index: usize, events: &mut Vec<Value>) -> bool {
        let p = &self.players[index];
        let Some(slot) = (0..INVENTORY_SLOTS).find(|&s| {
            let raw = p.items[s];
            raw > 0 && ITEMS[usize::from(raw) - 1].active() && p.item_cds[s] <= 0.0
        }) else {
            return false;
        };
        let yaw = p.facing;
        self.use_active_slot(index, slot, yaw, 0.0, events)
    }
    /// Fires the active item held in `slot` with its own per-slot cooldown.
    pub(super) fn use_active_slot(
        &mut self,
        index: usize,
        slot: usize,
        yaw: f32,
        reach: f32,
        events: &mut Vec<Value>,
    ) -> bool {
        if slot >= INVENTORY_SLOTS { return false; }
        let p = &self.players[index];
        let raw = p.items[slot];
        if raw == 0 { return false; }
        let item = usize::from(raw) - 1;
        if !ITEMS[item].active() { return false; }
        let effect = ITEMS[item].effect;
        let blocked_cc = match effect {
            Some(ItemEffect::Frostbreak) => p.effects.has(EffectKind::Stasis),
            Some(ItemEffect::GaleStep) => p.effects.cannot_move(),
            _ => p.effects.held() > 0.0,
        };
        if self.time < DRAFT || !p.in_play() || p.item_cds[slot] > 0.0 || blocked_cc {
            return false;
        }
        let aim_yaw = if yaw.is_finite() { yaw } else { p.facing };
        let (team, at, seat) = (p.team, (p.runner.x, p.runner.z), p.seat);
        match effect {
            Some(ItemEffect::AmberShell) => {
                self.cancel_attack(index);
                let was_travel = self.players[index].kit.travel.is_some();
                let p = &mut self.players[index];
                p.kit.casting = None;
                p.kit.travel = None;
                p.kit.roost = 0.0;
                p.kit.spin_left = 0.0;
                p.kit.bellow_left = 0.0;
                p.recall = 0.0;
                p.effects.apply(Effect::new(EffectKind::Stasis, None, TAG_ITEM,
                    ITEM_STASIS, 0.0));
                if was_travel && self.time >= DRAFT {
                    let cur = (self.players[index].runner.x, self.players[index].runner.z);
                    let out = if self.layout().in_wall(cur.0, cur.1, 0.45) {
                        self.layout().walk_target(cur)
                    } else {
                        cur
                    };
                    let safe = self.paths.keep_out(out, out);
                    self.players[index].runner.x = safe.0;
                    self.players[index].runner.z = safe.1;
                }
            }
            Some(ItemEffect::WindCharm) => {
                for ally in self.players.iter_mut().filter(|ally| ally.team == team
                    && ally.in_play()
                    && (ally.runner.x - at.0).hypot(ally.runner.z - at.1) <= WIND_RANGE) {
                    ally.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_ITEM,
                        WIND_SECONDS, WIND_HASTE));
                }
            }
            Some(ItemEffect::ChronoLocket) => {
                let stats = self.players[index].stats();
                let p = &mut self.players[index];
                let missing = (stats.mana - p.mana).max(0.0);
                p.mana = (p.mana + missing * CHRONO_MANA_SHARE).min(stats.mana);
                for cd in &mut p.cooldown[..3] {
                    *cd = (*cd - CHRONO_CD_REDUCE).max(0.0);
                }
            }
            Some(ItemEffect::TitansHearth) => {
                let shield_amount = self.players[index].stats().health * BASTION_SHIELD_SHARE;
                for ally in self.champions_near(team, false, at, BASTION_RANGE) {
                    let added = self.support_shield(index, ally, shield_amount,
                        BASTION_SHIELD_SECONDS, TAG_ITEM);
                    if added > 0.0 {
                        let target = &self.players[ally];
                        events.push(json!({"kind":"pet_arena_support","seat":seat,
                            "target":target.seat,"effect":"bubble","healed":0.0,
                            "shielded":added,"x":target.runner.x,"z":target.runner.z}));
                    }
                }
                for enemy in self.champions_near(team, true, at, BASTION_RANGE) {
                    self.apply_control(enemy, Some(index), TAG_ITEM, Control {
                        kind: EffectKind::Slow, seconds: BASTION_SLOW_SECONDS,
                        strength: BASTION_SLOW,
                    }, (0.0, 0.0), events);
                }
            }
            Some(ItemEffect::SunbellLantern) => {
                self.add_zone(index, ZoneKind::Sunbell, at, SUNBELL_RADIUS, 0.0,
                    SUNBELL_SECONDS, 0.0);
            }
            Some(ItemEffect::Frostbreak) => {
                let was_knocked = self.players[index].effects.has(EffectKind::Knock);
                let p = &mut self.players[index];
                p.effects.remove(EffectKind::Stun);
                p.effects.remove(EffectKind::Knock);
                p.effects.remove(EffectKind::Root);
                p.effects.remove(EffectKind::Silence);
                p.effects.remove(EffectKind::Slow);
                p.effects.remove(EffectKind::Taunt);
                p.effects.apply(Effect::timed(EffectKind::Braced, FROSTBREAK_SECONDS));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_ITEM,
                    FROSTBREAK_SECONDS, FROSTBREAK_HASTE));
                if was_knocked {
                    p.runner.vx = 0.0;
                    p.runner.vz = 0.0;
                }
            }
            Some(ItemEffect::GaleStep) => {
                let dist = if reach > 0.5 { reach.min(GALE_STEP_DASH) } else { GALE_STEP_DASH };
                let landed = self.layout().dash_landing(at, aim_yaw, dist).unwrap_or(at);
                let safe = self.paths.keep_out(landed, at);
                let stats = self.players[index].stats();
                {
                    let p = &mut self.players[index];
                    p.runner.x = safe.0;
                    p.runner.z = safe.1;
                    p.facing = aim_yaw;
                    p.kit.travel = None;
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_ITEM,
                        GALE_STEP_SECONDS, GALE_STEP_HASTE));
                }
                let victim = self.champions_near(team, true, safe, GALE_STEP_RANGE)
                    .into_iter()
                    .min_by(|&a, &b| {
                        let pa = &self.players[a];
                        let pb = &self.players[b];
                        let da = (pa.runner.x - safe.0).hypot(pa.runner.z - safe.1);
                        let db = (pb.runner.x - safe.0).hypot(pb.runner.z - safe.1);
                        da.total_cmp(&db)
                    });
                if let Some(to) = victim {
                    let (raw, kind) = if ITEMS[item].class == "Spell" {
                        (GALE_STEP_BASE + GALE_STEP_SPELL * stats.spell, DamageType::Magic)
                    } else {
                        (GALE_STEP_BASE + GALE_STEP_ATTACK * stats.attack, DamageType::Physical)
                    };
                    self.proc_hit(index, to, raw, kind, item, events);
                }
            }
            Some(ItemEffect::MirrorAegis) => {
                let stats = self.players[index].stats();
                let shield = MIRROR_AEGIS_SHIELD_BASE + stats.health * MIRROR_AEGIS_SHIELD_HP;
                self.add_shield(index, shield, MIRROR_AEGIS_SECONDS, Some(seat), TAG_ITEM);
                let p = &mut self.players[index];
                p.deflect_left = p.deflect_left.max(MIRROR_AEGIS_SECONDS);
                p.effects.apply(Effect::timed(EffectKind::Braced, MIRROR_AEGIS_SECONDS));
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_ITEM,
                    MIRROR_AEGIS_SECONDS, MIRROR_AEGIS_HASTE));
            }
            Some(ItemEffect::RimeSiphon) => {
                let (ax, az) = direction(aim_yaw);
                let target = self.champions_near(team, true, at, RIME_SIPHON_RANGE)
                    .into_iter()
                    .min_by(|&a, &b| {
                        let score = |idx: usize| {
                            let enemy = &self.players[idx];
                            let dx = enemy.runner.x - at.0;
                            let dz = enemy.runner.z - at.1;
                            let d = dx.hypot(dz).max(0.01);
                            let dot = (dx * ax + dz * az) / d;
                            d * (1.25 - 0.5 * dot.max(0.0))
                        };
                        score(a).total_cmp(&score(b))
                    });
                let Some(to) = target else { return false };
                let stats = self.players[index].stats();
                let (raw, kind) = if ITEMS[item].class == "Spell" {
                    (RIME_SIPHON_BASE + RIME_SIPHON_SPELL * stats.spell, DamageType::Magic)
                } else {
                    (RIME_SIPHON_BASE + RIME_SIPHON_ATTACK * stats.attack, DamageType::Physical)
                };
                let mut hit = Hit::new(raw, kind, Origin::Champion(index), CAST_ITEM);
                hit.proc = true;
                let landed = self.deal_damage(to, hit, events);
                let dealt = landed.health + landed.shield;
                if !landed.blocked {
                    let victim = &self.players[to];
                    events.push(json!({"kind":"crownfall_item_proc","seat":seat,
                        "victim":victim.seat,"item":item + 1,"amount":dealt,
                        "x":victim.runner.x,"z":victim.runner.z}));
                }
                self.apply_control(to, Some(index), TAG_ITEM, Control {
                    kind: EffectKind::Slow,
                    seconds: RIME_SIPHON_SECONDS,
                    strength: RIME_SIPHON_SLOW,
                }, (0.0, 0.0), events);
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                    TAG_ITEM, RIME_SIPHON_SECONDS, RIME_SIPHON_HASTE));
                if dealt > 0.0 {
                    self.heal(index, dealt * RIME_SIPHON_HEAL);
                }
            }
            _ => return false,
        }
        let p = &mut self.players[index];
        p.item_cds[slot] = ITEMS[item].cooldown();
        p.undo = None;
        p.recall = 0.0;
        let end_at = (p.runner.x, p.runner.z);
        events.push(json!({"kind":"crownfall_item","seat":seat,"item":item + 1,
            "x":end_at.0,"z":end_at.1}));
        true
    }
    /// Drinks one Renewal Flask.
    pub(super) fn use_flask(&mut self, index: usize, events: &mut Vec<Value>) -> bool {
        let p = &mut self.players[index];
        if self.time < DRAFT || !p.in_play() || p.flasks == 0 || !holds(&p.items, FLASK)
            || p.effects.find(EffectKind::Mend, None, TAG_FLASK).is_some() {
            return false;
        }
        p.flasks -= 1;
        if p.flasks == 0 {
            for slot in &mut p.items { if usize::from(*slot) == FLASK + 1 { *slot = 0; } }
        }
        p.undo = None;
        p.effects.apply(Effect::new(EffectKind::Mend, None, TAG_FLASK, FLASK_SECONDS,
            FLASK_HEALTH / FLASK_SECONDS));
        events.push(json!({"kind":"crownfall_item","seat":p.seat,"item":FLASK + 1,
            "x":p.runner.x,"z":p.runner.z}));
        true
    }
    /// Drinks one Mana Vial.
    pub(super) fn use_mana_vial(&mut self, index: usize, events: &mut Vec<Value>) -> bool {
        let p = &mut self.players[index];
        if self.time < DRAFT || !p.in_play() || p.mana_vials == 0 || !holds(&p.items, MANA_VIAL)
            || p.mana_vial_left > 0.0 {
            return false;
        }
        p.mana_vials -= 1;
        if p.mana_vials == 0 {
            for slot in &mut p.items { if usize::from(*slot) == MANA_VIAL + 1 { *slot = 0; } }
        }
        p.undo = None;
        p.mana_vial_left = MANA_VIAL_SECONDS;
        events.push(json!({"kind":"crownfall_item","seat":p.seat,"item":MANA_VIAL + 1,
            "x":p.runner.x,"z":p.runner.z}));
        true
    }
    /// The share of a target's defence a champion's damage of a kind ignores.
    pub(super) fn item_pierce(&self, from: usize, kind: DamageType) -> f32 {
        let p = &self.players[from];
        let pierces = match kind {
            DamageType::Physical => p.has_item(ItemEffect::PierceArmor),
            DamageType::Magic => p.has_item(ItemEffect::PierceResist),
            DamageType::True => false,
        };
        if pierces { PIERCE_SHARE } else { 0.0 }
    }
    /// A Spellbreak Shroud's veil takes magic damage before anything else
    /// and returns what is left of the hit.
    pub(super) fn veil_absorb(&mut self, to: usize, amount: f32, kind: DamageType) -> f32 {
        let now = self.time;
        let p = &mut self.players[to];
        if kind != DamageType::Magic || !p.has_item(ItemEffect::Veil) { return amount; }
        p.veil_hurt_at = now;
        let taken = p.veil.min(amount);
        p.veil -= taken;
        amount - taken
    }
    /// A Pocket Ember fires by itself when its holder is brought low.
    pub(super) fn ember_check(&mut self, to: usize, events: &mut Vec<Value>) {
        let now = self.time;
        let p = &self.players[to];
        let health = p.stats().health;
        if !p.has_item(ItemEffect::Ember) || p.hp <= 0.0 || p.hp >= health * EMBER_BELOW
            || now < p.ember_at {
            return;
        }
        self.players[to].ember_at = now + EMBER_COOLDOWN;
        let added = self.add_shield(to, health * EMBER_SHARE, EMBER_SECONDS, None, TAG_ITEM);
        let p = &self.players[to];
        events.push(json!({"kind":"crownfall_item_proc","seat":p.seat,"item":POCKET_EMBER + 1,
            "amount":added,"x":p.runner.x,"z":p.runner.z}));
    }
    fn is_area(champion: usize, cast: u8) -> bool {
        cast < 4 && ability_spec(champion, usize::from(cast)).shape.area()
            || cast == CAST_PASSIVE
    }
    pub(super) fn proc_hit(&mut self, from: usize, to: usize, raw: f32, kind: DamageType, item: usize,
        events: &mut Vec<Value>) {
        let mut hit = Hit::new(raw, kind, Origin::Champion(from), CAST_ITEM);
        hit.proc = true;
        let landed = self.deal_damage(to, hit, events);
        if !landed.blocked {
            let p = &self.players[to];
            events.push(json!({"kind":"crownfall_item_proc","seat":self.players[from].seat,
                "victim":p.seat,"item":item + 1,"amount":landed.health + landed.shield,
                "x":p.runner.x,"z":p.runner.z}));
        }
    }
    /// Deals AoE item proc damage to awake enemy pets within `radius` (skips sleeping camps).
    pub(super) fn blast_awake_pets(&mut self, owner: usize, at: (f32, f32), radius: f32,
        damage: f32, events: &mut Vec<Value>) {
        let team = self.players[owner].team;
        for minion in 0..self.minions.len() {
            let m = &self.minions[minion];
            if m.team != team && m.hp > 0.0 && (m.x - at.0).hypot(m.z - at.1) < radius
                && m.camp.is_none_or(|(camp, _)| self.camps[usize::from(camp)].target.is_some()) {
                self.damage_pet(minion, damage, Some(owner), events);
            }
        }
    }
    /// The extra damage a basic attack carries from Third Shot and
    /// Echo, counted against the target it lands on.
    fn basic_bonus(&mut self, from: usize, lock: ShotLock) -> Vec<(f32, DamageType, usize)> {
        let now = self.time;
        let p = &mut self.players[from];
        let mut bonus = Vec::new();
        if p.has_item(ItemEffect::ThirdShot) {
            if p.third_shot.0 != Some(lock) { p.third_shot = (Some(lock), 0); }
            p.third_shot.1 += 1;
            if p.third_shot.1 >= 3 {
                p.third_shot.1 = 0;
                let item = if p.has_item_class(ItemEffect::ThirdShot, "Spell") {
                    GALE_BOW_AP
                } else {
                    GALE_BOW
                };
                bonus.push((
                    THIRD_SHOT_BASE + THIRD_SHOT_PER_LEVEL * f32::from(p.level),
                    DamageType::Magic,
                    item,
                ));
            }
        }
        if p.has_item(ItemEffect::Echo) && now <= p.echo_until {
            p.echo_until = 0.0;
            p.echo_ready_at = now + ECHO_COOLDOWN;
            let stats = p.stats();
            if p.has_item_class(ItemEffect::Echo, "Spell") {
                bonus.push((ECHO_BASE + ECHO_SPELL * stats.spell, DamageType::Magic, ECHO_BELL));
            } else {
                bonus.push((
                    ECHO_BASE + ECHO_ATTACK * stats.attack,
                    DamageType::Physical,
                    ECHO_BELL_AD,
                ));
            }
        }
        bonus
    }
    /// Casting an ability readies an Echo Bell and Tempest Quiver's Volley.
    pub(super) fn item_on_cast(&mut self, index: usize) {
        let now = self.time;
        let p = &mut self.players[index];
        if p.has_item(ItemEffect::Echo) && now >= p.echo_ready_at {
            p.echo_until = now + ECHO_WINDOW;
        }
        if p.has_item(ItemEffect::Volley) {
            p.kit.volley_charges = VOLLEY_CHARGES;
            p.kit.volley_left = VOLLEY_SECONDS;
        }
    }
    /// What a champion's items do after one of its hits lands on an enemy
    /// champion. `dealt` is what came off health and shields.
    pub(super) fn item_after_hit(&mut self, from: usize, to: usize, hit: Hit, dealt: f32,
        events: &mut Vec<Value>) {
        let now = self.time;
        let victim_seat = self.players[to].seat;
        let attacker_seat = self.players[from].seat;
        self.players[from].undo = None;
        let fresh = {
            let p = &mut self.players[from];
            let fresh = !p.struck.iter().any(|(seat, at)| *seat == victim_seat
                && now - at < AMBUSH_SECONDS);
            p.struck.retain(|(seat, _)| *seat != victim_seat);
            p.struck.push((victim_seat, now));
            fresh
        };
        let attacker = &self.players[from];
        let champion = attacker.champ;
        if attacker.has_item(ItemEffect::Wound) {
            self.players[to].effects.apply(Effect::new(EffectKind::Wound, Some(attacker_seat),
                TAG_ITEM, WOUND_SECONDS, 0.0));
        }
        if hit.kind == DamageType::Physical {
            let mut drain = if self.players[from].has_item_class(ItemEffect::Drain, "Attack") {
                if Self::is_area(champion, hit.cast) { DRAIN_AREA_SHARE } else { DRAIN_SHARE }
            } else {
                0.0
            };
            if self.players[from].elixir == Some(ItemEffect::ElixirFury)
                && self.players[from].elixir_left > 0.0
            {
                drain += if Self::is_area(champion, hit.cast) {
                    ELIXIR_FURY_DRAIN * 0.5
                } else {
                    ELIXIR_FURY_DRAIN
                };
            }
            if drain > 0.0 {
                self.heal(from, dealt * drain);
            }
        } else if hit.kind == DamageType::Magic
            && self.players[from].has_item_class(ItemEffect::Drain, "Spell")
        {
            let drain = if Self::is_area(champion, hit.cast) { DRAIN_AREA_SHARE } else { DRAIN_SHARE };
            self.heal(from, dealt * drain);
        }
        if hit.cast == CAST_BASIC && self.players[to].has_item(ItemEffect::Blunt) {
            self.players[from].effects.apply(Effect::new(EffectKind::Blunted, Some(victim_seat),
                TAG_ITEM, BLUNT_SECONDS, BLUNT_SHARE));
        }
        if hit.proc { return; }
        if hit.cast == CAST_BASIC && self.players[to].has_item(ItemEffect::Thorns)
            && self.players[to].hp > 0.0 {
            let reflected = (hit.raw * THORNS_SHARE).max(THORNS_MIN);
            self.proc_hit(to, from, reflected, DamageType::Magic, BRAMBLE_CROWN, events);
            self.players[from].effects.apply(Effect::new(EffectKind::Wound, Some(victim_seat),
                TAG_ITEM, WOUND_SECONDS, 0.0));
        }
        let sb_match = (hit.cast == CAST_BASIC && self.players[from].has_item(ItemEffect::Shieldbreak))
            || (hit.kind == DamageType::Physical
                && self.players[from].has_item_class(ItemEffect::Shieldbreak, "Attack"))
            || (hit.kind == DamageType::Magic
                && self.players[from].has_item_class(ItemEffect::Shieldbreak, "Spell"));
        if sb_match {
            self.players[to].effects.apply(Effect::new(EffectKind::Shred, Some(attacker_seat),
                TAG_ITEM, SHATTER_SHRED_SECONDS, SHATTER_SHRED));
        }
        if hit.cast < 4 && self.players[from].has_item(ItemEffect::Rime) {
            self.apply_control(to, Some(from), TAG_ITEM, Control { kind: EffectKind::Slow,
                seconds: RIME_SECONDS, strength: RIME_SLOW }, (0.0, 0.0), events);
        }
        if hit.cast < 4 && self.players[from].has_item(ItemEffect::Wildfire) {
            let stats = self.players[from].stats();
            let is_spell = self.players[from].has_item_class(ItemEffect::Wildfire, "Spell");
            let (burn_dps, burst, kind, proc_item) = if is_spell {
                (
                    WILDFIRE_BURN_BASE + WILDFIRE_BURN_SPELL * stats.spell,
                    WILDFIRE_BURST_BASE + WILDFIRE_BURST_SPELL * stats.spell,
                    DamageType::Magic,
                    CINDER_CENSER,
                )
            } else {
                (
                    WILDFIRE_BURN_BASE + WILDFIRE_BURN_ATTACK * stats.attack,
                    WILDFIRE_BURST_BASE + WILDFIRE_BURST_ATTACK * stats.attack,
                    DamageType::Physical,
                    CINDER_CENSER_AD,
                )
            };
            let burning = self.players[to].effects.find(EffectKind::Burn, Some(attacker_seat),
                TAG_ITEM).is_some();
            if burning && now >= self.players[from].wildfire_ready_at {
                self.players[from].wildfire_ready_at = now + WILDFIRE_COOLDOWN;
                let at = (self.players[to].runner.x, self.players[to].runner.z);
                let team = self.players[from].team;
                for victim in self.champions_near(team, true, at, WILDFIRE_BURST_RADIUS) {
                    self.proc_hit(from, victim, burst, kind, proc_item, events);
                }
                if self.time >= DRAFT {
                    self.blast_awake_pets(from, at, WILDFIRE_BURST_RADIUS, burst, events);
                }
            }
            if self.players[to].hp > 0.0 {
                self.players[to].effects.apply(Effect::new(EffectKind::Burn, Some(attacker_seat),
                    TAG_ITEM, WILDFIRE_SECONDS, burn_dps));
            }
        }
        if hit.cast == CAST_BASIC {
            for (raw, kind, item) in self.basic_bonus(from, ShotLock::Champion(victim_seat)) {
                self.proc_hit(from, to, raw, kind, item, events);
            }
        }
        if fresh && self.players[from].has_item(ItemEffect::Ambush) {
            let raw = AMBUSH_BASE + AMBUSH_PER_LEVEL * f32::from(self.players[from].level);
            let (kind, item) = if self.players[from].has_item_class(ItemEffect::Ambush, "Spell") {
                (DamageType::Magic, NIGHT_EDGE_AP)
            } else {
                (DamageType::Physical, NIGHT_EDGE)
            };
            self.proc_hit(from, to, raw, kind, item, events);
        }
    }
    /// A basic attack on a pet with what the attacker's items add; Drain
    /// heals from it. Returns whether the pet died.
    pub(super) fn basic_on_pet(&mut self, by: usize, minion: usize, empowered: f32,
        events: &mut Vec<Value>) -> bool {
        let attack = self.players[by].stats().attack + empowered;
        let lock = ShotLock::Minion(self.minions[minion].id);
        let bonuses = self.basic_bonus(by, lock);
        let extra = bonuses.iter().map(|(raw, _, _)| raw).sum::<f32>();
        let magic_extra = bonuses.iter()
            .filter(|(_, kind, _)| *kind == DamageType::Magic)
            .map(|(raw, _, _)| raw).sum::<f32>();
        let dealt = (attack + extra).min(self.minions[minion].hp);
        let mut drain = if self.players[by].has_item_class(ItemEffect::Drain, "Attack") {
            DRAIN_SHARE
        } else {
            0.0
        };
        if self.players[by].elixir == Some(ItemEffect::ElixirFury)
            && self.players[by].elixir_left > 0.0
        {
            drain += ELIXIR_FURY_DRAIN;
        }
        if drain > 0.0 {
            self.heal(by, attack.min(dealt) * drain);
        }
        if magic_extra > 0.0 && self.players[by].has_item_class(ItemEffect::Drain, "Spell") {
            self.heal(by, magic_extra.min(dealt) * DRAIN_SHARE);
        }
        self.damage_pet(minion, attack + extra, Some(by), events)
    }
    /// The damage of a champion's basic attack on a tower or the Crown
    /// before the per-hit limit.
    pub(super) fn structure_attack(&self, player: usize) -> f32 {
        let p = &self.players[player];
        let stats = p.stats();
        let duel_scale = if self.duel() {
            match champion_positions(p.champ % CHAMPIONS.len())[0] {
                0 => 0.68, // Top juggernauts
                1 => 0.95, // Carry
                2 => 1.20, // Support
                3 => 1.30, // Roamer
                _ => 1.12, // Mid
            }
        } else {
            1.0
        };
        let fury_structure = if p.elixir == Some(ItemEffect::ElixirFury) && p.elixir_left > 0.0 {
            1.0 + ELIXIR_FURY_STRUCTURE
        } else {
            1.0
        };
        (stats.attack + STRUCTURE_SPELL_SHARE * stats.spell) * self.tuning.champion_structure
            * duel_scale
            * if p.has_item(ItemEffect::Breaker) { 1.0 + BREAKER_SHARE } else { 1.0 }
            * fury_structure
    }
    /// How much stronger a champion's heals and shields are.
    fn support_power(&self, from: usize) -> f32 {
        if self.players[from].has_item(ItemEffect::Kindness) { 1.0 + KINDNESS_SHARE } else { 1.0 }
    }
    fn rally(&mut self, from: usize, to: usize) {
        if from != to && self.players[from].has_item(ItemEffect::Rally) {
            let seat = self.players[from].seat;
            self.players[to].effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_ITEM,
                RALLY_SECONDS, RALLY_SHARE));
        }
    }
    fn tether(&mut self, from: usize, to: usize) {
        if from != to && self.players[from].has_item(ItemEffect::Tether)
            && self.players[from].team == self.players[to].team {
            let until = self.time + TETHER_SECONDS;
            let seat = self.players[from].seat;
            self.players[from].bond_ally = Some((to, until));
            self.players[from].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                TAG_TETHER, TETHER_SECONDS, TETHER_HASTE));
            self.players[to].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                TAG_TETHER, TETHER_SECONDS, TETHER_HASTE));
        }
    }
    /// A heal one champion gives another, or itself, with its items.
    pub(super) fn support_heal(&mut self, from: usize, to: usize, amount: f32) -> f32 {
        let healed = self.heal(to, amount * self.support_power(from));
        self.players[from].tally.mended += healed;
        if healed > 0.0 {
            self.rally(from, to);
            self.tether(from, to);
        }
        healed
    }
    pub(super) fn support_shield(&mut self, from: usize, to: usize, amount: f32, seconds: f32,
        tag: u8) -> f32 {
        let seat = self.players[from].seat;
        let added = self.add_shield(to, amount * self.support_power(from), seconds, Some(seat),
            tag);
        self.players[from].tally.mended += added;
        if added > 0.0 {
            self.rally(from, to);
            self.tether(from, to);
        }
        added
    }
    /// A takedown or an assist shortens a Quickening Glass holder's basic
    /// cooldowns.
    pub(super) fn item_on_takedown(&mut self, index: usize) {
        let p = &mut self.players[index];
        if p.has_item(ItemEffect::Quickening) {
            for cooldown in &mut p.cooldown[..3] { *cooldown *= 1.0 - QUICKENING_SHARE; }
        }
    }
    /// A last hit on a pet pays the Sharing Charm holders near it on the
    /// same team, and counts against a holder who takes the hit itself.
    pub(super) fn charm_on_last_hit(&mut self, by: usize, at: (f32, f32), events: &mut Vec<Value>) {
        let now = self.time;
        let team = self.players[by].team;
        if self.players[by].has_item(ItemEffect::SharingCharm) {
            let p = &mut self.players[by];
            if now - p.charm_hit_at < CHARM_QUIET { p.charm_quiet_until = now + CHARM_QUIET; }
            p.charm_hit_at = now;
            return;
        }
        for p in self.players.iter_mut().filter(|p| p.team == team && p.in_play()
            && p.has_item(ItemEffect::SharingCharm) && now >= p.charm_quiet_until
            && (p.runner.x - at.0).hypot(p.runner.z - at.1) <= CHARM_RANGE) {
            p.earn(CHARM_GOLD);
            events.push(json!({"kind":"crownfall_charm","seat":p.seat,"gold":CHARM_GOLD,
                "x":p.runner.x,"z":p.runner.z}));
        }
    }
    /// How much harder a champion hits camp creatures.
    pub fn camp_damage_share(&self, index: usize) -> f32 {
        if self.players[index].has_item(ItemEffect::TrailKnife) { 1.0 + KNIFE_CAMP_DAMAGE }
            else { 1.0 }
    }
    /// Once a tick: passive gold, auras, the items that work on a clock,
    /// and the end of an undo.
    pub(super) fn step_items(&mut self, dt: f32) {
        if self.kind != 1 || self.time < DRAFT + MATCH_HOLD { return; }
        let now = self.time;
        let rate = if self.duel() { DUEL_PASSIVE_GOLD }
            else if self.short { SHORT_PASSIVE_GOLD }
            else { self.pacing().passive_gold };
        let banners = self.players.iter().enumerate()
            .filter(|(_, p)| p.in_play() && p.has_item(ItemEffect::Banner))
            .map(|(index, p)| (index, p.team, p.runner.x, p.runner.z)).collect::<Vec<_>>();
        let mut permafrost_pulses = Vec::new();
        for index in 0..self.players.len() {
            let p = &mut self.players[index];
            if !p.selected { continue; }
            p.gold_carry += rate * dt;
            let whole = p.gold_carry.floor();
            p.gold_carry -= whole;
            p.earn(whole as u16);
            p.banner = banners.iter().any(|(holder, team, x, z)| *holder != index
                && *team == p.team && (p.runner.x - x).hypot(p.runner.z - z) <= BANNER_RANGE);
            if p.bond_ally.is_some_and(|(_, until)| now >= until) {
                p.bond_ally = None;
            }
            if p.elixir_left > 0.0 {
                p.elixir_left = (p.elixir_left - dt).max(0.0);
                if p.elixir_left <= 0.0 {
                    p.elixir = None;
                    p.refit();
                }
            }
            if !p.at_fountain && p.respawn <= 0.0 && now >= DRAFT + OPENING_SHOP { p.undo = None; }
            if p.respawn > 0.0 || p.busy { continue; }
            if p.mana_vial_left > 0.0 {
                let step = p.mana_vial_left.min(dt);
                p.mana_vial_left -= step;
                let max_mana = p.stats().mana;
                p.mana = (p.mana + (MANA_VIAL_MANA / MANA_VIAL_SECONDS) * step).min(max_mana);
            }
            if p.elixir == Some(ItemEffect::ElixirSorcery) && p.elixir_left > 0.0 {
                let max_mana = p.stats().mana;
                p.mana = (p.mana + ELIXIR_SORCERY_MANA_REGEN * dt).min(max_mana);
            }
            if p.has_item(ItemEffect::SecondBreath) && now - p.hurt_at >= SECOND_BREATH_WAIT {
                let amount = p.stats().health * SECOND_BREATH_SHARE * dt;
                Self::heal_one(p, amount);
            }
            if p.has_item(ItemEffect::Veil) && now - p.veil_hurt_at >= VEIL_REFILL {
                p.veil = p.veil_size();
            }
            if p.has_item(ItemEffect::Permafrost) && p.hp > 0.0 {
                p.permafrost_pulse -= dt;
                if p.permafrost_pulse <= 0.0 {
                    p.permafrost_pulse = PERMAFROST_PULSE;
                    permafrost_pulses.push((p.seat, p.team, (p.runner.x, p.runner.z)));
                }
            }
        }
        for (holder_seat, team, at) in permafrost_pulses {
            for victim in self.champions_near(team, true, at, PERMAFROST_RANGE) {
                let effects = &mut self.players[victim].effects;
                let keep_longer = effects.find(EffectKind::Blunted, Some(holder_seat), TAG_ITEM)
                    .is_some_and(|row| row.left > PERMAFROST_BLUNT_SECONDS
                        && row.strength >= PERMAFROST_BLUNT);
                if !keep_longer {
                    effects.apply(Effect::new(EffectKind::Blunted, Some(holder_seat), TAG_ITEM,
                        PERMAFROST_BLUNT_SECONDS, PERMAFROST_BLUNT));
                }
            }
        }
    }
    /// The recommended opening purchase, paid for from the starting gold.
    pub(super) fn give_start(&mut self, index: usize, events: &mut Vec<Value>) {
        if self.players[index].shopped { return; }
        let charm_taken = self.team_has_charm(index);
        let solo_duel = self.duel();
        let p = &mut self.players[index];
        p.shopped = true;
        let build_pos = if solo_duel && p.position.is_none() {
            let [pri, sec] = champion_positions(p.champ);
            if pri == 2 { Some(sec) } else { Some(pri) }
        } else {
            p.position
        };
        let build = recommended_build(p.champ, build_pos);
        let start = if build.start == SHARING_CHARM && (charm_taken || solo_duel) { GLOWSHARD }
            else { build.start };
        let mut given = Vec::new();
        for item in std::iter::once(start)
            .chain(std::iter::repeat_n(FLASK, usize::from(build.flasks))) {
            let cost = ITEMS[item].cost;
            if p.gold < cost { continue; }
            p.gold -= cost;
            p.grant(&[item]);
            given.push(item + 1);
        }
        events.push(json!({"kind":"crownfall_start_items","seat":p.seat,"items":given,
            "gold":p.gold}));
    }
}
