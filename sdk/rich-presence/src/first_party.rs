//! Our own games. They report over a loopback port of their own rather than
//! Discord's pipes, may send a scoreboard and a join offer, and are detected
//! by executable like any other game when they don't report.

use tawks_game_detect::{DetectableGame, Executable};

pub struct FirstPartyGame {
    pub id: &'static str,
    pub name: &'static str,
    /// Served by the Tawks web app.
    pub icon_path: &'static str,
    pub executables: &'static [(&'static str, &'static str)],
    pub scoreboard: bool,
    pub join: bool,
    /// The teams whose logos Tawks hosts for this game, as "<pack>/<team>".
    pub logos: &'static [&'static str],
}

pub const PUCKLAB: &str = "tawks:pucklab";
pub const TAWKATHON: &str = "tawks:tawkathon";

pub const GAMES: &[FirstPartyGame] = &[
    FirstPartyGame {
        id: PUCKLAB,
        name: "PuckLab",
        icon_path: "/presence/pucklab.svg",
        executables: &[("win32", "pucklab.exe"), ("linux", "pucklab.x86_64")],
        scoreboard: true,
        join: true,
        logos: PUCKLAB_LEAGUE,
    },
    FirstPartyGame {
        id: TAWKATHON,
        name: "Tawkathon",
        icon_path: "/presence/tawkathon.png",
        executables: &[
            ("win32", "tawkathon-native.exe"),
            ("linux", "tawkathon-native"),
            ("darwin", "tawkathon-native"),
        ],
        scoreboard: true,
        join: false,
        logos: &[],
    },
];

/// The PuckLab League, PuckLab's official roster (pack tawks.sample). Their
/// logos are PuckLab's own art, copied into apps/tawks/static/presence/teams.
pub const PUCKLAB_LEAGUE: &[&str] = &[
    "tawks.sample/ash",
    "tawks.sample/csr",
    "tawks.sample/ecf",
    "tawks.sample/fdg",
    "tawks.sample/hrn",
    "tawks.sample/irv",
    "tawks.sample/lbc",
    "tawks.sample/lmb",
    "tawks.sample/mst",
    "tawks.sample/rdg",
    "tawks.sample/svs",
    "tawks.sample/wwk",
];

/// A first-party game reporting a finished offline game or season.
pub const OFFLINE_RESULT: &str = "TAWKS_OFFLINE_RESULT";

/// Where first-party games find the desktop app: the first of these it could bind.
pub const PORTS: std::ops::RangeInclusive<u16> = 6473..=6476;

pub fn find(id: &str) -> Option<&'static FirstPartyGame> {
    GAMES.iter().find(|game| game.id == id)
}

pub fn is_first_party(id: &str) -> bool {
    find(id).is_some()
}

/// The first-party games as detectable-list entries, so the desktop app shows
/// them as played even before they report anything richer.
pub fn detectable() -> Vec<DetectableGame> {
    GAMES
        .iter()
        .map(|game| DetectableGame {
            id: game.id.to_string(),
            name: game.name.to_string(),
            icon_hash: None,
            executables: game
                .executables
                .iter()
                .map(|(os, name)| Executable {
                    os: os.to_string(),
                    name: name.to_string(),
                })
                .collect(),
        })
        .collect()
}
