//! The engine-facing wrapper: seats and instances, practice AI turns at a
//! pace a person can follow, refusals shown to the player who was refused,
//! and the award when the game ends. A finished table stays up, with its
//! scores, until someone asks for a new game.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use game_framework::{GameEffect, GameLogic};
use serde::{Deserialize, Serialize};

use crate::ai;
use crate::game::{Action, AiLevel, Card, Game, GameLength, LogEntry, Stage};
use crate::view::{self, TracklinesView};

#[derive(Clone, Debug)]
pub struct TracklinesInitArgs {
    pub seed: Option<u64>,
    /// How long a practice AI waits after the last move before making its own.
    pub ai_delay: Duration,
    /// How long a player may sit on a turn while other people wait, before
    /// the practice AI plays it for them. None never steps in.
    pub turn_limit: Option<Duration>,
}

impl Default for TracklinesInitArgs {
    fn default() -> Self {
        Self {
            seed: None,
            ai_delay: Duration::from_millis(900),
            turn_limit: Some(Duration::from_secs(90)),
        }
    }
}

impl TracklinesInitArgs {
    /// TRACKLINES_AI_DELAY_MS and TRACKLINES_TURN_SECONDS (0 turns it off) override the defaults.
    pub fn from_env() -> Self {
        let number = |key: &str| {
            std::env::var(key)
                .ok()
                .and_then(|v| v.trim().parse::<u64>().ok())
        };
        let mut args = Self::default();
        if let Some(ms) = number("TRACKLINES_AI_DELAY_MS") {
            args.ai_delay = Duration::from_millis(ms);
        }
        if let Some(seconds) = number("TRACKLINES_TURN_SECONDS") {
            args.turn_limit = (seconds > 0).then(|| Duration::from_secs(seconds));
        }
        args
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum TracklinesAction {
    View {
        name: String,
        avatar_url: String,
        instance_id: String,
    },
    Join {
        name: String,
        avatar_url: String,
        instance_id: String,
    },
    AddAi,
    RemoveAi,
    Leave,
    SetLength {
        length: GameLength,
    },
    Start,
    DrawCard {
        slot: Option<usize>,
    },
    ClaimRoute {
        route: u16,
        color: Option<Card>,
    },
    SetAiLevel {
        level: AiLevel,
    },
    BuyRights {
        route: u16,
        color: Option<Card>,
    },
    Washout {
        route: u16,
    },
    DrawTickets,
    KeepTickets {
        keep: Vec<u16>,
    },
    Reset,
    /// A tick-driven move for a practice AI seat.
    AiExecute {
        player_id: String,
        action: Action,
    },
    /// A tick-driven move for a player who ran out their turn clock.
    Autoplay {
        player_id: String,
        turn: u32,
        action: Action,
    },
}

const AWAY_TURN: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct TracklinesState {
    pub game: Game,
    pub viewer_instances: HashMap<String, String>,
    pub finished_announced: bool,
    pub lobby_id: String,
    /// The last refusal each player was given, until their next move goes through.
    pub refusals: HashMap<String, (u64, String)>,
    refusal_seq: u64,
    last_move_at: Instant,
    turn_started_at: Instant,
    clock_turn: u32,
    ai_delay: Duration,
    turn_limit: Option<Duration>,
    /// Players whose last turn the practice AI played, until they move again themselves.
    away: HashSet<String>,
    autoplay_noted: Option<u32>,
}

impl TracklinesState {
    fn is_ai(&self, id: &str) -> bool {
        self.game.player(id).map(|p| p.is_ai).unwrap_or(false)
    }

    pub fn is_away(&self, id: &str) -> bool {
        self.away.contains(id)
    }

    /// The clock only runs when another person is waiting on this one, and
    /// runs short for someone whose last turn already had to be played for them.
    fn turn_clock(&self) -> Option<Duration> {
        let active = self
            .game
            .active_player()
            .filter(|_| self.game.stage == Stage::Playing)?;
        let limit = match self.turn_limit? {
            limit if self.is_away(&active.id) => limit.min(AWAY_TURN),
            limit => limit,
        };
        let others_waiting = self
            .game
            .players
            .iter()
            .any(|p| !p.is_ai && p.id != active.id);
        (!active.is_ai && others_waiting)
            .then(|| limit.saturating_sub(self.turn_started_at.elapsed()))
    }

    pub fn turn_seconds_left(&self) -> Option<u64> {
        self.turn_clock().map(|left| left.as_secs())
    }

    fn finish_effects(&mut self) -> Vec<GameEffect> {
        if self.game.stage != Stage::Finished || self.finished_announced {
            return Vec::new();
        }
        self.finished_announced = true;
        self.report_award();
        let mut effects = Vec::new();
        for p in &self.game.players {
            if p.is_ai || Some(&p.id) != self.game.winner_id.as_ref() {
                continue;
            }
            let mut meta = HashMap::new();
            meta.insert("won".into(), serde_json::json!(true));
            meta.insert("score".into(), serde_json::json!(p.score()));
            meta.insert(
                "player_count".into(),
                serde_json::json!(self.game.players.len()),
            );
            effects.push(GameEffect::MilestoneEvent {
                game_id: "tracklines".into(),
                event_key: "game_completed".into(),
                user_id: p.id.clone(),
                lobby_id: String::new(),
                meta,
            });
        }
        effects
    }

    fn report_award(&self) {
        let standings: Vec<crate::award::Standing> = self
            .game
            .players
            .iter()
            .map(|p| crate::award::Standing {
                id: &p.id,
                is_ai: p.is_ai,
                rank: (p.score(), p.tickets_done),
            })
            .collect();
        crate::award::report(serde_json::json!({
            "game": crate::award::GAME,
            "reference_id": crate::award::reference_id(&self.lobby_id, self.game.seed),
            "lobby_id": (!self.lobby_id.is_empty()).then_some(&self.lobby_id),
            "players": crate::award::players(&standings),
        }));
    }

    fn apply_game(&mut self, player_id: &str, action: Action) -> Result<Vec<GameEffect>> {
        self.game.apply(player_id, action)?;
        self.last_move_at = Instant::now();
        // Any move by the active player shows they are here; a new turn starts a new clock.
        self.turn_started_at = Instant::now();
        self.clock_turn = self.game.turn;
        Ok(self.finish_effects())
    }

    /// A player's own move. A refusal is not an error to the engine: it is
    /// written into that player's view, where they are looking.
    fn player_move(&mut self, player_id: &str, action: Action) -> Result<Vec<GameEffect>> {
        match self.apply_game(player_id, action) {
            Ok(effects) => {
                self.refusals.remove(player_id);
                self.away.remove(player_id);
                Ok(effects)
            }
            Err(refused) => {
                self.refusal_seq += 1;
                self.refusals.insert(
                    player_id.to_string(),
                    (self.refusal_seq, refused.to_string()),
                );
                Ok(Vec::new())
            }
        }
    }
}

impl GameLogic for TracklinesState {
    type Action = TracklinesAction;
    type View = TracklinesView;
    type Effect = GameEffect;
    type InitArgs = TracklinesInitArgs;

    fn new(args: Self::InitArgs) -> Self {
        let seed = args.seed.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(7)
        });
        Self {
            game: Game::new(seed),
            viewer_instances: HashMap::new(),
            finished_announced: false,
            lobby_id: String::new(),
            refusals: HashMap::new(),
            refusal_seq: 0,
            last_move_at: Instant::now(),
            turn_started_at: Instant::now(),
            clock_turn: 0,
            ai_delay: args.ai_delay,
            turn_limit: args.turn_limit,
            away: HashSet::new(),
            autoplay_noted: None,
        }
    }

    fn lobby_started(&mut self, lobby_id: &str) {
        self.lobby_id = lobby_id.to_string();
    }

    fn get_instance_id_for_player_id(&self, player_id: &str) -> Option<String> {
        self.viewer_instances.get(player_id).cloned()
    }

    fn get_player_ids(&self) -> Vec<String> {
        let mut ids: HashSet<String> = self.game.players.iter().map(|p| p.id.clone()).collect();
        ids.extend(self.viewer_instances.keys().cloned());
        ids.into_iter().collect()
    }

    fn should_fanout(&self, action: &Self::Action) -> bool {
        !matches!(action, TracklinesAction::View { .. })
    }

    fn update(&mut self, player_id: &str, action: Self::Action) -> Result<Vec<Self::Effect>> {
        match action {
            TracklinesAction::View { instance_id, .. } => {
                self.viewer_instances
                    .insert(player_id.to_string(), instance_id);
                Ok(Vec::new())
            }
            TracklinesAction::Join {
                name,
                avatar_url,
                instance_id,
            } => {
                self.viewer_instances
                    .insert(player_id.to_string(), instance_id);
                self.player_move(player_id, Action::Join { name, avatar_url })
            }
            TracklinesAction::AddAi => self.player_move(player_id, Action::AddAi),
            TracklinesAction::RemoveAi => self.player_move(player_id, Action::RemoveAi),
            TracklinesAction::Leave => self.player_move(player_id, Action::Leave),
            TracklinesAction::SetLength { length } => {
                self.player_move(player_id, Action::SetLength { length })
            }
            TracklinesAction::Start => self.player_move(player_id, Action::Start),
            TracklinesAction::DrawCard { slot } => {
                self.player_move(player_id, Action::DrawCard { slot })
            }
            TracklinesAction::ClaimRoute { route, color } => {
                self.player_move(player_id, Action::ClaimRoute { route, color })
            }
            TracklinesAction::DrawTickets => self.player_move(player_id, Action::DrawTickets),
            TracklinesAction::SetAiLevel { level } => {
                self.player_move(player_id, Action::SetAiLevel { level })
            }
            TracklinesAction::BuyRights { route, color } => {
                self.player_move(player_id, Action::BuyRights { route, color })
            }
            TracklinesAction::Washout { route } => {
                self.player_move(player_id, Action::Washout { route })
            }
            TracklinesAction::KeepTickets { keep } => {
                self.player_move(player_id, Action::KeepTickets { keep })
            }
            TracklinesAction::Reset => {
                let outcome = self.player_move(player_id, Action::Reset);
                if !self.refusals.contains_key(player_id) {
                    self.finished_announced = false;
                    self.refusals.clear();
                }
                outcome
            }
            TracklinesAction::AiExecute {
                player_id: ai_id,
                action,
            } => {
                if !self.is_ai(&ai_id) {
                    return Err(anyhow!("Not an AI seat"));
                }
                self.apply_game(&ai_id, action)
            }
            TracklinesAction::Autoplay {
                player_id: away,
                turn,
                action,
            } => {
                // The player may have moved between the tick and now.
                if self.game.turn != turn || !self.game.is_active(&away) {
                    return Ok(Vec::new());
                }
                let started = self.turn_started_at;
                let before = self.game.log.len();
                let effects = self.apply_game(&away, action)?;
                if self.game.turn == turn {
                    // Mid-turn: the clock stays run out so the rest follows.
                    self.turn_started_at = started;
                }
                if self.autoplay_noted != Some(turn) {
                    self.autoplay_noted = Some(turn);
                    self.game.log.insert(
                        before,
                        LogEntry::Autoplayed {
                            player: away.clone(),
                        },
                    );
                }
                self.away.insert(away);
                Ok(effects)
            }
        }
    }

    fn view_for(&self, player_id: &str) -> Self::View {
        view::build(self, player_id)
    }

    fn tick(&mut self) -> Vec<Self::Action> {
        if self.game.stage != Stage::Playing {
            return Vec::new();
        }
        if self.clock_turn != self.game.turn {
            self.clock_turn = self.game.turn;
            self.turn_started_at = Instant::now();
        }
        // Opening tickets are chosen by everyone at once, so a practice opponent does not wait for its turn.
        let choosing = self
            .game
            .players
            .iter()
            .find(|p| p.is_ai && !p.ticket_offer.is_empty())
            .map(|p| p.id.clone());
        if let Some(id) = choosing {
            return ai::next_action(&self.game, &id)
                .map(|action| TracklinesAction::AiExecute {
                    player_id: id,
                    action,
                })
                .into_iter()
                .collect();
        }
        let Some(active) = self.game.active_player() else {
            return Vec::new();
        };
        let id = active.id.clone();
        if active.is_ai {
            if self.last_move_at.elapsed() < self.ai_delay {
                return Vec::new();
            }
            return ai::next_action(&self.game, &id)
                .map(|action| TracklinesAction::AiExecute {
                    player_id: id,
                    action,
                })
                .into_iter()
                .collect();
        }
        if self.turn_clock() == Some(Duration::ZERO) {
            return ai::next_action(&self.game, &id)
                .map(|action| TracklinesAction::Autoplay {
                    player_id: id,
                    turn: self.game.turn,
                    action,
                })
                .into_iter()
                .collect();
        }
        Vec::new()
    }
}
