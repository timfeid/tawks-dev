//! A pet ringout bout and an avatar led Crownfall match. The room owns every hit, cooldown, and score.
use serde_json::{Value, json};

use crate::bout::{ArenaAction, ArenaCommand, ArenaTarget, BodyProfile, Bout, Contestant, Input, Stick};
use crate::ground::{Runner, step_runner};
mod abilities;
mod bot_fights;
mod bot_kits;
mod bot_mind;
mod bots;
mod camps;
mod combat;
mod damage;
mod economy;
mod effects;
mod flow;
pub use flow::{SpotlightActor, SpotlightMinion};
mod harness;
mod items;
mod kits;
mod lesson;
mod map;
mod mechanics;
mod minions;
mod orders;
mod passives;
mod paths;
mod rift;
mod seats;
mod separation;
mod side;
pub use side::{party_trial_options, portal_options, portal_pick, portal_pick_fresh, portal_words};
mod skins;
pub use skins::*;
mod snapshot;
mod spells;
pub use spells::*;
mod stats;
mod step;
mod train;
mod vision;
mod zones;
#[cfg(test)]
mod bot_feel_tests;
#[cfg(test)]
mod bot_tests;
#[cfg(test)]
mod portal_tests;
#[cfg(test)]
mod portal_game_tests;
#[cfg(test)]
mod champion_tests;
#[cfg(test)]
mod combat_tests;
#[cfg(test)]
mod duel_tests;
#[cfg(test)]
mod camp_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod item_tests;
#[cfg(test)]
mod mechanics_tests;
#[cfg(test)]
mod pile_tests;
#[cfg(test)]
mod rift_tests;
#[cfg(test)]
mod seat_tests;
#[cfg(test)]
mod takedown_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod train_tests;
#[cfg(test)]
mod vision_tests;
#[cfg(test)]
mod yule_tests;
mod towers;

use bots::*;
use bot_mind::{BotMind, tier_row};
pub use bot_mind::{BOT_AIM_ERROR, BOT_CARRY_ON, BOT_LEAD, BOT_SIGHT_LAG, BOT_TURN, BOT_UNSEEN};
pub use bots::{BOT_PACK_FROM, SHORT_BOT_PACK_FROM, SHORT_RACE_HEALTH};
use damage::*;
use passives::*;
use zones::*;
pub use camps::*;
use camps::{Camp, CreatureBurn, initial_camps_for_map};
pub use damage::{FOUNTAIN_SHARE, RECAP_SECONDS, REVEAL_ON_ACT, REVEAL_ON_HIT};
pub use economy::*;
pub use effects::*;
pub use flow::*;
use flow::{Flow, Tally};
pub use harness::*;
pub use items::*;
pub use kits::*;
pub use lesson::{LESSON_CHAMPION, LESSON_LAST_TOWERS, LESSON_LEVEL, LESSON_STEPS};
use lesson::Lesson;
pub use map::*;
pub use mechanics::*;
pub use rift::*;
use rift::Rift;
pub use seats::*;
use seats::Seating;
pub use snapshot::stats_of;
pub use stats::*;
pub use step::{FOUNTAIN_RADIUS, RESPAWN_GRACE};
pub use towers::{BACKDOOR_RANGE, BACKDOOR_SHARE};
pub use train::*;
pub use vision::*;
pub use orders::{ATTACK_MOVE_ACQUIRE, ATTACK_MOVE_TIE, INPUT_BUFFER_SECONDS, ORDER_FOG_PATIENCE};
pub use paths::{CROWN_FOOTPRINT, CrownfallPaths, MAX_ROUTE, Route, TOWER_FOOTPRINT};
pub use separation::CHAMPION_RADIUS;
pub use minions::FORMATION;
use orders::Orders;


pub const KEYS: [&str; 2] = ["pet_ringout", "pet_teamfight"];
pub const SHORT_KEY: &str = "pet_crownrush";
pub const SHORT_NAME: &str = "Snowdrift Rush";
pub const SHORT_RULES: &str = "1v1 to 5v5 on a scaling single-lane snow bridge. Break their Crown to win.";
pub const RUSH_2_KEY: &str = "pet_crownrush_2";
pub const RUSH_4_KEY: &str = "pet_crownrush_4";
pub const RUSH_5_KEY: &str = "pet_crownrush_5";
pub const DUEL_KEY: &str = "pet_crownduel";
pub const DUEL_NAME: &str = "Snowdrift Rush 1v1";
pub const DUEL_RULES: &str = "One against one on the Rush lane. Farm, trade, push your pets through two towers and break the Crown.";
pub const YULE_KEY: &str = "pet_yuletide";
pub const YULE_NAME: &str = "Market";
pub const YULE_RULES: &str = "Choose a champion and break the enemy Crown in a snow-lit alpine village. Full 4v4 teams push pet waves down pinched hourglass lanes around the Holiday Market Square, contest Emberhorn and Tidecaller in outer glades, and clash over the central Crown Rift.";
pub const SUMMIT_KEY: &str = "pet_summit";
pub const SUMMIT_NAME: &str = "Summit 5v5";
pub const SUMMIT_RULES: &str = "Five a side across Top, Mid, and Bot lanes. The Crown Rift opens in the NW River Pit while Mid clashes through center.";
pub const TRAIN_KEY: &str = "pet_crowntrain";
pub const TRAIN_NAME: &str = "Crown Train";
pub const TRAIN_RULES: &str = "Five a side payload tug-of-war (15–20 min). Start at Level 6 with free Payload Boots (+65% sprint toward the Train out of combat). Escort the Crown Train through two Checkpoint Gates into the enemy Station, and contest the Summit Overlook Beacon for Steam Overdrive.";
/// Any Crownfall format.
pub fn is_crownfall(key: &str) -> bool {
    key == KEYS[1] || one_lane(key) || key == YULE_KEY || key == SUMMIT_KEY || key == TRAIN_KEY
}
/// Either pet arena, or a Crownfall format.
pub fn is_arena(key: &str) -> bool {
    KEYS.contains(&key) || one_lane(key) || key == YULE_KEY || key == SUMMIT_KEY || key == TRAIN_KEY
}
/// Rush (1v1–5v5): the configurable one-lane map.
pub fn one_lane(key: &str) -> bool {
    matches!(key, SHORT_KEY | DUEL_KEY | RUSH_2_KEY | RUSH_4_KEY | RUSH_5_KEY)
}
/// Map a Rush team size (`1..=5`) to its canonical bout/queue key.
pub fn rush_key_for_size(side: usize) -> &'static str {
    match side.clamp(1, 5) {
        1 => DUEL_KEY,
        2 => RUSH_2_KEY,
        3 => SHORT_KEY,
        4 => RUSH_4_KEY,
        _ => RUSH_5_KEY,
    }
}
/// Champions a side in a Crownfall format.
pub fn side_size(key: &str) -> usize {
    match key {
        DUEL_KEY => DUEL_TEAM,
        RUSH_2_KEY => 2,
        SHORT_KEY => SHORT_TEAM,
        RUSH_4_KEY => 4,
        RUSH_5_KEY | SUMMIT_KEY | TRAIN_KEY => SUMMIT_TEAM,
        _ => 4,
    }
}
pub const SHORT_TEAM: usize = 3;
pub const DUEL_TEAM: usize = 1;
pub const SUMMIT_TEAM: usize = 5;
pub const TRAIN_TEAM: usize = 5;
pub const SHORT_HALF_WIDTH: f32 = 16.5;
// Stands in for the head count wherever pacing is tuned by room size.
const SHORT_FORMAT: usize = 0;
const SHORT_LIMIT: f32 = DRAFT + SHORT_STOP;
/// Rush's hard stop, counted from the end of the draft (15 min ceiling for ~12 min Bo3 matches).
pub const SHORT_STOP: f32 = 900.0;
/// Seconds after the draft at which Rush's overtime starts: knock-outs last
/// their full length and structures take `SHORT_OVERTIME_STRUCTURE` times
/// the damage. Nothing falls by the clock; a tower still has to be hit.
pub const SHORT_OVERTIME: f32 = 660.0;
pub const SHORT_OVERTIME_STRUCTURE: f32 = 2.0;
/// A plow in every overtime wave slowed bot matches down, so overtime keeps
/// the plow in every second wave.
pub const SHORT_OVERTIME_PLOWS: bool = false;
const SHORT_LANE: usize = 2;
const CONCEDE_VOTE: f32 = 30.0;
pub const NAMES: [&str; 2] = ["Skyline Scramble", "Snowdrift"];
pub const RULES: [&str; 2] = [
    "Launch rivals out of the ring. Small pets move quickly; broad pets hit farther and harder, and resist launches. Charge a heavy strike for a knockout.",
    "Choose a champion and break the enemy Crown. Full teams push pet waves down two lanes: a solo laner on top, a Carry and Support on the bottom, and a Roamer who clears the camps on the pond and ganks. Break the outer and inner tower of either lane to reach the last tower, then the Crown. Stand in the Crown Rift's circle when it opens to pull it your way and empower your pets.",
];
pub const CHAMPIONS: &[&str] = &[
    "Pyra",
    "Nyx",
    "Orrin",
    "Bram",
    "Aegis-7",
    "Jolt",
    "Sno",
    "Solis",
    "Mako-9",
    "Pip",
    "Mortadell",
    "Dredge",
    "Velor",
    "Fenn",
    "Kipp",
    "Luma",
    "Ignis",
    "Valk-4",
    "Bogg",
    "Aurelia",
    "Barnaby",
    "Marrow",
    "Slick",
    "Eira",
    "Kurogane",
    "Orson",
    "Torvald",
    "Bramble",
    "Inspector Bao",
    "Sylph",
    "Pango",
    "Rocco",
    "Bruin",
    "Cobb",
    "Prism",
    "Banshee Mara",
    "Vexis",
    "Gordie",
    "Slyth",
    "Selene",
    "Vesper",
    "Gill",
    "Tuku",
    "Glim",
    "Finley",
    "Rivet",
    "Borus",
    "Pippin",
    "Newt",
    "Quackwell",
];
pub const CHAMPION_UNLOCK_TICKETS: u32 = 5;
pub const STARTER_CHAMPIONS: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 11];
pub fn is_starter_champion(champ: usize) -> bool {
    STARTER_CHAMPIONS.contains(&champ)
}
pub fn champion_slug(champ: usize) -> String {
    CHAMPIONS[champ % CHAMPIONS.len()]
        .to_ascii_lowercase()
        .replace([' ', '-'], "_")
}
/// Prior slugs for renamed champions so players who unlocked them before a rename
/// retain both champion and skin entitlements.
pub fn champion_legacy_slugs(champ: usize) -> &'static [&'static str] {
    match champ % CHAMPIONS.len() {
        0 => &["cinderfox"],
        1 => &["shadepaw"],
        2 => &["runewisp", "runebot"],
        3 => &["thornhide"],
        4 => &["misttail", "medidrone"],
        5 => &["voltkit"],
        6 => &["frostmole", "frosty"],
        7 => &["sunhound"],
        8 => &["tidemink", "mechashark"],
        9 => &["sporeling", "prismink", "inksplash"],
        10 => &["flintfinch", "meatboy"],
        11 => &["hookbill", "krakbeard"],
        12 => &["sleetjaw", "nightfang"],
        13 => &["duskquill", "foxbow"],
        14 => &["brambleback", "voltram", "jolthare", "voltbun"],
        15 => &["glimmerbell", "flutterbell"],
        16 => &["cinderclaw", "lavahound", "ashenlord"],
        17 => &["tinkertusk", "morserbot"],
        18 => &["miretoad"],
        19 => &["starweaver", "starjelly"],
        20 => &["kestrel", "skygriff"],
        21 => &["rumblehorn", "rexbone"],
        22 => &["sootwhisker", "toxipaw"],
        23 => &["borealis"],
        24 => &["nightlynx", "shinkage"],
        25 => &["ironpaw", "anvilbear"],
        26 => &["rimebull"],
        27 => &["gritfang", "shellbash"],
        28 => &["cragbeaver", "detecpanda"],
        29 => &["vesperwing", "stormwitch"],
        30 => &["kettleshell", "steampango"],
        31 => &["snapjaws", "knucklepaw"],
        32 => &["honeygrit", "buzzzbear"],
        33 => &["quillstride", "cluckblade"],
        34 => &["glassveil"],
        35 => &["echojay", "micpigeon", "grimwail"],
        36 => &["flickerfang", "mantisnip"],
        37 => &["sootbarrel", "bombabeetle"],
        38 => &["gossamer", "whipviper"],
        39 => &["loommoth"],
        40 => &["clockowl"],
        41 => &["spitjet", "chompjet"],
        42 => &["pebblepop", "pengupop"],
        43 => &["snapclaw", "crabulb"],
        44 => &["puffguard", "triggerfin"],
        45 => &["bunkercrab", "scrapclaw"],
        46 => &["tuskram"],
        47 => &["chinchime", "hamchime"],
        48 => &["axlbloom", "salabloom"],
        49 => &["quirkybill", "portalduck"],
        _ => &[],
    }
}
pub fn unlocked_from_wardrobe(owned: &[String]) -> Vec<usize> {
    let mut unlocked = STARTER_CHAMPIONS.to_vec();
    for i in 0..CHAMPIONS.len() {
        let slug = champion_slug(i);
        let matches = |s: &str| {
            let short = format!("champ-{s}");
            let full = format!("tawkathon-champ-{s}");
            owned.iter().any(|id| id == &short || id == &full)
        };
        if matches(&slug) || champion_legacy_slugs(i).iter().any(|s| matches(s)) {
            unlocked.push(i);
        }
    }
    unlocked.sort_unstable();
    unlocked.dedup();
    unlocked
}
pub const ROLES: [&str; 50] = [
    "the hearth-fox",
    "the unseen claw",
    "the prism construct",
    "the crag colossus",
    "the polarity medic",
    "the railgun hare",
    "the winter's wrath",
    "the solar hound",
    "the riptide engine",
    "the chroma painter",
    "the siege cask",
    "the abyssal corsair",
    "the inkblade",
    "the barbed dune",
    "the arc bounder",
    "the gossamer chime",
    "the ashen forgemaster",
    "the cogwheel battery",
    "the gullet king",
    "the abyssal bloom",
    "the rift pinballer",
    "the graveyard hound",
    "the aerosol bandit",
    "the aurora stag",
    "the crimson fold",
    "the crucible bear",
    "the glacier horn",
    "the iron carapace",
    "the frost sleuth",
    "the tempest blade",
    "the boiler-jet",
    "the brass alley",
    "the espresso roar",
    "the razor rooster",
    "the mirage stalker",
    "the hollow choir",
    "the silk reaper",
    "the frozen snipe",
    "the twin-coil",
    "the lunar weaver",
    "the midnight toller",
    "the hydro-prism",
    "the cragslider",
    "the prism crab",
    "the gatling guppy",
    "the junkyard titan",
    "the tusk avalanche",
    "the scale-chime",
    "the immortal alchemist",
    "the rift-hopper",
];
pub const ABILITIES: [[&str; 4]; 50] = [
    ["Ember Orb", "Dazzle", "Hearth Ring", "Cinderfall"],
    ["Shadow Fang", "Living Shadow", "Shadow Slash", "Final Cut"],
    ["Pulse Bolt", "Stasis Beam", "Prism Relay", "Orbital Singularity"],
    ["Fault Slam", "Monolith Shell", "Tremor Vault", "Continental Clamp"],
    ["Plasma Dart", "Mag-Heal", "Pulse Ribbon", "Magnetic Polarity"],
    ["Volt Shot", "Spark Snare", "Roll", "Rail Surge"],
    ["Packed Slag", "Glacial Wave", "Blizzard Blink", "Glacier Drop"],
    ["Sunfang Lunge", "Solar Flare", "Comet Pounce", "Supernova Meteor"],
    ["Tide Chomp", "Plasma Bubble", "Turbine Whirlpool", "Tidal Surge"],
    ["Cyan Inkjet", "Magenta Splat", "Gold Ink-Hop", "Turf Canvas"],
    ["Meat Stretch", "Meat Rush", "Meatball Lob", "Salami Siege"],
    ["Pirate Hook", "Anchor Yank", "Sea Buoy", "Soul Voodoo"],
    ["Ink Blot", "Ink Trail", "Quill Lunge", "Final Stroke"],
    ["Piercing Arrow", "Arrow Recall", "Fox Vault", "Arrow Volley"],
    ["Arc Bolt", "Chain Discharge", "Volt Zip", "Gigavolt Skyfall"],
    ["Sparkle Bolt", "Bell Tether", "Rescue Ribbon", "Golden Chime"],
    ["Pyre Strike", "Blast Furnace", "Molten Surge", "Cataclysmic Inferno"],
    ["Cogwheel Ricochet", "Heliblade Sentry", "Overclock Pulse", "Arc-Magnet Salvo"],
    ["Tongue Lash", "Deep Croak", "Belly Bounce", "Swallow Whole"],
    ["Jelly Orb", "Tidal Whip", "Tentacle Pull", "Abyssal Bloom"],
    ["Ball Launch", "Spring Bumper", "Flip & Tilt", "Multiball!"],
    ["Bury & Dig", "Fetch!", "Tug-of-War", "Mark Territory"],
    ["Acid Spray", "Fume Spray", "Aerosol Spark", "Toxic Spraydown"],
    ["Antler Arc", "Aurora Veil", "Radiant Hoof", "Aurora Swap"],
    ["Origami Star", "Bamboo Leap", "Crimson Lunge", "Origami Sever"],
    ["Hurl Anvil", "Ringing Quake", "Chain Yank", "Crucible Slam"],
    ["Glacier Toss", "Hearth Bell", "Icebreaker Stomp", "Avalanche Stampede"],
    ["Snap Bite", "Shell Guard", "Shell Charge", "Shell Slam"],
    ["Ice Barricade", "Crystal Shatter", "Shoulder Check", "Glacier Fortress"],
    ["Gale Crescent", "Tempest Beacon", "Twilight Gust", "Storm Shift"],
    ["Boiler Grapple", "Shell Clamp", "Steam-Jet Roll", "Overpressure Meltdown"],
    ["Haymaker Flick", "Knuckle Rush", "Alley Sidestep", "Sonic Uppercut"],
    ["Snarl & Maul", "Espresso Brace", "Beehive Toss", "Summon Grizzle"],
    ["Bouncing Feathers", "Wing Fan", "Feather Pin", "Rooster Tempest"],
    ["Lash & Reel", "Mirror Cyclone", "Ghost Step", "Mirror Clone"],
    ["Death Shriek", "Haunting Wail", "Spectral Swoop", "Phantom Encore"],
    ["Web Snare", "Mantis Feint", "Ambush Pounce", "Silk Thunderdome"],
    ["Slap Shot", "Give & Go", "Power Skate", "Overtime Slapshot"],
    ["Twin Fang Spray", "Scale Harden", "Viper Lash", "Twin Fate Tether"],
    ["Lunar Spindle", "Silk Snare", "Flutter Veil", "Puppet Strings"],
    ["Pendulum Feather", "Hourglass Mark", "Swoop Rewind", "Midnight Toll"],
    ["Pressure Jet", "Puddle Lob", "Riptide Blast", "Prism Ricochet"],
    ["Skip Stone", "Ice Crack", "Belly-Slide", "Penguin Slingshot"],
    ["Prism Flash", "Blue Floodlight", "Red Overdrive", "Prism High-Beam"],
    ["Machine Gun Burst", "Recoil Shockwave", "Spin-Leap Slam", "Squad Chorus"],
    ["Scrap Swing", "Trash Barrage", "Can Shield", "Crane Drop"],
    ["Tusk Cleave", "Tusk Fling", "Mammoth Stomp", "Glacial Katamari"],
    ["Cheek Puff", "Bell Bath", "Static Fluff", "Scale Chime"],
    ["Bubble Tether", "Gill Pulse", "Slippery Dash", "Immortal Vial"],
    ["Warp Quack", "Bill Scoop", "Duck Dive", "Wormhole Gate"],
];
pub const TEAM_ROLES: [&str; 4] = ["Frontline", "Damage", "Control", "Healer"];
pub const TEAM_POSITIONS: [&str; 4] = ["Top", "Bottom Carry", "Bottom Support", "Mid Roamer"];
pub const SUMMIT_POSITIONS: [&str; 5] = ["Top", "Bottom Carry", "Bottom Support", "Roamer", "Mid"];
pub const ROLE_SHORT_NAMES: [&str; 5] = ["Top", "Carry", "Support", "Roamer", "Mid"];
pub const ROLE_TINY_NAMES: [&str; 5] = ["Top", "Cry", "Sup", "Rmr", "Mid"];
/// Each champion's two intended roles: `[primary, secondary]`
/// (`0 = Top, 1 = Carry, 2 = Support, 3 = Roamer, 4 = Mid`).
pub const CHAMPION_POSITIONS: [[usize; 2]; 50] = [
    [4, 1], // 0  Cinderfox    Mid / Carry
    [3, 4], // 1  Shadepaw     Roamer / Mid
    [4, 1], // 2  Runewisp     Mid / Carry
    [0, 2], // 3  Thornhide    Top / Support
    [2, 4], // 4  Misttail     Support / Mid
    [1, 4], // 5  Voltkit      Carry / Mid
    [4, 2], // 6  Frostmole    Mid / Support
    [3, 0], // 7  Sunhound     Roamer / Top
    [2, 4], // 8  Tidemink     Support / Mid
    [4, 2], // 9  Prismink     Mid / Support
    [1, 0], // 10 Flintfinch   Carry / Top
    [2, 4], // 11 Hookbill     Support / Mid
    [4, 3], // 12 Velor        Mid / Roamer
    [3, 1], // 13 Duskquill    Roamer / Carry
    [4, 3], // 14 Jolthare     Mid / Roamer
    [2, 4], // 15 Glimmerbell  Support / Mid
    [0, 3], // 16 Cinderclaw   Top / Roamer
    [1, 4], // 17 Tinkertusk   Carry / Mid
    [2, 0], // 18 Miretoad     Support / Top
    [4, 1], // 19 Starweaver   Mid / Carry
    [1, 3], // 20 Kestrel      Carry / Roamer
    [0, 3], // 21 Rumblehorn   Top / Roamer
    [4, 1], // 22 Sootwhisker  Mid / Carry
    [2, 0], // 23 Borealis     Support / Top
    [3, 4], // 24 Nightlynx    Roamer / Mid
    [0, 3], // 25 Ironpaw      Top / Roamer
    [2, 3], // 26 Rimebull     Support / Roamer
    [0, 3], // 27 Gritfang     Top / Roamer
    [0, 2], // 28 Cragbeaver   Top / Support
    [4, 3], // 29 Vesperwing   Mid / Roamer
    [0, 3], // 30 Kettleshell  Top / Roamer
    [3, 0], // 31 Snapjaws     Roamer / Top
    [0, 2], // 32 Honeygrit    Top / Support
    [3, 0], // 33 Quillstride  Roamer / Top
    [3, 4], // 34 Glassveil    Roamer / Mid
    [4, 3], // 35 Echojay      Mid / Roamer
    [3, 0], // 36 Flickerfang  Roamer / Top
    [1, 4], // 37 Sootbarrel   Carry / Mid
    [4, 2], // 38 Gossamer     Mid / Support
    [4, 1], // 39 Loommoth     Mid / Carry
    [1, 4], // 40 Clockowl     Carry / Mid
    [1, 4], // 41 Spitjet      Carry / Mid
    [1, 3], // 42 Pebblepop    Carry / Roamer
    [1, 4], // 43 Snapclaw     Carry / Mid
    [0, 2], // 44 Puffguard    Top / Support
    [0, 2], // 45 Bunkercrab   Top / Support
    [3, 0], // 46 Tuskram      Roamer / Top
    [2, 4], // 47 Chinchime    Support / Mid
    [2, 4], // 48 Axlbloom     Support / Mid
    [4, 2], // 49 Quirkybill   Mid / Support
];
pub fn champion_positions(champion: usize) -> [usize; 2] {
    CHAMPION_POSITIONS[champion % CHAMPIONS.len()]
}
pub fn champion_roles_label(champion: usize) -> String {
    let [a, b] = champion_positions(champion);
    format!("{} / {}", ROLE_SHORT_NAMES[a], ROLE_SHORT_NAMES[b])
}
pub fn champion_roles_short(champion: usize) -> String {
    let [a, b] = champion_positions(champion);
    format!("{} / {}", ROLE_TINY_NAMES[a], ROLE_TINY_NAMES[b])
}
pub const CHAMPION_ROLE: [usize; 50] = [
    1, 1, 2, 0, 3, 1, 2, 0, 3, 2, 1, 0, 1, 1,
    1, 3, 0, 1, 0, 2, 1, 2, 1, 0, 1, 0, 0, 0, 2, 1,
    0, 0, 0, 0, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 0, 0, 0, 3, 3, 2,
];
pub const ROLE_DEFAULT: [usize; 5] = [3, 5, 4, 2, 0];
/// A basic attack's shot leaves this far in front of the champion and lands
/// on touching the target's body.
pub const ATTACK_MUZZLE: f32 = 0.8;
/// A shot lands on a pet from this far off its middle.
const PET_SHOT_REACH: f32 = 0.4;
const ATTACK_SHOT_RADIUS: f32 = 0.38;
/// How near the middle of a champion a basic attack's shot lands.
pub const ATTACK_TOUCH: f32 = ATTACK_SHOT_RADIUS + 0.45;
/// Champion body radius used for non-basic skillshot hit checks and aim guides.
pub const SKILLSHOT_CHAMPION_RADIUS: f32 = 0.65;
/// Whether a champion suits a position: what bots draft and what the draft
/// recommends. Every champion suits two roles (primary + secondary flex).
/// People may take any champion in any position.
pub fn champion_allowed(position: usize, champion: usize) -> bool {
    if position >= SUMMIT_POSITIONS.len() {
        return false;
    }
    let [primary, secondary] = champion_positions(champion);
    position == primary || position == secondary
}
/// The lobby's four bot levels as Crownfall's three difficulties: Easy,
/// Steady, and Sharp for the upper two.
pub fn lobby_skill(level: f32) -> f32 {
    if level < 0.3 { 0.35 } else if level < 0.6 { 0.7 } else { 0.95 }
}
pub const DRAFT: f32 = 45.0;
pub const LIMIT: f32 = 720.0;
/// The hard stop of a Clash, counted from the end of the draft.
pub const CLASH_SECONDS: f32 = 42.0 * 60.0;
const RING_LIMIT: f32 = 60.0;
pub const RING: f32 = 11.5;
const MAX_HP: f32 = 240.0;
// A target that was in range when a basic attack began can keep moving during
// the windup. The swing still releases unless it escapes substantially.
const AUTO_RELEASE_LEASH: f32 = 1.5;
/// Health of an outer, an inner and the last tower, and of a Crown, in a
/// full 4v4 Clash (~25 min target).
pub const TOWER_HP: [f32; 3] = [8900.0, 16000.0, 17800.0];
pub const CROWN_HP: f32 = 22200.0;
/// 3v3 Snowdrift Showdown baseline towers & Crown (~12 min target with Roaming Crown Hill).
pub const SHORT_TOWER_HP: [f32; 2] = [3600.0, 4400.0];
pub const SHORT_CROWN_HP: f32 = 5800.0;
pub const SHORT_PET_STRUCTURE: f32 = 1.0;
pub const SHORT_HIT_CAP: f32 = 0.1;
pub const SHORT_RESPAWN_GROWS_FROM: f32 = 240.0;
/// The share of a hit a Rush tower takes with no enemy pet beside it: all
/// of it. With the backdoor rule a won fight rarely had pets at the tower
/// in time, and most bot matches ran to the hard stop.
pub const SHORT_BACKDOOR_SHARE: f32 = 1.0;
/// The numbers a pacing pass turns. A match plays with the defaults; the
/// measuring harness may hand a match other values before it starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub tower_hp: [f32; 3],
    pub crown_hp: f32,
    pub structure_share: [f32; 3],
    pub surge_seconds: [f32; 3],
    pub surge_pet: f32,
    /// What a champion's basic attack and a Clash pet's hit on a structure
    /// are multiplied by.
    pub champion_structure: f32,
    pub pet_structure: f32,
    /// Seconds after the draft at which the first Rift opens, and from a
    /// capture to the next opening.
    pub rift_first: f32,
    pub rift_return: f32,
    /// How much harder the team with fewer towers pulls the Rift.
    pub rift_trailing_pull: f32,
    /// Seconds into a match from which bots in a group take a tower
    /// without pets.
    pub pack_from: f32,
    pub short_tower_hp: [f32; 2],
    pub short_crown_hp: f32,
    /// Seconds after the draft at which Rush's overtime starts, what a
    /// structure takes from then on and whether every wave brings a plow.
    pub short_overtime: f32,
    pub short_overtime_structure: f32,
    pub short_overtime_plows: bool,
    /// What a pet's hit on a structure is multiplied by in Rush.
    pub short_pet_structure: f32,
    /// The most of a Rush structure one basic attack takes.
    pub short_hit_cap: f32,
    /// Seconds after the draft from which a Rush knock-out grows from
    /// `SHORT_RESPAWN_SHARE` of its Clash length to the whole of it at overtime.
    pub short_respawn_grows_from: f32,
    pub short_pack_from: f32,
    /// The share of a hit a Rush tower takes with no enemy pet beside it.
    pub short_backdoor: f32,
    /// In Rush's race for the Crowns a bot backs away from enemy pets only
    /// under this share of its health.
    pub short_race_health: f32,
    /// The hard stop on the Rush map, counted from the end of the draft.
    pub short_stop: f32,
    /// Bot behaviours a measuring run switches off, one bit each
    /// (`BOT_*` in `bots.rs`), to compare with and without.
    pub bots_off: u32,
    /// Seconds between waves in Clash and in Rush, and what lane pet gold
    /// and experience are multiplied by.
    pub wave_seconds: f32,
    pub short_wave_seconds: f32,
    pub pet_gold: f32,
    pub pet_xp: f32,
    /// A plow comes with every this many waves: Clash before and after
    /// `PLOW_EVERY_SECOND_FROM`, and Rush.
    pub plow_every: [u32; 2],
    pub short_plow_every: u32,
}
impl Default for Tuning {
    fn default() -> Self {
        Self { tower_hp: TOWER_HP, crown_hp: CROWN_HP,
            structure_share: STRUCTURE_SHARE, surge_seconds: SURGE_SECONDS,
            surge_pet: SURGE_PET, champion_structure: 1.0, pet_structure: PET_STRUCTURE,
            rift_first: RIFT_FIRST, rift_return: RIFT_RETURN,
            rift_trailing_pull: RIFT_TRAILING_PULL,
            pack_from: BOT_PACK_FROM, short_tower_hp: SHORT_TOWER_HP,
            short_crown_hp: SHORT_CROWN_HP, short_overtime: SHORT_OVERTIME,
            short_overtime_structure: SHORT_OVERTIME_STRUCTURE,
            short_overtime_plows: SHORT_OVERTIME_PLOWS,
            short_pet_structure: SHORT_PET_STRUCTURE,
            short_hit_cap: SHORT_HIT_CAP,
            short_respawn_grows_from: SHORT_RESPAWN_GROWS_FROM,
            short_pack_from: SHORT_BOT_PACK_FROM, short_backdoor: SHORT_BACKDOOR_SHARE,
            short_race_health: SHORT_RACE_HEALTH, short_stop: SHORT_STOP, bots_off: 0,
            wave_seconds: WAVE_SECONDS, short_wave_seconds: SHORT_WAVE_SECONDS,
            pet_gold: 1.0, pet_xp: 1.0, plow_every: PLOW_EVERY, short_plow_every: SHORT_PLOW_EVERY }
    }
}
impl Tuning {
    /// A Duel's numbers: Rush's, with one champion a side to push them.
    pub fn duel() -> Self {
        Self { short_tower_hp: DUEL_TOWER_HP, short_crown_hp: DUEL_CROWN_HP,
            short_overtime: DUEL_OVERTIME, short_respawn_grows_from: DUEL_RESPAWN_GROWS_FROM,
            short_pack_from: DUEL_OVERTIME, short_stop: DUEL_STOP, pet_gold: DUEL_PET_GOLD,
            pet_xp: DUEL_PET_XP, ..Self::default() }
    }
    /// 4v4 Snowdrift Clash's numbers: accelerated gold & XP pacing so carries/enchanters
    /// hit 2.5-3+ items and every role hits Lv 6 for the 5:00 Rift.
    pub fn clash() -> Self {
        Self {
            pet_gold: CLASH_PET_GOLD,
            pet_xp: CLASH_PET_XP,
            ..Self::default()
        }
    }
    /// Auto-scaling single-lane Showdown tuning for any team size `side >= 1`
    /// targeting ~4 min per player per side (minimum ~8 min at 1v1, 12m at 3v3, 16m at 4v4, 20m at 5v5).
    pub fn showdown(side: usize) -> Self {
        match side {
            0 | 1 => Self::duel(),
            2 => Self {
                short_tower_hp: [2150.0, 2650.0],
                short_crown_hp: 3500.0,
                short_overtime: 540.0,
                short_respawn_grows_from: 210.0,
                short_pack_from: 330.0,
                short_stop: 1200.0,
                ..Self::default()
            },
            3 => Self::default(),
            4 => Self {
                short_tower_hp: [6000.0, 7800.0],
                short_crown_hp: 10200.0,
                short_overtime: 900.0,
                short_respawn_grows_from: 330.0,
                short_pack_from: 540.0,
                short_stop: 1800.0,
                ..Self::default()
            },
            5 => Self {
                short_tower_hp: [9200.0, 12200.0],
                short_crown_hp: 16400.0,
                short_overtime: 1140.0,
                short_respawn_grows_from: 420.0,
                short_pack_from: 660.0,
                short_stop: 2400.0,
                ..Self::default()
            },
            n => {
                let extra = (n - 5) as f32;
                Self {
                    short_tower_hp: [9200.0 + 3200.0 * extra, 12200.0 + 4400.0 * extra],
                    short_crown_hp: 16400.0 + 6200.0 * extra,
                    short_overtime: 1140.0 + 240.0 * extra,
                    short_respawn_grows_from: 420.0 + 90.0 * extra,
                    short_pack_from: 660.0 + 120.0 * extra,
                    short_stop: 2400.0 + 480.0 * extra,
                    ..Self::default()
                }
            }
        }
    }
    /// Summit 5v5's numbers: beefier towers and Crown across three lanes (~30 min target),
    /// plus slightly slower Rift openings for a fuller laning phase.
    pub fn summit() -> Self {
        Self {
            tower_hp: SUMMIT_TOWER_HP,
            crown_hp: SUMMIT_CROWN_HP,
            rift_first: SUMMIT_RIFT_FIRST,
            rift_return: SUMMIT_RIFT_RETURN,
            ..Self::default()
        }
    }
    /// 5v5 Crown Train numbers (15–20 min payload tug-of-war across 2 Checkpoint Gates + Crown Station).
    pub fn train() -> Self {
        Self {
            tower_hp: TRAIN_TOWER_HP,
            crown_hp: TRAIN_CROWN_HP,
            pet_gold: 1.0,
            pet_xp: 1.0,
            wave_seconds: 9999.0,
            ..Self::default()
        }
    }
}
/// 5v5 Crown Train Checkpoint Gates (Outer, Inner) and Crown Station HP (15–20 min target).
pub const TRAIN_TOWER_HP: [f32; 3] = [20000.0, 26000.0, 26000.0];
pub const TRAIN_CROWN_HP: f32 = 34000.0;
pub const TRAIN_START_LEVEL: u8 = 6;
pub const TRAIN_START_GOLD: u16 = 1600;
/// 4v4 Snowdrift Clash minion/camp gold and XP multipliers.
pub const CLASH_PET_GOLD: f32 = 1.25;
pub const CLASH_PET_XP: f32 = 1.15;
/// Summit 5v5 towers, Crown, Rift cadence, and post-draft safety cap (48 minutes, ~32–35 min avg).
pub const SUMMIT_TOWER_HP: [f32; 3] = [9400.0, 16400.0, 18400.0];
pub const SUMMIT_CROWN_HP: f32 = 23200.0;
pub const SUMMIT_RIFT_FIRST: f32 = 360.0;
pub const SUMMIT_RIFT_RETURN: f32 = 240.0;
pub const SUMMIT_LIMIT: f32 = 48.0 * 60.0;
/// 1v1 Showdown / Duel towers and Crown (~8 min target).
pub const DUEL_TOWER_HP: [f32; 2] = [1050.0, 1200.0];
pub const DUEL_CROWN_HP: f32 = 1750.0;
/// Seconds after the draft at which a 1v1 Showdown's overtime starts.
pub const DUEL_OVERTIME: f32 = 480.0;
pub const DUEL_STOP: f32 = 600.0;
pub const DUEL_RESPAWN_GROWS_FROM: f32 = 180.0;
/// Duel starts at level 6 with core item gold, snappy wave XP, and boosted lane gold.
pub const DUEL_PET_XP: f32 = 1.0;
pub const DUEL_PET_GOLD: f32 = 1.5;
pub const DUEL_START_LEVEL: u8 = 6;
pub const DUEL_START_GOLD: u16 = 1400;
/// Smaller Clash sizes have fewer champions to bring a structure down:
/// the share of a full Clash's structure health at one, two and three a side.
pub const STRUCTURE_SHARE: [f32; 3] = [0.6, 0.85, 0.85];
fn structure_share(player_count: usize, tuning: &Tuning) -> f32 {
    match player_count {
        0..=2 => tuning.structure_share[0],
        3..=4 => tuning.structure_share[1],
        5..=6 => tuning.structure_share[2],
        _ => 1.0,
    }
}
pub const SPAR_HP: f32 = 600.0;
const SPAR_SHOT: f32 = 30.0;
pub const SHORT_WAVE_SECONDS: f32 = 18.0;
pub const SHORT_PLOW_EVERY: u32 = 2;
/// The level whose stats the draft preview plays with.
pub const PREVIEW_LEVEL: u8 = 6;
pub const CROWN_SHIELD_END: f32 = 90.0;
pub const ARENA_RADIUS: f32 = 53.0;
/// Lane centrelines: top, bottom, and the single Rush lane. The camera looks
/// from +z toward -z, so the top lane, toward the top of the screen and of
/// the minimap, is the one at negative z.
pub const LANE_Z: [f32; 3] = [-35.0, 35.0, 0.0];
/// The lane a position plays in: top (0), carry/support bottom (1), mid (2), or roamer (none).
pub fn position_lane(position: usize) -> Option<usize> {
    match position { 0 => Some(0), 1 | 2 => Some(1), 4 => Some(2), _ => None }
}
pub fn lane_path_z(lane: usize, x: f32) -> f32 {
    let phase = x.clamp(-36.0, 36.0) * std::f32::consts::PI / 36.0;
    let bend = phase.sin();
    let shoulder = (2.0 * phase).sin();
    LANE_Z[lane] + lane_sign(lane) *
        (8.2 * bend * bend + 1.5 * shoulder * shoulder)
}
// The short map's lane runs straight through the middle; `signum` would call zero positive.
fn lane_sign(lane: usize) -> f32 {
    if LANE_Z[lane] == 0.0 { 0.0 } else { LANE_Z[lane].signum() }
}
fn balanced_step_order(count: usize, turn: u64, seed: u64) -> Vec<usize> {
    if count == 0 { return Vec::new(); }
    let phase = turn.wrapping_add(seed);
    let mut order = (0..count).collect::<Vec<_>>();
    order.rotate_left((phase % count as u64) as usize);
    // A rotation alone still lets an earlier roster entry act before its next
    // neighbor on all but one tick. Reverse each full cycle so every pair gets
    // the same number of first actions, regardless of roster position.
    if (phase / count as u64) % 2 == 1 { order.reverse(); }
    order
}
pub const CROWN_POS: [(f32, f32); 2] = [(-39.0, 0.0), (39.0, 0.0)];
/// Snow piles: four on the pond at the mouths of the Snowling clearings,
/// four on the outer edge of the lanes and two on the frozen stream between
/// a lane and the gap in the boards.
pub const BRUSH: [(f32, f32); 10] = [(17.0, 10.0), (17.0, -10.0), (-17.0, 10.0), (-17.0, -10.0),
    (-7.0, -44.5), (7.0, -44.5), (-7.0, 44.5), (7.0, 44.5), (0.0, -29.5), (0.0, 29.5)];
/// The warming hut: where a champion comes back, heals and shops.
pub const HUT_POS: [(f32, f32); 2] = [(-45.0, 0.0), (45.0, 0.0)];
/// The frozen stream: a champion on it glides.
pub const STREAM_HALF_WIDTH: f32 = 2.5;
pub const STREAM_Z: (f32, f32) = (9.0, 35.0);
pub const GLIDE_HASTE: f32 = 0.15;
pub fn on_stream(x: f32, z: f32) -> bool {
    x.abs() <= STREAM_HALF_WIDTH && (STREAM_Z.0..=STREAM_Z.1).contains(&z.abs())
}
/// Seconds between the Crown breaking and the result, while everything
/// stands still and the Crown shatters.
pub const CROWN_FALL_SECONDS: f32 = 3.0;
/// The wall shapes of one quarter of the map, as (x from, x to, z from, z
/// to); the other three quarters mirror them. In order: the two runs of rink
/// boards between a lane and the pond, with the side gate between them and
/// the frozen stream's gap at x = 0; a side of a buff den; the ridge between
/// the den and the gate; the base side, the boards side, the Rift side and
/// the middle side of a Snowling clearing, which leave a mouth toward the
/// Rift and a gap toward the middle; and the rock on the flank between the
/// boards and the lane.
const WALL_SHAPES: [(f32, f32, f32, f32); 9] = [
    (3.5, 11.0, 22.0, 24.5), (17.0, 28.0, 22.0, 24.5),
    (5.5, 7.0, 13.0, 22.0),
    (11.0, 13.0, 11.0, 17.0),
    (28.0, 29.5, 6.0, 18.5), (20.0, 28.0, 17.0, 18.5), (20.0, 21.5, 12.5, 17.0),
    (20.0, 24.0, 4.5, 6.0),
    (19.0, 25.0, 29.5, 31.5),
];
/// How many of `JUNGLE_WALLS`, from the start, are rink boards running along
/// x. The rest are ice ridges and rocks, some of them long in z.
pub const BOARD_WALLS: usize = 8;
const fn mirrored_walls() -> [(f32, f32, f32, f32); WALL_SHAPES.len() * 4] {
    let mut walls = [(0.0, 0.0, 0.0, 0.0); WALL_SHAPES.len() * 4];
    let mut shape = 0;
    while shape < WALL_SHAPES.len() {
        let (x0, x1, z0, z1) = WALL_SHAPES[shape];
        walls[shape * 4] = (x0, x1, z0, z1);
        walls[shape * 4 + 1] = (-x1, -x0, z0, z1);
        walls[shape * 4 + 2] = (x0, x1, -z1, -z0);
        walls[shape * 4 + 3] = (-x1, -x0, -z1, -z0);
        shape += 1;
    }
    walls
}
// Walking cannot pass through a wall, a basic attack, a skillshot and sight
// stop at one, and the gaps between them are the ways through. Dashes stop
// at a wall; a leap, Blink and Warp cross one.
pub const JUNGLE_WALLS: [(f32, f32, f32, f32); WALL_SHAPES.len() * 4] = mirrored_walls();
pub const PORTALS: [(f32, f32); 2] = [(-12.0, 0.0), (12.0, 0.0)];
/// Seconds a pad waits for somebody from the other team.
pub const PORTAL_WAIT: f32 = 10.0;
/// A portal duel still going after this long is decided where the balls are.
pub const PORTAL_DUEL_CAP: f32 = 25.0;
/// The duel's platform shrinks between these seconds until nothing is left.
pub const PORTAL_DUEL_SHRINK: (f32, f32) = (3.0, 18.0);
/// A struck ball in a portal duel steers back from the rim a little weaker
/// than it rolls, where the standalone round gives it nearly three times
/// the grip: duels end on a knock-off, not on the platform leaving.
pub const PORTAL_DUEL_GRIP: f32 = 0.8;
/// The full-blown sports, racing, and action minigames used for Snowdrift Portal Duels & Party Trials.
pub const PORTAL_GAMES: &[&str] = &[
    "soccer",
    "hockey",
    "basketball",
    "football",
    "volleyball",
    "tennis",
    "jetski",
    "kart",
    "bumper",
    "coins",
    "powder",
    "race",
    "flux_skip",
    "rime",
];
/// Seconds every portal minigame but Bumper Balls runs for; it is scored
/// at its own end like the full round.
pub const PORTAL_GAME_SECONDS: f32 = 20.0;
/// Seconds the picked minigame is named on screen with a 3..2..1 countdown before it starts.
pub const PORTAL_INTRO: f32 = 3.0;
/// Experience for winning a portal duel, and for losing or drawing one.
pub const PORTAL_XP: (u16, u16) = (80, 20);
/// Additional portal duel experience per second the minigame lasted, matching
/// lane wave soak (~147 XP per 25 s) so roamers do not fall behind during
/// longer minigames.
pub const PORTAL_XP_PER_SECOND: f32 = 5.5;
/// Both pads close for this long after a duel.
pub const PORTAL_COOLDOWN: f32 = 180.0;
/// Both pads close for this long after a wait nobody answered.
pub const PORTAL_LAPSE_COOLDOWN: f32 = 20.0;
/// A bot does not open another wait this soon after its team's lapsed.
const PORTAL_BOT_RETRY: f32 = 150.0;
/// Untouchable seconds after coming back from the portal duel.
pub const SIDE_RETURN_GRACE: f32 = 3.0;
/// Rift Shards required to awaken the Rift (resets to 0 after the Rift is captured).
pub const PARTY_TRIAL_SHARDS: u8 = 10;
/// Seconds after a team wins the Rift before the whole-lobby Party Trial begins.
pub const PARTY_TRIAL_WARN: f32 = 10.0;
/// Interactive warm-up practice seconds before a Party Trial with humans starts.
pub const PARTY_TRIAL_PRACTICE: f32 = 15.0;
/// Seconds the minigame results screen stays open with a 5..4..3..2..1 countdown before instant resume on Snowdrift.
pub const PARTY_TRIAL_RESUME: f32 = 5.0;
pub const PARTY_TRIAL_GAME_SECONDS: f32 = 90.0;
pub const PARTY_TRIAL_CAP: f32 = 95.0;
pub const PARTY_TRIAL_COOLDOWN: f32 = 210.0;
pub const PARTY_TRIAL_WIN_XP: u16 = 140;
pub const PARTY_TRIAL_LOSE_XP: u16 = 0;
pub const PARTY_TRIAL_DRAW_XP: u16 = 0;
pub const PARTY_TRIAL_WIN_GOLD: u16 = 150;
pub const PARTY_TRIAL_LOSE_GOLD: u16 = 0;
pub const PARTY_TRIAL_DRAW_GOLD: u16 = 0;
pub const PARTY_TRIAL_CALLER_BONUS_GOLD: u16 = 40;
pub const PARTY_TRIAL_BARON_SECONDS: f32 = 60.0;
pub const PARTY_TRIAL_HASTE: f32 = 0.14;
pub const PORTAL_BOON_MAX: u8 = 4;
const MAX_LEVEL: u8 = 18;
/// Eighteen levels give eighteen points: five ranks in each basic ability
/// and three in the ultimate.
pub const MAX_ABILITY_RANK: [u8; 4] = [5, 5, 5, 3];
/// The levels at which each rank of the ultimate can be taken.
pub const ULTIMATE_LEVELS: [u8; 3] = [6, 11, 16];
/// The highest rank a slot may hold at a level: basics no more than half the
/// level rounded up, the ultimate by its level gates.
pub fn rank_cap(slot: usize, level: u8) -> u8 {
    if slot == 3 {
        ULTIMATE_LEVELS.iter().filter(|gate| level >= **gate).count() as u8
    } else {
        level.div_ceil(2).min(MAX_ABILITY_RANK[slot])
    }
}
pub fn can_rank_up(slot: usize, rank: u8, level: u8) -> bool {
    rank < rank_cap(slot, level)
}
/// Rush starts a few levels in so a five minute match is not spent locked.
pub const SHORT_START_LEVEL: u8 = 3;
pub const RECALL_SECONDS: f32 = 6.0;
/// After the draft everyone stands at their spawn for this long before the
/// gates open and the first waves set out.
pub const MATCH_HOLD: f32 = 3.0;
/// Seconds after the draft before the first waves meet in the middle of
/// their lanes: the walk to lane.
pub const FIRST_CLASH: f32 = MATCH_HOLD + 13.5;
/// An enemy champion who touched the victim this recently gets the takedown
/// when a tower or pets land the last blow, and an assist otherwise.
pub const TAKEDOWN_WINDOW: f32 = 10.0;
/// Pets with no enemy pet to fight turn on a champion this close, and let
/// go once the champion is past the leash.
pub const PET_AGGRO: f32 = 3.2;
pub const PET_LEASH: f32 = 4.6;
/// A pet that can see an enemy pet this close keeps marching to fight it.
const PET_SIGHT: f32 = 6.5;
/// A wave's own formation reaches 3.3 from the middle of the road where the
/// road bends; a pet pushed further out than this comes back at the regroup
/// speed. It stays under the 4.0 a pet attacks a tower from.
const PET_ROAD_HALF_WIDTH: f32 = 3.6;
const PET_REGROUP_SPEED: f32 = 0.8;
/// The order a bot unlocks and raises its three basic abilities in.
pub fn bot_skill_order(champion: usize) -> [usize; 3] {
    match champion {
        4 | 8 | GLIMMERBELL => [1, 0, 2],
        1 | 3 | 7 | SLEETJAW | KESTREL | NIGHTLYNX => [0, 2, 1],
        _ => [0, 1, 2],
    }
}
const MINION_SHOT_FLIGHT: f32 = 0.50;

#[derive(Clone, Debug)]
struct Minion {
    kind: PetKind,
    id: u32,
    team: u8,
    lane: usize,
    x: f32,
    z: f32,
    hp: f32,
    max_hp: f32,
    attack: f32,
    /// Seconds for which a Stun, Knock or Root holds the pet where it is.
    held: f32,
    /// The champion it answers before anything else, until when and from how far.
    aggro: Option<(u8, f32, f32)>,
    // The champion it turned on for want of a pet to fight.
    chase: Option<u8>,
    /// Carries a Rift Surge's extra health.
    surged: bool,
    /// The camp a neutral creature belongs to and its spot in it.
    camp: Option<(u8, u8)>,
}
#[derive(Clone, Debug)]
struct Tower {
    team: u8,
    lane: Option<usize>,
    tier: u8, // 0 outer, 1 inner, 2 last tower before the Crown
    x: f32,
    z: f32,
    hp: f32,
    max_hp: f32,
    shot: f32,
    target: Option<TowerTarget>,
    /// The champion a hurt defender called the tower onto, and until when.
    called: Option<(u8, f32)>,
    /// Seconds before the first shot at a champion just locked on.
    warning: f32,
    champion_shots: u8,
    last_champion_shot: f32,
}
impl Tower {
    fn new(team: u8, lane: Option<usize>, tier: u8, x: f32, z: f32, max_hp: f32) -> Self {
        Self { team, lane, tier, x, z, hp: max_hp, max_hp, shot: 0.0, target: None,
            called: None, warning: 0.0, champion_shots: 0, last_champion_shot: -10.0 }
    }
}
/// When a tower fell, for the match reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TowerKill {
    pub at: f32,
    pub team: u8,
    pub tier: u8,
    pub lane: Option<usize>,
}
fn tower_plates(tower: &Tower) -> u8 {
    if tower.tier == 0 {
        ((tower.hp / tower.max_hp * 5.0).ceil() as u8).min(5)
    } else { 0 }
}
/// Public scoreboard fields that remain visible for an enemy hidden in fog of war.
/// Everything else on a fogged player object is nulled out so newly added kit/status
/// fields can never leak coordinates or live state.
const FOGGED_SCOREBOARD_FIELDS: &[&str] = &[
    "seat", "name", "team", "champ", "champion", "skin", "role", "position",
    "level", "takedowns", "deaths", "assists", "last_hits", "respawn", "selected", "bot",
    "hidden", "color", "skill", "left", "connected", "streak", "bounty", "xp_next", "score",
    "stocks", "slot", "pet", "body_width", "absent", "concede", "phantom",
];

fn hide_fogged_player(player: &mut Value) {
    if let Some(obj) = player.as_object_mut() {
        for (key, value) in obj.iter_mut() {
            if !FOGGED_SCOREBOARD_FIELDS.contains(&key.as_str()) {
                *value = Value::Null;
            }
        }
        obj.insert("hidden".to_string(), json!(true));
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TowerTarget { Champion(u8), Minion(u32) }
#[derive(Clone, Debug)]
struct TowerProjectile {
    tower: usize,
    target: TowerTarget,
    damage: f32,
    x: f32,
    y: f32,
    z: f32,
}
#[derive(Clone, Debug)]
struct SparBot {
    x: f32,
    z: f32,
    home_x: f32,
    home_z: f32,
    hp: f32,
    shot: f32,
    stun: f32,
    // Its own clock, so a stun holds it in place.
    sway: f32,
    knock_vx: f32,
    knock_vz: f32,
    knock_left: f32,
    fling_arc: bool,
    burn: f32,
    kindling: f32,
    hit_dmg: f32,
    root: f32,
    silence: f32,
    blunted: f32,
    slow: f32,
    taunt: f32,
    taunter: Option<usize>,
    thorn: f32,
    rune_mark: f32,
    quills: u8,
    quills_left: f32,
    portal_cd: f32,
    scale_left: f32,
    puppet: f32,
    puppet_caster: Option<usize>,
    puppet_tick: f32,
    mortal_vial_left: f32,
    mortal_vial_stored: f32,
    mortal_vial_share: f32,
}
#[derive(Clone, Debug)]
struct Skillshot {
    id: u32,
    owner: usize,
    slot: u8,
    rank: u8,
    x: f32,
    z: f32,
    vx: f32,
    vz: f32,
    remaining: f32,
    damage: f32,
    control: Option<Control>,
    radius: f32,
    /// Passes through pets and stops at the first champion.
    first_champion: bool,
    lock: Option<ShotLock>,
    // Where a locked shot last saw its target.
    seen: (f32, f32),
    /// Match time it was launched.
    born: f32,
    /// Bobber Toss: the float's run out and back.
    bobber: Option<Bobber>,
    /// Pierces all enemies and terrain without stopping (Nightlynx Q).
    pierce: bool,
    /// Superheated Q (Cinderfox Flare Orb) or Bubble-empowered Q (Tidemink).
    empowered: bool,
    travelled: f32,
    chain_acid: bool,
    chain_smoke: bool,
    spell_ice_line: bool,
    /// Remaining wall-ricochet bounces for this linear skillshot.
    bounces: u8,
    /// True once this shot has bounced off a wall (+15% Trick-Shot bonus).
    ricocheted: bool,
    /// True once this shot has been parried & reflected back at its shooter.
    deflected: bool,
    /// True once this shot has warped through a Quirkybill Wormhole Portal (prevents loops).
    portal_warped: bool,
    /// Caught and suspended mid-air by Bunkercrab's Prism Catch dome: `(crab_index, offset_x, offset_z)`.
    caught_by: Option<(usize, f32, f32)>,
    hit_champs: Vec<usize>,
    hit_pets: Vec<u32>,
    hit_spar: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Bobber {
    /// On its way back to Hookbill.
    home: bool,
    /// The champions this leg has shielded, a bit per index.
    passed: u32,
}
/// Number of enemy basic attacks required to destroy a Tinkertusk Clockwork Turret.
pub const TURRET_HITS: u8 = 3;
const TURRET_GOLD: u16 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutoTarget {
    Minion(usize),
    Champion(usize),
    Spar(usize),
    Tower(usize),
    Crown,
    Beacon(u32),
    Turret(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShotLock { Champion(u8), Minion(u32), Spar(usize), Tower(usize), Crown, Beacon(u32), Turret(u32) }

struct SideBoutResults {
    remaining: f32,
    summary: Value,
}
struct SideBout {
    key: &'static str,
    /// Interactive warm-up practice seconds before the 3..2..1 intro (0 in duels / all-bot matches).
    practice: f32,
    /// Contestant roster saved so the bout resets cleanly at the end of practice.
    contestants: Vec<Contestant>,
    /// Seconds left of the minigame's name on screen; it starts after.
    intro: f32,
    game: Box<dyn Bout>,
    seats: Vec<u8>,
    elapsed: f32,
    /// A strike sent a ball off, as against the platform leaving it.
    knocked_off: bool,
    /// `(caller_team, caller_seat)` for a whole-party trial, `None` for a 1v1 duel.
    party_trial: Option<(u8, u8)>,
    /// Held open inside the minigame after a Party Trial finishes to show results + return countdown.
    results: Option<SideBoutResults>,
}
struct PortalQueue {
    seat: u8,
    remaining: f32,
}
#[derive(Clone, Copy, Debug)]
struct PartyTrialCall {
    team: u8,
    caller: u8,
    key: &'static str,
    remaining: f32,
}

#[derive(Clone, Debug)]
struct Fighter {
    seat: u8,
    is_bot: bool,
    team: u8,
    pet: u8,
    width: f32,
    skill: f32,
    runner: Runner,
    champ: usize,
    role: usize,
    position: Option<usize>,
    slot: usize,
    // Filled in by the arena itself; the room has no member for this seat.
    phantom: bool,
    seating: Seating,
    concede_until: f32,
    held_concede: bool,
    tally: Tally,
    ping_times: Vec<f32>,
    bot_pinged_at: f32,
    /// When this champion last began a cast; an Easy bot spaces its abilities.
    bot_cast_at: f32,
    mind: BotMind,
    /// A bot played this person's seat this tick, and on the tick before.
    minded: bool,
    away: bool,
    /// Until when a returning person is told the seat is theirs again.
    back_until: f32,
    selected: bool,
    effects: Effects,
    kit: KitState,
    /// What items add to the champion's own values.
    bonus: StatBonus,
    /// In the draft a champion plays with the stats of `PREVIEW_LEVEL`.
    preview: bool,
    hp: f32,
    mana: f32,
    level: u8,
    xp: u16,
    points: u8,
    ranks: [u8; 4],
    last_upgrade: u8,
    damage: f32,
    stocks: u8,
    score: i32,
    cooldown: [f32; 4],
    pub(super) spells: [u8; 2],
    pub(super) spell_cd: [f32; 2],
    auto_cd: f32,
    auto_windup: f32,
    auto_windup_total: f32,
    auto_windup_target: Option<ShotLock>,
    auto_backswing: f32,
    // What the last tick overshot the interval by, so quantised ticks do
    // not stretch it.
    auto_carry: f32,
    facing: f32,
    arena_target: Option<ArenaTarget>,
    orders: Orders,
    aim_reach: f32,
    aim_end: Option<(f32, f32)>,
    gank_target: Option<u8>,
    gank_until: f32,
    last_hits: u16,
    gold: u16,
    /// Passive gold not yet a whole coin.
    gold_carry: f32,
    /// Everything earned since the match began, spent or not.
    earned: u32,
    /// A row of `ITEMS` plus one in each slot; zero is empty.
    items: [u8; INVENTORY_SLOTS],
    flasks: u8,
    mana_vials: u8,
    mana_vial_left: f32,
    elixir: Option<ItemEffect>,
    elixir_left: f32,
    undo: Option<Undo>,
    /// Has bought, or been given, an opening purchase.
    shopped: bool,
    /// When each finished item was bought, for the match reports.
    finished_at: Vec<f32>,
    /// Per-slot active item cooldowns; each outlasts selling the item and follows swaps.
    item_cds: [f32; INVENTORY_SLOTS],
    held_item_key: bool,
    third_shot: (Option<ShotLock>, u8),
    /// Enemy champions this one has hit, and when.
    struck: Vec<(u8, f32)>,
    echo_until: f32,
    echo_ready_at: f32,
    veil: f32,
    veil_hurt_at: f32,
    hurt_at: f32,
    ember_at: f32,
    charm_hit_at: f32,
    charm_quiet_until: f32,
    wildfire_ready_at: f32,
    resonance_ready_at: f32,
    permafrost_pulse: f32,
    permafrost_burst_at: f32,
    bond_ally: Option<(usize, f32)>,
    chorus_ready_at: f32,
    /// Stands in an ally's Warden's Banner.
    banner: bool,
    /// When a bot last played this seat.
    minded_at: f32,
    recall: f32,
    held_recall: bool,
    recall_hold: f32,
    // Enemy champions who hurt or stunned this one, and when.
    touched: Vec<(u8, f32)>,
    deaths: u16,
    assists: u16,
    /// Takedowns since this champion last went down.
    streak: u8,
    /// Takedowns in the current multi-kill, and when the last of them fell.
    multi: u8,
    multi_at: f32,
    /// Knock-outs since its last takedown or assist.
    deaths_in_row: u8,
    /// The damage taken in the last ten seconds, for the recap.
    recap: Vec<DamageRecord>,
    /// Hard-CC `(applied_at, duration)` taken from enemies in the last ten seconds.
    cc_recap: Vec<(f32, f32)>,
    beacon_charges: u8,
    beacon_timer: f32,
    level_times: [Option<f32>; 3],
    at_fountain: bool,
    /// Seconds until an enemy hut next burns this champion.
    hut_burn: f32,
    busy: bool,
    // The ringout's flinch and its moment of safety after a hit; Crownfall
    // keeps both as effects.
    lock: f32,
    invuln: f32,
    respawn: f32,
    charge: f32,
    charging: bool,
    held_w: bool,
    held_e: bool,
    knock_x: f32,
    knock_z: f32,
    height: f32,
    vertical_speed: f32,
    last_hit: Option<usize>,
    tower_aggro_until: f32,
    /// Seconds it has been in a snow pile and not revealed, out of pets' sight.
    unseen: f32,
    tower_flee_until: f32,
    diving: bool,
    action_n: u32,
    cast: u8,
    action_yaw: f32,
    action_facing_until: f32,
    avatar_x: f32,
    portal_boons: u8,
    /// Level 6 / 11 / 16 Kit Augment selections (`Some(0)` or `Some(1)` per tier).
    augments: [Option<u8>; 3],
    /// Remaining Projectile Deflect parry window (seconds).
    deflect_left: f32,
    /// Earliest match time Deflector's Stance augment can trigger again.
    deflect_aug_ready_at: f32,
    /// Earliest match time Snowstep Mirage augment can trigger again.
    mirage_ready_at: f32,
    /// Primed element `(element, expires_at, source_seat)` for Elemental Reactions.
    element_prime: Option<(Element, f32, u8)>,
    /// Earliest match time this champion can suffer another Elemental Reaction.
    reaction_ready_at: f32,
    /// Last position where this champion dropped a snow footprint.
    track_last: Option<(f32, f32)>,
    pub(super) skin: u8,
    pub(super) unlocked: Option<Vec<usize>>,
    pub(super) unlocked_skins: Option<Vec<u8>>,
    pub(super) tickets: Option<i32>,
    /// Dedicated Field Gadget slot (Crown Train Gadget Mule drops; separate from 6-item build).
    pub(super) field_gadget: Option<FieldGadgetKind>,
    /// Permanent Summit 5v5 Glacier Drake elemental stacks (`[Hearthfire, Glacier, Gale, Aurora]`).
    pub(super) drake_stacks: [u8; 4],
    /// Permanent 4-stack Summit Soul element claimed by this champion's team.
    pub(super) drake_soul: Option<DrakeElement>,
    /// Internal cooldown (seconds) for Soul combat procs.
    pub(super) drake_soul_cd: f32,
    /// Remaining seconds of Elder Frostwyrm Aspect buff on this champion.
    pub(super) elder_left: f32,
}
impl Fighter {
    pub(super) fn is_unlocked(&self, champ: usize) -> bool {
        self.unlocked.as_ref().is_none_or(|list| list.contains(&champ))
    }
    fn stats(&self) -> Stats {
        let level = if self.preview { self.level.max(PREVIEW_LEVEL) } else { self.level };
        let mut stats = champion_stats(self.champ, level, &self.bonus);
        if self.portal_boons > 0 {
            let scale = f32::from(self.portal_boons);
            stats.attack *= 1.0 + 0.03 * scale;
            stats.spell *= 1.0 + 0.03 * scale;
            stats.move_speed *= 1.0 + 0.015 * scale;
        }
        // Permanent Summit 5v5 Glacier Drake elemental stack buffs:
        // [0] Hearthfire (+5% Attack & Spell/stack), [1] Glacier (+6% Armor & Resist/stack),
        // [2] Gale (+4% Move Speed & +6 Haste/stack), [3] Aurora (+5% Max HP & +10% Mana Regen/stack).
        if self.drake_stacks[0] > 0 {
            let s = f32::from(self.drake_stacks[0]);
            stats.attack *= 1.0 + 0.05 * s;
            stats.spell *= 1.0 + 0.05 * s;
        }
        if self.drake_stacks[1] > 0 {
            let s = f32::from(self.drake_stacks[1]);
            stats.armor *= 1.0 + 0.06 * s;
            stats.resist *= 1.0 + 0.06 * s;
        }
        if self.drake_stacks[2] > 0 {
            let s = f32::from(self.drake_stacks[2]);
            stats.move_speed *= 1.0 + 0.04 * s;
            stats.haste += 6.0 * s;
        }
        if self.drake_stacks[3] > 0 {
            let s = f32::from(self.drake_stacks[3]);
            stats.health *= 1.0 + 0.05 * s;
            stats.mana_regen *= 1.0 + 0.10 * s;
        }
        if self.effects.has(EffectKind::Flow) {
            let tier = buff_tier_from_strength(self.effects.strongest(EffectKind::Flow));
            stats.haste += flow_haste_for_tier(tier);
            stats.mana_regen *= flow_mana_regen_for_tier(tier);
            let speed_bonus = flow_speed_bonus(tier);
            if speed_bonus > 0.0 {
                stats.move_speed *= 1.0 + speed_bonus;
            }
        }
        if self.effects.has(EffectKind::Kindle) {
            let tier = buff_tier_from_strength(self.effects.strongest(EffectKind::Kindle));
            let dmg_bonus = kindle_damage_bonus(tier);
            if dmg_bonus > 0.0 {
                stats.attack *= 1.0 + dmg_bonus;
                stats.spell *= 1.0 + dmg_bonus;
            }
        }
        if self.banner {
            stats.armor += BANNER_DEFENCE;
            stats.resist += BANNER_DEFENCE;
        }
        let fortified = self.effects.strongest(EffectKind::Fortify);
        let shredded = self.effects.strongest(EffectKind::Shred);
        stats.armor = (stats.armor + fortified - shredded).max(0.0);
        stats.resist = (stats.resist + fortified - shredded).max(0.0);
        if self.kit.roost > 0.0 { stats.range = ROOST_RANGE; }
        if self.champ == GRITFANG && self.kit.fury_stacks > 0 {
            let grit = 4.0 * f32::from(self.kit.fury_stacks);
            stats.armor += grit;
            stats.resist += grit;
        }
        if self.champ == VESPERWING && self.kit.feral {
            stats.range = RAVEN_ATTACK_RANGE;
            stats.move_speed += RAVEN_MOVE_BONUS;
            let def = RAVEN_DEFENSE_BASE + RAVEN_DEFENSE_PER_LEVEL * f32::from(level);
            stats.armor += def;
            stats.resist += def;
        }
        if self.champ == HONEYGRIT && self.kit.spite > 0 {
            stats.armor += 2.75 * f32::from(self.kit.spite);
            stats.resist += 2.75 * f32::from(self.kit.spite);
        }
        if self.champ == PUFFGUARD && self.kit.inflate > 0 {
            let per = 7.2 + 1.35 * f32::from(self.level);
            stats.armor += per * f32::from(self.kit.inflate);
            stats.resist += per * f32::from(self.kit.inflate);
        }
        if self.champ == BUNKERCRAB && self.kit.scrap_stacks > 0 {
            let s = f32::from(self.kit.scrap_stacks);
            stats.health += SCRAP_HP_PER_STACK * s;
            stats.armor += SCRAP_ARMOR_PER_STACK * s;
            stats.resist += SCRAP_RESIST_PER_STACK * s;
            stats.attack += SCRAP_ATTACK_PER_STACK * s;
        }
        if self.champ == SPITJET && self.kit.in_water {
            stats.range += 1.2;
        }
        if self.has_augment(2, 1) {
            stats.range += AUGMENT_APEX_RANGE;
        }
        let quickened = self.effects.attack_speed()
            + f32::from(self.kit.charges) * STATIC_SPEED
            + f32::from(self.kit.salvage_stacks) * SALVAGE_STEP
            + if self.kit.frenzy > 0.0 { ability_spec(7, 3).power_at(3, self.ranks[3].max(1)) }
                else { 0.0 }
            + if self.kit.roost > 0.0 {
                ability_spec(FLINTFINCH, 3).power_at(3, self.ranks[3].max(1)) } else { 0.0 }
            + if self.champ == VESPERWING && self.kit.feral {
                raven_attack_speed(self.ranks[3].max(1)) } else { 0.0 };
        if quickened != 0.0 {
            stats.attack_speed = (stats.attack_speed * (1.0 + quickened)).min(MAX_ATTACK_SPEED);
        }
        stats
    }
    fn speed(&self) -> f32 {
        move_speed(self.stats().move_speed, self.effects.haste(), self.effects.slow())
    }
    fn in_play(&self) -> bool {
        self.selected && self.respawn <= 0.0 && !self.busy
    }
}

/// Periodic Market (`MapKind::Yuletide`) downhill skier or snowboarder carving
/// down the groomed woods and snow-bridge ski runs from Summit Terminal.
#[derive(Clone, Debug)]
pub(super) struct AlpineRider {
    pub(super) id: u32,
    pub(super) run: u8,
    pub(super) boarder: bool,
    pub(super) s: f32,
    pub(super) telegraph: f32,
    pub(super) lane_offset: f32,
    pub(super) sway_amp: f32,
    pub(super) sway_freq: f32,
    pub(super) sway_phase: f32,
    pub(super) speed: f32,
    pub(super) x: f32,
    pub(super) z: f32,
    pub(super) vx: f32,
    pub(super) vz: f32,
    pub(super) yaw: f32,
    pub(super) carve: f32,
    pub(super) hit_seats: Vec<u8>,
}

/// Starweaver R local time-dilation speed scales by rank (45% / 55% / 65% slow -> 55% / 45% / 35% speed).
pub(super) const GLOBAL_TIME_SLOW_SCALES: [f32; 3] = [0.55, 0.45, 0.35];
/// Starweaver R local time-dilation duration by rank (4.0 / 4.5 / 5.0 s).
pub(super) const GLOBAL_TIME_SLOW_DURATIONS: [f32; 3] = [4.0, 4.5, 5.0];
/// Radius around Starweaver's Jelly Orb / Supernova affected by Abyssal Bloom time dilation.
pub(super) const TIME_SLOW_RADIUS: f32 = 16.0;
/// Radius around Vesper affected by Midnight Toll 2-second rewind.
pub(super) const REWIND_LOCAL_RADIUS: f32 = 16.0;
pub(super) const GLOBAL_REWIND_SECONDS: f32 = 2.0;
pub(super) const GLOBAL_REWIND_ANIM: f32 = 1.25;

#[derive(Clone, Debug)]
pub(super) struct RewindFighter {
    pub(super) seat: u8,
    pub(super) x: f32,
    pub(super) z: f32,
    pub(super) facing: f32,
    pub(super) hp: f32,
    pub(super) mana: f32,
    pub(super) respawn: f32,
    pub(super) deaths: u16,
    pub(super) deaths_in_row: u8,
    pub(super) assists: u16,
    pub(super) streak: u8,
    pub(super) earned: u32,
    pub(super) level: u8,
    pub(super) xp: u16,
    pub(super) score: i32,
    pub(super) effects: Effects,
}
#[derive(Clone, Debug)]
pub(super) struct RewindFrame {
    pub(super) time: f32,
    pub(super) team_score: [u8; 2],
    pub(super) fighters: Vec<RewindFighter>,
    pub(super) spar: [(f32, f32, f32); 2],
}
#[derive(Clone, Debug)]
pub(super) struct RewindAnim {
    pub(super) caster_seat: u8,
    pub(super) caster_team: u8,
    pub(super) left: f32,
    pub(super) total: f32,
    /// Living champion seats within `REWIND_LOCAL_RADIUS` of Vesper when R was cast.
    pub(super) affected_seats: Vec<u8>,
    /// Ordered newest (`[0]`, cast moment) backward to oldest (`[last]`, ~2.0 s earlier)
    /// so `step_global_rewind` scrubs smoothly backward through real recorded gameplay.
    pub(super) frames: Vec<RewindFrame>,
}

pub struct PetArena {
    kind: usize,
    /// The map geometry: Clash, Rush (also Duel), or Yuletide.
    pub map: MapKind,
    short: bool,
    /// Champions a side on the Rush/Showdown map (1..=5+).
    side: usize,
    /// True only when constructed via legacy `new_crown_duel` so `Bout::key()` stays `DUEL_KEY`.
    legacy_duel_key: bool,
    seed: u64,
    players: Vec<Fighter>,
    time: f32,
    turn: u64,
    team_score: [u8; 2],
    crown_hp: [f32; 2],
    rift: Rift,
    camps: Vec<Camp>,
    /// Summit 5v5 Bottom-River Glacier Drake ("Frostwyrm") state (elements, team stacks, Soul & Elder).
    pub(super) drake: DrakeState,
    /// Per-team Emberhorn (`[0]`) and Tidecaller (`[1]`) clears (`0..=MAX_BUFF_TIER`) for scaling buffs.
    pub(super) team_buff_clears: [[u8; 2]; 2],
    creature_burns: Vec<CreatureBurn>,
    pet_quills: Vec<PetQuills>,
    /// Set while Kindle burns tick on creatures, so a burn does not renew itself.
    kindle_tick: bool,
    /// The Crown that broke, and the seconds left before the result.
    ending: Option<(u8, f32)>,
    /// Party contests, the portal pads and their duel: always on in Clash,
    /// never in Rush. Only the measurement harness and tests turn it off.
    party_contests: bool,
    tuning: Tuning,
    minions: Vec<Minion>,
    next_minion_id: u32,
    towers: Vec<Tower>,
    paths: CrownfallPaths,
    tower_projectiles: Vec<TowerProjectile>,
    minion_projectiles: Vec<(u32, f32, f32)>,
    /// The hits the pets will land on each other in the next seconds, as a
    /// bot reckons them, and the turn they were reckoned on.
    wave_forecast: (u64, Vec<(u32, f32, f32)>),
    minion_wave: f32,
    spar: [SparBot; 2],
    skillshots: Vec<Skillshot>,
    next_shot_id: u32,
    seed_traps: Vec<Trap>,
    zones: Vec<Zone>,
    next_zone_id: u32,
    walls: Vec<PlayerWall>,
    next_wall_id: u32,
    fate_tethers: Vec<FateTether>,
    echoing_tether: bool,
    /// Flickerfang R (1v1 Silk Thunderdome): active isolated pocket duels (supports mirror matches).
    duel_realms: Vec<DuelRealm>,
    /// Frostmole R (Whiteout Blackout): `(caster_seat, caster_team, left, total)` per active cast.
    blackouts: Vec<(u8, u8, f32, f32)>,
    beacons: Vec<Beacon>,
    next_beacon_id: u32,
    wave_count: u32,
    /// Knock-outs wait here while the champions take their turns in a tick.
    ko_deferred: bool,
    pending_ko: Vec<(usize, Option<usize>, &'static str)>,
    /// Catch of the Day buffs wait until simultaneous skillshot hits finish.
    catch_deferred: bool,
    pending_catch: Vec<usize>,
    result: Option<Vec<Vec<u8>>>,
    portal_queue: Option<PortalQueue>,
    portal_cd: f32,
    /// When each team's wait last went unanswered.
    portal_lapsed: [Option<f32>; 2],
    portal_duels: Vec<PortalDuel>,
    portal_lapses: u32,
    portal_games: &'static [&'static str],
    portal_intro: f32,
    portal_started: u32,
    portal_last_game: Option<&'static str>,
    portal_played: Vec<&'static str>,
    party_shards: [u8; 2],
    party_trial_cd: f32,
    party_trial_call: Option<PartyTrialCall>,
    /// Post-minigame 5 s pause countdown before the main arena resumes.
    trial_resume: Option<f32>,
    portal_boons: [u8; 2],
    side_bout: Option<SideBout>,
    bot_tower_guard_on: bool,
    /// Staged duels hold what they were given; their bots do not shop.
    bot_shop_on: bool,
    /// Counters for the bot match reports.
    tower_deaths: u32,
    uncovered_dives: u32,
    uncovered_seconds: f32,
    tower_kills: Vec<TowerKill>,
    /// Seconds into the match of the first knock-out, and whether a champion
    /// was credited with it.
    first_knock_out: Option<(f32, bool)>,
    /// Each team's total gold earned eight minutes in.
    gold_at_eight: Option<[u32; 2]>,
    /// Every champion's gold earned, level and finished items at the end
    /// of each minute.
    minutes: Vec<Vec<MinuteSample>>,
    flow: Flow,
    lesson: Option<Lesson>,
    riders: Vec<AlpineRider>,
    rider_cd: f32,
    next_rider_id: u32,
    weather: WeatherState,
    tracks: Vec<SnowTrack>,
    pub(super) train: CrownTrainState,
    /// Starweaver R: global time slows `(caster_seat, caster_team, left, total, speed_scale)` per active cast.
    pub(super) time_slows: Vec<(u8, u8, f32, f32, f32)>,
    /// Clockowl R: rolling 2.2 s history buffer & active global 2.0 s rewind animation.
    pub(super) rewind_history: Vec<RewindFrame>,
    pub(super) rewind_clock: f32,
    pub(super) rewind_sample_at: f32,
    pub(super) rewind_anim: Option<RewindAnim>,
    pub(super) rewind_lockout_until: f32,
    /// True when this PetArena is a local Spotlight Video Theater sandbox (minions hold formation).
    pub(super) spotlight_mode: bool,
}

impl PetArena {
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_portal_duel(&mut self, seat: u8) -> bool {
        let Some(team) = self.players.iter().find(|p| p.seat == seat).map(|p| p.team) else {
            return false;
        };
        let Some(rival) = self.players.iter().find(|p| p.team != team).map(|p| p.seat) else {
            return false;
        };
        self.start_side_bout([seat, rival], &mut Vec::new());
        self.side_bout.is_some()
    }
    /// Portal duels in this match draw only from `games`, for scripted runs.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_portal_games(&mut self, games: &'static [&'static str]) {
        self.portal_games = games;
    }
    pub fn layout(&self) -> &'static MapLayout {
        if self.short {
            MapLayout::get_showdown(self.side)
        } else {
            MapLayout::get(self.map)
        }
    }
    pub(super) fn short_half_length(&self) -> f32 {
        if self.short { showdown_dims(self.side).0 } else { SHORT_HALF_LENGTH }
    }
    pub(super) fn short_half_width(&self) -> f32 {
        if self.short { showdown_dims(self.side).1 } else { SHORT_HALF_WIDTH }
    }
    pub(super) fn short_scale(&self) -> (f32, f32) {
        if self.short { showdown_scale(self.side) } else { (1.0, 1.0) }
    }
    pub(super) fn crown_pos(&self, team: usize) -> (f32, f32) {
        self.layout().crowns[team.min(1)]
    }
    pub(super) fn hut_pos(&self, team: usize) -> (f32, f32) {
        self.layout().huts[team.min(1)]
    }
    fn crown_open(&self, team: usize) -> bool {
        // The Crown opens when the last tower falls; Rush has none, so there
        // it opens when both towers are down.
        let last = self.towers.iter().any(|t| t.team as usize == 1 - team && t.tier == 2);
        self.kind == 1 && !self.towers.iter().any(|t| t.team as usize == 1 - team
            && t.hp > 0.0 && (!last || t.tier == 2))
    }
    /// One against one on the Rush map.
    fn duel(&self) -> bool {
        self.short && self.side == DUEL_TEAM
    }
    pub fn is_market(&self) -> bool {
        !self.short && self.map == MapKind::Yuletide
    }
    pub fn is_yule_valley(&self) -> bool {
        !self.short && self.map.is_yule_valley()
    }
    pub fn side_size(&self) -> usize {
        if self.short { self.side } else { self.layout().team_size }
    }
    pub(super) fn starts_in(&self) -> f32 {
        if self.time < DRAFT {
            0.0
        } else {
            (DRAFT + MATCH_HOLD - self.time).max(0.0)
        }
    }
    pub fn pacing(&self) -> MapPacing {
        MapPacing::for_map(self.map)
    }
    pub(super) fn start_gold(&self) -> u16 {
        if self.duel() {
            DUEL_START_GOLD
        } else if self.map == MapKind::CrownTrain {
            TRAIN_START_GOLD
        } else if self.short {
            SHORT_START_GOLD
        } else {
            START_GOLD
        }
    }
    fn lanes(&self) -> std::ops::Range<usize> {
        if self.short { SHORT_LANE..SHORT_LANE + 1 }
        else if self.map == MapKind::CrownTrain { 0..1 }
        else if self.players.len() < 4 { 1..2 }
        else { 0..self.layout().lane_count }
    }
    fn limit(&self) -> f32 {
        if let Some(from) = self.lesson_last_step_from() { return from + SHORT_LIMIT - DRAFT; }
        if self.kind == 0 {
            RING_LIMIT
        } else if self.short {
            DRAFT + self.tuning.short_stop
        } else if self.map == MapKind::Summit {
            DRAFT + SUMMIT_LIMIT
        } else {
            DRAFT + self.pacing().match_stop
        }
    }
    pub fn crown_max_hp(&self) -> f32 {
        if self.short { self.tuning.short_crown_hp }
            else { self.tuning.crown_hp * structure_share(self.players.len(), &self.tuning) }
    }
    /// Replays the set-up with other numbers. For the measuring harness,
    /// before the match begins.
    pub fn retune(&mut self, tuning: Tuning) {
        self.tuning = tuning;
        let layout = self.layout();
        self.towers = layout.initial_towers(if self.short { SHORT_FORMAT } else { self.players.len() },
            &tuning);
        self.paths = Self::build_paths_for_map(self.map, &self.towers);
        self.crown_hp = [self.crown_max_hp(); 2];
        if self.rift.opens_at < f32::MAX { self.rift.opens_at = DRAFT + tuning.rift_first; }
    }
    /// Gold in hand for every champion of one team. For the measuring
    /// harness: a match in which one side starts ahead.
    pub fn head_start(&mut self, team: u8, gold: u16) {
        for p in self.players.iter_mut().filter(|p| p.team == team) { p.earn(gold); }
    }
    /// For the measuring harness: the same match with no portal pads.
    pub fn without_party_contests(&mut self) {
        self.party_contests = false;
        self.portal_queue = None;
        self.party_trial_call = None;
    }
    /// When Rush's overtime starts. The lesson has none.
    fn short_overtime_at(&self) -> f32 {
        if self.lesson.is_some() { f32::MAX } else { DRAFT + self.tuning.short_overtime }
    }
    fn short_overtime(&self) -> bool {
        self.short && self.time >= self.short_overtime_at()
    }
    /// The share of its Clash length a knock-out lasts.
    fn respawn_share(&self) -> f32 {
        if !self.short || self.short_overtime() { return 1.0; }
        if self.lesson.is_some() { return SHORT_RESPAWN_SHARE; }
        let (from, full) = (self.tuning.short_respawn_grows_from, self.tuning.short_overtime);
        let grown = ((self.time - DRAFT - from) / (full - from).max(1.0)).clamp(0.0, 1.0);
        SHORT_RESPAWN_SHARE + (1.0 - SHORT_RESPAWN_SHARE) * grown
    }
    pub fn new(kind: usize, contestants: &[Contestant], seed: u64) -> Self {
        Self::build(kind, None, contestants, &[], seed)
    }
    /// Full 4v4 Crownfall Yuletide on the Alpine Hourglass & Holiday Square map.
    pub fn new_yule(contestants: &[Contestant], seed: u64) -> Self {
        Self::build_map(1, MapKind::Yuletide, None, contestants, &[], seed)
    }
    /// Experimental 5v5 three-lane Crownfall Summit map with an off-center side-pit Rift.
    pub fn new_summit(contestants: &[Contestant], seed: u64) -> Self {
        Self::build_map(1, MapKind::Summit, None, contestants, &[], seed)
    }
    /// 5v5 Armed Tug-of-War Crown Train mode on the S-curve alpine canyon rail.
    pub fn new_train(contestants: &[Contestant], seed: u64) -> Self {
        Self::build_map(1, MapKind::CrownTrain, None, contestants, &[], seed)
    }
    /// Auto-scaling single-lane Snowdrift Showdown (`side` champions per team, `1..=5+`).
    /// Seats the room did not fill are played by the arena's own bots.
    pub fn new_showdown(contestants: &[Contestant], seed: u64, side: usize) -> Self {
        Self::one_lane(contestants, seed, side.max(1))
    }
    /// One lane, configurable 1v1 to 5v5. Seats the room did not fill are played by
    /// the arena's own bots.
    pub fn new_rush_sized(contestants: &[Contestant], seed: u64, side: usize) -> Self {
        Self::one_lane(contestants, seed, side.clamp(1, 5))
    }
    /// One lane, three a side. Seats the room did not fill are played by the
    /// arena's own bots, so two to six contestants all get a full match.
    pub fn new_short(contestants: &[Contestant], seed: u64) -> Self {
        Self::new_showdown(contestants, seed, SHORT_TEAM)
    }
    /// One against one on the Showdown lane. Two people play each other; one
    /// alone plays the arena's bot.
    pub fn new_crown_duel(contestants: &[Contestant], seed: u64) -> Self {
        let mut game = Self::new_showdown(contestants, seed, DUEL_TEAM);
        game.legacy_duel_key = true;
        game
    }
    fn one_lane(contestants: &[Contestant], seed: u64, side: usize) -> Self {
        let mut roster = contestants.iter().take(side * 2).cloned().collect::<Vec<_>>();
        let mut sizes = [0usize; 2];
        for c in &mut roster {
            let mut team = usize::from(c.team.min(1));
            if sizes[team] >= side { team = 1 - team; }
            c.team = team as u8;
            sizes[team] += 1;
        }
        let bots = roster.iter().filter(|c| c.is_bot).map(|c| c.skill).collect::<Vec<_>>();
        let skill = if bots.is_empty() { 0.55 } else { bots.iter().sum::<f32>() / bots.len() as f32 };
        let mut phantoms = Vec::new();
        // Above every room seat, so a late joiner's seat never collides.
        let mut seat = 8u8;
        for team in 0..2u8 {
            while sizes[team as usize] < side {
                while roster.iter().any(|c| c.seat == seat) { seat += 1; }
                roster.push(Contestant::bot(seat, skill).on_team(team));
                phantoms.push(seat);
                sizes[team as usize] += 1;
            }
        }
        Self::build_map(1, MapKind::Rush, Some(side), &roster, &phantoms, seed)
    }
    /// `one_lane` is the champions a side on the Rush map, or none for the
    /// ringout and Clash.
    fn build(kind: usize, one_lane: Option<usize>, contestants: &[Contestant], phantoms: &[u8], seed: u64) -> Self {
        let map = if one_lane.is_some() { MapKind::Rush } else { MapKind::Clash };
        Self::build_map(kind, map, one_lane, contestants, phantoms, seed)
    }
    fn build_map(
        kind: usize,
        map: MapKind,
        one_lane: Option<usize>,
        contestants: &[Contestant],
        phantoms: &[u8],
        seed: u64,
    ) -> Self {
        assert!(kind < 2);
        let short = map.is_short();
        let side = one_lane.unwrap_or(0);
        let duel = one_lane == Some(DUEL_TEAM);
        let tuning = if short {
            Tuning::showdown(side)
        } else if map == MapKind::Summit {
            Tuning::summit()
        } else if map == MapKind::CrownTrain {
            Tuning::train()
        } else if map == MapKind::Clash {
            Tuning::clash()
        } else if map == MapKind::Yuletide {
            Tuning {
                tower_hp: [4800.0, 8800.0, 9800.0],
                crown_hp: 12500.0,
                rift_first: MARKET_RIFT_FIRST,
                rift_return: MARKET_RIFT_RETURN,
                ..Tuning::default()
            }
        } else {
            Tuning::default()
        };
        let layout = if short { MapLayout::get_showdown(side) } else { MapLayout::get(map) };
        let team_size = if short { side.max(1) } else { layout.team_size };
        let count = contestants.len();
        let start_level = if duel {
            DUEL_START_LEVEL
        } else if map == MapKind::CrownTrain {
            TRAIN_START_LEVEL
        } else if short {
            SHORT_START_LEVEL
        } else {
            1
        };
        let start_gold = if duel {
            DUEL_START_GOLD
        } else if map == MapKind::CrownTrain {
            TRAIN_START_GOLD
        } else if short {
            SHORT_START_GOLD
        } else {
            START_GOLD
        };
        let crown_hp = if short { tuning.short_crown_hp }
            else { tuning.crown_hp * structure_share(count, &tuning) };
        let mut players: Vec<Fighter> = contestants
            .iter()
            .enumerate()
            .map(|(index, c)| {
                let team = if kind == 1 {
                    c.team.min(1)
                } else {
                    index as u8 % 2
                };
                let slot = if kind == 1 {
                    contestants[..index]
                        .iter()
                        .filter(|prior| prior.team.min(1) == team)
                        .count()
                        % team_size
                } else {
                    0
                };
                let position = (kind == 1
                    && !short
                    && contestants
                        .iter()
                        .filter(|other| other.team.min(1) == team)
                        .count()
                        == team_size)
                    .then_some(slot);
                let champ = if kind == 1 {
                    if c.is_bot && duel {
                        duel_bot_champion(seed, team)
                    } else if c.is_bot {
                        position.map_or_else(|| bot_champion(slot, seed.wrapping_add(u64::from(team) * u64::from(short))),
                            |pos| bot_champion_for_team_position(pos, seed, team))
                    } else {
                        ROLE_DEFAULT[slot % ROLE_DEFAULT.len()]
                    }
                } else {
                    index % CHAMPIONS.len()
                };
                let role = if kind == 1 { CHAMPION_ROLE[champ] } else { 0 };
                let (x, z) = if kind == 1 && !c.is_bot {
                    layout.draft_spawn(team, slot)
                } else {
                    layout.draft_bot_spawn(index, count, team, kind, role, seed)
                };
                Fighter {
                    seat: c.seat,
                    is_bot: c.is_bot,
                    team,
                    pet: c.pet,
                    width: c.body_width,
                    skill: c.skill.clamp(0.0, 1.0),
                    runner: Runner::at(x, z).with_width(c.body_width),
                    champ,
                    role,
                    position,
                    slot,
                    phantom: phantoms.contains(&c.seat),
                    seating: Seating::default(),
                    concede_until: 0.0,
                    held_concede: false,
                    tally: Tally::default(),
                    ping_times: Vec::new(),
                    bot_pinged_at: -100.0,
                    bot_cast_at: -100.0,
                    mind: BotMind::default(),
                    minded: false,
                    away: false,
                    back_until: 0.0,
                    selected: c.is_bot || kind == 0,
                    effects: Effects::default(),
                    kit: KitState::default(),
                    bonus: StatBonus::default(),
                    preview: false,
                    hp: if kind == 1 { base_stats(champ, start_level).health } else { MAX_HP },
                    mana: base_stats(champ, start_level).mana,
                    level: start_level,
                    xp: 0,
                    points: if kind != 1 {
                        0
                    } else if map == MapKind::CrownTrain {
                        start_level.saturating_sub(4)
                    } else {
                        start_level
                    },
                    ranks: if kind != 1 || map == MapKind::CrownTrain {
                        [1; 4]
                    } else {
                        [0; 4]
                    },
                    last_upgrade: 0,
                    damage: 0.0,
                    stocks: 3,
                    score: 0,
                    cooldown: [0.0; 4],
                    spells: if c.is_bot && kind == 1 {
                        bot_spells_for(position, role, champ, seed, c.seat)
                    } else {
                        DEFAULT_SPELLS
                    },
                    spell_cd: [0.0; 2],
                    auto_cd: 0.0,
                    auto_windup: 0.0,
                    auto_windup_total: 0.0,
                    auto_windup_target: None,
                    auto_backswing: 0.0,
                    auto_carry: 0.0,
                    facing: {
                        let fwd = layout.team_forward(team);
                        fwd.0.atan2(fwd.1)
                    },
                    arena_target: None,
                    orders: Orders::default(),
                    aim_reach: 0.0,
                    aim_end: None,
                    gank_target: None,
                    gank_until: 0.0,
                    last_hits: 0,
                    gold: if kind != 1 { 0 } else { start_gold },
                    gold_carry: 0.0,
                    earned: if kind != 1 { 0 } else { u32::from(start_gold) },
                    items: [0; INVENTORY_SLOTS],
                    flasks: 0,
                    mana_vials: 0,
                    mana_vial_left: 0.0,
                    elixir: None,
                    elixir_left: 0.0,
                    undo: None,
                    shopped: false,
                    finished_at: Vec::new(),
                    item_cds: [0.0; INVENTORY_SLOTS],
                    third_shot: (None, 0),
                    struck: Vec::new(),
                    echo_until: 0.0,
                    echo_ready_at: 0.0,
                    veil: 0.0,
                    veil_hurt_at: -100.0,
                    hurt_at: -100.0,
                    ember_at: 0.0,
                    charm_hit_at: -100.0,
                    charm_quiet_until: 0.0,
                    wildfire_ready_at: 0.0,
                    resonance_ready_at: 0.0,
                    permafrost_pulse: 0.0,
                    permafrost_burst_at: 0.0,
                    bond_ally: None,
                    chorus_ready_at: 0.0,
                    banner: false,
                    minded_at: -100.0,
                    held_item_key: false,
                    recall: 0.0,
                    held_recall: false,
                    recall_hold: 0.0,
                    touched: Vec::new(),
                    deaths: 0,
                    assists: 0,
                    streak: 0,
                    multi: 0,
                    multi_at: -100.0,
                    deaths_in_row: 0,
                    recap: Vec::new(),
                    cc_recap: Vec::new(),
                    beacon_charges: BEACON_START,
                    beacon_timer: 0.0,
                    level_times: [None; 3],
                    at_fountain: false,
                    hut_burn: 0.0,
                    busy: false,
                    lock: 0.0,
                    invuln: 0.0,
                    respawn: 0.0,
                    charge: 0.0,
                    charging: false,
                    held_w: false,
                    held_e: false,
                    knock_x: 0.0,
                    knock_z: 0.0,
                    height: 0.0,
                    vertical_speed: 0.0,
                    last_hit: None,
                    tower_aggro_until: 0.0,
                    unseen: 0.0,
                    tower_flee_until: 0.0,
                    diving: false,
                    action_n: 0,
                    cast: 0,
                    action_yaw: 0.0,
                    action_facing_until: 0.0,
                    avatar_x: (index as f32 - (count as f32 - 1.0) * 0.5) * 2.8,
                    portal_boons: 0,
                    augments: [None; 3],
                    deflect_left: 0.0,
                    deflect_aug_ready_at: -100.0,
                    mirage_ready_at: -100.0,
                    element_prime: None,
                    reaction_ready_at: -100.0,
                    track_last: None,
                    skin: 0,
                    unlocked: None,
                    unlocked_skins: None,
                    tickets: None,
                    field_gadget: None,
                    drake_stacks: [0; 4],
                    drake_soul: None,
                    drake_soul_cd: 0.0,
                    elder_left: 0.0,
                }
            })
            .collect();
        if kind == 1 && map == MapKind::CrownTrain {
            for p in &mut players {
                p.grant(&[TRAIL_BOOTS]);
            }
        }
        let towers = layout.initial_towers(if short { SHORT_FORMAT } else { count }, &tuning);
        Self {
            kind,
            map,
            short,
            side: one_lane.unwrap_or(0),
            legacy_duel_key: false,
            seed,
            players,
            time: 0.0,
            turn: 0,
            team_score: [0, 0],
            crown_hp: [crown_hp; 2],
            rift: Rift::new_at(
                kind == 1 && !duel && !map.is_yule_valley() && map != MapKind::CrownTrain,
                if short { SHORT_RIFT_FIRST } else { tuning.rift_first },
            ),
            camps: initial_camps_for_map(kind == 1 && !short, layout),
            drake: DrakeState::new(seed),
            team_buff_clears: [[0; 2]; 2],
            creature_burns: Vec::new(),
            pet_quills: Vec::new(),
            kindle_tick: false,
            ending: None,
            party_contests: kind == 1 && !short && map != MapKind::CrownTrain,
            tuning,
            minions: Vec::new(),
            next_minion_id: 1,
            paths: Self::build_paths_for_layout(layout, &towers),
            towers,
            tower_projectiles: Vec::new(),
            minion_projectiles: Vec::new(),
            wave_forecast: (u64::MAX, Vec::new()),
            minion_wave: WAVE_SECONDS,
            spar: [
                SparBot {
                    x: layout.spar[0].0,
                    z: layout.spar[0].1,
                    home_x: layout.spar[0].0,
                    home_z: layout.spar[0].1,
                    hp: SPAR_HP,
                    shot: 2.0,
                    stun: 0.0,
                    sway: 0.0,
                    knock_vx: 0.0,
                    knock_vz: 0.0,
                    knock_left: 0.0,
                    fling_arc: false,
                    burn: 0.0,
                    kindling: 0.0,
                    hit_dmg: 0.0,
                    root: 0.0,
                    silence: 0.0,
                    blunted: 0.0,
                    slow: 0.0,
                    taunt: 0.0,
                    taunter: None,
                    thorn: 0.0,
                    rune_mark: 0.0,
                    quills: 0,
                    quills_left: 0.0,
                    portal_cd: 0.0,
                    scale_left: 0.0,
                    puppet: 0.0,
                    puppet_caster: None,
                    puppet_tick: 0.0,
                    mortal_vial_left: 0.0,
                    mortal_vial_stored: 0.0,
                    mortal_vial_share: 0.0,
                },
                SparBot {
                    x: layout.spar[1].0,
                    z: layout.spar[1].1,
                    home_x: layout.spar[1].0,
                    home_z: layout.spar[1].1,
                    hp: SPAR_HP,
                    shot: 2.0,
                    stun: 0.0,
                    sway: 0.0,
                    knock_vx: 0.0,
                    knock_vz: 0.0,
                    knock_left: 0.0,
                    fling_arc: false,
                    burn: 0.0,
                    kindling: 0.0,
                    hit_dmg: 0.0,
                    root: 0.0,
                    silence: 0.0,
                    blunted: 0.0,
                    slow: 0.0,
                    taunt: 0.0,
                    taunter: None,
                    thorn: 0.0,
                    rune_mark: 0.0,
                    quills: 0,
                    quills_left: 0.0,
                    portal_cd: 0.0,
                    scale_left: 0.0,
                    puppet: 0.0,
                    puppet_caster: None,
                    puppet_tick: 0.0,
                    mortal_vial_left: 0.0,
                    mortal_vial_stored: 0.0,
                    mortal_vial_share: 0.0,
                },
            ],
            skillshots: Vec::new(),
            next_shot_id: 1,
            seed_traps: Vec::new(),
            zones: Vec::new(),
            next_zone_id: 1,
            walls: Vec::new(),
            next_wall_id: 1,
            fate_tethers: Vec::new(),
            echoing_tether: false,
            duel_realms: Vec::new(),
            blackouts: Vec::new(),
            beacons: Vec::new(),
            next_beacon_id: 1,
            wave_count: 0,
            ko_deferred: false,
            pending_ko: Vec::new(),
            catch_deferred: false,
            pending_catch: Vec::new(),
            result: None,
            portal_queue: None,
            portal_cd: 0.0,
            portal_lapsed: [None; 2],
            portal_duels: Vec::new(),
            portal_lapses: 0,
            portal_games: PORTAL_GAMES,
            portal_intro: PORTAL_INTRO,
            portal_started: 0,
            portal_last_game: None,
            portal_played: Vec::new(),
            party_shards: [0, 0],
            party_trial_cd: 0.0,
            party_trial_call: None,
            trial_resume: None,
            portal_boons: [0, 0],
            side_bout: None,
            bot_tower_guard_on: true,
            bot_shop_on: true,
            tower_deaths: 0,
            uncovered_dives: 0,
            uncovered_seconds: 0.0,
            tower_kills: Vec::new(),
            first_knock_out: None,
            gold_at_eight: None,
            minutes: Vec::new(),
            flow: Flow::default(),
            lesson: None,
            riders: Vec::new(),
            rider_cd: 16.0,
            next_rider_id: 1,
            weather: WeatherState::new(seed, short),
            tracks: Vec::new(),
            train: CrownTrainState::default(),
            time_slows: Vec::new(),
            rewind_history: Vec::new(),
            rewind_clock: 0.0,
            rewind_sample_at: -100.0,
            rewind_anim: None,
            rewind_lockout_until: -100.0,
            spotlight_mode: false,
        }
    }
    /// Returns the active Flickerfang Silk Thunderdome containing `index`, if any.
    fn duel_realm_for(&self, index: usize) -> Option<DuelRealm> {
        self.duel_realms.iter().copied().find(|r| r.owner == index || r.victim == Some(index))
    }
    /// Whether `target` can interact with `source` across any active Flickerfang Silk Thunderdomes.
    /// Duelists inside a realm are phased out from everyone outside that exact realm.
    pub(super) fn same_duel_realm(&self, target: usize, source: Option<usize>) -> bool {
        for realm in &self.duel_realms {
            let to_in = target == realm.owner || realm.victim == Some(target);
            let from_in = source.is_some_and(|f| f == realm.owner || realm.victim == Some(f));
            if to_in != from_in {
                return false;
            }
        }
        true
    }
    /// Speed multiplier applied to units/projectiles belonging to `team` during
    /// Starweaver's Time Slow (`0.55 / 0.45 / 0.35` for enemy team, `1.0` otherwise).
    pub(super) fn enemy_time_scale(&self, team: u8) -> f32 {
        self.time_slows.iter()
            .filter(|&&(_, slow_team, left, _, _)| left > 0.0 && team != slow_team)
            .map(|&(_, _, _, _, scale)| scale)
            .fold(1.0_f32, f32::min)
    }
    /// Spatial version of `enemy_time_scale`: only slows enemy units/projectiles within
    /// `TIME_SLOW_RADIUS` (16 u) of Starweaver's Jelly Orb / Supernova (or caster position).
    pub(super) fn enemy_time_scale_at(&self, team: u8, pos: (f32, f32)) -> f32 {
        let mut best = 1.0_f32;
        for &(slow_seat, slow_team, left, _, scale) in &self.time_slows {
            if left <= 0.0 || team == slow_team {
                continue;
            }
            let center = self.players.iter().position(|p| p.seat == slow_seat).and_then(|ci| {
                self.zones.iter()
                    .find(|z| z.owner == ci && matches!(z.kind, ZoneKind::Supernova | ZoneKind::GravityOrb))
                    .map(|z| (z.x, z.z))
                    .or_else(|| Some((self.players[ci].runner.x, self.players[ci].runner.z)))
            });
            if let Some((cx, cz)) = center {
                if (pos.0 - cx).hypot(pos.1 - cz) <= TIME_SLOW_RADIUS {
                    best = best.min(scale);
                }
            }
        }
        best
    }
    fn finish(&mut self) {
        if self.kind == 1 {
            self.side_bout = None;
            self.portal_queue = None;
            self.party_trial_call = None;
            for player in &mut self.players { player.busy = false; }
            let winner = match self.crown_hp[0].total_cmp(&self.crown_hp[1]) {
                std::cmp::Ordering::Greater => Some(0),
                std::cmp::Ordering::Less => Some(1),
                std::cmp::Ordering::Equal => {
                    let tower_hp = [0u8, 1].map(|team| self.towers.iter()
                        .filter(|tower| tower.team == team)
                        .map(|tower| tower.hp.max(0.0)).sum::<f32>());
                    let ord = tower_hp[0].total_cmp(&tower_hp[1]);
                    let ord = if ord == std::cmp::Ordering::Equal && self.is_crown_train() {
                        if self.train.s > 0.001 {
                            std::cmp::Ordering::Greater
                        } else if self.train.s < -0.001 {
                            std::cmp::Ordering::Less
                        } else {
                            std::cmp::Ordering::Equal
                        }
                    } else {
                        ord
                    };
                    match ord.then(self.team_score[0].cmp(&self.team_score[1])) {
                        std::cmp::Ordering::Greater => Some(0),
                        std::cmp::Ordering::Less => Some(1),
                        std::cmp::Ordering::Equal => None,
                    }
                },
            };
            let first = self
                .players
                .iter()
                .filter(|p| winner.is_none_or(|w| p.team == w))
                .map(|p| p.seat)
                .collect::<Vec<_>>();
            let second = self
                .players
                .iter()
                .filter(|p| winner.is_some_and(|w| p.team != w))
                .map(|p| p.seat)
                .collect::<Vec<_>>();
            let phantom = |seat: &u8| self.players.iter().any(|p| p.seat == *seat && p.phantom);
            let first = first.into_iter().filter(|seat| !phantom(seat)).collect::<Vec<_>>();
            let second = second.into_iter().filter(|seat| !phantom(seat)).collect::<Vec<_>>();
            let (first, second) = if first.is_empty() { (second, Vec::new()) } else { (first, second) };
            self.result = Some(if second.is_empty() {
                vec![first]
            } else {
                vec![first, second]
            });
        } else {
            let mut ranked = self
                .players
                .iter()
                .map(|p| (p.seat, p.score, p.stocks))
                .collect::<Vec<_>>();
            ranked.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)));
            let mut groups: Vec<Vec<u8>> = Vec::new();
            let mut previous = None;
            for (seat, score, stocks) in ranked {
                if previous != Some((score, stocks)) {
                    groups.push(Vec::new());
                }
                groups.last_mut().unwrap().push(seat);
                previous = Some((score, stocks));
            }
            self.result = Some(groups);
        }
    }
}
impl PetArena {
    pub fn is_drafting(&self) -> bool {
        self.kind == 1 && self.time < DRAFT
    }
    pub fn set_seat_unlocked(&mut self, seat: u8, unlocked: Option<Vec<usize>>) {
        for p in &mut self.players {
            if p.seat == seat || p.seating.joining.is_some_and(|(waiting, _)| waiting == seat) {
                p.unlocked = unlocked.clone();
            }
        }
    }
    pub fn set_unlocked_skins(&mut self, seat: usize, unlocked: Option<Vec<u8>>) {
        let drafting = self.time < DRAFT;
        for p in &mut self.players {
            if usize::from(p.seat) == seat
                || p.seating.joining.is_some_and(|(waiting, _)| usize::from(waiting) == seat)
            {
                p.unlocked_skins = unlocked.clone();
                if drafting && !is_skin_unlocked(p.unlocked_skins.as_deref(), p.champ, p.skin) {
                    p.skin = 0;
                }
            }
        }
    }
    pub fn set_seat_tickets(&mut self, seat: u8, tickets: Option<i32>) {
        for p in &mut self.players {
            if p.seat == seat || p.seating.joining.is_some_and(|(waiting, _)| waiting == seat) {
                p.tickets = tickets;
            }
        }
    }
    pub fn seat_champion(&self, seat: u8) -> Option<usize> {
        self.players.iter().find(|p| p.seat == seat).map(|p| p.champ)
    }
}

impl Bout for PetArena {
    fn key(&self) -> &'static str {
        if self.legacy_duel_key {
            DUEL_KEY
        } else {
            match self.map {
                MapKind::Rush => rush_key_for_size(self.side),
                MapKind::Yuletide => YULE_KEY,
                MapKind::Summit => SUMMIT_KEY,
                MapKind::CrownTrain => TRAIN_KEY,
                MapKind::Clash => KEYS[self.kind],
            }
        }
    }
    fn step(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        self.step_match(inputs, dt, events);
    }
    fn bot_input(&mut self, seat: u8, dt: f32) -> Input {
        // A bot minding a person's seat plays it; their standing order ends.
        let now = self.time;
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            if !p.is_bot { p.orders.clear(); }
            p.minded_at = now;
        }
        let sight = self.bot_perceive(seat);
        let input = self.bot_decide(seat, dt);
        let input = self.bot_take_last_hit(seat, input);
        let input = self.bot_focus(seat, input);
        let input = self.bot_kit(seat, input);
        let input = self.bot_dodge(seat, input);
        let input = self.bot_tower_guard(seat, input);
        let input = self.bot_mana_discipline(seat, input);
        let input = self.bot_round_towers(seat, input);
        let input = self.bot_round_walls(seat, input);
        self.bot_show_present(sight);
        self.bot_attend(seat, &input);
        self.bot_motor(seat, input, dt)
    }
    fn absent_input(&mut self, seat: u8, dt: f32) -> Input {
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            p.minded = !p.is_bot;
        }
        self.bot_input(seat, dt)
    }
    fn configure(&mut self, options: &Value) {
        if options["lesson"] == true { self.begin_lesson(); }
        // A dropped person's seat is played at the lobby's difficulty.
        if let Some(skill) = options["bot_skill"].as_f64() {
            for p in self.players.iter_mut().filter(|p| !p.is_bot) { p.skill = skill as f32; }
        }
    }
    fn snapshot(&self) -> Value {
        self.snapshot_value()
    }
    fn snapshot_for(&self, seat: Option<u8>) -> Option<Value> {
        self.snapshot_for_seat(seat)
    }
    fn snapshot_for_with_base(&self, seat: Option<u8>, base: &Value) -> Option<Value> {
        self.snapshot_for_seat_with_base(seat, Some(base))
    }
    fn events_for(&self, seat: Option<u8>, events: &[Value]) -> Vec<Value> {
        self.events_for_seat(seat, events)
    }
    /// The newcomer joins the side with more people (so friends end up
    /// together) and keeps the bot's champion, level and gold.
    fn seat_person(&mut self, free_seat: Option<u8>) -> Option<u8> {
        if self.kind != 1 || self.result.is_some() { return None; }
        let people = [0u8, 1].map(|team| self.players.iter()
            .filter(|p| p.team == team && !p.is_bot).count());
        let first = if people[1] > people[0] { 1 } else { 0 };
        let drafting = self.time < DRAFT;
        let layout = self.layout();
        for team in [first, 1 - first] {
            let Some(p) = self.players.iter_mut().find(|p| p.team == team && p.is_bot
                && p.phantom == free_seat.is_some()) else { continue };
            if let Some(seat) = free_seat { p.seat = seat; }
            p.is_bot = false;
            p.phantom = false;
            if drafting {
                p.selected = false;
                let (x, z) = layout.draft_spawn(p.team, p.slot);
                p.runner = Runner::at(x, z).with_width(p.width);
            }
            return Some(p.seat);
        }
        None
    }
    fn release_seat(&mut self, seat: u8) -> Option<u8> {
        self.leave_seat(seat)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
    fn arena_action(&mut self, seat: u8, action: ArenaAction) {
        self.take_action(seat, action);
    }
    fn placements(&self) -> Option<Vec<Vec<u8>>> {
        self.result.clone()
    }
}
