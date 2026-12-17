//! Champion stats: one row per champion, what a level adds, and the
//! formulas every damage, cooldown and timing figure is worked out with.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Frontline,
    Skirmisher,
    Assassin,
    Carry,
    Caster,
    Control,
    Support,
}
impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Frontline => "Frontline",
            Class::Skirmisher => "Skirmisher",
            Class::Assassin => "Assassin",
            Class::Carry => "Carry",
            Class::Caster => "Caster",
            Class::Control => "Control",
            Class::Support => "Support",
        }
    }
    /// League-style 3-tier gameplay hurtbox radius (small / standard / frontline).
    pub const fn gameplay_radius(self) -> f32 {
        match self {
            Class::Frontline => 0.76,
            Class::Skirmisher | Class::Control => 0.65,
            Class::Assassin | Class::Carry | Class::Caster | Class::Support => 0.58,
        }
    }
}

/// Gameplay hurtbox radius for `champ`, shared by skillshots, cones, AoEs,
/// and the native client's ground selection ring.
pub fn champion_gameplay_radius(champ: usize) -> f32 {
    CHAMPION_STATS
        .get(champ)
        .map_or(0.65, |stats| stats.class.gameplay_radius())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageMix {
    Physical,
    Magic,
    Mixed,
}
impl DamageMix {
    pub fn label(self) -> &'static str {
        match self {
            DamageMix::Physical => "Physical",
            DamageMix::Magic => "Magic",
            DamageMix::Mixed => "Mixed",
        }
    }
}

/// One champion's base values. The rules, the tooltips, the draft card and
/// the client's animation all read this table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChampionStats {
    pub class: Class,
    pub damage_mix: DamageMix,
    pub health: f32,
    pub health_per_level: f32,
    pub attack: f32,
    pub attack_per_level: f32,
    /// Basic attacks a second at level 1.
    pub attack_speed: f32,
    /// Share of the base attack speed gained with each level.
    pub attack_speed_per_level: f32,
    pub armor: f32,
    pub armor_per_level: f32,
    pub resist: f32,
    pub resist_per_level: f32,
    pub move_speed: f32,
    pub range: f32,
    pub mana: f32,
    pub mana_per_level: f32,
    /// Share of the interval between starting a basic attack and its
    /// release: the hit, or the shot leaving.
    pub wind_up: f32,
    /// Share of the interval spent finishing the swing after the release.
    pub backswing: f32,
    /// Units a second; a melee attack has none and lands at the release.
    pub projectile_speed: Option<f32>,
    /// Radians a second.
    pub turn_rate: f32,
}

const fn row(class: Class, damage_mix: DamageMix, health: (f32, f32), attack: (f32, f32),
    attack_speed: (f32, f32), armor: (f32, f32), resist: (f32, f32), move_speed: f32, range: f32,
    mana: f32, timing: (f32, f32, Option<f32>, f32)) -> ChampionStats {
    ChampionStats {
        class,
        damage_mix,
        health: health.0, health_per_level: health.1,
        attack: attack.0, attack_per_level: attack.1,
        attack_speed: attack_speed.0, attack_speed_per_level: attack_speed.1,
        armor: armor.0, armor_per_level: armor.1,
        resist: resist.0, resist_per_level: resist.1,
        move_speed, range, mana, mana_per_level: mana * 0.14,
        wind_up: timing.0, backswing: timing.1, projectile_speed: timing.2,
        // League-snappy turn rate (~30-75 rad/s): champions snap 180°/360° almost instantly.
        turn_rate: timing.3 * 4.2,
    }
}

pub const CHAMPION_STATS: [ChampionStats; 50] = [
    // Cinderfox (mid-long pyro caster)
    row(Class::Caster, DamageMix::Magic, (735.0, 96.0), (39.0, 3.05), (0.67, 0.015), (31.0, 4.35), (32.2, 2.22),
        4.98, 8.6, 340.0, (0.24, 0.22, Some(22.0), 11.0)),
    // Shadepaw (close assassin)
    row(Class::Assassin, DamageMix::Physical, (692.0, 83.0), (48.4, 4.12), (0.80, 0.034), (33.6, 3.92), (31.8, 2.12),
        5.21, 3.0, 260.0, (0.15, 0.18, None, 18.0)),
    // Runewisp (long-range arcane artillery)
    row(Class::Caster, DamageMix::Magic, (640.0, 47.0), (37.5, 2.08), (0.68, 0.013), (27.2, 1.95), (26.0, 0.98),
        4.78, 9.4, 360.0, (0.23, 0.22, Some(26.0), 10.0)),
    // Thornhide (heavy frontline)
    row(Class::Frontline, DamageMix::Mixed, (548.0, 57.5), (35.8, 2.55), (0.66, 0.013), (24.0, 2.68), (22.4, 1.54),
        4.85, 3.4, 280.0, (0.24, 0.30, None, 7.0)),
    // Misttail (mid-range enchanter)
    row(Class::Support, DamageMix::Magic, (782.0, 99.0), (41.2, 3.28), (0.70, 0.018), (34.0, 4.72), (34.6, 2.66),
        5.02, 7.6, 340.0, (0.19, 0.20, Some(26.0), 13.0)),
    // Voltkit (long-range marksman)
    row(Class::Carry, DamageMix::Physical, (548.0, 76.0), (39.8, 5.25), (0.74, 0.046), (21.4, 3.45), (20.8, 1.38),
        4.80, 9.6, 280.0, (0.15, 0.18, Some(34.0), 14.0)),
    // Frostmole (short-mid control mage)
    row(Class::Control, DamageMix::Magic, (450.0, 71.5), (25.2, 2.95), (0.62, 0.016), (16.8, 3.25), (17.4, 1.75),
        4.82, 7.5, 320.0, (0.22, 0.24, Some(21.0), 8.0)),
    // Sunhound (lunge skirmisher)
    row(Class::Skirmisher, DamageMix::Physical, (544.0, 84.0), (33.8, 3.88), (0.70, 0.026), (23.4, 3.88), (23.2, 2.26),
        5.00, 3.6, 260.0, (0.22, 0.28, None, 9.0)),
    // Tidemink (close-mid warden support)
    row(Class::Support, DamageMix::Magic, (615.0, 80.5), (31.5, 2.62), (0.70, 0.019), (24.8, 3.62), (25.2, 1.84),
        4.94, 6.8, 340.0, (0.20, 0.20, Some(23.0), 12.0)),
    // Prismink (mid-range paint mage)
    row(Class::Control, DamageMix::Magic, (636.0, 58.5), (35.8, 2.12), (0.68, 0.013), (27.2, 2.54), (27.0, 1.30),
        4.94, 8.2, 340.0, (0.20, 0.20, Some(22.0), 11.0)),
    // Flintfinch (long-range sniper carry)
    row(Class::Carry, DamageMix::Physical, (505.0, 67.0), (41.8, 4.45), (0.70, 0.034), (19.0, 3.00), (20.8, 1.22),
        4.75, 9.3, 280.0, (0.18, 0.20, Some(30.0), 12.0)),
    // Hookbill (short-range frontline catcher)
    row(Class::Frontline, DamageMix::Mixed, (870.0, 122.0), (42.5, 3.60), (0.76, 0.032), (45.0, 6.00), (42.5, 3.80),
        5.14, 6.7, 340.0, (0.20, 0.22, Some(25.0), 11.0)),
    // Sleetjaw (heavy bite assassin)
    row(Class::Assassin, DamageMix::Physical, (595.0, 64.0), (36.0, 2.75), (0.73, 0.023), (26.0, 2.65), (23.8, 1.45),
        5.07, 3.2, 260.0, (0.18, 0.22, None, 14.0)),
    // Duskquill (short-mid dart assassin)
    row(Class::Assassin, DamageMix::Physical, (744.0, 86.5), (55.0, 4.60), (0.84, 0.036), (36.2, 4.15), (32.8, 2.15),
        5.18, 7.2, 300.0, (0.20, 0.20, Some(28.0), 13.0)),
    // Jolthare (agile snow-hare storm conductor mage)
    row(Class::Caster, DamageMix::Magic, (532.0, 42.0), (28.5, 1.48), (0.66, 0.011), (20.0, 1.72), (20.8, 0.94),
        4.88, 7.8, 340.0, (0.19, 0.20, Some(26.0), 13.0)),
    // Glimmerbell (short-mid lantern support)
    row(Class::Support, DamageMix::Magic, (698.0, 85.0), (38.5, 3.00), (0.69, 0.017), (32.0, 4.18), (32.2, 2.38),
        4.93, 7.0, 360.0, (0.20, 0.20, Some(24.0), 12.0)),
    // Cinderclaw (molten claw skirmisher)
    row(Class::Skirmisher, DamageMix::Mixed, (538.0, 61.0), (33.5, 2.45), (0.64, 0.015), (23.0, 2.75), (21.0, 1.50),
        4.74, 3.5, 280.0, (0.22, 0.26, None, 9.0)),
    // Tinkertusk (mid-long engineer carry)
    row(Class::Carry, DamageMix::Physical, (490.0, 63.0), (34.0, 4.25), (0.67, 0.035), (18.8, 2.88), (18.2, 1.16),
        4.80, 9.1, 300.0, (0.17, 0.19, Some(28.0), 13.0)),
    // Miretoad (extended tongue-whip frontline)
    row(Class::Frontline, DamageMix::Magic, (710.0, 106.0), (43.2, 4.65), (0.70, 0.023), (34.2, 5.00), (33.6, 3.22),
        4.94, 4.2, 310.0, (0.24, 0.28, None, 7.5)),
    // Starweaver (mid-range astral controller)
    row(Class::Control, DamageMix::Magic, (488.0, 35.5), (26.6, 1.25), (0.63, 0.009), (17.6, 1.45), (18.2, 0.66),
        4.69, 8.2, 360.0, (0.22, 0.22, Some(22.0), 10.0)),
    // Kestrel (mobile mid-range hunter carry)
    row(Class::Carry, DamageMix::Physical, (576.0, 68.5), (41.5, 4.60), (0.74, 0.039), (23.2, 3.10), (22.8, 1.28),
        4.94, 8.6, 280.0, (0.16, 0.18, Some(32.0), 14.0)),
    // Rumblehorn (horn-reach skirmisher)
    row(Class::Skirmisher, DamageMix::Mixed, (636.0, 68.5), (40.2, 2.98), (0.71, 0.021), (29.2, 3.25), (25.8, 1.76),
        4.69, 3.6, 280.0, (0.22, 0.26, None, 9.0)),
    // Sootwhisker (short-mid alchemist battlemage)
    row(Class::Caster, DamageMix::Magic, (532.0, 46.0), (32.4, 1.85), (0.66, 0.013), (21.0, 2.08), (21.8, 1.04),
        4.88, 7.3, 350.0, (0.22, 0.22, Some(24.0), 11.0)),
    // Borealis (extended polearm/aurora vanguard)
    row(Class::Frontline, DamageMix::Magic, (638.0, 35.5), (37.8, 1.48), (0.67, 0.009), (27.4, 1.56), (26.8, 0.90),
        4.82, 4.0, 320.0, (0.23, 0.28, None, 8.0)),
    // Nightlynx (agile close assassin)
    row(Class::Assassin, DamageMix::Physical, (692.0, 102.0), (54.4, 6.00), (0.84, 0.044), (34.2, 5.00), (31.4, 2.68),
        5.18, 3.1, 270.0, (0.16, 0.19, None, 16.0)),
    // Ironpaw (hammer reach skirmisher)
    row(Class::Skirmisher, DamageMix::Mixed, (704.0, 90.0), (47.0, 4.55), (0.74, 0.028), (34.6, 4.25), (28.8, 2.34),
        4.98, 3.5, 300.0, (0.23, 0.28, None, 8.0)),
    // Rimebull (wide-horn frontline)
    row(Class::Frontline, DamageMix::Mixed, (648.0, 74.5), (38.5, 2.95), (0.69, 0.017), (30.4, 3.55), (28.2, 2.02),
        4.82, 3.5, 300.0, (0.25, 0.30, None, 7.2)),
    // Gritfang (cleaver skirmisher)
    row(Class::Skirmisher, DamageMix::Physical, (730.0, 86.5), (52.8, 4.58), (0.80, 0.029), (35.2, 4.10), (32.0, 2.38),
        4.98, 3.4, 280.0, (0.22, 0.26, None, 9.0)),
    // Cragbeaver (timber-tail frontline)
    row(Class::Frontline, DamageMix::Mixed, (605.0, 69.0), (36.2, 2.70), (0.66, 0.016), (27.6, 3.25), (27.0, 1.95),
        4.82, 3.4, 320.0, (0.23, 0.28, None, 8.0)),
    // Vesperwing (mid-range shapeshifter oracle / fast magic storm-raven)
    row(Class::Assassin, DamageMix::Magic, (770.0, 60.0), (52.5, 2.90), (0.78, 0.021), (36.8, 2.90), (34.5, 1.70),
        5.02, 7.8, 340.0, (0.19, 0.21, Some(28.0), 14.0)),
    // Kettleshell (brawler skirmisher)
    row(Class::Skirmisher, DamageMix::Physical, (590.0, 81.5), (39.2, 4.02), (0.72, 0.026), (29.6, 4.08), (26.2, 2.34),
        4.94, 3.2, 280.0, (0.22, 0.26, None, 9.0)),
    // Snapjaws (tight mantis striker)
    row(Class::Skirmisher, DamageMix::Physical, (508.0, 93.0), (33.6, 5.18), (0.67, 0.034), (20.6, 4.48), (19.6, 2.58),
        4.87, 2.9, 270.0, (0.20, 0.24, None, 10.0)),
    // Honeygrit (heavy maul frontline)
    row(Class::Frontline, DamageMix::Physical, (664.0, 77.2), (40.4, 3.06), (0.69, 0.019), (30.8, 3.66), (28.6, 2.10),
        4.94, 3.3, 280.0, (0.23, 0.28, None, 8.0)),
    // Quillstride (extended martial-reach skirmisher)
    row(Class::Skirmisher, DamageMix::Physical, (548.0, 81.0), (37.4, 4.10), (0.68, 0.026), (24.0, 3.70), (22.2, 2.12),
        4.94, 3.9, 280.0, (0.20, 0.24, None, 10.5)),
    // Glassveil (whip-blade assassin)
    row(Class::Assassin, DamageMix::Mixed, (775.0, 93.0), (56.8, 5.00), (0.82, 0.033), (38.4, 4.58), (36.2, 2.62),
        5.27, 3.7, 280.0, (0.17, 0.20, None, 15.0)),
    // Echojay (fast dive assassin)
    row(Class::Assassin, DamageMix::Magic, (728.0, 82.0), (52.0, 4.30), (0.80, 0.031), (35.0, 3.90), (33.4, 2.32),
        5.10, 3.1, 340.0, (0.18, 0.20, None, 15.0)),
    // Flickerfang (venom strike assassin)
    row(Class::Assassin, DamageMix::Physical, (690.0, 108.0), (49.5, 6.10), (0.78, 0.042), (32.5, 5.45), (30.8, 3.04),
        5.20, 3.2, 270.0, (0.16, 0.19, None, 16.0)),
    // Sootbarrel (Gordie — blue-line hockey sniper carry)
    row(Class::Carry, DamageMix::Physical, (556.0, 74.5), (41.2, 4.85), (0.74, 0.040), (22.5, 3.30), (22.2, 1.40),
        4.86, 9.5, 300.0, (0.20, 0.20, Some(28.0), 12.5)),
    // Gossamer (long-mid web controller)
    row(Class::Control, DamageMix::Magic, (478.0, 48.0), (27.5, 1.72), (0.63, 0.010), (17.8, 2.12), (18.8, 1.00),
        4.69, 8.9, 340.0, (0.21, 0.22, Some(21.0), 9.5)),
    // Loommoth (artillery moon caster)
    row(Class::Caster, DamageMix::Magic, (518.0, 50.5), (31.4, 1.90), (0.65, 0.013), (19.7, 2.25), (22.4, 1.14),
        4.75, 10.0, 360.0, (0.22, 0.22, Some(22.0), 11.0)),
    // Clockowl (longest-range sniper caster)
    row(Class::Caster, DamageMix::Magic, (482.0, 51.0), (31.5, 2.35), (0.65, 0.015), (17.2, 2.15), (19.6, 1.05),
        4.70, 10.8, 360.0, (0.22, 0.22, Some(24.0), 11.0)),
    // Spitjet (long-range water-jet sniper carry)
    row(Class::Carry, DamageMix::Physical, (510.0, 61.0), (35.5, 4.25), (0.66, 0.033), (20.2, 2.72), (20.2, 1.22),
        4.74, 9.4, 290.0, (0.16, 0.19, Some(28.0), 13.5)),
    // Pebblepop (mid-long stone-skipper carry)
    row(Class::Carry, DamageMix::Physical, (596.0, 84.5), (47.5, 6.25), (0.79, 0.051), (25.4, 3.85), (25.0, 1.82),
        4.91, 9.2, 290.0, (0.17, 0.19, Some(25.0), 13.0)),
    // Snapclaw (mid-long thermal carry)
    row(Class::Carry, DamageMix::Mixed, (380.0, 49.5), (27.0, 3.42), (0.63, 0.028), (11.8, 2.25), (13.2, 0.96),
        4.75, 9.1, 300.0, (0.16, 0.19, Some(26.0), 13.0)),
    // Puffguard (spiny frontline)
    row(Class::Frontline, DamageMix::Magic, (667.0, 67.5), (36.5, 2.35), (0.67, 0.014), (31.2, 3.05), (27.4, 1.74),
        4.90, 3.3, 300.0, (0.24, 0.28, None, 7.5)),
    // Scrapclaw (ranged scrap-bullet junkyard scavenger with arcade crane claw)
    row(Class::Frontline, DamageMix::Physical, (490.0, 74.0), (35.0, 3.80), (0.68, 0.022), (21.0, 3.30), (20.0, 1.75),
        4.84, 5.8, 300.0, (0.22, 0.24, Some(26.0), 8.5)),
    // Tuskram (charging tusk frontline)
    row(Class::Frontline, DamageMix::Physical, (440.0, 40.8), (26.8, 1.60), (0.63, 0.012), (16.6, 1.68), (18.4, 1.10),
        4.69, 3.5, 290.0, (0.24, 0.29, None, 7.5)),
    // Chinchime (mid-long chime support)
    row(Class::Support, DamageMix::Magic, (704.0, 90.0), (38.5, 3.12), (0.71, 0.020), (32.4, 4.38), (33.0, 2.38),
        5.08, 8.6, 350.0, (0.20, 0.20, Some(22.0), 12.5)),
    // Axlbloom (mid-range bloom support)
    row(Class::Support, DamageMix::Magic, (712.0, 89.0), (37.0, 2.92), (0.69, 0.019), (32.0, 4.25), (32.2, 2.34),
        4.97, 8.3, 350.0, (0.20, 0.20, Some(22.0), 12.5)),
    // Quirkybill (long-mid electro controller)
    row(Class::Control, DamageMix::Magic, (622.0, 85.0), (38.0, 3.60), (0.71, 0.024), (26.4, 4.02), (26.0, 2.22),
        4.82, 9.0, 340.0, (0.21, 0.22, Some(22.0), 9.5)),
];

pub fn champion_damage_mix(champ: usize) -> DamageMix {
    CHAMPION_STATS[champ % CHAMPIONS.len()].damage_mix
}

pub const MAX_ATTACK_SPEED: f32 = 2.5;
pub const MIN_MOVE_SPEED: f32 = 1.5;
pub const MIN_WIND_UP: f32 = 0.08;
/// A champion's basic attack on a tower or the Crown adds this share of Spell.
pub const STRUCTURE_SPELL_SHARE: f32 = 0.4;
/// No single hit removes more than this share of a structure's health.
pub const STRUCTURE_HIT_CAP: f32 = 0.05;

/// What a champion's items add to its own values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatBonus {
    pub health: f32,
    pub mana: f32,
    pub attack: f32,
    pub spell: f32,
    pub armor: f32,
    pub resist: f32,
    /// Added to the level growth, as a share of the base attack speed.
    pub attack_speed: f32,
    pub haste: f32,
    pub move_speed: f32,
}

impl StatBonus {
    pub fn add(&mut self, other: &StatBonus) {
        self.health += other.health;
        self.mana += other.mana;
        self.attack += other.attack;
        self.spell += other.spell;
        self.armor += other.armor;
        self.resist += other.resist;
        self.attack_speed += other.attack_speed;
        self.haste += other.haste;
        self.move_speed += other.move_speed;
    }
}

/// A champion's totals at a level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub health: f32,
    pub mana: f32,
    pub attack: f32,
    pub spell: f32,
    pub armor: f32,
    pub resist: f32,
    /// Basic attacks a second.
    pub attack_speed: f32,
    pub haste: f32,
    /// Units a second before haste and slows.
    pub move_speed: f32,
    pub range: f32,
    pub health_regen: f32,
    pub mana_regen: f32,
}

pub fn is_melee(champion: usize) -> bool {
    CHAMPION_STATS[champion % CHAMPIONS.len()].projectile_speed.is_none()
}

pub fn champion_stats(champion: usize, level: u8, bonus: &StatBonus) -> Stats {
    let base = &CHAMPION_STATS[champion % CHAMPIONS.len()];
    let gained = f32::from(level.max(1) - 1);
    let melee = base.projectile_speed.is_none();
    Stats {
        health: base.health + base.health_per_level * gained + bonus.health,
        mana: base.mana + base.mana_per_level * gained + bonus.mana,
        attack: base.attack + base.attack_per_level * gained + bonus.attack,
        spell: bonus.spell,
        armor: base.armor + base.armor_per_level * gained + bonus.armor,
        resist: base.resist + base.resist_per_level * gained + bonus.resist,
        attack_speed: (base.attack_speed
            * (1.0 + base.attack_speed_per_level * gained + bonus.attack_speed).max(0.2))
            .min(MAX_ATTACK_SPEED),
        haste: bonus.haste,
        move_speed: base.move_speed + bonus.move_speed,
        range: base.range,
        health_regen: if melee { 2.2 + 0.12 * gained } else { 1.2 + 0.08 * gained },
        mana_regen: if matches!(base.class, Class::Caster | Class::Support) {
            3.5 + 0.65 * gained
        } else {
            3.0 + 0.55 * gained
        },
    }
}
/// A champion's totals at a level with nothing bought.
pub fn base_stats(champion: usize, level: u8) -> Stats {
    champion_stats(champion, level, &StatBonus::default())
}

impl Stats {
    pub fn attack_interval(&self) -> f32 {
        1.0 / self.attack_speed.max(0.05)
    }
}
pub fn attack_wind_up(champion: usize, interval: f32) -> f32 {
    (interval * CHAMPION_STATS[champion % CHAMPIONS.len()].wind_up).max(MIN_WIND_UP)
}
pub fn attack_backswing(champion: usize, interval: f32) -> f32 {
    interval * CHAMPION_STATS[champion % CHAMPIONS.len()].backswing
}
/// Seconds a champion needs to turn through `angle` radians.
pub fn turn_seconds(champion: usize, angle: f32) -> f32 {
    angle.abs() / CHAMPION_STATS[champion % CHAMPIONS.len()].turn_rate
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageType {
    Physical,
    Magic,
    /// Reduced by nothing. Reserved for the fountain.
    True,
}
impl DamageType {
    pub fn name(self) -> &'static str {
        match self {
            DamageType::Physical => "physical",
            DamageType::Magic => "magic",
            DamageType::True => "true",
        }
    }
}

/// The share of a hit that lands through `defence` points of Armor or
/// Resist: each point makes health last 1% longer.
pub fn mitigation(defence: f32, pierce: f32) -> f32 {
    let effective = (defence * (1.0 - pierce.clamp(0.0, 1.0))).max(0.0);
    100.0 / (100.0 + effective)
}
/// A cooldown shortened by Haste.
pub fn hasted(cooldown: f32, haste: f32) -> f32 {
    cooldown * 100.0 / (100.0 + haste.max(0.0))
}
/// Walking speed: only the strongest haste and the strongest slow count.
pub fn move_speed(base: f32, haste: f32, slow: f32) -> f32 {
    (base * (1.0 + haste.max(0.0)) * (1.0 - slow.clamp(0.0, 1.0))).max(MIN_MOVE_SPEED)
}

/// Overtime, counted from the end of the draft: every wave brings a plow,
/// structures take half as much damage again and knock-outs last longer.
/// From the second step structures take twice the damage.
pub const OVERTIME: f32 = 25.0 * 60.0;
pub const OVERTIME_SECOND_STEP: f32 = 30.0 * 60.0;
pub const OVERTIME_RESPAWN: f32 = 5.0;
pub fn overtime_structure_share(seconds: f32) -> f32 {
    if seconds >= OVERTIME_SECOND_STEP { 2.0 } else if seconds >= OVERTIME { 1.5 } else { 1.0 }
}
pub const RESPAWN_CAP: f32 = 40.0;
pub const SHORT_RESPAWN_SHARE: f32 = 0.6;
pub fn respawn_seconds_capped(level: u8, short: bool, cap: f32) -> f32 {
    let seconds = (4.0 + 2.0 * f32::from(level)).min(cap);
    if short { seconds * SHORT_RESPAWN_SHARE } else { seconds }
}
pub fn respawn_seconds(level: u8, short: bool) -> f32 {
    respawn_seconds_capped(level, short, RESPAWN_CAP)
}

pub const MARKET_STOP: f32 = 16.0 * 60.0;
pub const MARKET_OVERTIME: f32 = 12.0 * 60.0;
pub const MARKET_OVERTIME_SECOND_STEP: f32 = 14.0 * 60.0;
pub const MARKET_OVERTIME_RESPAWN: f32 = 4.0;
pub const MARKET_RIFT_FIRST: f32 = 210.0;
pub const MARKET_RIFT_RETURN: f32 = 150.0;
pub const MARKET_PLOW_EVERY_SECOND_FROM: f32 = 360.0;
pub const MARKET_RESPAWN_CAP: f32 = 28.0;
pub const CLASH_PASSIVE_GOLD: f32 = 2.0;
pub const MARKET_PASSIVE_GOLD: f32 = 1.35;

pub const SUMMIT_OVERTIME: f32 = 34.0 * 60.0;
pub const SUMMIT_OVERTIME_SECOND_STEP: f32 = 39.0 * 60.0;
/// 5v5 Crown Train (Payload) 18:00 regulation clock (targets 15–20 min matches).
pub const TRAIN_LIMIT: f32 = 18.0 * 60.0;
pub const TRAIN_OVERTIME: f32 = 14.0 * 60.0;
pub const TRAIN_OVERTIME_SECOND_STEP: f32 = 16.5 * 60.0;
pub const TRAIN_OVERTIME_RESPAWN: f32 = 2.0;
pub const TRAIN_RESPAWN_CAP: f32 = 24.0;
pub const TRAIN_PASSIVE_GOLD: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapPacing {
    pub match_stop: f32,
    pub overtime: f32,
    pub overtime_second_step: f32,
    pub overtime_respawn: f32,
    pub rift_first: f32,
    pub rift_return: f32,
    pub plow_every_second_from: f32,
    pub respawn_cap: f32,
    pub passive_gold: f32,
}
impl MapPacing {
    pub const CLASH: Self = Self {
        match_stop: CLASH_SECONDS,
        overtime: OVERTIME,
        overtime_second_step: OVERTIME_SECOND_STEP,
        overtime_respawn: OVERTIME_RESPAWN,
        rift_first: RIFT_FIRST,
        rift_return: RIFT_RETURN,
        plow_every_second_from: PLOW_EVERY_SECOND_FROM,
        respawn_cap: RESPAWN_CAP,
        passive_gold: CLASH_PASSIVE_GOLD,
    };
    pub const MARKET: Self = Self {
        match_stop: MARKET_STOP,
        overtime: MARKET_OVERTIME,
        overtime_second_step: MARKET_OVERTIME_SECOND_STEP,
        overtime_respawn: MARKET_OVERTIME_RESPAWN,
        rift_first: MARKET_RIFT_FIRST,
        rift_return: MARKET_RIFT_RETURN,
        plow_every_second_from: MARKET_PLOW_EVERY_SECOND_FROM,
        respawn_cap: MARKET_RESPAWN_CAP,
        passive_gold: MARKET_PASSIVE_GOLD,
    };
    pub const SUMMIT: Self = Self {
        match_stop: SUMMIT_LIMIT,
        overtime: SUMMIT_OVERTIME,
        overtime_second_step: SUMMIT_OVERTIME_SECOND_STEP,
        overtime_respawn: OVERTIME_RESPAWN,
        rift_first: SUMMIT_RIFT_FIRST,
        rift_return: SUMMIT_RIFT_RETURN,
        plow_every_second_from: PLOW_EVERY_SECOND_FROM,
        respawn_cap: RESPAWN_CAP,
        passive_gold: PASSIVE_GOLD,
    };
    pub const TRAIN: Self = Self {
        match_stop: TRAIN_LIMIT,
        overtime: TRAIN_OVERTIME,
        overtime_second_step: TRAIN_OVERTIME_SECOND_STEP,
        overtime_respawn: TRAIN_OVERTIME_RESPAWN,
        rift_first: f32::MAX,
        rift_return: f32::MAX,
        plow_every_second_from: PLOW_EVERY_SECOND_FROM,
        respawn_cap: TRAIN_RESPAWN_CAP,
        passive_gold: TRAIN_PASSIVE_GOLD,
    };
    pub const fn for_map(map: MapKind) -> Self {
        match map {
            MapKind::Yuletide => Self::MARKET,
            MapKind::Summit => Self::SUMMIT,
            MapKind::CrownTrain => Self::TRAIN,
            MapKind::Clash | MapKind::Rush => Self::CLASH,
        }
    }
    pub fn overtime_structure_share(self, seconds: f32) -> f32 {
        if seconds >= self.overtime_second_step { 2.0 }
        else if seconds >= self.overtime { 1.5 }
        else { 1.0 }
    }
}

pub const TOWER_RANGE: f32 = 11.4;
pub const TOWER_WARNING: f32 = 0.6;
pub const TOWER_RAMP: f32 = 0.2;
pub const TOWER_RAMP_SHOTS: u8 = 3;
pub const TOWER_RAMP_RESET: f32 = 3.0;
/// A defender hurt inside a tower's range calls it onto the attacker for
/// this long.
pub const TOWER_CALL_SECONDS: f32 = 2.0;
/// A tower's first shot at a champion, before Armor, `minutes` into the match.
pub fn tower_shot_base(minutes: f32) -> f32 {
    85.0 + 6.0 * minutes.max(0.0)
}
/// The shot after `shots` in a row on one champion.
pub fn tower_shot_damage(minutes: f32, shots: u8) -> f32 {
    tower_shot_base(minutes) * (1.0 + TOWER_RAMP * f32::from(shots.min(TOWER_RAMP_SHOTS)))
}
pub fn tower_reload(tier: u8) -> f32 {
    if tier == 2 { 1.0 } else { 1.2 }
}

/// The three pets of a wave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PetKind {
    Guard,
    Lantern,
    Plow,
    /// The camp creatures. They belong to neither team.
    Snowling,
    Emberhorn,
    Tidecaller,
    /// Bottom-River Epic Boss on 5v5 Summit (Glacier Drake / Elder Frostwyrm).
    Frostwyrm,
    /// Roaming neutral Supply Couriers on 5v5 Crown Train.
    CoinPorter,
    MedSled,
    GadgetMule,
    SteamConvoy,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PetStats {
    pub name: &'static str,
    pub health: f32,
    pub health_per_minute: f32,
    pub pet_damage: f32,
    pub interval: f32,
    pub range: f32,
    pub structure_damage: f32,
    /// Share of its maximum health one tower shot removes.
    pub tower_shot: f32,
    pub gold: u16,
    pub experience: u16,
    /// How wide it stands: units closer than the sum of two radii push apart,
    /// and the client draws the body and its team ring to this size.
    pub radius: f32,
}
impl PetKind {
    pub const fn stats(self) -> PetStats {
        match self {
            // Gold and experience are a quarter more than when waves came
            // every 20 s, so a lane pays about the same each minute at 25 s.
            PetKind::Guard => PetStats { name: "Guard", health: 310.0, health_per_minute: 18.0,
                pet_damage: 10.0, interval: 1.0, range: 2.5, structure_damage: 10.0,
                tower_shot: 0.45, gold: 35, experience: 38, radius: 0.9 },
            PetKind::Lantern => PetStats { name: "Lantern", health: 195.0, health_per_minute: 12.0,
                pet_damage: 16.0, interval: 1.4, range: 5.0, structure_damage: 16.0,
                tower_shot: 0.70, gold: 25, experience: 25, radius: 0.6 },
            PetKind::Plow => PetStats { name: "Plow", health: 680.0, health_per_minute: 44.0,
                pet_damage: 26.0, interval: 1.6, range: 6.5, structure_damage: 80.0,
                tower_shot: 0.12, gold: 70, experience: 63, radius: 1.5 },
            // A camp pays when its last creature falls, not for each one.
            PetKind::Snowling => PetStats { name: "Snowling", health: 365.0,
                health_per_minute: 40.0, pet_damage: 15.2, interval: 0.95, range: 2.2,
                structure_damage: 0.0, tower_shot: 1.0, gold: 0, experience: 0, radius: 0.5 },
            PetKind::Emberhorn => PetStats { name: "Emberhorn", health: 2000.0,
                health_per_minute: 155.0, pet_damage: 78.0, interval: 1.15, range: 5.2,
                structure_damage: 0.0, tower_shot: 1.0, gold: 0, experience: 0, radius: 1.10 },
            PetKind::Tidecaller => PetStats { name: "Tidecaller", health: 2000.0,
                health_per_minute: 155.0, pet_damage: 78.0, interval: 1.15, range: 5.2,
                structure_damage: 0.0, tower_shot: 1.0, gold: 0, experience: 0, radius: 1.10 },
            PetKind::Frostwyrm => PetStats { name: "Frostwyrm", health: 3800.0,
                health_per_minute: 380.0, pet_damage: 115.0, interval: 1.35, range: 5.2,
                structure_damage: 0.0, tower_shot: 1.0, gold: 0, experience: 0, radius: 1.55 },
            PetKind::CoinPorter => PetStats { name: "Coin Porter", health: 460.0,
                health_per_minute: 38.0, pet_damage: 0.0, interval: 2.0, range: 1.5,
                structure_damage: 0.0, tower_shot: 1.0, gold: 130, experience: 95, radius: 0.78 },
            PetKind::MedSled => PetStats { name: "Med-Sled", health: 680.0,
                health_per_minute: 50.0, pet_damage: 0.0, interval: 2.0, range: 1.5,
                structure_damage: 0.0, tower_shot: 1.0, gold: 75, experience: 70, radius: 0.90 },
            PetKind::GadgetMule => PetStats { name: "Gadget Mule", health: 820.0,
                health_per_minute: 58.0, pet_damage: 14.0, interval: 1.4, range: 2.2,
                structure_damage: 0.0, tower_shot: 1.0, gold: 85, experience: 80, radius: 0.95 },
            PetKind::SteamConvoy => PetStats { name: "Steam Convoy", health: 2400.0,
                health_per_minute: 165.0, pet_damage: 52.0, interval: 1.1, range: 3.2,
                structure_damage: 0.0, tower_shot: 1.0, gold: 220, experience: 180, radius: 1.45 },
        }
    }
    pub fn is_courier(self) -> bool {
        matches!(self, PetKind::CoinPorter | PetKind::MedSled | PetKind::GadgetMule | PetKind::SteamConvoy)
    }
    pub fn code(self) -> &'static str {
        match self {
            PetKind::Guard => "guard",
            PetKind::Lantern => "lantern",
            PetKind::Plow => "plow",
            PetKind::Snowling => "snowling",
            PetKind::Emberhorn => "emberhorn",
            PetKind::Tidecaller => "tidecaller",
            PetKind::Frostwyrm => "frostwyrm",
            PetKind::CoinPorter => "coin_porter",
            PetKind::MedSled => "med_sled",
            PetKind::GadgetMule => "gadget_mule",
            PetKind::SteamConvoy => "steam_convoy",
        }
    }
    pub fn max_health(self, minutes: f32) -> f32 {
        let stats = self.stats();
        stats.health + stats.health_per_minute * minutes.max(0.0).floor()
    }
}
/// A pet deals this share of its pet damage to a champion, as physical damage.
pub const PET_CHAMPION_SHARE: f32 = 0.6;
/// Flat basic-attack bonus dealt by champions to lane pets (Guard/Lantern/Plow).
pub const PET_LAST_HIT_BONUS: f32 = 14.0;
/// Pets hit structures this much harder for each minute played.
pub const PET_STRUCTURE_GROWTH: f32 = 0.03;
pub const PET_SPEED: f32 = 2.4;
pub const WAVE_SECONDS: f32 = 25.0;
/// What a Clash pet's hit on a structure is multiplied by. Waves 25 s apart
/// spend less time at a tower than waves 20 s apart did.
pub const PET_STRUCTURE: f32 = 2.5;
/// From here a plow joins every wave instead of every third.
pub const PLOW_EVERY_SECOND_FROM: f32 = 600.0;
/// A plow joins every third wave, and every wave from `PLOW_EVERY_SECOND_FROM`.
pub const PLOW_EVERY: [u32; 2] = [3, 1];
