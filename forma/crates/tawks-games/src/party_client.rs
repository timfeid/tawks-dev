//! Native Forma Tawkathon Game Client:
//! - Complete 50-champion, 8-spell, 6-mode README, and 34-bout catalog
//! - Live Postgres-backed Ranked API (`ranked_profile`, `ranked_leaderboard`, `ranked_give_props`)
//! - Live `/party/ws` WebSocket client with `snapdelta` patching
//! - Alternating 3-ban-per-team Ranked Ban Phase (`Blue → Red → Blue → Red → Blue → Red`),
//!   Champion Select, Skins, Summoner Spells, and Item Build Loadout persistence
//! - Cross-lobby Ranked Queue + 12s Ready Check + Automatic Team Voice Lobby Offer (even for non-friends)
//! - Direct-into-match launch handoff to `tawkathon-native --tawks-stdin` and post-game summary capture

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::tawkathon_native::{self, LaunchSession, PartyPass};

// ═══════════════════════════════════════════════════════════════════════════
// 1. Tawkathon Game Modes, READMEs & 50-Champion / 8-Spell Catalog
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct ModeReadmeSection {
    pub heading: &'static str,
    pub body: &'static str,
}

#[derive(Clone, Debug)]
pub struct GameModeSpec {
    pub channel_name: &'static str,
    pub key: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub icon: &'static str,
    pub players_label: &'static str,
    pub duration_label: &'static str,
    pub ranked_queue: Option<&'static str>,
    pub supports_bans: bool,
    pub summary: &'static str,
    pub readme: &'static [ModeReadmeSection],
}

pub const GAME_MODES: &[GameModeSpec] = &[
    GameModeSpec {
        channel_name: "Snowdrift",
        key: "pet_teamfight",
        title: "Snowdrift (4v4)",
        subtitle: "4v4 alpine valley MOBA · 2 lanes + jungle + Frost Crown",
        icon: "snowflake",
        players_label: "4v4 (1–8 players + bots)",
        duration_label: "~20–25 min",
        ranked_queue: Some("snowdrift"),
        supports_bans: true,
        summary: "Classic 4v4 Tawkathon MOBA set across an alpine valley. Draft from 50 champions, coordinate lane pressure and jungle camps, contest the Frost Crown, and shatter the enemy Nexus.",
        readme: &[
            ModeReadmeSection {
                heading: "Overview & Win Condition",
                body: "Two teams of four (Blue vs Red) clash across Top and Bottom lanes with a central jungle and river objectives. Push minion waves, break Outer and Inner Towers, claim the central Rift / Frost Crown buff, and destroy the enemy Nexus to win.",
            },
            ModeReadmeSection {
                heading: "Roles & Draft (Ranked: 3 Alternating Bans Each)",
                body: "Four positions per team: Top (frontline/bruiser), Bottom Carry (late-game damage), Bottom Support (peel/healing/vision), and Mid Roamer (ganks & camps). In Ranked matches, Blue and Red alternate 3 bans each (6 total) before locking champions, skins, two Rift Spells (F/G), and an item build order.",
            },
            ModeReadmeSection {
                heading: "Controls & In-Match Flow",
                body: "Right-click to move/attack, Q / W / E / R for champion abilities, F / G for Rift Spells, B to Recall, and P / Shop at base to follow or tweak your pre-selected build order. Augments unlock at key level milestones.",
            },
            ModeReadmeSection {
                heading: "Ranked & Team Voice",
                body: "Queue Solo or with a Lobby in the Play channel. Matchmaking pairs teams by average Elo MMR across Frost, Drift, Glaze, Rime, Glacier, Summit, and Crown tiers. When a match pops, everyone on your team is offered a shared Team Voice lobby automatically — even if you aren't friends yet.",
            },
        ],
    },
    GameModeSpec {
        channel_name: "Summit 5v5",
        key: "pet_summit",
        title: "Summit (5v5)",
        subtitle: "Full 5v5 3-lane MOBA · Top, Mid, Bot + NW River Rift",
        icon: "mountain",
        players_label: "5v5 (1–10 players + bots)",
        duration_label: "~25–30 min",
        ranked_queue: Some("snowdrift"),
        supports_bans: true,
        summary: "Full-scale 5v5 competitive map with dedicated Top, Mid, Bottom Carry, Bottom Support, and Roamer roles plus the NW River Rift boss pit.",
        readme: &[
            ModeReadmeSection {
                heading: "Overview & Win Condition",
                body: "Summit expands Snowdrift to a full three-lane battlefield with a solo Mid lane and a contested NW River Rift pit. Coordinate five-player teamfights, vision wards, split pushes, and baron-style Rift steals to siege the enemy Nexus.",
            },
            ModeReadmeSection {
                heading: "5 Roles & Ranked Ban Phase",
                body: "Five distinct seats per side: Top, Mid, Carry, Support, and Roamer. Ranked Summit runs the 6-ban alternating draft (Blue 1 → Red 1 → Blue 2 → Red 2 → Blue 3 → Red 3) followed by champion picks, skins, Rift Spells, and custom build loadouts right here in Forma before launching directly into the arena.",
            },
            ModeReadmeSection {
                heading: "Macro Tips",
                body: "Mid priority unlocks early roams to the NW Rift Pit. Roamers should track camp timers and hover lanes when enemies push past river. Use pings and Team Voice to call objective setups 20 seconds early.",
            },
        ],
    },
    GameModeSpec {
        channel_name: "Showdown",
        key: "pet_crownrush",
        title: "Snowdrift Showdown",
        subtitle: "Fast 1v1–5v5 scaling single-lane brawl (~8–12 min)",
        icon: "zap",
        players_label: "1v1 to 5v5",
        duration_label: "~8–12 min",
        ranked_queue: Some("snowdrift-rush"),
        supports_bans: true,
        summary: "Non-stop single-lane teamfight action that scales from 1v1 Duel up to 5v5 ARAM-style brawls with accelerated gold, XP, and sudden-death overtime.",
        readme: &[
            ModeReadmeSection {
                heading: "Overview & Scaling",
                body: "All action happens on one high-tempo lane with boosted passive gold and faster level-ups. Choose 1v1 (Ranked Duel queue: `snowdrift-duel`) or 2v2–5v5 (Ranked Showdown queue: `snowdrift-rush`).",
            },
            ModeReadmeSection {
                heading: "Overtime & Sudden Death",
                body: "A visible Overtime clock keeps matches crisp. Once overtime triggers, towers weaken and respawn timers tighten so decisive teamfights close out the lane quickly.",
            },
            ModeReadmeSection {
                heading: "Draft & Loadout",
                body: "Ranked Showdown & Duel run the alternating 3-ban-per-side ban phase before picks. Pick sustain or poke Rift Spells (Mend, Shield, Blink, Winter Storm) and lock your starter build in Forma.",
            },
        ],
    },
    GameModeSpec {
        channel_name: "Cops & Robbers",
        key: "city_heist",
        title: "Cops & Robbers",
        subtitle: "3-night asymmetric heist · cruisers, terror radius & minigame gear",
        icon: "shield",
        players_label: "2–8 players (+ AI fill)",
        duration_label: "~12–18 min",
        ranked_queue: None,
        supports_bans: false,
        summary: "Asymmetric cat-and-mouse heist across a snowy city over three nights. Robbers crack safes with skill-check tools and haul loot to getaway vans while Police patrol with cruisers, searchlights, and snow tracks.",
        readme: &[
            ModeReadmeSection {
                heading: "Roles & Objective",
                body: "Robbers coordinate to infiltrate buildings, complete lockpick/hack/suction gear checks, bag loot, and extract before dawn across 3 nights. Police track footprints in the snow, sweep alleys with cruiser searchlights, arrest suspects, and offer plea deals to jailed robbers.",
            },
            ModeReadmeSection {
                heading: "Lobby Rules (Configurable Before Launch)",
                body: "• Keep Sides: stay Police/Crew across nights instead of rotating.\n• Blackout: city streetlights cut out — rely on flashlights & cruiser beams.\n• Hot Loot: high-value bags ping periodically.\n• Quick Heist: faster timers and compact quota.\n• Proximity Voice: spatial 3D voice volume based on in-city distance.\n• Getaway Driver: dedicated vehicle extraction role.",
            },
            ModeReadmeSection {
                heading: "Controls",
                body: "WASD move, Mouse look, Left-Click tool/action, Shift dodge/sprint, E enter/exit cruiser or interact, Q callout/clarity pulse, Tab map & jobs.",
            },
        ],
    },
    GameModeSpec {
        channel_name: "Tawkathon Board",
        key: "board",
        title: "Tawkathon Board",
        subtitle: "Party board game · vacuum suction/blow, wild items & post-round bouts",
        icon: "dices",
        players_label: "2–8 players (+ bots)",
        duration_label: "10–30 rounds",
        ranked_queue: None,
        supports_bans: false,
        summary: "Full party board adventure across themed maps. Roll dice, buy chaotic items and vacuum upgrades, steal coins and trophies, and battle in a 3D minigame bout after every round.",
        readme: &[
            ModeReadmeSection {
                heading: "How a Night Plays Out",
                body: "Each round every player takes a board turn — using items, rolling to move across branching paths, visiting shops, firing cannons, or pulling out their Vacuum to suck coins/crates (or blow rivals away!). After all turns finish, players vote on a 3D minigame bout for bonus coins.",
            },
            ModeReadmeSection {
                heading: "Setup Options",
                body: "Pick your Board Map, choose 10–30 rounds, add or remove bots at any skill level (Easy / Normal / Hard), toggle Pairs mode, and customize your Tawkathon character in Forma's Customize tab before launching.",
            },
            ModeReadmeSection {
                heading: "Bonus Trophies & Podium",
                body: "At the end of the final round, surprise bonus trophies (most coins, minigame MVP, biggest spender, vacuum menace) are awarded before the final podium crowns the winner.",
            },
        ],
    },
    GameModeSpec {
        channel_name: "Arcade Classics",
        key: "arcade_bouts",
        title: "Arcade Classics (34 Bouts)",
        subtitle: "Instant 3D sports, racers, shooters, survival & co-op minigames",
        icon: "gamepad-2",
        players_label: "2–8 players (+ bots)",
        duration_label: "2–5 min / bout",
        ranked_queue: None,
        supports_bans: false,
        summary: "Jump directly into any of Tawkathon's 34 standalone 3D bouts without playing a full board — from Soccer, Hockey, Kart & Jet Ski racing to Paint Blasters, Ghosts, Glass Bridge, and Diner Dash.",
        readme: &[
            ModeReadmeSection {
                heading: "Sports & Racers",
                body: "Soccer, Hockey, Basketball, Football, Volleyball, Tennis, Dodgeball, Jet Ski, Kart Racing, Rocker Rally, and Powder Run — responsive arcade physics with controller or keyboard/mouse.",
            },
            ModeReadmeSection {
                heading: "Action & Party Chaos",
                body: "Paint Blasters, Tank, Ghosts, Crumble Run, Balloon Brawl, Hot Potato Panic, Bumper Balls, Coin Scramble, Tug of War, Fuse, Last Floor, Teeter, Glass Bridge, and Sumo.",
            },
            ModeReadmeSection {
                heading: "Co-op & Brain Bouts",
                body: "Diner, Bridge Crew, Blueprints, Mugshot, Lineup, Stencil, Echo, Gallery, Flux Skip, and Rime. Pick any bout below, set bot skill, and launch straight into the match.",
            },
        ],
    },
];

#[derive(Clone, Copy, Debug)]
pub struct ArcadeBoutInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub blurb: &'static str,
}

pub const ARCADE_BOUTS: &[ArcadeBoutInfo] = &[
    // Sports & Racers
    ArcadeBoutInfo { key: "soccer", name: "Soccer", category: "Sports", blurb: "Fast 3D arcade pitch with power shots and slides." },
    ArcadeBoutInfo { key: "hockey", name: "Hockey", category: "Sports", blurb: "Ice rink slapshots, body checks, and breakaways." },
    ArcadeBoutInfo { key: "basketball", name: "Basketball", category: "Sports", blurb: "Full-court dunks, steals, and buzzer beaters." },
    ArcadeBoutInfo { key: "football", name: "Football", category: "Sports", blurb: "Gridiron passes, jukes, and open-field tackles." },
    ArcadeBoutInfo { key: "volleyball", name: "Volleyball", category: "Sports", blurb: "Timed bumps, sets, and spikes over the net." },
    ArcadeBoutInfo { key: "tennis", name: "Tennis", category: "Sports", blurb: "Topspin rallies and sharp cross-court volleys." },
    ArcadeBoutInfo { key: "dodgeball", name: "Dodgeball", category: "Sports", blurb: "Catch, throw, and knock your rivals out." },
    ArcadeBoutInfo { key: "jetski", name: "Jet Ski", category: "Racers", blurb: "Wave-jumping water race through buoy gates." },
    ArcadeBoutInfo { key: "kart", name: "Kart", category: "Racers", blurb: "Drift boosts and arcade circuits." },
    ArcadeBoutInfo { key: "race", name: "Rocker Rally", category: "Racers", blurb: "Pump left and right and steer onto boost pads." },
    ArcadeBoutInfo { key: "powder", name: "Powder Run", category: "Racers", blurb: "Downhill alpine slalom through deep snow." },
    // Action & Party
    ArcadeBoutInfo { key: "shooter", name: "Paint Blasters", category: "Action", blurb: "One paintball eliminates. Win four rounds." },
    ArcadeBoutInfo { key: "tank", name: "Tank Arena", category: "Action", blurb: "Ricochet shells and destructible cover." },
    ArcadeBoutInfo { key: "ghosts", name: "Ghosts", category: "Action", blurb: "Hunt or survive with flashlight beams." },
    ArcadeBoutInfo { key: "bumper", name: "Bumper Balls", category: "Party", blurb: "Shove rivals off the icy island." },
    ArcadeBoutInfo { key: "crumble", name: "Crumble Run", category: "Party", blurb: "Every tile collapses behind you — keep moving." },
    ArcadeBoutInfo { key: "balloon", name: "Balloon Brawl", category: "Party", blurb: "Dash into rivals to pop all four balloons." },
    ArcadeBoutInfo { key: "hotpotato", name: "Hot Potato Panic", category: "Party", blurb: "Tag someone before the fuse runs out." },
    ArcadeBoutInfo { key: "coins", name: "Coin Scramble", category: "Party", blurb: "Grab raining coins and tackle rivals to spill theirs." },
    ArcadeBoutInfo { key: "tug", name: "Tug of War", category: "Party", blurb: "Rhythm-pull battle over the pit." },
    ArcadeBoutInfo { key: "fuse", name: "Fuse", category: "Party", blurb: "Defuse or pass the live charge in time." },
    ArcadeBoutInfo { key: "lastfloor", name: "Last Floor", category: "Party", blurb: "Hold your footing as floors drop out." },
    ArcadeBoutInfo { key: "teeter", name: "Teeter", category: "Party", blurb: "Balance on a tilting platform above the abyss." },
    ArcadeBoutInfo { key: "glass", name: "Glass Bridge", category: "Party", blurb: "Read subtle tells and leap across tempered panes." },
    ArcadeBoutInfo { key: "flux_skip", name: "Flux Skip", category: "Party", blurb: "Jump rotating energy beams as speed ramps up." },
    ArcadeBoutInfo { key: "rime", name: "Rime", category: "Party", blurb: "Survive creeping frost zones across the rink." },
    // Co-op & Puzzle
    ArcadeBoutInfo { key: "diner", name: "Diner", category: "Co-op", blurb: "Cook, plate, and serve orders under pressure." },
    ArcadeBoutInfo { key: "bridgecrew", name: "Bridge Crew", category: "Co-op", blurb: "Crew stations together to survive space hazards." },
    ArcadeBoutInfo { key: "blueprints", name: "Blueprints", category: "Puzzle", blurb: "Reconstruct the target structure fastest." },
    ArcadeBoutInfo { key: "echo", name: "Echo", category: "Puzzle", blurb: "Repeat escalating audio-visual sequences." },
    ArcadeBoutInfo { key: "lineup", name: "Lineup", category: "Puzzle", blurb: "Spot the culprit from witness clues." },
    ArcadeBoutInfo { key: "stencil", name: "Stencil", category: "Puzzle", blurb: "Match cutout silhouettes before the wall hits." },
    ArcadeBoutInfo { key: "mugshot", name: "Mugshot", category: "Puzzle", blurb: "Snap the right suspect at the perfect instant." },
    ArcadeBoutInfo { key: "gallery", name: "Ghost Gallery", category: "Puzzle", blurb: "Spot haunted changes across the museum." },
];

pub fn game_mode_by_channel(channel: &str) -> Option<&'static GameModeSpec> {
    GAME_MODES
        .iter()
        .find(|m| m.channel_name.eq_ignore_ascii_case(channel))
}

pub fn game_mode_by_key(key: &str) -> Option<&'static GameModeSpec> {
    GAME_MODES.iter().find(|m| m.key == key)
}

// ── Exact 50 Snowdrift Champions, Roles, Abilities & 8 Rift Spells ──

pub const CHAMPIONS: &[&str] = &[
    "Cinderfox", "Shadepaw", "Runebot", "Thornhide", "Medidrone",
    "Voltkit", "Frosty", "Sunhound", "Mechashark", "Inksplash",
    "Meatboy", "Krakbeard", "Nightfang", "Foxbow", "Voltbun",
    "Flutterbell", "Lavahound", "Morserbot", "Miretoad", "Starjelly",
    "Skygriff", "Rexbone", "Toxipaw", "Borealis", "Shinkage",
    "Anvilbear", "Rimebull", "Shellbash", "Detecpanda", "Stormwitch",
    "Steampango", "Knucklepaw", "Buzzzbear", "Cluckblade", "Glassveil",
    "Micpigeon", "Mantisnip", "Bombabeetle", "Whipviper", "Loommoth",
    "Clockowl", "Chompjet", "Pengupop", "Crabulb", "Triggerfin",
    "Scrapclaw", "Tuskram", "Hamchime", "Salabloom", "Portalduck",
];

pub const CHAMPION_ROLES: &[&str] = &[
    "ember mage", "shadow assassin", "arcane robot", "stone golem", "magnetic medic",
    "rapid-fire carry", "frost snowman", "diving bruiser", "cyber shark", "ink-splat mage",
    "meaty siege cube", "squid captain", "panther hunter", "desert fox archer", "tesla rabbit",
    "fairy butterfly", "magma hound", "artillery mech", "toad warrior", "astral jellyfish",
    "winged griffin", "fossil dino", "toxic raccoon", "aurora elk", "shadow shinobi",
    "polar blacksmith", "frost minotaur", "brawler turtle", "detective panda", "storm bladewitch",
    "steam pangolin", "alley brawler", "caffeinated bear", "combat chicken", "chameleon sniper",
    "karaoke pigeon", "mantis assassin", "bombardier beetle", "coiling viper", "luna moth",
    "chrono watcher", "deep-sea marksman", "slingshot penguin", "lightbulb crab", "machine-gun fish",
    "junkyard juggernaut", "glacial mammoth", "bell hamster", "healer salamander", "portal duck",
];

pub const CHAMPION_ABILITIES: &[[&str; 4]] = &[
    ["Ember Orb", "Dazzle", "Hearth Ring", "Cinderfall"],
    ["Shadow Fang", "Living Shadow", "Shadow Slash", "Final Cut"],
    ["Pulse Bolt", "Stasis Beam", "Prism Relay", "Orbital Singularity"],
    ["Crag Cleave", "Monolith Shell", "Boulder Charge", "Groundbreak"],
    ["Plasma Dart", "Mag-Heal", "Pulse Ribbon", "Magnetic Polarity"],
    ["Volt Shot", "Spark Snare", "Roll", "Rail Surge"],
    ["Icicle Shard", "Snowball Freeze", "Ice Shatter", "Blizzard Blackout"],
    ["Sunfang Lunge", "Solar Flare", "Comet Pounce", "Supernova Meteor"],
    ["Tide Chomp", "Plasma Bubble", "Turbine Whirlpool", "Tidal Surge"],
    ["Cyan Inkjet", "Magenta Splat", "Gold Ink-Hop", "Turf Canvas"],
    ["Meat Stretch", "Meat Rush", "Meatball Lob", "Salami Siege"],
    ["Pirate Hook", "Anchor Yank", "Sea Buoy", "Soul Voodoo"],
    ["Panther Rake", "Predator Scent", "Shadow Pounce", "Savage Gorge"],
    ["Piercing Arrow", "Arrow Recall", "Fox Vault", "Arrow Volley"],
    ["Arc Bolt", "Chain Discharge", "Volt Zip", "Gigavolt Skyfall"],
    ["Sparkle Bolt", "Bell Tether", "Rescue Ribbon", "Golden Chime"],
    ["Magma Spit", "Volcanic Guard", "Jaw Drag", "Caldera Eruption"],
    ["Cogwheel Ricochet", "Heliblade Sentry", "Overclock Pulse", "Arc-Magnet Salvo"],
    ["Tongue Lash", "Belly Bounce", "Deep Croak", "Swallow Whole"],
    ["Jelly Orb", "Tidal Whip", "Tentacle Pull", "Abyssal Bloom"],
    ["Feather Fan", "Tailwind Banner", "Sky Dive", "Razor Gale"],
    ["Skull Charge", "Rib Deflect", "Fossil Tremor", "Meteor Stampede"],
    ["Acid Spray", "Fume Spray", "Aerosol Spark", "Toxic Spraydown"],
    ["Antler Arc", "Aurora Veil", "Radiant Hoof", "Aurora Swap"],
    ["Kunai Mark", "Guardian Leap", "Phantom Lunge", "Eclipse Sever"],
    ["Hurl Anvil", "Ringing Quake", "Chain Yank", "Crucible Slam"],
    ["Glacier Toss", "Hearth Bell", "Icebreaker Stomp", "Avalanche Stampede"],
    ["Snap Bite", "Shell Guard", "Shell Charge", "Shell Slam"],
    ["Ice Barricade", "Shoulder Check", "Crystal Shatter", "Glacier Fortress"],
    ["Gale Crescent", "Tempest Beacon", "Twilight Gust", "Storm Shift"],
    ["Boiler Grapple", "Shell Clamp", "Steam-Jet Roll", "Overpressure Meltdown"],
    ["Haymaker Flick", "Alley Sidestep", "Knuckle Rush", "Sonic Uppercut"],
    ["Snarl & Maul", "Espresso Brace", "Beehive Toss", "Summon Grizzle"],
    ["Bouncing Feathers", "Wing Fan", "Feather Pin", "Rooster Tempest"],
    ["Lash & Reel", "Ghost Step", "Mirror Cyclone", "Mirror Clone"],
    ["Mic Note", "Reverb Mic", "Sonic Swoop", "Encore Clone"],
    ["Web Snare", "Mantis Feint", "Ambush Pounce", "Silk Thunderdome"],
    ["Acid Glob", "Spark Capsule", "Recoil Jet", "Kiln Mimic"],
    ["Twin Fang Spray", "Scale Harden", "Viper Lash", "Twin Fate Tether"],
    ["Lunar Spindle", "Silk Snare", "Flutter Veil", "Puppet Strings"],
    ["Pendulum Feather", "Hourglass Mark", "Swoop Rewind", "Midnight Toll"],
    ["Pressure Jet", "Puddle Lob", "Hydro Skip", "Prism Ricochet"],
    ["Skip Stone", "Belly-Slide", "Ice Crack", "Penguin Slingshot"],
    ["Volt Flash", "Red Overdrive", "Blue Floodlight", "Prism High-Beam"],
    ["Machine Gun Burst", "Recoil Shockwave", "Spin-Leap Slam", "Squad Chorus"],
    ["Scrap Swing", "Trash Barrage", "Can Shield", "Crane Drop"],
    ["Tusk Cleave", "Mammoth Stomp", "Tusk Fling", "Glacial Katamari"],
    ["Cheek Puff", "Bell Bath", "Static Fluff", "Scale Chime"],
    ["Bubble Tether", "Gill Pulse", "Slippery Dash", "Immortal Vial"],
    ["Warp Quack", "Duck Dive", "Bill Scoop", "Wormhole Gate"],
];

/// `[primary, secondary]` role indices (`0=Top, 1=Carry, 2=Support, 3=Roamer, 4=Mid`).
pub const CHAMPION_POSITIONS: &[[usize; 2]] = &[
    [4, 1], [3, 4], [4, 1], [0, 2], [2, 4], [1, 4], [4, 2], [3, 0], [2, 4], [4, 2],
    [1, 0], [2, 4], [3, 0], [3, 1], [4, 3], [2, 4], [0, 3], [1, 4], [2, 0], [4, 1],
    [1, 3], [0, 3], [4, 1], [2, 0], [3, 4], [0, 3], [2, 3], [0, 3], [0, 2], [4, 3],
    [0, 3], [3, 0], [0, 2], [3, 0], [3, 4], [4, 3], [3, 0], [1, 4], [4, 2], [4, 1],
    [1, 4], [1, 4], [1, 3], [1, 4], [0, 2], [0, 2], [3, 0], [2, 4], [2, 4], [4, 2],
];

pub const POSITION_NAMES: [&str; 5] = ["Top", "Carry", "Support", "Roamer", "Mid"];
pub const STARTER_CHAMPIONS: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 11];
pub const CHAMPION_UNLOCK_TICKETS: i32 = 5;

pub const RIFT_SPELLS: &[(&str, &str, u32)] = &[
    ("Blink", "Instant wall-crossing blink toward your cursor.", 180),
    ("Scorch", "Burns target enemy for true damage over 4s, wounding and revealing.", 120),
    ("Mend", "Heals you and nearest ally + 25% Haste for 1.5s.", 150),
    ("Shield", "Instant self-shield for 2.5s.", 120),
    ("Mute", "Silences, slows, and cuts enemy damage by 30%.", 135),
    ("Freeze", "Stasis for 1.75s, then shatters to slow nearby enemies.", 150),
    ("Winter Storm", "Summons a pulsing blizzard zone that slows & weakens enemies.", 135),
    ("Ice Line", "Fires an ice hook that reels in the first enemy hit.", 135),
];

pub const BUILD_PRESETS: &[(&str, &str, &[u8])] = &[
    ("Standard Core", "Balanced damage, boots, and survivability", &[0, 4, 8, 12, 16]),
    ("Aggressive Burst", "Early lethality / spell-power snowball", &[1, 5, 9, 13, 17]),
    ("Frontline Bruiser", "Health, armor, tenacity, and engage aura", &[2, 6, 10, 14, 18]),
    ("Utility Support", "Cooldown haste, team shields, and vision", &[3, 7, 11, 15, 19]),
];

pub fn champion_slug(idx: usize) -> String {
    CHAMPIONS[idx % CHAMPIONS.len()].to_ascii_lowercase()
}

pub fn champion_portrait_path(idx: usize) -> Option<PathBuf> {
    let slug = champion_slug(idx);
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("TAWKATHON_ASSETS_DIR") {
        if !dir.trim().is_empty() {
            roots.push(PathBuf::from(dir));
        }
    }
    if let Ok(root) = tawkathon_native::tawkathon_root() {
        if let Some(tgt) = tawkathon_native::target() {
            if let Some((dir, _)) = tawkathon_native::latest_installed(&root, tgt) {
                roots.push(dir.join("assets"));
            }
        }
    }
    // Optional local dev checkout fallback when running inside a monorepo
    if let Some(repo_root) = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
    {
        roots.push(repo_root.join("apps/tawkathon-native/assets"));
    }
    for r in roots {
        for rel in [
            format!("crownfall/portraits/{slug}.png"),
            format!("crownfall/portraits/{slug}.jpg"),
            format!("crownfall/portraits/{slug}.webp"),
        ] {
            let p = r.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

// ── Per-Champion Build Loadout Persistence (`~/.config/tawks/tawkathon_builds.json`) ──

fn builds_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("tawks")
            .join("tawkathon_builds.json"),
    )
}

pub fn load_saved_builds() -> HashMap<String, usize> {
    if cfg!(test) {
        return HashMap::new();
    }
    let Some(p) = builds_path() else {
        return HashMap::new();
    };
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_champion_build_preset(champ: usize, preset_idx: usize) {
    if cfg!(test) {
        return;
    }
    let Some(p) = builds_path() else {
        return;
    };
    let mut map = load_saved_builds();
    map.insert(champion_slug(champ), preset_idx.min(BUILD_PRESETS.len() - 1));
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string_pretty(&map) {
        let _ = std::fs::write(p, text);
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 2. Real Postgres Ranked & MMR Client (apps/api/src/http/routers/ranked.rs)
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedProfileView {
    pub user_id: String,
    pub queue: String,
    pub mmr: i32,
    pub peak_mmr: i32,
    pub rp: i32,
    pub tier: String,
    pub division: u8,
    pub label: String,
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    pub placements_played: u8,
    pub placements_needed: u8,
    pub win_streak: u32,
    pub provisional: bool,
}

impl Default for RankedProfileView {
    fn default() -> Self {
        Self {
            user_id: String::new(),
            queue: "snowdrift".into(),
            mmr: 1200,
            peak_mmr: 1200,
            rp: 0,
            tier: "Unranked".into(),
            division: 0,
            label: "Unranked".into(),
            games: 0,
            wins: 0,
            losses: 0,
            placements_played: 0,
            placements_needed: 5,
            win_streak: 0,
            provisional: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedLeaderRow {
    pub rank: u32,
    pub user_id: String,
    pub name: String,
    pub tier: String,
    pub division: u8,
    pub label: String,
    pub mmr: i32,
    pub rp: i32,
    pub wins: u32,
    pub losses: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RankedLeaderboardView {
    pub queue: String,
    pub scope: String,
    pub entries: Vec<RankedLeaderRow>,
    pub me: Option<RankedLeaderRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedDeltaView {
    pub user_id: String,
    pub team: u8,
    pub won: bool,
    pub mmr_before: i32,
    pub mmr_after: i32,
    pub rp_before: i32,
    pub rp_after: i32,
    pub rp_delta: i32,
    pub tier_before: String,
    pub div_before: u8,
    pub label_before: String,
    pub tier_after: String,
    pub div_after: u8,
    pub label_after: String,
    pub promoted: bool,
    pub demoted: bool,
    pub placements_played: u8,
    pub placements_needed: u8,
    #[serde(default)]
    pub base_rp: i32,
    #[serde(default)]
    pub upset_rp: i32,
    #[serde(default)]
    pub streak_rp: i32,
    #[serde(default)]
    pub win_streak: u32,
    #[serde(default)]
    pub is_placement: bool,
}

pub fn tier_accent_rgb(tier: &str) -> (u8, u8, u8) {
    match tier.to_ascii_lowercase().as_str() {
        "frost" => (148, 163, 184),
        "drift" => (125, 211, 252),
        "glaze" => (56, 189, 248),
        "rime" => (52, 211, 153),
        "glacier" => (167, 139, 250),
        "summit" => (251, 191, 36),
        "crown" => (244, 63, 94),
        _ => (113, 113, 122),
    }
}

fn parse_ranked_profile(v: &Value, queue: &str) -> Option<RankedProfileView> {
    let tier = v
        .get("tier")
        .and_then(Value::as_str)
        .unwrap_or("Unranked")
        .to_string();
    let division = v.get("division").and_then(Value::as_u64).unwrap_or(0) as u8;
    let placements_played = v
        .get("placements_played")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u8;
    let placements_needed = v
        .get("placements_needed")
        .and_then(Value::as_u64)
        .unwrap_or(5) as u8;
    let label = v
        .get("label")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| {
            if tier == "Unranked" || placements_played < placements_needed {
                "Unranked".into()
            } else if tier == "Crown" {
                "Crown".into()
            } else {
                let roman = match division {
                    1 => "I",
                    2 => "II",
                    3 => "III",
                    _ => "IV",
                };
                format!("{tier} {roman}")
            }
        });
    Some(RankedProfileView {
        user_id: v
            .get("user_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        queue: v
            .get("queue")
            .and_then(Value::as_str)
            .unwrap_or(queue)
            .to_string(),
        mmr: v.get("mmr").and_then(Value::as_i64).unwrap_or(1200) as i32,
        peak_mmr: v.get("peak_mmr").and_then(Value::as_i64).unwrap_or(1200) as i32,
        rp: v.get("rp").and_then(Value::as_i64).unwrap_or(0) as i32,
        tier,
        division,
        label,
        games: v.get("games").and_then(Value::as_u64).unwrap_or(0) as u32,
        wins: v.get("wins").and_then(Value::as_u64).unwrap_or(0) as u32,
        losses: v.get("losses").and_then(Value::as_u64).unwrap_or(0) as u32,
        placements_played,
        placements_needed,
        win_streak: v.get("win_streak").and_then(Value::as_u64).unwrap_or(0) as u32,
        provisional: v
            .get("provisional")
            .and_then(Value::as_bool)
            .unwrap_or(placements_played < placements_needed),
    })
}

fn parse_leader_row(v: &Value) -> Option<RankedLeaderRow> {
    Some(RankedLeaderRow {
        rank: v.get("rank").and_then(Value::as_u64)? as u32,
        user_id: v.get("user_id").and_then(Value::as_str)?.to_string(),
        name: v
            .get("name")
            .or_else(|| v.get("display_name"))
            .or_else(|| v.get("username"))
            .and_then(Value::as_str)
            .unwrap_or("Player")
            .to_string(),
        tier: v
            .get("tier")
            .and_then(Value::as_str)
            .unwrap_or("Unranked")
            .to_string(),
        division: v.get("division").and_then(Value::as_u64).unwrap_or(0) as u8,
        label: v
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("Unranked")
            .to_string(),
        mmr: v.get("mmr").and_then(Value::as_i64).unwrap_or(1200) as i32,
        rp: v.get("rp").and_then(Value::as_i64).unwrap_or(0) as i32,
        wins: v.get("wins").and_then(Value::as_u64).unwrap_or(0) as u32,
        losses: v.get("losses").and_then(Value::as_u64).unwrap_or(0) as u32,
    })
}

/// Query real Postgres-persisted Ranked Profile (`apps/api` `ranked_profile`).
pub fn fetch_ranked_profile(queue: &str, user_id: Option<&str>) -> Option<RankedProfileView> {
    let mut input = json!({ "queue": queue });
    if let Some(uid) = user_id {
        if !uid.is_empty() {
            input["user_id"] = json!(uid);
        }
    }
    let raw = tawks_net::stack::rspc_query("ranked_profile", Some(&input))?;
    parse_ranked_profile(&raw, queue)
}

/// Query real Postgres-persisted Ranked Leaderboard (`global` | `friends` | `lobby`).
pub fn fetch_ranked_leaderboard(
    queue: &str,
    scope: &str,
    lobby_user_ids: Option<&[String]>,
) -> Option<RankedLeaderboardView> {
    let mut input = json!({
        "queue": queue,
        "scope": scope,
        "limit": 25,
    });
    if let Some(ids) = lobby_user_ids {
        input["user_ids"] = json!(ids);
    }
    let raw = tawks_net::stack::rspc_query("ranked_leaderboard", Some(&input))?;
    let entries = raw
        .get("entries")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(parse_leader_row).collect())
        .unwrap_or_default();
    let me = raw.get("me").and_then(parse_leader_row);
    Some(RankedLeaderboardView {
        queue: queue.to_string(),
        scope: scope.to_string(),
        entries,
        me,
    })
}

/// Give post-game props (`gg` | `clutch` | `team_player`) directly via `apps/api`.
pub fn give_ranked_props(
    match_id: &str,
    recipient_user_id: &str,
    kind: &str,
) -> Result<Value, String> {
    tawks_net::stack::rspc_mutation_result(
        "ranked_give_props",
        &json!({
            "match_id": match_id,
            "recipient_user_id": recipient_user_id,
            "kind": kind,
        }),
    )
}

// ═══════════════════════════════════════════════════════════════════════════
// 3. Alternating 3-Ban-Per-Team Ranked Ban Phase + Draft Snapshot Model
// ═══════════════════════════════════════════════════════════════════════════

/// Alternating 3v3 Ranked Ban Turn Order: Blue 1 -> Red 1 -> Blue 2 -> Red 2 -> Blue 3 -> Red 3.
pub const RANKED_BAN_ORDER: [u8; 6] = [0, 1, 0, 1, 0, 1];
pub const RANKED_BAN_TURN_SECS: f32 = 18.0;

#[derive(Clone, Debug, PartialEq)]
pub struct BanSlotState {
    pub team: u8,
    pub champion: Option<usize>,
    pub locked: bool,
    pub banner_name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DraftSeatState {
    pub seat: u8,
    pub team: u8,
    pub slot: u8,
    pub position: Option<usize>,
    pub user_id: String,
    pub name: String,
    pub is_bot: bool,
    pub champion: usize,
    pub locked: bool,
    pub skin: u8,
    pub spells: [u8; 2],
    pub rank_label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TeamVoiceOffer {
    pub team_lobby_id: String,
    pub team_lobby_name: String,
    pub team_idx: u8,
    pub teammates: Vec<String>,
    pub joined: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct QueueView {
    pub active: bool,
    pub format: String,
    pub ranked: bool,
    pub elapsed_secs: u32,
    pub queued_players: usize,
    pub needed_players: usize,
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChallengeView {
    pub active: bool,
    pub code: String,
    pub format: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClientStage {
    /// Play hub / game picker (not yet in a draft or active match)
    Home,
    /// Queued in MMR matchmaking
    InQueue,
    /// Match found — 12s Ready Check before entering draft
    ReadyCheck {
        format: String,
        ranked: bool,
        remaining_secs: f32,
        accepted: bool,
    },
    /// Pre-game room (Cops & Robbers, Board, Arcade Bouts, or Snowdrift seat/role setup)
    MatchRoom,
    /// Ranked-only alternating 3-ban-per-team phase (Blue -> Red x 3)
    BanPhase,
    /// Champion select, skins, Rift Spells & build loadout
    ChampSelect,
    /// Final 5s loadout countdown before auto-launching `tawkathon-native`
    Launching { countdown_secs: f32 },
    /// `tawkathon-native` is live and rendering the 3D match
    InMatch,
    /// Post-game summary, Ranked RP deltas, Props & Play Again
    PostGame,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartyClientSnapshot {
    pub connected: bool,
    pub local_preview: bool,
    pub status_text: String,
    pub error: Option<String>,
    pub user_id: String,
    pub user_name: String,
    pub match_id: String,
    pub lobby_id: Option<String>,
    pub host_seat: u8,
    pub my_seat: Option<u8>,
    pub my_team: u8,
    pub is_host: bool,
    pub spectating: bool,
    pub selected_game: String,
    pub ranked_match: bool,
    pub stage: ClientStage,
    pub queue: QueueView,
    pub challenge: ChallengeView,
    // Ban phase (Ranked only: 6 alternating turns, 3 per team)
    pub bans: Vec<BanSlotState>,
    pub ban_turn_index: usize,
    pub ban_timer_secs: f32,
    pub ban_hover_champ: Option<usize>,
    // Champion select & loadout
    pub seats: Vec<DraftSeatState>,
    pub draft_timer_secs: f32,
    pub my_champion: usize,
    pub my_locked: bool,
    pub my_skin: u8,
    pub my_spells: [u8; 2],
    pub my_build_preset: usize,
    pub unlocked_champions: HashSet<usize>,
    // Pre-game setup (non-MOBA & Snowdrift setup)
    pub split_teams: bool,
    pub showdown_side: u8,
    pub bot_skill: String,
    pub board_rounds: u8,
    pub board_map: String,
    pub city_police: u8,
    pub city_jobs: u8,
    pub city_rules: HashSet<String>,
    // Team Voice Lobby Offer (works even when matched teammates aren't friends!)
    pub team_voice_offer: Option<TeamVoiceOffer>,
    // Post-game Ranked delta
    pub post_game_deltas: Vec<RankedDeltaView>,
    pub post_game_winner_team: Option<u8>,
    pub props_given: HashSet<u8>,
}

impl Default for PartyClientSnapshot {
    fn default() -> Self {
        let unlocked: HashSet<usize> = STARTER_CHAMPIONS.iter().copied().collect();
        Self {
            connected: false,
            local_preview: false,
            status_text: "Ready to play".into(),
            error: None,
            user_id: String::new(),
            user_name: "Player".into(),
            match_id: String::new(),
            lobby_id: None,
            host_seat: 0,
            my_seat: Some(0),
            my_team: 0,
            is_host: true,
            spectating: false,
            selected_game: "pet_teamfight".into(),
            ranked_match: false,
            stage: ClientStage::Home,
            queue: QueueView::default(),
            challenge: ChallengeView::default(),
            bans: default_ban_slots(),
            ban_turn_index: 0,
            ban_timer_secs: RANKED_BAN_TURN_SECS,
            ban_hover_champ: None,
            seats: Vec::new(),
            draft_timer_secs: 45.0,
            my_champion: 0,
            my_locked: false,
            my_skin: 0,
            my_spells: [0, 1],
            my_build_preset: 0,
            unlocked_champions: unlocked,
            split_teams: false,
            showdown_side: 3,
            bot_skill: "normal".into(),
            board_rounds: 15,
            board_map: "snowfalls".into(),
            city_police: 2,
            city_jobs: 4,
            city_rules: HashSet::from(["proximity_voice".to_string()]),
            team_voice_offer: None,
            post_game_deltas: Vec::new(),
            post_game_winner_team: None,
            props_given: HashSet::new(),
        }
    }
}

pub fn default_ban_slots() -> Vec<BanSlotState> {
    RANKED_BAN_ORDER
        .iter()
        .map(|&team| BanSlotState {
            team,
            champion: None,
            locked: false,
            banner_name: if team == 0 { "Blue Team" } else { "Red Team" }.into(),
        })
        .collect()
}

impl PartyClientSnapshot {
    pub fn banned_champions(&self) -> HashSet<usize> {
        self.bans
            .iter()
            .filter(|b| b.locked)
            .filter_map(|b| b.champion)
            .collect()
    }

    pub fn active_ban_team(&self) -> Option<u8> {
        if self.stage != ClientStage::BanPhase || !self.ranked_match {
            return None;
        }
        RANKED_BAN_ORDER.get(self.ban_turn_index).copied()
    }

    pub fn is_my_ban_turn(&self) -> bool {
        self.active_ban_team() == Some(self.my_team)
    }

    pub fn is_champion_banned(&self, champ: usize) -> bool {
        self.bans
            .iter()
            .any(|b| b.locked && b.champion == Some(champ))
    }

    pub fn is_champion_taken_on_team(&self, champ: usize) -> bool {
        self.seats.iter().any(|s| {
            s.team == self.my_team
                && Some(s.seat) != self.my_seat
                && s.locked
                && s.champion == champ
        })
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 4. SnapDelta Patch Applier (matches open/games/party/src/snapdelta.rs)
// ═══════════════════════════════════════════════════════════════════════════

pub fn apply_snap_delta(base: &mut Value, patch: &Value) {
    let Some(pobj) = patch.as_object() else {
        *base = patch.clone();
        return;
    };
    match base {
        Value::Object(map) => {
            if let Some(removed) = pobj.get("d").and_then(Value::as_array) {
                for k in removed.iter().filter_map(Value::as_str) {
                    map.remove(k);
                }
            }
            if let Some(set_obj) = pobj.get("s").and_then(Value::as_object) {
                for (k, v) in set_obj {
                    map.insert(k.clone(), v.clone());
                }
            }
            if let Some(patch_obj) = pobj.get("p").and_then(Value::as_object) {
                for (k, sub) in patch_obj {
                    if let Some(entry) = map.get_mut(k) {
                        apply_snap_delta(entry, sub);
                    }
                }
            }
        }
        Value::Array(items) => {
            if pobj.contains_key("k") {
                let mut by_id: HashMap<u64, Value> = items
                    .drain(..)
                    .filter_map(|v| Some((v.get("id")?.as_u64()?, v)))
                    .collect();
                if let Some(updates) = pobj.get("u").and_then(Value::as_array) {
                    for pair in updates {
                        if let Some(arr) = pair.as_array() {
                            if arr.len() == 2 {
                                if let Some(id) = arr[0].as_u64() {
                                    if let Some(entry) = by_id.get_mut(&id) {
                                        apply_snap_delta(entry, &arr[1]);
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(added) = pobj.get("n").and_then(Value::as_array) {
                    for item in added {
                        if let Some(id) = item.get("id").and_then(Value::as_u64) {
                            by_id.insert(id, item.clone());
                        }
                    }
                }
                if let Some(order) = pobj.get("o").and_then(Value::as_array) {
                    for id in order.iter().filter_map(Value::as_u64) {
                        if let Some(v) = by_id.remove(&id) {
                            items.push(v);
                        }
                    }
                } else {
                    let mut rest: Vec<(u64, Value)> = by_id.into_iter().collect();
                    rest.sort_by_key(|(id, _)| *id);
                    items.extend(rest.into_iter().map(|(_, v)| v));
                }
            } else {
                if let Some(vals) = pobj.get("v").and_then(Value::as_array) {
                    for pair in vals {
                        if let Some(arr) = pair.as_array() {
                            if arr.len() == 2 {
                                if let Some(idx) = arr[0].as_u64().map(|n| n as usize) {
                                    if idx < items.len() {
                                        items[idx] = arr[1].clone();
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(patches) = pobj.get("i").and_then(Value::as_array) {
                    for pair in patches {
                        if let Some(arr) = pair.as_array() {
                            if arr.len() == 2 {
                                if let Some(idx) = arr[0].as_u64().map(|n| n as usize) {
                                    if idx < items.len() {
                                        apply_snap_delta(&mut items[idx], &arr[1]);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => *base = patch.clone(),
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 5. Global Singleton Client State & WebSocket / Local Draft Controller
// ═══════════════════════════════════════════════════════════════════════════

struct LivePartyRuntime {
    snap: PartyClientSnapshot,
    ws_tx: Option<Sender<String>>,
    pass: Option<PartyPass>,
    instance_id: String,
    workflow_id: String,
    raw_game: Value,
    auto_launched_match: String,
}

static RUNTIME: OnceLock<Mutex<LivePartyRuntime>> = OnceLock::new();
static CLIENT_REV: AtomicU64 = AtomicU64::new(1);
static SESSION_GEN: AtomicU64 = AtomicU64::new(1);
static MATCH_WATCHER_ACTIVE: AtomicBool = AtomicBool::new(false);

fn rt_cell() -> &'static Mutex<LivePartyRuntime> {
    RUNTIME.get_or_init(|| {
        Mutex::new(LivePartyRuntime {
            snap: PartyClientSnapshot::default(),
            ws_tx: None,
            pass: None,
            instance_id: String::new(),
            workflow_id: "wf-party-bot".into(),
            raw_game: Value::Null,
            auto_launched_match: String::new(),
        })
    })
}

fn bump_rev() {
    CLIENT_REV.fetch_add(1, Ordering::SeqCst);
}

pub fn client_rev() -> u64 {
    CLIENT_REV.load(Ordering::Relaxed)
}

pub fn snapshot() -> PartyClientSnapshot {
    rt_cell()
        .lock()
        .map(|g| g.snap.clone())
        .unwrap_or_default()
}

fn send_ws_json(val: Value) -> bool {
    let tx_opt = rt_cell().lock().ok().and_then(|g| g.ws_tx.clone());
    if let Some(tx) = tx_opt {
        if tx.send(val.to_string()).is_ok() {
            return true;
        }
    }
    false
}

/// Build a shared Team Voice Lobby offer for all players seated on `my_team`
/// (even when matched teammates are NOT friends on Tawks).
pub fn build_team_voice_offer(
    match_id: &str,
    my_team: u8,
    seats: &[DraftSeatState],
    already_joined: bool,
) -> Option<TeamVoiceOffer> {
    if match_id.is_empty() {
        return None;
    }
    let teammates: Vec<String> = seats
        .iter()
        .filter(|s| s.team == my_team && !s.is_bot)
        .map(|s| s.name.clone())
        .collect();
    let team_name = if my_team == 0 { "Blue Team" } else { "Red Team" };
    let slug: String = match_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(28)
        .collect();
    Some(TeamVoiceOffer {
        team_lobby_id: format!("tawkathon-team-{slug}-t{my_team}"),
        team_lobby_name: format!("{team_name} Voice"),
        team_idx: my_team,
        teammates,
        joined: already_joined,
    })
}

/// Disconnect any active `/party/ws` session and return to the Play home view.
pub fn leave_session() {
    SESSION_GEN.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut rt) = rt_cell().lock() {
        rt.ws_tx = None;
        rt.pass = None;
        rt.raw_game = Value::Null;
        rt.auto_launched_match.clear();
        let uid = rt.snap.user_id.clone();
        let uname = rt.snap.user_name.clone();
        let unlocked = rt.snap.unlocked_champions.clone();
        rt.snap = PartyClientSnapshot {
            user_id: uid,
            user_name: uname,
            unlocked_champions: unlocked,
            ..Default::default()
        };
    }
    bump_rev();
}

/// Connect Forma directly to an existing `/party/ws` pass (from a Voice Lobby workflow or Play channel).
pub fn connect_with_pass(
    pass: PartyPass,
    user_id: String,
    user_name: String,
    instance_id: String,
    workflow_id: String,
    lobby_id: Option<String>,
) {
    let ws_url = pass.ws_url.clone();
    let token = pass.token.clone();
    let match_id = pass.match_id.clone();
    let my_gen = SESSION_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();

    if let Ok(mut rt) = rt_cell().lock() {
        rt.ws_tx = Some(tx);
        rt.pass = Some(pass);
        rt.instance_id = instance_id;
        rt.workflow_id = workflow_id;
        rt.raw_game = Value::Null;
        rt.snap.connected = false;
        rt.snap.local_preview = false;
        rt.snap.error = None;
        rt.snap.status_text = "Connecting to Tawkathon party server…".into();
        rt.snap.user_id = user_id;
        rt.snap.user_name = user_name;
        rt.snap.match_id = match_id;
        rt.snap.lobby_id = lobby_id;
        rt.snap.stage = ClientStage::MatchRoom;
    }
    bump_rev();

    if std::env::var("TAWKS_OFFLINE").ok().as_deref() == Some("1") {
        return;
    }
    std::thread::Builder::new()
        .name("forma-party-ws".into())
        .spawn(move || run_party_ws_loop(my_gen, ws_url, token, rx))
        .ok();
}

fn run_party_ws_loop(my_gen: u64, ws_url: String, token: String, rx: Receiver<String>) {
    let conn = tungstenite::connect(&ws_url);
    if SESSION_GEN.load(Ordering::SeqCst) != my_gen {
        return;
    }
    let (mut socket, _) = match conn {
        Ok(ok) => ok,
        Err(err) => {
            if SESSION_GEN.load(Ordering::SeqCst) == my_gen {
                if let Ok(mut rt) = rt_cell().lock() {
                    rt.snap.connected = false;
                    rt.snap.error = Some(format!("Party server unavailable: {err}"));
                    rt.snap.status_text = "Offline — using local lobby preview".into();
                }
                bump_rev();
            }
            return;
        }
    };

    // Set non-blocking read timeout on underlying TCP stream when possible
    match socket.get_mut() {
        tungstenite::stream::MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(Some(Duration::from_millis(40)));
        }
        tungstenite::stream::MaybeTlsStream::NativeTls(s) => {
            let _ = s.get_mut().set_read_timeout(Some(Duration::from_millis(40)));
        }
        _ => {}
    }

    let hello = json!({ "type": "hello", "token": token, "voice": false }).to_string();
    let _ = socket.send(tungstenite::Message::Text(hello.into()));
    let delta_mode = json!({ "type": "snapshot_mode", "delta": true }).to_string();
    let _ = socket.send(tungstenite::Message::Text(delta_mode.into()));

    if SESSION_GEN.load(Ordering::SeqCst) != my_gen {
        let _ = socket.close(None);
        return;
    }
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.connected = true;
        rt.snap.error = None;
        rt.snap.status_text = "Connected to Tawkathon server".into();
    }
    bump_rev();

    loop {
        if SESSION_GEN.load(Ordering::SeqCst) != my_gen {
            let _ = socket.close(None);
            return;
        }
        while let Ok(out_msg) = rx.try_recv() {
            if socket
                .send(tungstenite::Message::Text(out_msg.into()))
                .is_err()
            {
                if SESSION_GEN.load(Ordering::SeqCst) == my_gen {
                    if let Ok(mut rt) = rt_cell().lock() {
                        rt.snap.connected = false;
                        rt.ws_tx = None;
                    }
                    bump_rev();
                }
                return;
            }
        }
        // Check if runtime dropped our channel (client left or handed off to tawkathon-native)
        let still_mine = SESSION_GEN.load(Ordering::SeqCst) == my_gen
            && rt_cell().lock().map(|rt| rt.ws_tx.is_some()).unwrap_or(false);
        if !still_mine {
            let _ = socket.close(None);
            return;
        }
        match socket.read() {
            Ok(tungstenite::Message::Text(txt)) => {
                if SESSION_GEN.load(Ordering::SeqCst) == my_gen {
                    if let Ok(val) = serde_json::from_str::<Value>(txt.as_str()) {
                        handle_server_msg(val);
                    }
                }
            }
            Ok(tungstenite::Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(ref e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }

    if SESSION_GEN.load(Ordering::SeqCst) == my_gen {
        if let Ok(mut rt) = rt_cell().lock() {
            rt.snap.connected = false;
        }
        bump_rev();
    }
}

fn handle_server_msg(msg: Value) {
    let kind = msg.get("type").and_then(Value::as_str).unwrap_or("");
    let mut should_launch_match = false;
    if let Ok(mut rt) = rt_cell().lock() {
        match kind {
            "welcome" => {
                if let Some(uid) = msg.get("user_id").and_then(Value::as_str) {
                    rt.snap.user_id = uid.to_string();
                }
                if let Some(mid) = msg.get("match_id").and_then(Value::as_str) {
                    rt.snap.match_id = mid.to_string();
                }
                rt.snap.connected = true;
            }
            "room" => {
                if let Some(room) = msg.get("room") {
                    if let Some(game) = room.get("game").and_then(Value::as_str) {
                        rt.snap.selected_game = game.to_string();
                    }
                    if let Some(host) = room.get("host").and_then(Value::as_u64) {
                        rt.snap.host_seat = host as u8;
                    }
                    if let Some(ranked) = room.get("ranked").and_then(Value::as_bool) {
                        rt.snap.ranked_match = ranked;
                    }
                    if let Some(members) = room.get("members").and_then(Value::as_array) {
                        for m in members {
                            if m.get("user_id").and_then(Value::as_str)
                                == Some(rt.snap.user_id.as_str())
                            {
                                if let Some(seat) = m.get("seat").and_then(Value::as_u64) {
                                    rt.snap.my_seat = Some(seat as u8);
                                    rt.snap.is_host = seat as u8 == rt.snap.host_seat;
                                }
                            }
                        }
                    }
                    let phase = room.get("phase").and_then(Value::as_str).unwrap_or("lobby");
                    match phase {
                        "lobby" => {
                            if !matches!(rt.snap.stage, ClientStage::InQueue | ClientStage::PostGame) {
                                rt.snap.stage = ClientStage::MatchRoom;
                            }
                        }
                        "countdown" | "playing" => {
                            // If non-MOBA or MOBA draft finished, auto-launch tawkathon-native!
                            let is_moba = matches!(
                                rt.snap.selected_game.as_str(),
                                "pet_teamfight" | "pet_summit" | "pet_crownrush" | "pet_crownduel" | "pet_yuletide"
                            );
                            if !is_moba {
                                should_launch_match = true;
                            }
                        }
                        "results" | "game_over" | "finale" => {
                            rt.snap.stage = ClientStage::PostGame;
                        }
                        _ => {}
                    }
                }
            }
            "snap" => {
                if let Some(game) = msg.get("game") {
                    rt.raw_game = game.clone();
                    should_launch_match = sync_draft_from_game_json(&mut rt);
                }
            }
            "delta" => {
                if let Some(patch) = msg.get("patch") {
                    apply_snap_delta(&mut rt.raw_game, patch);
                    should_launch_match = sync_draft_from_game_json(&mut rt);
                }
            }
            "queue_state" => {
                let active = msg.get("active").and_then(Value::as_bool).unwrap_or(false);
                rt.snap.queue = QueueView {
                    active,
                    format: msg
                        .get("format")
                        .and_then(Value::as_str)
                        .unwrap_or(&rt.snap.selected_game)
                        .to_string(),
                    ranked: msg.get("ranked").and_then(Value::as_bool).unwrap_or(false),
                    elapsed_secs: msg.get("elapsed_secs").and_then(Value::as_u64).unwrap_or(0) as u32,
                    queued_players: msg.get("queued_players").and_then(Value::as_u64).unwrap_or(0) as usize,
                    needed_players: msg.get("needed_players").and_then(Value::as_u64).unwrap_or(2) as usize,
                    status: msg
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("Searching for players…")
                        .to_string(),
                };
                if active {
                    rt.snap.stage = ClientStage::InQueue;
                }
            }
            "challenge_state" => {
                rt.snap.challenge = ChallengeView {
                    active: msg.get("active").and_then(Value::as_bool).unwrap_or(false),
                    code: msg
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    format: msg
                        .get("format")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                };
            }
            "ranked_match_delta" => {
                if let Some(arr) = msg.get("deltas").and_then(Value::as_array) {
                    rt.snap.post_game_deltas = arr
                        .iter()
                        .filter_map(|v| serde_json::from_value::<RankedDeltaView>(v.clone()).ok())
                        .collect();
                    rt.snap.stage = ClientStage::PostGame;
                }
            }
            "error" => {
                if let Some(m) = msg.get("message").and_then(Value::as_str) {
                    rt.snap.error = Some(m.to_string());
                }
            }
            _ => {}
        }
    }
    bump_rev();

    if should_launch_match {
        let _ = launch_native_into_match();
    }
}

fn sync_draft_from_game_json(rt: &mut LivePartyRuntime) -> bool {
    let g = &rt.raw_game;
    let draft = g.get("draft").and_then(Value::as_bool).unwrap_or(false);
    let draft_phase = g.get("draft_phase").and_then(Value::as_str).unwrap_or("");
    if let Some(ranked) = g.get("ranked").and_then(Value::as_bool) {
        rt.snap.ranked_match = ranked;
    }

    if let Some(players) = g.get("players").and_then(Value::as_array) {
        let mut seats = Vec::with_capacity(players.len());
        for p in players {
            let seat = p.get("seat").and_then(Value::as_u64).unwrap_or(0) as u8;
            let team = p.get("team").and_then(Value::as_u64).unwrap_or(0) as u8;
            let slot = p.get("slot").and_then(Value::as_u64).unwrap_or(0) as u8;
            let champ = p.get("champ").and_then(Value::as_u64).unwrap_or(0) as usize;
            let locked = p.get("selected").and_then(Value::as_bool).unwrap_or(false);
            let skin = p.get("skin").and_then(Value::as_u64).unwrap_or(0) as u8;
            let is_bot = p.get("bot").and_then(Value::as_bool).unwrap_or(false);
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(if is_bot { "Bot" } else { "Player" })
                .to_string();
            let user_id = p
                .get("user_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let position = p.get("position").and_then(Value::as_u64).map(|n| n as usize);
            let sp0 = p
                .pointer("/spells/0")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u8;
            let sp1 = p
                .pointer("/spells/1")
                .and_then(Value::as_u64)
                .unwrap_or(1) as u8;
            let rank_label = p
                .get("rank_label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if Some(seat) == rt.snap.my_seat || (!user_id.is_empty() && user_id == rt.snap.user_id) {
                rt.snap.my_seat = Some(seat);
                rt.snap.my_team = team;
                rt.snap.my_champion = champ;
                rt.snap.my_locked = locked;
                rt.snap.my_skin = skin;
                rt.snap.my_spells = [sp0, sp1];
            }
            seats.push(DraftSeatState {
                seat,
                team,
                slot,
                position,
                user_id,
                name,
                is_bot,
                champion: champ,
                locked,
                skin,
                spells: [sp0, sp1],
                rank_label,
            });
        }
        rt.snap.seats = seats;
        let already_joined = rt
            .snap
            .team_voice_offer
            .as_ref()
            .is_some_and(|o| o.joined);
        rt.snap.team_voice_offer = build_team_voice_offer(
            &rt.snap.match_id,
            rt.snap.my_team,
            &rt.snap.seats,
            already_joined,
        );
    }

    if let Some(bans_arr) = g.get("bans").and_then(Value::as_array) {
        let mut parsed = Vec::new();
        for (i, b) in bans_arr.iter().enumerate() {
            let team = b
                .get("team")
                .and_then(Value::as_u64)
                .map(|n| n as u8)
                .unwrap_or(RANKED_BAN_ORDER.get(i).copied().unwrap_or(0));
            let champ = b.get("champion").and_then(Value::as_u64).map(|n| n as usize);
            let locked = b.get("locked").and_then(Value::as_bool).unwrap_or(champ.is_some());
            let banner_name = b
                .get("banner")
                .and_then(Value::as_str)
                .unwrap_or(if team == 0 { "Blue Team" } else { "Red Team" })
                .to_string();
            parsed.push(BanSlotState {
                team,
                champion: champ,
                locked,
                banner_name,
            });
        }
        if !parsed.is_empty() {
            rt.snap.bans = parsed;
        }
    }
    if let Some(turn) = g.get("ban_turn").and_then(Value::as_u64) {
        rt.snap.ban_turn_index = turn as usize;
    }
    if let Some(bt) = g.get("ban_time_left").and_then(Value::as_f64) {
        rt.snap.ban_timer_secs = bt as f32;
    }
    if let Some(dt) = g.get("draft_left").and_then(Value::as_f64) {
        rt.snap.draft_timer_secs = dt as f32;
    }

    if draft {
        if draft_phase == "ban" && rt.snap.ranked_match {
            rt.snap.stage = ClientStage::BanPhase;
        } else {
            rt.snap.stage = ClientStage::ChampSelect;
        }
        false
    } else if g.get("winner").is_some() && !g["winner"].is_null() {
        rt.snap.post_game_winner_team = g.get("winner").and_then(Value::as_u64).map(|n| n as u8);
        rt.snap.stage = ClientStage::PostGame;
        false
    } else {
        // Draft finished & match is live -> trigger direct handoff into tawkathon-native!
        let mid = rt.snap.match_id.clone();
        if !mid.is_empty() && rt.auto_launched_match != mid {
            rt.auto_launched_match = mid;
            return true;
        }
        false
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// 6. Client Actions (Work Live over /party/ws AND in Local Interactive Mode)
// ═══════════════════════════════════════════════════════════════════════════

/// Open a game mode in the Forma client (selecting its setup / draft room).
pub fn open_mode_room(
    game_key: &str,
    ranked: bool,
    user_id: &str,
    user_name: &str,
    lobby_id: Option<String>,
) {
    let saved_builds = load_saved_builds();
    let is_moba = matches!(
        game_key,
        "pet_teamfight" | "pet_summit" | "pet_crownrush" | "pet_crownduel" | "pet_yuletide"
    );
    let side_size: usize = match game_key {
        "pet_summit" => 5,
        "pet_crownduel" => 1,
        "pet_crownrush" => 3,
        _ => 4,
    };

    if send_ws_json(json!({ "type": "choose_game", "key": game_key })) {
        if is_moba {
            let _ = send_ws_json(json!({ "type": "crownfall_format", "key": game_key }));
        }
    }

    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.user_id = user_id.to_string();
        rt.snap.user_name = if user_name.is_empty() {
            "Player".into()
        } else {
            user_name.to_string()
        };
        rt.snap.lobby_id = lobby_id.clone();
        rt.snap.selected_game = game_key.to_string();
        rt.snap.ranked_match = ranked && is_moba;
        rt.snap.error = None;
        rt.snap.my_locked = false;
        rt.snap.ban_turn_index = 0;
        rt.snap.ban_hover_champ = None;
        rt.snap.bans = default_ban_slots();
        rt.snap.ban_timer_secs = RANKED_BAN_TURN_SECS;
        rt.snap.draft_timer_secs = 45.0;
        rt.snap.post_game_deltas.clear();
        rt.snap.props_given.clear();

        if !rt.snap.connected {
            rt.snap.local_preview = true;
            if rt.snap.match_id.is_empty() {
                rt.snap.match_id = format!(
                    "local-{}-{}",
                    game_key,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() % 10_000)
                        .unwrap_or(1)
                );
            }
            // Populate seats for immediate interactive preview / solo practice
            let mut seats = Vec::new();
            let bot_names = [
                "FrostBot", "GlazeAI", "RimeGuard", "CrownBot",
                "SummitAI", "DriftBot", "BlazeAI", "GaleBot",
                "EchoAI", "PrismBot",
            ];
            let mut bi = 0usize;
            for team in 0..2u8 {
                for slot in 0..side_size {
                    let is_me = team == 0 && slot == 0;
                    let seat_idx = team * (side_size as u8) + (slot as u8);
                    let default_champ = (team as usize * 5 + slot) % 10;
                    seats.push(DraftSeatState {
                        seat: seat_idx,
                        team,
                        slot: slot as u8,
                        position: Some(slot.min(4)),
                        user_id: if is_me {
                            rt.snap.user_id.clone()
                        } else {
                            format!("bot-{seat_idx}")
                        },
                        name: if is_me {
                            rt.snap.user_name.clone()
                        } else {
                            let n = bot_names[bi % bot_names.len()];
                            bi += 1;
                            n.to_string()
                        },
                        is_bot: !is_me,
                        champion: if is_me { rt.snap.my_champion } else { default_champ },
                        locked: false,
                        skin: 0,
                        spells: [0, 1],
                        rank_label: if is_me { "Unranked".into() } else { "Bot".into() },
                    });
                }
            }
            rt.snap.my_seat = Some(0);
            rt.snap.my_team = 0;
            rt.snap.is_host = true;
            rt.snap.seats = seats;
            rt.snap.team_voice_offer = build_team_voice_offer(
                &rt.snap.match_id,
                0,
                &rt.snap.seats,
                false,
            );
        }

        let preset = saved_builds
            .get(&champion_slug(rt.snap.my_champion))
            .copied()
            .unwrap_or(0);
        rt.snap.my_build_preset = preset;
        rt.snap.stage = ClientStage::MatchRoom;
    }
    bump_rev();
}

/// Start Ranked or Unranked Matchmaking Queue.
fn seed_local_draft_roster(rt: &mut LivePartyRuntime, game_key: &str) {
    let side_size = match game_key {
        "pet_summit" => 5,
        "pet_crownduel" => 1,
        "pet_crownrush" => 3,
        _ => 4,
    };
    rt.snap.local_preview = true;
    if rt.snap.match_id.is_empty() {
        rt.snap.match_id = format!(
            "local-{}-{}",
            game_key,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() % 10_000)
                .unwrap_or(1)
        );
    }
    let mut seats = Vec::new();
    let bot_names = [
        "FrostBot", "GlazeAI", "RimeGuard", "CrownBot", "SummitAI", "DriftBot", "BlazeAI",
        "GaleBot", "EchoAI", "PrismBot",
    ];
    let mut bi = 0usize;
    for team in 0..2u8 {
        for slot in 0..side_size {
            let is_me = team == 0 && slot == 0;
            let seat_idx = team * (side_size as u8) + (slot as u8);
            let default_champ = (team as usize * 5 + slot) % 10;
            seats.push(DraftSeatState {
                seat: seat_idx,
                team,
                slot: slot as u8,
                position: Some(slot.min(4)),
                user_id: if is_me {
                    rt.snap.user_id.clone()
                } else {
                    format!("bot-{seat_idx}")
                },
                name: if is_me {
                    rt.snap.user_name.clone()
                } else {
                    let n = bot_names[bi % bot_names.len()];
                    bi += 1;
                    n.to_string()
                },
                is_bot: !is_me,
                champion: if is_me { rt.snap.my_champion } else { default_champ },
                locked: false,
                skin: 0,
                spells: [0, 1],
                rank_label: if is_me { "Unranked".into() } else { "Bot".into() },
            });
        }
    }
    rt.snap.my_seat = Some(0);
    rt.snap.my_team = 0;
    rt.snap.is_host = true;
    rt.snap.my_locked = false;
    rt.snap.ban_turn_index = 0;
    rt.snap.ban_hover_champ = None;
    rt.snap.bans = default_ban_slots();
    rt.snap.ban_timer_secs = RANKED_BAN_TURN_SECS;
    rt.snap.draft_timer_secs = 45.0;
    rt.snap.seats = seats;
    rt.snap.team_voice_offer = build_team_voice_offer(&rt.snap.match_id, 0, &rt.snap.seats, false);
}

fn spawn_launch_countdown(my_gen: u64, secs: u32) {
    if cfg!(test) {
        return;
    }
    std::thread::Builder::new()
        .name("forma-tk-launch-cd".into())
        .spawn(move || {
            for rem in (1..=secs).rev() {
                if SESSION_GEN.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                let still_launching = rt_cell()
                    .lock()
                    .map(|mut rt| {
                        if matches!(rt.snap.stage, ClientStage::Launching { .. }) {
                            rt.snap.stage = ClientStage::Launching {
                                countdown_secs: rem as f32,
                            };
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !still_launching {
                    return;
                }
                bump_rev();
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            if SESSION_GEN.load(Ordering::SeqCst) != my_gen {
                return;
            }
            let ready = rt_cell()
                .lock()
                .map(|rt| matches!(rt.snap.stage, ClientStage::Launching { .. }))
                .unwrap_or(false);
            if ready {
                let _ = launch_native_into_match();
            }
        })
        .ok();
}

/// Queue into live MMR matchmaking (or bot-fill local matchmaking) for `format` (Ranked or Quick).
/// Flow: Select Game -> Queue -> MATCH FOUND! Ready Check -> Ranked 3v3 Bans -> Champion Select -> Launch!
pub fn start_queue(format: &str, ranked: bool, user_id: &str, user_name: &str) {
    let my_gen = SESSION_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let sent = send_ws_json(json!({
        "type": "queue_join",
        "format": format,
        "ranked": ranked,
    }));
    let is_moba = matches!(
        format,
        "pet_teamfight" | "pet_summit" | "pet_crownrush" | "pet_crownduel"
    );
    let ranked_eff = ranked && is_moba;
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.user_id = user_id.to_string();
        rt.snap.user_name = if user_name.is_empty() {
            "Player".into()
        } else {
            user_name.to_string()
        };
        rt.snap.selected_game = format.to_string();
        rt.snap.ranked_match = ranked_eff;
        rt.snap.error = None;
        rt.snap.queue = QueueView {
            active: true,
            format: format.to_string(),
            ranked: ranked_eff,
            elapsed_secs: 0,
            queued_players: 1,
            needed_players: if format == "pet_crownduel" { 2 } else { 4 },
            status: if ranked_eff {
                "Searching for MMR-matched opponents…".into()
            } else {
                "Finding match…".into()
            },
        };
        rt.snap.stage = ClientStage::InQueue;
    }
    bump_rev();

    if !cfg!(test) {
        let fmt_s = format.to_string();
        std::thread::Builder::new()
            .name("forma-tk-queue".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if SESSION_GEN.load(Ordering::SeqCst) != my_gen {
                        break;
                    }
                    let keep = rt_cell()
                        .lock()
                        .map(|mut rt| {
                            if rt.snap.stage != ClientStage::InQueue {
                                return false;
                            }
                            rt.snap.queue.elapsed_secs = rt.snap.queue.elapsed_secs.saturating_add(1);
                            // When not waiting on a live remote WS matchmaker, pop Match Found after 2s
                            if !sent && rt.snap.queue.elapsed_secs >= 2 {
                                rt.snap.stage = ClientStage::ReadyCheck {
                                    format: fmt_s.clone(),
                                    ranked: ranked_eff,
                                    remaining_secs: 12.0,
                                    accepted: false,
                                };
                                return false;
                            }
                            true
                        })
                        .unwrap_or(false);
                    bump_rev();
                    if !keep {
                        break;
                    }
                }
            })
            .ok();
    }
}

pub fn leave_queue() {
    SESSION_GEN.fetch_add(1, Ordering::SeqCst);
    let _ = send_ws_json(json!({ "type": "queue_leave" }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.queue.active = false;
        rt.snap.stage = ClientStage::Home;
    }
    bump_rev();
}

pub fn accept_ready_check() {
    let my_gen = SESSION_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let mut auto_launch = false;
    if let Ok(mut rt) = rt_cell().lock() {
        let game_key = rt.snap.selected_game.clone();
        let is_moba = matches!(
            game_key.as_str(),
            "pet_teamfight" | "pet_summit" | "pet_crownrush" | "pet_crownduel"
        );
        if !rt.snap.connected && rt.snap.seats.is_empty() {
            seed_local_draft_roster(&mut rt, &game_key);
        }
        rt.snap.queue.active = false;
        if is_moba {
            rt.snap.stage = if rt.snap.ranked_match {
                ClientStage::BanPhase
            } else {
                ClientStage::ChampSelect
            };
        } else {
            rt.snap.stage = ClientStage::Launching {
                countdown_secs: 2.0,
            };
            auto_launch = true;
        }
    }
    bump_rev();
    if auto_launch {
        spawn_launch_countdown(my_gen, 2);
    }
}

pub fn decline_ready_check() {
    leave_queue();
}

pub fn create_challenge(format: &str) {
    let sent = send_ws_json(json!({ "type": "challenge_create", "format": format }));
    if !sent {
        if let Ok(mut rt) = rt_cell().lock() {
            rt.snap.error = Some("Join a lobby or connect to the Tawkathon server to generate a live invite code.".into());
        }
        bump_rev();
    }
}

pub fn join_challenge(code: &str) {
    let clean = code.trim().to_ascii_uppercase();
    if clean.len() < 4 {
        return;
    }
    let sent = send_ws_json(json!({ "type": "challenge_join", "code": clean }));
    if !sent {
        if let Ok(mut rt) = rt_cell().lock() {
            rt.snap.error = Some(format!("Not connected to party server — could not join code {clean}."));
        }
        bump_rev();
    }
}

/// Host clicks "Start Draft" (MOBA) or "Launch Match" (Cops & Robbers / Board / Arcade).
pub fn begin_from_room() -> Result<(), String> {
    let (game, ranked, connected) = rt_cell()
        .lock()
        .map(|rt| (rt.snap.selected_game.clone(), rt.snap.ranked_match, rt.snap.connected))
        .unwrap_or_default();
    let is_moba = matches!(
        game.as_str(),
        "pet_teamfight" | "pet_summit" | "pet_crownrush" | "pet_crownduel" | "pet_yuletide"
    );

    if is_moba {
        if connected {
            let _ = send_ws_json(json!({ "type": "crownfall_begin" }));
        }
        if let Ok(mut rt) = rt_cell().lock() {
            rt.snap.ban_turn_index = 0;
            rt.snap.ban_hover_champ = None;
            rt.snap.bans = default_ban_slots();
            rt.snap.ban_timer_secs = RANKED_BAN_TURN_SECS;
            rt.snap.my_locked = false;
            // Ranked matches run alternating 3v3 Ban Phase; Unranked goes straight to Champ Select!
            rt.snap.stage = if ranked {
                ClientStage::BanPhase
            } else {
                ClientStage::ChampSelect
            };
        }
        bump_rev();
        Ok(())
    } else {
        if connected {
            match game.as_str() {
                "city_heist" => {
                    let _ = send_ws_json(json!({ "type": "start_city", "watch": false }));
                }
                "board" => {
                    let _ = send_ws_json(json!({ "type": "start_party" }));
                }
                other => {
                    let _ = send_ws_json(json!({ "type": "choose_game", "key": other }));
                    let _ = send_ws_json(json!({ "type": "start" }));
                }
            }
        }
        launch_native_into_match()
    }
}

/// Hover a champion during the Ranked Ban Phase.
pub fn hover_ban(champion: usize) {
    let _ = send_ws_json(json!({
        "type": "arena_command",
        "command": { "kind": "draft_ban_preview", "champion": champion }
    }));
    if let Ok(mut rt) = rt_cell().lock() {
        if rt.snap.stage == ClientStage::BanPhase && !rt.snap.is_champion_banned(champion) {
            rt.snap.ban_hover_champ = Some(champion);
        }
    }
    bump_rev();
}

/// Confirm/lock a ban during the alternating 3v3 Ranked Ban Phase.
/// In local preview mode, automatically plays the opposing team's bot ban turn right after yours!
pub fn confirm_ban(champion: usize) {
    let _ = send_ws_json(json!({
        "type": "arena_command",
        "command": { "kind": "draft_ban_confirm", "champion": champion }
    }));
    if let Ok(mut rt) = rt_cell().lock() {
        if rt.snap.stage != ClientStage::BanPhase || !rt.snap.ranked_match {
            return;
        }
        if rt.snap.is_champion_banned(champion) {
            return;
        }
        let idx = rt.snap.ban_turn_index;
        if idx < rt.snap.bans.len() && rt.snap.is_my_ban_turn() {
            rt.snap.bans[idx].champion = Some(champion);
            rt.snap.bans[idx].locked = true;
            rt.snap.bans[idx].banner_name = rt.snap.user_name.clone();
            rt.snap.ban_turn_index += 1;
            rt.snap.ban_hover_champ = None;
            rt.snap.ban_timer_secs = RANKED_BAN_TURN_SECS;

            // If local preview / solo against bots, let Red team bot take its alternating ban immediately
            if !rt.snap.connected {
                while rt.snap.ban_turn_index < rt.snap.bans.len() && !rt.snap.is_my_ban_turn() {
                    let b_idx = rt.snap.ban_turn_index;
                    let banned = rt.snap.banned_champions();
                    let bot_pick = [1, 14, 24, 36, 11, 29, 0, 5, 19, 34]
                        .into_iter()
                        .find(|c| !banned.contains(c))
                        .unwrap_or(0);
                    rt.snap.bans[b_idx].champion = Some(bot_pick);
                    rt.snap.bans[b_idx].locked = true;
                    rt.snap.bans[b_idx].banner_name = "Red Team".into();
                    rt.snap.ban_turn_index += 1;
                }
            }

            if rt.snap.ban_turn_index >= rt.snap.bans.len() {
                // If user's default hovered champion got banned, move them to an unbanned starter
                let banned = rt.snap.banned_champions();
                if banned.contains(&rt.snap.my_champion) {
                    if let Some(&fallback) = STARTER_CHAMPIONS.iter().find(|c| !banned.contains(c)) {
                        rt.snap.my_champion = fallback;
                    }
                }
                rt.snap.stage = ClientStage::ChampSelect;
            }
        }
    }
    bump_rev();
}

pub fn pick_champion(champion: usize) {
    let _ = send_ws_json(json!({
        "type": "arena_command",
        "command": { "kind": "draft_preview", "champion": champion }
    }));
    let saved = load_saved_builds();
    if let Ok(mut rt) = rt_cell().lock() {
        if rt.snap.is_champion_banned(champion) || rt.snap.my_locked {
            return;
        }
        rt.snap.my_champion = champion;
        rt.snap.my_build_preset = saved.get(&champion_slug(champion)).copied().unwrap_or(0);
        if let Some(seat_id) = rt.snap.my_seat {
            if let Some(s) = rt.snap.seats.iter_mut().find(|s| s.seat == seat_id) {
                s.champion = champion;
            }
        }
    }
    bump_rev();
}

pub fn lock_champion() {
    let champ = rt_cell().lock().map(|rt| rt.snap.my_champion).unwrap_or(0);
    let _ = send_ws_json(json!({
        "type": "arena_command",
        "command": { "kind": "draft_confirm", "champion": champ }
    }));
    if let Ok(mut rt) = rt_cell().lock() {
        if rt.snap.is_champion_banned(champ) {
            rt.snap.error = Some("That champion was banned!".into());
            bump_rev();
            return;
        }
        rt.snap.my_locked = true;
        if let Some(seat_id) = rt.snap.my_seat {
            if let Some(s) = rt.snap.seats.iter_mut().find(|s| s.seat == seat_id) {
                s.champion = champ;
                s.locked = true;
            }
        }
        // In local preview mode, auto-lock bots on unbanned distinct champions & start 3s launch countdown!
        let mut start_countdown = false;
        if !rt.snap.connected {
            let banned = rt.snap.banned_champions();
            let mut team_taken: [HashSet<usize>; 2] = [HashSet::new(), HashSet::new()];
            for s in &rt.snap.seats {
                if !s.is_bot && s.locked {
                    team_taken[(s.team as usize).min(1)].insert(s.champion);
                }
            }
            for s in &mut rt.snap.seats {
                if s.is_bot {
                    let t = (s.team as usize).min(1);
                    let mut c = s.champion % CHAMPIONS.len();
                    while banned.contains(&c) || team_taken[t].contains(&c) {
                        c = (c + 1) % CHAMPIONS.len();
                    }
                    team_taken[t].insert(c);
                    s.champion = c;
                    s.locked = true;
                }
            }
            if !rt.snap.seats.is_empty() && rt.snap.seats.iter().all(|s| s.locked) {
                rt.snap.stage = ClientStage::Launching {
                    countdown_secs: 3.0,
                };
                start_countdown = true;
            }
        }
        drop(rt);
        bump_rev();
        if start_countdown {
            let my_gen = SESSION_GEN.fetch_add(1, Ordering::SeqCst) + 1;
            spawn_launch_countdown(my_gen, 3);
        }
        return;
    }
    bump_rev();
}

pub fn unlock_champion() {
    SESSION_GEN.fetch_add(1, Ordering::SeqCst);
    let _ = send_ws_json(json!({
        "type": "arena_command",
        "command": { "kind": "draft_unconfirm" }
    }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.my_locked = false;
        if matches!(rt.snap.stage, ClientStage::Launching { .. }) {
            rt.snap.stage = ClientStage::ChampSelect;
        }
        if let Some(seat_id) = rt.snap.my_seat {
            if let Some(s) = rt.snap.seats.iter_mut().find(|s| s.seat == seat_id) {
                s.locked = false;
            }
        }
    }
    bump_rev();
}

pub fn select_skin(skin_slot: u8) {
    let _ = send_ws_json(json!({
        "type": "arena_command",
        "command": { "kind": "draft_skin", "skin": skin_slot }
    }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.my_skin = skin_slot;
        if let Some(seat_id) = rt.snap.my_seat {
            if let Some(s) = rt.snap.seats.iter_mut().find(|s| s.seat == seat_id) {
                s.skin = skin_slot;
            }
        }
    }
    bump_rev();
}

pub fn select_spell(slot_idx: usize, spell_id: u8) {
    if let Ok(mut rt) = rt_cell().lock() {
        let s = slot_idx.min(1);
        let other = 1 - s;
        if rt.snap.my_spells[other] == spell_id {
            rt.snap.my_spells[other] = rt.snap.my_spells[s];
        }
        rt.snap.my_spells[s] = spell_id.min((RIFT_SPELLS.len() - 1) as u8);
        let sp = rt.snap.my_spells;
        if let Some(seat_id) = rt.snap.my_seat {
            if let Some(seat) = rt.snap.seats.iter_mut().find(|x| x.seat == seat_id) {
                seat.spells = sp;
            }
        }
        drop(rt);
        let _ = send_ws_json(json!({
            "type": "arena_command",
            "command": { "kind": "draft_spells", "spells": [sp[0], sp[1]] }
        }));
    }
    bump_rev();
}

pub fn select_build_preset(preset_idx: usize) {
    let clamped = preset_idx.min(BUILD_PRESETS.len() - 1);
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.my_build_preset = clamped;
        save_champion_build_preset(rt.snap.my_champion, clamped);
    }
    bump_rev();
}

pub fn set_bot_skill(level: &str) {
    let _ = send_ws_json(json!({ "type": "choose_skill", "level": level }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.bot_skill = level.to_string();
    }
    bump_rev();
}

pub fn toggle_split_teams(split: bool) {
    let _ = send_ws_json(json!({ "type": "crownfall_setup", "split": split }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.split_teams = split;
    }
    bump_rev();
}

pub fn set_showdown_side(side: u8) {
    let s = side.clamp(1, 5);
    let _ = send_ws_json(json!({ "type": "crownfall_setup", "side": s }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.showdown_side = s;
    }
    bump_rev();
}

pub fn set_board_rounds(rounds: u8) {
    let r = rounds.clamp(10, 30);
    let _ = send_ws_json(json!({ "type": "choose_rounds", "rounds": r }));
    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.board_rounds = r;
    }
    bump_rev();
}

pub fn toggle_city_rule(rule: &str) {
    if let Ok(mut rt) = rt_cell().lock() {
        let on = if rt.snap.city_rules.contains(rule) {
            rt.snap.city_rules.remove(rule);
            false
        } else {
            rt.snap.city_rules.insert(rule.to_string());
            true
        };
        drop(rt);
        let _ = send_ws_json(json!({ "type": "city_rule", "rule": rule, "on": on }));
    }
    bump_rev();
}

pub fn mark_team_voice_joined(joined: bool) {
    if let Ok(mut rt) = rt_cell().lock() {
        if let Some(offer) = rt.snap.team_voice_offer.as_mut() {
            offer.joined = joined;
        }
    }
    bump_rev();
}

// ═══════════════════════════════════════════════════════════════════════════
// 7. Direct Launch into `tawkathon-native` + Process Watcher
// ═══════════════════════════════════════════════════════════════════════════

/// Launch `tawkathon-native` straight into the selected match/mode with zero Bevy start menu!
/// - Online match: exchanges a fresh 60s `/party/native-pass` ticket and hands off via `--tawks-stdin`.
/// - Offline / Solo Practice: launches local `tawkathon-native` directly into the chosen mode!
pub fn launch_native_into_match() -> Result<(), String> {
    let (pass_opt, instance_id, workflow_id, user_id, lobby_id, game_key, build_preset) = rt_cell()
        .lock()
        .map(|rt| {
            (
                rt.pass.clone(),
                rt.instance_id.clone(),
                rt.workflow_id.clone(),
                rt.snap.user_id.clone(),
                rt.snap.lobby_id.clone(),
                rt.snap.selected_game.clone(),
                rt.snap.my_build_preset,
            )
        })
        .map_err(|_| "Client state unavailable".to_string())?;

    let (dir, binary) = tawkathon_native::resolve_launch_binary()?;
    let chosen_build: Vec<u8> = BUILD_PRESETS
        .get(build_preset)
        .map(|(_, _, items): &(&str, &str, &[u8])| items.to_vec())
        .unwrap_or_default();

    if let Some(pass) = pass_opt {
        // Close Forma's player WS socket cleanly so tawkathon-native takes over the player seat
        if let Ok(mut rt) = rt_cell().lock() {
            rt.ws_tx = None;
        }
        let session = LaunchSession {
            protocol: 1,
            pass,
            instance_id,
            workflow_id,
            user_id,
            lobby_id,
            models: Vec::new(),
            direct_launch: true,
            chosen_build,
        }
        .exchange()?;
        tawkathon_native::launch_verified_session(&binary, &dir, &session)?;
    } else {
        // Solo / Practice launch straight into the selected game mode (no Bevy start menu!)
        tawkathon_native::launch_solo_practice(&binary, &dir, &game_key)?;
    }

    if let Ok(mut rt) = rt_cell().lock() {
        rt.snap.stage = ClientStage::InMatch;
        rt.snap.error = None;
        rt.snap.status_text = format!(
            "Playing {} in Tawkathon…",
            game_mode_by_key(&game_key)
                .map(|m| m.title)
                .unwrap_or(&game_key)
        );
    }
    bump_rev();

    // Watch child process so Forma automatically returns to Post-Game when the match ends!
    if !MATCH_WATCHER_ACTIVE.swap(true, Ordering::SeqCst) {
        std::thread::Builder::new()
            .name("forma-tawkathon-watch".into())
            .spawn(|| {
                let started = Instant::now();
                while tawkathon_native::running_match_id().is_some() {
                    std::thread::sleep(Duration::from_millis(450));
                }
                MATCH_WATCHER_ACTIVE.store(false, Ordering::SeqCst);
                if started.elapsed() >= Duration::from_secs(1) {
                    if let Ok(mut rt) = rt_cell().lock() {
                        if rt.snap.stage == ClientStage::InMatch {
                            rt.snap.stage = ClientStage::PostGame;
                            rt.snap.status_text = "Match finished — ready to play again".into();
                        }
                    }
                    bump_rev();
                }
            })
            .ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_integrity_50_champions_8_spells_6_modes_34_bouts() {
        assert_eq!(CHAMPIONS.len(), 50);
        assert_eq!(CHAMPION_ROLES.len(), 50);
        assert_eq!(CHAMPION_ABILITIES.len(), 50);
        assert_eq!(CHAMPION_POSITIONS.len(), 50);
        assert_eq!(RIFT_SPELLS.len(), 8);
        assert_eq!(GAME_MODES.len(), 6);
        assert_eq!(ARCADE_BOUTS.len(), 34);
        for m in GAME_MODES {
            assert!(!m.readme.is_empty(), "mode {} missing README", m.title);
        }
    }

    #[test]
    fn snapdelta_patches_objects_and_keyed_arrays() {
        let mut base = json!({
            "draft": true,
            "ban_turn": 0,
            "players": [
                {"id": 1, "champ": 0, "selected": false},
                {"id": 2, "champ": 3, "selected": false}
            ]
        });
        let patch = json!({
            "s": {"ban_turn": 1},
            "p": {
                "players": {
                    "k": 1,
                    "u": [[1, {"s": {"champ": 7, "selected": true}}]]
                }
            }
        });
        apply_snap_delta(&mut base, &patch);
        assert_eq!(base["ban_turn"], 1);
        assert_eq!(base["players"][0]["champ"], 7);
        assert_eq!(base["players"][0]["selected"], true);
        assert_eq!(base["players"][1]["champ"], 3);
    }

    fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn ranked_ban_phase_alternates_3_bans_each_and_blocks_banned_picks() {
        let _guard = test_lock();
        leave_session();
        open_mode_room("pet_teamfight", true, "u-alice", "Alice", None);
        begin_from_room().unwrap();
        let s0 = snapshot();
        assert_eq!(s0.stage, ClientStage::BanPhase);
        assert_eq!(s0.bans.len(), 6);
        assert_eq!(s0.active_ban_team(), Some(0)); // Blue 1

        // Blue bans 0 -> Red bot auto-bans -> Blue 2 -> Red bot -> Blue 3 -> Red bot -> ChampSelect!
        confirm_ban(0);
        let s1 = snapshot();
        assert_eq!(s1.stage, ClientStage::BanPhase);
        assert_eq!(s1.ban_turn_index, 2); // Blue 1 + Red 1 done
        assert_eq!(s1.bans[0].team, 0);
        assert_eq!(s1.bans[1].team, 1);

        confirm_ban(2);
        confirm_ban(4);
        let s_done = snapshot();
        assert_eq!(s_done.stage, ClientStage::ChampSelect);
        assert_eq!(s_done.banned_champions().len(), 6);
        assert!(s_done.is_champion_banned(0));
        assert!(s_done.is_champion_banned(2));
        assert!(s_done.is_champion_banned(4));

        // Banned champion cannot be selected
        let before = s_done.my_champion;
        pick_champion(0);
        assert_eq!(snapshot().my_champion, before);
        assert!(!s_done.is_champion_banned(before));
    }

    #[test]
    fn unranked_skips_ban_phase_straight_to_champ_select() {
        let _guard = test_lock();
        leave_session();
        open_mode_room("pet_teamfight", false, "u-alice", "Alice", None);
        begin_from_room().unwrap();
        assert_eq!(snapshot().stage, ClientStage::ChampSelect);
    }

    #[test]
    fn team_voice_offer_created_for_matched_teammates() {
        let seats = vec![
            DraftSeatState {
                seat: 0, team: 0, slot: 0, position: Some(0),
                user_id: "u-1".into(), name: "Alice".into(), is_bot: false,
                champion: 0, locked: false, skin: 0, spells: [0, 1], rank_label: "Glaze II".into(),
            },
            DraftSeatState {
                seat: 1, team: 0, slot: 1, position: Some(1),
                user_id: "u-stranger".into(), name: "BobStranger".into(), is_bot: false,
                champion: 5, locked: false, skin: 0, spells: [0, 2], rank_label: "Glaze III".into(),
            },
        ];
        let offer = build_team_voice_offer("match-xyz", 0, &seats, false).unwrap();
        assert_eq!(offer.team_lobby_id, "tawkathon-team-match-xyz-t0");
        assert_eq!(offer.teammates, vec!["Alice", "BobStranger"]);
        assert!(!offer.joined);
    }
}
