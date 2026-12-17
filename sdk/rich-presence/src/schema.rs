//! The rich status a game reports while someone plays it. Its shape follows
//! Discord's activity (details, state, timestamps, party) so games that speak
//! Discord's protocol map straight onto it. The scoreboard and the join offer
//! are Tawks additions that only first-party games may send.

use serde::{Deserialize, Serialize};
use specta::Type;

pub const TEXT_MAX: usize = 128;
pub const PARTY_ID_MAX: usize = 64;
pub const PARTY_MAX: u32 = 64;
pub const SCORE_MAX: u32 = 999;
pub const ABBR_MAX: usize = 4;
pub const PERIOD_MAX: usize = 12;
pub const CLOCK_MAX: usize = 8;
pub const STRIPES_MAX: usize = 4;
pub const CREST_PATHS_MAX: usize = 8;
pub const CREST_PATH_MAX: usize = 4096;
pub const TEAM_NAME_MAX: usize = 32;
pub const CREST_PARTS_MAX: usize = 48;
pub const CREST_DATA_MAX: usize = 32 * 1024;
/// 2100-01-01 in Unix milliseconds.
const LATEST_MS: i64 = 4_102_444_800_000;

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct RichActivity {
    /// What the player is doing, such as "Lab club · Lab Rivals".
    #[serde(default)]
    pub details: Option<String>,
    /// The second line, such as "In a game" or "Waiting for an opponent".
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub timestamps: Option<ActivityTimestamps>,
    #[serde(default)]
    pub party: Option<ActivityParty>,
    #[serde(default)]
    pub scoreboard: Option<Scoreboard>,
    #[serde(default)]
    pub join: Option<ActivityJoin>,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ActivityTimestamps {
    /// Unix milliseconds.
    #[serde(default)]
    #[specta(type = Option<f64>)]
    pub start: Option<i64>,
    #[serde(default)]
    #[specta(type = Option<f64>)]
    pub end: Option<i64>,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ActivityParty {
    #[serde(default)]
    pub id: Option<String>,
    pub size: u32,
    pub max: u32,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScorePhase {
    Live,
    Intermission,
    Final,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Scoreboard {
    pub home: ScoreTeam,
    pub away: ScoreTeam,
    /// "1st", "OT", "SO" and the like.
    #[serde(default)]
    pub period: Option<String>,
    /// Time left in the period when the score last changed, "08:14".
    #[serde(default)]
    pub clock: Option<String>,
    pub phase: ScorePhase,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ScoreTeam {
    /// Up to four capital letters or digits. Never a real team's crest or a player's name.
    pub abbr: String,
    pub score: u32,
    /// "Ashmere Harriers", or a Lab club's name.
    #[serde(default)]
    pub name: Option<String>,
    /// The team's mark beside its abbreviation.
    #[serde(default)]
    pub crest: Option<TeamCrest>,
    /// The team's scorebug colours, for its abbreviation.
    #[serde(default)]
    pub colors: Option<TeamColors>,
    #[serde(default)]
    pub jersey: Option<Jersey>,
    /// The side the reporting player is on.
    #[serde(default)]
    pub mine: bool,
}

/// A team's mark, always drawn by Tawks from data: a logo Tawks hosts, a Lab
/// club's crest design, or plain vector art. Never an uploaded image.
#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TeamCrest {
    /// A logo Tawks hosts, by "<pack>/<team>". Only ids the game is known to have are kept.
    Hosted { id: String },
    /// A Lab club's crest as designed in Jersey Lab.
    Club {
        primary: String,
        secondary: String,
        shape: ClubCrestShape,
        frame: ClubCrestFrame,
    },
    /// A roster pack's own logo or a Jersey Lab emblem, as filled and stroked paths.
    Vector {
        view_box: [f32; 4],
        parts: Vec<VectorPart>,
    },
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClubCrestShape {
    Diamond,
    Circle,
    Shield,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClubCrestFrame {
    Plain,
    Laurel,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct VectorPart {
    pub d: String,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub stroke: Option<String>,
    #[serde(default)]
    pub stroke_width: Option<f32>,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TeamColors {
    pub fill: String,
    pub text: String,
}

pub use tawks_game_model::pucklab_jersey::{Jersey, JerseyCrest, JerseyStripe, StripePattern};

#[derive(Type, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JoinPolicy {
    /// Friends join straight away.
    Open,
    /// Friends ask and the host decides.
    Ask,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ActivityJoin {
    pub policy: JoinPolicy,
    /// Set by the server for the people who may see it; anything a reporter sends is dropped.
    #[serde(default)]
    pub token: Option<String>,
}

/// What a reporter may include beyond Discord's fields.
#[derive(Debug, Clone, Copy, Default)]
pub struct Allow {
    pub scoreboard: bool,
    pub join: bool,
    /// Team logo ids this game may name.
    pub logos: &'static [&'static str],
}

fn text(value: Option<String>, max: usize) -> Option<String> {
    let cleaned: String = value?
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = trimmed.chars().take(max).collect();
    (!short.is_empty()).then_some(short)
}

fn color(value: &str) -> Result<String, &'static str> {
    let ok = value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|b| b.is_ascii_hexdigit());
    ok.then(|| value.to_ascii_uppercase())
        .ok_or("Jersey colours must be #RRGGBB")
}

fn optional_color(value: Option<String>) -> Result<Option<String>, &'static str> {
    value.as_deref().map(color).transpose()
}

fn timestamp(value: Option<i64>) -> Option<i64> {
    value.filter(|t| (1..=LATEST_MS).contains(t))
}

fn path_data(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= CREST_PATH_MAX
        && path
            .bytes()
            .all(|b| b"MmLlHhVvCcSsQqTtAaZzEe0123456789.,- ".contains(&b))
}

fn view_box_ok(view_box: &[f32; 4]) -> bool {
    view_box
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 10_000.0)
        && view_box[2] > 0.0
        && view_box[3] > 0.0
}

impl TeamCrest {
    /// `None` for a hosted logo the game may not name; an error for malformed art.
    fn sanitized(self, logos: &[&str]) -> Result<Option<Self>, &'static str> {
        Ok(match self {
            TeamCrest::Hosted { id } => logos
                .contains(&id.as_str())
                .then_some(TeamCrest::Hosted { id }),
            TeamCrest::Club {
                primary,
                secondary,
                shape,
                frame,
            } => Some(TeamCrest::Club {
                primary: color(&primary)?,
                secondary: color(&secondary)?,
                shape,
                frame,
            }),
            TeamCrest::Vector { view_box, parts } => {
                let size: usize = parts.iter().map(|p| p.d.len()).sum();
                if parts.is_empty()
                    || parts.len() > CREST_PARTS_MAX
                    || size > CREST_DATA_MAX
                    || !view_box_ok(&view_box)
                    || !parts.iter().all(|p| path_data(&p.d))
                {
                    return Err("Invalid team crest");
                }
                let parts = parts
                    .into_iter()
                    .map(|p| {
                        Ok(VectorPart {
                            d: p.d,
                            fill: optional_color(p.fill)?,
                            stroke: optional_color(p.stroke)?,
                            stroke_width: p
                                .stroke_width
                                .filter(|w| w.is_finite() && *w > 0.0 && *w <= 64.0),
                        })
                    })
                    .collect::<Result<Vec<_>, &'static str>>()?;
                Some(TeamCrest::Vector { view_box, parts })
            }
        })
    }
}

impl ScoreTeam {
    /// What a side shows when it looks like a real NHL club: Home or Away and nothing else.
    fn neutral(side: &str, score: u32, mine: bool) -> Self {
        ScoreTeam {
            abbr: side.into(),
            score,
            name: None,
            crest: None,
            colors: None,
            jersey: None,
            mine,
        }
    }

    fn sanitized(self, side: &str, logos: &[&str]) -> Result<Self, &'static str> {
        let abbr = self.abbr.trim().to_ascii_uppercase();
        if abbr.is_empty()
            || abbr.len() > ABBR_MAX
            || !abbr
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            return Err("Team abbreviations are one to four letters or digits");
        }
        if self.score > SCORE_MAX {
            return Err("Score out of range");
        }
        let name = text(self.name, TEAM_NAME_MAX);
        if crate::nhl::is_nhl_code(&abbr) || name.as_deref().is_some_and(crate::nhl::has_nhl_name) {
            return Ok(Self::neutral(side, self.score, self.mine));
        }
        let colors = match self.colors {
            Some(c) => Some(TeamColors {
                fill: color(&c.fill)?,
                text: color(&c.text)?,
            }),
            None => None,
        };
        Ok(ScoreTeam {
            abbr,
            score: self.score,
            name,
            crest: match self.crest {
                Some(crest) => crest.sanitized(logos)?,
                None => None,
            },
            colors,
            jersey: self.jersey.map(Jersey::sanitized).transpose()?,
            mine: self.mine,
        })
    }
}

impl RichActivity {
    /// Trims text to its caps and refuses anything malformed. Fields the
    /// reporter may not send are dropped, as is any join token.
    pub fn sanitized(self, allow: Allow) -> Result<Self, &'static str> {
        let timestamps = self.timestamps.and_then(|t| {
            let t = ActivityTimestamps {
                start: timestamp(t.start),
                end: timestamp(t.end),
            };
            (t.start.is_some() || t.end.is_some()).then_some(t)
        });
        let party = match self.party {
            Some(p) if p.max == 0 || p.max > PARTY_MAX || p.size > p.max => {
                return Err("Invalid party size")
            }
            Some(p) => Some(ActivityParty {
                id: text(p.id, PARTY_ID_MAX),
                size: p.size,
                max: p.max,
            }),
            None => None,
        };
        let scoreboard = match self.scoreboard.filter(|_| allow.scoreboard) {
            Some(board) => Some(Scoreboard {
                home: board.home.sanitized("HOME", allow.logos)?,
                away: board.away.sanitized("AWAY", allow.logos)?,
                period: text(board.period, PERIOD_MAX),
                clock: text(board.clock, CLOCK_MAX),
                phase: board.phase,
            }),
            None => None,
        };
        Ok(RichActivity {
            details: text(self.details, TEXT_MAX),
            state: text(self.state, TEXT_MAX),
            timestamps,
            party,
            scoreboard,
            join: self.join.filter(|_| allow.join).map(|j| ActivityJoin {
                policy: j.policy,
                token: None,
            }),
        })
    }
}

/// A game or season a first-party game finished offline, against the
/// computer. It cannot be verified, so it only feeds modest offline milestones.
#[derive(Type, Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OfflineResult {
    Game {
        /// Chosen by the game, once per result, so a resend is not counted twice.
        id: String,
        mode: OfflineMode,
        difficulty: Difficulty,
        user_score: u32,
        cpu_score: u32,
        #[serde(default)]
        overtime: bool,
        #[serde(default)]
        shootout: bool,
        /// The most goals the player was behind at any point.
        #[serde(default)]
        trailed_by: u32,
    },
    Season {
        id: String,
        mode: OfflineMode,
        difficulty: Difficulty,
        #[serde(default)]
        champion: bool,
        wins: u32,
        losses: u32,
        #[serde(default)]
        ot_losses: u32,
        /// Games of the player's team they played themselves rather than simulated.
        played: u32,
    },
    CareerStarted {
        id: String,
    },
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OfflineMode {
    PlayNow,
    Season,
    Playoffs,
}

#[derive(Type, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    Rookie,
    Pro,
    AllStar,
    Superstar,
}

pub const OFFLINE_ID_MAX: usize = 64;
pub const OFFLINE_SCORE_MAX: u32 = 99;
pub const OFFLINE_SEASON_GAMES_MAX: u32 = 300;

impl OfflineResult {
    pub fn id(&self) -> &str {
        match self {
            OfflineResult::Game { id, .. }
            | OfflineResult::Season { id, .. }
            | OfflineResult::CareerStarted { id } => id,
        }
    }

    /// Refuses anything malformed or impossible. A shootout is always overtime.
    pub fn sanitized(self) -> Result<Self, &'static str> {
        let id = self.id();
        if id.is_empty()
            || id.len() > OFFLINE_ID_MAX
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err("Invalid result id");
        }
        match self {
            OfflineResult::Game {
                id,
                mode,
                difficulty,
                user_score,
                cpu_score,
                overtime,
                shootout,
                trailed_by,
            } => {
                if user_score > OFFLINE_SCORE_MAX
                    || cpu_score > OFFLINE_SCORE_MAX
                    || trailed_by > OFFLINE_SCORE_MAX
                {
                    return Err("Invalid score");
                }
                Ok(OfflineResult::Game {
                    id,
                    mode,
                    difficulty,
                    user_score,
                    cpu_score,
                    overtime: overtime || shootout,
                    shootout,
                    trailed_by,
                })
            }
            OfflineResult::Season {
                mode: OfflineMode::PlayNow,
                ..
            } => Err("A season is a Season or Playoffs"),
            OfflineResult::Season {
                wins,
                losses,
                ot_losses,
                played,
                ..
            } if wins + losses + ot_losses > OFFLINE_SEASON_GAMES_MAX
                || played > OFFLINE_SEASON_GAMES_MAX =>
            {
                Err("Invalid season record")
            }
            other => Ok(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(user_score: u32, cpu_score: u32) -> OfflineResult {
        OfflineResult::Game {
            id: "r-1".into(),
            mode: OfflineMode::PlayNow,
            difficulty: Difficulty::Pro,
            user_score,
            cpu_score,
            overtime: false,
            shootout: true,
            trailed_by: 0,
        }
    }

    #[test]
    fn offline_results_are_checked() {
        let OfflineResult::Game { overtime, .. } = game(3, 2).sanitized().unwrap() else {
            unreachable!()
        };
        assert!(overtime, "a shootout is overtime");
        assert!(game(100, 2).sanitized().is_err());
        let bad_id = OfflineResult::CareerStarted {
            id: "no spaces".into(),
        };
        assert!(bad_id.sanitized().is_err());
        let season = |mode, wins| OfflineResult::Season {
            id: "s".into(),
            mode,
            difficulty: Difficulty::Rookie,
            champion: true,
            wins,
            losses: 1,
            ot_losses: 0,
            played: 10,
        };
        assert!(season(OfflineMode::Season, 50).sanitized().is_ok());
        assert!(season(OfflineMode::PlayNow, 50).sanitized().is_err());
        assert!(season(OfflineMode::Season, 400).sanitized().is_err());
        let parsed: OfflineResult = serde_json::from_value(serde_json::json!({
            "kind": "game", "id": "abc", "mode": "season", "difficulty": "all_star",
            "user_score": 2, "cpu_score": 1
        }))
        .unwrap();
        assert_eq!(parsed.id(), "abc");
    }

    fn team(abbr: &str) -> ScoreTeam {
        ScoreTeam {
            abbr: abbr.into(),
            score: 2,
            name: None,
            crest: Some(TeamCrest::Hosted {
                id: "tawks.sample/ash".into(),
            }),
            colors: Some(TeamColors {
                fill: "#123b74".into(),
                text: "#ffffff".into(),
            }),
            jersey: Some(Jersey {
                body: "#123b74".into(),
                sleeves: None,
                yoke: None,
                collar: None,
                trim: Some("#ffffff".into()),
                sleeve_stripes: vec![JerseyStripe {
                    pattern: StripePattern::Double,
                    color: "#c93845".into(),
                }],
                hem_stripes: vec![],
                crest: None,
            }),
            mine: true,
        }
    }

    fn rich() -> RichActivity {
        RichActivity {
            details: Some("  Lab club\u{7} ·   Lab Rivals ".into()),
            state: Some("x".repeat(300)),
            timestamps: Some(ActivityTimestamps {
                start: Some(1_800_000_000_000),
                end: Some(-5),
            }),
            party: Some(ActivityParty {
                id: Some("p".into()),
                size: 1,
                max: 2,
            }),
            scoreboard: Some(Scoreboard {
                home: team("ash"),
                away: team("LBC"),
                period: Some("2nd".into()),
                clock: Some("08:14".into()),
                phase: ScorePhase::Live,
            }),
            join: Some(ActivityJoin {
                policy: JoinPolicy::Ask,
                token: Some("forged".into()),
            }),
        }
    }

    #[test]
    fn text_is_cleaned_and_capped() {
        let clean = rich().sanitized(Allow::default()).unwrap();
        assert_eq!(clean.details.as_deref(), Some("Lab club · Lab Rivals"));
        assert_eq!(clean.state.unwrap().chars().count(), TEXT_MAX);
        let stamps = clean.timestamps.unwrap();
        assert_eq!(stamps.start, Some(1_800_000_000_000));
        assert_eq!(stamps.end, None);
    }

    #[test]
    fn extensions_need_permission_and_tokens_never_pass() {
        let plain = rich().sanitized(Allow::default()).unwrap();
        assert!(plain.scoreboard.is_none() && plain.join.is_none());
        let first_party = rich()
            .sanitized(Allow {
                scoreboard: true,
                join: true,
                logos: &["tawks.sample/ash"],
            })
            .unwrap();
        let board = first_party.scoreboard.unwrap();
        assert_eq!(board.home.abbr, "ASH");
        assert_eq!(board.home.jersey.unwrap().body, "#123B74");
        assert_eq!(first_party.join.unwrap().token, None);
    }

    #[test]
    fn malformed_parts_are_refused() {
        let allow = Allow {
            scoreboard: true,
            join: true,
            logos: &[],
        };
        let mut bad = rich();
        bad.scoreboard.as_mut().unwrap().home.abbr = "TOOLONG".into();
        assert!(bad.sanitized(allow).is_err());
        let mut bad = rich();
        bad.scoreboard
            .as_mut()
            .unwrap()
            .away
            .jersey
            .as_mut()
            .unwrap()
            .body = "red".into();
        assert!(bad.sanitized(allow).is_err());
        let mut bad = rich();
        bad.party.as_mut().unwrap().size = 9;
        assert!(bad.sanitized(allow).is_err());
        let mut bad = rich();
        bad.scoreboard
            .as_mut()
            .unwrap()
            .home
            .jersey
            .as_mut()
            .unwrap()
            .crest = Some(JerseyCrest::Emblem {
            paths: vec!["M0 0\"/><script>".into()],
            view_box: [0.0, 0.0, 15.0, 15.0],
            color: "#FFFFFF".into(),
            back: None,
        });
        assert!(bad.sanitized(allow).is_err());
    }

    #[test]
    fn nhl_teams_become_home_and_away_and_unknown_logos_drop() {
        let allow = Allow {
            scoreboard: true,
            join: false,
            logos: &["tawks.sample/ash"],
        };
        let mut modded = rich();
        modded.scoreboard.as_mut().unwrap().home.abbr = "TOR".into();
        modded.scoreboard.as_mut().unwrap().away.name = Some("Boston Bruins".into());
        let board = modded.sanitized(allow).unwrap().scoreboard.unwrap();
        assert_eq!(board.home, ScoreTeam::neutral("HOME", 2, true));
        assert_eq!(board.away, ScoreTeam::neutral("AWAY", 2, true));

        let mut stray = rich();
        stray.scoreboard.as_mut().unwrap().home.crest = Some(TeamCrest::Hosted {
            id: "nhl-legacy/tor".into(),
        });
        stray.scoreboard.as_mut().unwrap().away.crest = Some(TeamCrest::Club {
            primary: "#23333f".into(),
            secondary: "#50e1d5".into(),
            shape: ClubCrestShape::Shield,
            frame: ClubCrestFrame::Laurel,
        });
        let board = stray.sanitized(allow).unwrap().scoreboard.unwrap();
        assert_eq!(board.home.crest, None);
        assert!(
            matches!(board.away.crest, Some(TeamCrest::Club { ref primary, .. }) if primary == "#23333F")
        );
        assert_eq!(board.away.colors.unwrap().fill, "#123B74");

        let mut art = rich();
        art.scoreboard.as_mut().unwrap().home.crest = Some(TeamCrest::Vector {
            view_box: [0.0, 0.0, 200.0, 200.0],
            parts: vec![VectorPart {
                d: "M100 8 183 42 174 133Z".into(),
                fill: Some("#123b74".into()),
                stroke: Some("#c93845".into()),
                stroke_width: Some(6.0),
            }],
        });
        let board = art.clone().sanitized(allow).unwrap().scoreboard.unwrap();
        assert!(matches!(board.home.crest, Some(TeamCrest::Vector { .. })));
        if let Some(TeamCrest::Vector { parts, .. }) =
            &mut art.scoreboard.as_mut().unwrap().home.crest
        {
            parts[0].d = "M0 0<image href=x>".into();
        }
        assert!(art.sanitized(allow).is_err());
    }

    #[test]
    fn emblem_crests_pass() {
        let mut ok = rich();
        ok.scoreboard
            .as_mut()
            .unwrap()
            .home
            .jersey
            .as_mut()
            .unwrap()
            .crest = Some(JerseyCrest::Emblem {
            paths: vec!["M7.5,0C5.5,0,4,1.567,4,3.5c0.0024,1.5629-1e-3,2Z".into()],
            view_box: [0.0, 0.0, 15.0, 15.0],
            color: "#ffffff".into(),
            back: Some("#000000".into()),
        });
        assert!(ok
            .sanitized(Allow {
                scoreboard: true,
                join: false,
                logos: &[],
            })
            .is_ok());
    }
}
