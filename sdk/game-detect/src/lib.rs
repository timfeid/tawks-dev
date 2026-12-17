//! Discord's list of detectable PC games, trimmed to what Tawks needs, and
//! the matching of running processes against it.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use specta::Type;

pub const DISCORD_DETECTABLE_URL: &str = "https://discord.com/api/v9/applications/detectable";

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DetectableGame {
    pub id: String,
    pub name: String,
    pub icon_hash: Option<String>,
    pub executables: Vec<Executable>,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Executable {
    /// `win32`, `linux` or `darwin`.
    pub os: String,
    /// Lower case with forward slashes: a file name such as `rocketleague.exe`,
    /// or a path suffix such as `win64/cs2.exe`.
    pub name: String,
}

impl DetectableGame {
    pub fn icon_url(&self) -> Option<String> {
        self.icon_hash.as_ref().map(|hash| {
            format!(
                "https://cdn.discordapp.com/app-icons/{}/{}.png?size=64",
                self.id, hash
            )
        })
    }
}

#[derive(Deserialize)]
struct RawApp {
    id: String,
    name: String,
    #[serde(default)]
    icon_hash: Option<String>,
    #[serde(default)]
    executables: Option<Vec<RawExecutable>>,
}

#[derive(Deserialize)]
struct RawExecutable {
    os: String,
    name: String,
    #[serde(default)]
    is_launcher: bool,
    #[serde(default)]
    arguments: Option<String>,
}

fn normalize(path: &str) -> String {
    path.trim().replace('\\', "/").to_lowercase()
}

fn is_icon_hash(hash: &str) -> bool {
    !hash.is_empty()
        && hash.len() <= 64
        && hash.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parses Discord's `applications/detectable` response and keeps the games
/// that can be told apart by executable alone. A leading `>` marks a match on
/// the command line, and entries with `arguments` need one too (Garry's Mod
/// is `hl2.exe -game garrysmod`), so both are left out rather than letting
/// every Source game read as one of them. Launchers are left out so a game
/// shows only while it is actually running.
pub fn trim(raw: &[u8]) -> Result<Vec<DetectableGame>, serde_json::Error> {
    let apps: Vec<RawApp> = serde_json::from_slice(raw)?;
    Ok(apps
        .into_iter()
        .filter(|app| !app.id.is_empty() && app.id.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|app| {
            let executables: Vec<Executable> = app
                .executables
                .unwrap_or_default()
                .into_iter()
                .filter(|exe| !exe.is_launcher && exe.arguments.as_deref().unwrap_or("").is_empty())
                .filter(|exe| matches!(exe.os.as_str(), "win32" | "linux" | "darwin"))
                .map(|exe| Executable {
                    os: exe.os,
                    name: normalize(&exe.name),
                })
                .filter(|exe| {
                    !exe.name.is_empty()
                        && !exe.name.starts_with('>')
                        && !exe.name.starts_with('/')
                        && !exe.name.ends_with('/')
                })
                .collect();
            let name = app.name.trim().to_string();
            (!executables.is_empty() && !name.is_empty()).then(|| DetectableGame {
                id: app.id,
                name,
                icon_hash: app.icon_hash.filter(|hash| is_icon_hash(hash)),
                executables,
            })
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }

    /// Linux also matches Windows executables, since most games there run
    /// under Proton or Wine with their Windows file names.
    fn accepts(self, os: &str) -> bool {
        match self {
            Platform::Windows => os == "win32",
            Platform::Linux => os == "linux" || os == "win32",
            Platform::MacOs => os == "darwin",
        }
    }
}

struct Pattern {
    segments: Vec<String>,
    game: usize,
}

pub struct Matcher {
    games: Vec<DetectableGame>,
    by_last_segment: HashMap<String, Vec<Pattern>>,
}

impl Matcher {
    pub fn new(games: Vec<DetectableGame>, platform: Platform) -> Self {
        let mut by_last_segment: HashMap<String, Vec<Pattern>> = HashMap::new();
        for (game, entry) in games.iter().enumerate() {
            for exe in entry
                .executables
                .iter()
                .filter(|exe| platform.accepts(&exe.os))
            {
                let segments: Vec<String> = normalize(&exe.name)
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                let Some(last) = segments.last().cloned() else {
                    continue;
                };
                by_last_segment
                    .entry(last)
                    .or_default()
                    .push(Pattern { segments, game });
            }
        }
        Self {
            games,
            by_last_segment,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.by_last_segment.is_empty()
    }

    /// Indexes of the games one path could belong to. A pattern matches the
    /// end of the path, or, for a macOS `.app` bundle, the bundle folder
    /// anywhere along it.
    fn games_for_path(&self, path: &str, found: &mut BTreeSet<usize>) {
        let path = normalize(path);
        let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        for (end, segment) in segments.iter().enumerate() {
            let last = end + 1 == segments.len();
            if !last && !segment.ends_with(".app") {
                continue;
            }
            let Some(patterns) = self.by_last_segment.get(*segment) else {
                continue;
            };
            for pattern in patterns {
                let len = pattern.segments.len();
                if len <= end + 1
                    && segments[end + 1 - len..=end]
                        .iter()
                        .zip(&pattern.segments)
                        .all(|(a, b)| a == b)
                {
                    found.insert(pattern.game);
                }
            }
        }
    }

    /// The game being played among these processes, each given by the paths
    /// it is known by (its executable, its first argument). The game already
    /// showing stays while it runs, so two games open at once don't flip.
    pub fn detect<I, P, S>(&self, processes: I, current: Option<&str>) -> Option<&DetectableGame>
    where
        I: IntoIterator<Item = P>,
        P: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut found = BTreeSet::new();
        for paths in processes {
            for path in paths {
                self.games_for_path(path.as_ref(), &mut found);
            }
        }
        let games: Vec<&DetectableGame> =
            found.into_iter().map(|index| &self.games[index]).collect();
        games
            .iter()
            .find(|game| Some(game.id.as_str()) == current)
            .or(games.first())
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &[u8] = include_bytes!("../tests/detectable-sample.json");

    fn matcher(platform: Platform) -> Matcher {
        Matcher::new(trim(FIXTURE).unwrap(), platform)
    }

    fn detect(matcher: &Matcher, paths: &[&str]) -> Option<String> {
        matcher
            .detect(paths.iter().map(|path| [*path]), None)
            .map(|game| game.name.clone())
    }

    #[test]
    fn trims_to_what_matching_needs() {
        let games = trim(FIXTURE).unwrap();
        let rocket = games.iter().find(|g| g.name == "Rocket League").unwrap();
        assert_eq!(rocket.id, "356877880938070016");
        assert_eq!(
            rocket.executables,
            vec![Executable {
                os: "win32".into(),
                name: "rocketleague.exe".into()
            }]
        );
        assert_eq!(
            rocket.icon_url().unwrap(),
            "https://cdn.discordapp.com/app-icons/356877880938070016/a74899a5190c48a3e6ce9f8d2eaff348.png?size=64"
        );
        let minecraft = games.iter().find(|g| g.name == "Minecraft").unwrap();
        assert!(minecraft
            .executables
            .iter()
            .all(|exe| !exe.name.starts_with('>')));
        let league = games
            .iter()
            .find(|g| g.name == "League of Legends")
            .unwrap();
        assert!(league
            .executables
            .iter()
            .all(|exe| exe.name != "leagueclientux.exe"));
        let gmod = games.iter().find(|g| g.name == "Garry's Mod").unwrap();
        assert!(gmod
            .executables
            .iter()
            .all(|exe| exe.name != "hl2.exe" && exe.name != "garrysmod/hl2.exe"));
    }

    #[test]
    fn plain_file_name_matches_anywhere() {
        let m = matcher(Platform::Windows);
        assert_eq!(
            detect(
                &m,
                &[r"C:\Program Files\Epic Games\rocketleague\Binaries\Win64\RocketLeague.exe"]
            )
            .as_deref(),
            Some("Rocket League")
        );
        assert_eq!(detect(&m, &[r"C:\Games\NotRocketLeague.exe"]), None);
    }

    #[test]
    fn path_suffix_needs_the_folder() {
        let m = matcher(Platform::Windows);
        assert_eq!(
            detect(&m, &[r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe"])
                .as_deref(),
            Some("Counter-Strike 2")
        );
        assert_eq!(detect(&m, &[r"C:\tools\cs2.exe"]), None);
        assert_eq!(detect(&m, &[r"C:\tools\xwin64\cs2.exe"]), None);
    }

    #[test]
    fn argument_matched_entries_are_skipped() {
        let m = matcher(Platform::Windows);
        assert_eq!(
            detect(&m, &[r"C:\Steam\steamapps\common\GarrysMod\hl2.exe"]),
            None
        );
        assert_eq!(
            detect(
                &m,
                &[r"C:\Steam\steamapps\common\GarrysMod\bin\win64\gmod.exe"]
            )
            .as_deref(),
            Some("Garry's Mod")
        );
        assert_eq!(detect(&m, &[r"C:\Program Files\Java\bin\javaw.exe"]), None);
    }

    #[test]
    fn linux_native_and_wine() {
        let m = matcher(Platform::Linux);
        assert_eq!(
            detect(
                &m,
                &["/var/players/p1/.steam/steam/steamapps/common/Factorio/bin/x64/factorio"]
            )
            .as_deref(),
            Some("Factorio")
        );
        assert_eq!(
            detect(
                &m,
                &["/var/players/p1/.steam/steam/steamapps/common/Terraria/Terraria.bin.x86"]
            )
            .as_deref(),
            Some("Terraria")
        );
        assert_eq!(
            detect(
                &m,
                &[r"Z:\var\players\p1\Games\rocketleague\Binaries\Win64\RocketLeague.exe"]
            )
            .as_deref(),
            Some("Rocket League")
        );
        assert_eq!(
            detect(
                &matcher(Platform::Windows),
                &["/opt/factorio/bin/x64/factorio"]
            ),
            None
        );
    }

    #[test]
    fn mac_app_bundle_matches_inside_it() {
        let m = matcher(Platform::MacOs);
        assert_eq!(
            detect(
                &m,
                &["/Applications/League of Legends.app/Contents/MacOS/LeagueofLegends"]
            )
            .as_deref(),
            Some("League of Legends")
        );
        assert_eq!(detect(&m, &[r"C:\Games\RocketLeague.exe"]), None);
    }

    #[test]
    fn keeps_the_current_game_while_it_runs() {
        let m = matcher(Platform::Windows);
        let processes = [[r"C:\a\RocketLeague.exe"], [r"C:\b\Factorio.exe"]];
        let first = m.detect(processes, None).unwrap().id.clone();
        let other = if first == "356877880938070016" {
            "358422126602223616"
        } else {
            "356877880938070016"
        };
        assert_eq!(m.detect(processes, Some(other)).unwrap().id, other);
    }
}
