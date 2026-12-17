//! Rules: seats, the board for this table size, cards, building routes,
//! running rights and washouts, hidden tickets, the last round and scoring.
//! Pure state, driven by `Action`s; no engine here.

use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use anyhow::{Result, anyhow};
use rand::SeedableRng;
use rand::seq::SliceRandom;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::map::{self, ROUTES, Route, Ticket, TicketTier, TrackColor};

pub const MAX_PLAYERS: usize = 5;
pub const MIN_PLAYERS: usize = 2;
pub const STARTING_HAND: usize = 4;
pub const MARKET_SLOTS: usize = 5;
/// This many wilds face up at once clears the market.
pub const MARKET_WILD_LIMIT: usize = 3;
pub const OPENING_OFFER: usize = 3;
pub const OPENING_KEEP: usize = 2;
pub const TICKET_OFFER: usize = 2;
pub const LONGEST_LINE_BONUS: i32 = 10;
pub const MOST_TICKETS_BONUS: i32 = 10;
/// What a running-rights piece still in hand scores at the end.
pub const UNUSED_RIGHTS_POINTS: i32 = 3;
/// A player who ends a turn with this many cars or fewer starts the last round.
pub const LAST_ROUND_CARS: u8 = 2;
/// Extra cards, of any kind, to rebuild the roadbed of a washed-out route.
pub const WASHOUT_REPAIR: usize = 2;
pub const WASHOUTS_EACH: u8 = 1;
pub const RIGHTS_EACH: u8 = 1;
const COPIES_PER_COLOR: usize = 10;
const WILD_COPIES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Card {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    /// Stands in for any color.
    Wild,
}

impl Card {
    pub const COLORS: [Card; 6] = [
        Card::Red,
        Card::Orange,
        Card::Yellow,
        Card::Green,
        Card::Blue,
        Card::Purple,
    ];
    pub const ALL: [Card; 7] = [
        Card::Red,
        Card::Orange,
        Card::Yellow,
        Card::Green,
        Card::Blue,
        Card::Purple,
        Card::Wild,
    ];

    pub fn for_track(color: TrackColor) -> Option<Card> {
        match color {
            TrackColor::Red => Some(Card::Red),
            TrackColor::Orange => Some(Card::Orange),
            TrackColor::Yellow => Some(Card::Yellow),
            TrackColor::Green => Some(Card::Green),
            TrackColor::Blue => Some(Card::Blue),
            TrackColor::Purple => Some(Card::Purple),
            TrackColor::Any => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Card::Red => "red",
            Card::Orange => "orange",
            Card::Yellow => "yellow",
            Card::Green => "green",
            Card::Blue => "blue",
            Card::Purple => "purple",
            Card::Wild => "wild",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Lobby,
    Playing,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameLength {
    #[default]
    Quick,
    Full,
}

impl GameLength {
    /// Cars each player starts with, set against the board that table size
    /// plays on so that there is never room for everyone.
    pub fn cars(self, players: usize) -> u8 {
        match (self, players) {
            (GameLength::Quick, _) => 22,
            (GameLength::Full, 5..) => 26,
            (GameLength::Full, _) => 30,
        }
    }

    /// The table size whose part of the map is played: a full game opens one size larger.
    pub fn region(self, players: usize) -> usize {
        match self {
            GameLength::Quick => players,
            GameLength::Full => (players + 1).min(MAX_PLAYERS),
        }
    }
}

/// How well a practice opponent plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiLevel {
    Easy,
    #[default]
    Steady,
    Sharp,
}

/// Where the active player is inside their turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnPhase {
    /// Nothing done yet: take cards, build, take tickets, or use a special.
    Start,
    /// One card taken; the turn ends with a second, which may not be a face-up wild.
    DrewOne,
    /// New tickets were drawn and at least one must be kept.
    ChoosingTickets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
    pub is_ai: bool,
    pub level: AiLevel,
    pub cars: u8,
    pub hand: Vec<Card>,
    /// Every ticket kept. Whether each is joined is only settled, and only shown to rivals, at the end.
    pub tickets: Vec<Ticket>,
    pub ticket_offer: Vec<Ticket>,
    /// How many of the current offer must be kept.
    pub must_keep: usize,
    pub claimed: Vec<u16>,
    /// Rival routes this player has bought running rights over.
    pub rights: Vec<u16>,
    pub rights_left: u8,
    pub washouts_left: u8,
    pub route_points: i32,
    /// Finished tickets less failed ones, set when the game ends.
    pub ticket_points: i32,
    pub tickets_done: usize,
    pub tickets_failed: usize,
    pub bonus_points: i32,
    /// Longest unbroken line of this player's own track, in cars.
    pub longest: u32,
    /// Tickets of this player's that can no longer be finished, and why. Only they see it.
    #[serde(default)]
    pub lost: Vec<LostTicket>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LostCause {
    /// Every way left runs over other players' track this player cannot cross.
    Closed { by: String, route: u16 },
    /// The cheapest way left needs more cars than this player has.
    Cars { need: u32, have: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LostTicket {
    pub ticket: u16,
    pub turn: u32,
    pub cause: LostCause,
}

impl Player {
    fn new(id: String, name: String, avatar_url: String, is_ai: bool, level: AiLevel) -> Self {
        Self {
            id,
            name,
            avatar_url,
            is_ai,
            level,
            cars: 0,
            hand: Vec::new(),
            tickets: Vec::new(),
            ticket_offer: Vec::new(),
            must_keep: 0,
            claimed: Vec::new(),
            rights: Vec::new(),
            rights_left: RIGHTS_EACH,
            washouts_left: WASHOUTS_EACH,
            route_points: 0,
            ticket_points: 0,
            tickets_done: 0,
            tickets_failed: 0,
            bonus_points: 0,
            longest: 0,
            lost: Vec::new(),
        }
    }

    pub fn hand_count(&self, card: Card) -> usize {
        self.hand.iter().filter(|c| **c == card).count()
    }

    pub fn score(&self) -> i32 {
        self.route_points + self.ticket_points + self.bonus_points
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LogEntry {
    Joined {
        player: String,
    },
    /// `card` is hidden when it came off the deck.
    TookCard {
        player: String,
        card: Option<Card>,
    },
    /// Three wilds showed at once, so the face-up row was dealt again.
    MarketCleared,
    Built {
        player: String,
        route: u16,
        points: u16,
        repaired: bool,
    },
    /// Running rights bought over `owner`'s route, who scores its points.
    Rights {
        player: String,
        route: u16,
        owner: String,
        points: u16,
    },
    Washout {
        player: String,
        route: u16,
    },
    TookTickets {
        player: String,
        kept: usize,
    },
    Skipped {
        player: String,
    },
    /// The practice AI played this turn for a player whose turn clock ran out.
    Autoplayed {
        player: String,
    },
    LastRound {
        player: String,
    },
    Finished {
        winner: String,
    },
}

/// One way to pay: `count` cards of `card`, `wilds` wild cards, and for a
/// washed-out route `extra` more cards of any kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payment {
    pub card: Card,
    pub count: usize,
    pub wilds: usize,
    pub extra: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteState {
    /// This part of the map is closed at this table size.
    OutOfPlay,
    Owned(String),
    /// The other track of a pair is taken and this table is too small to open both.
    PairClosed,
    /// The player already owns the other track of the pair.
    PairYours,
    NotEnoughCars {
        short: u8,
    },
    NeedCards {
        short: usize,
    },
    /// Payments the player could make right now, best first.
    Affordable(Vec<Payment>),
}

/// The cheapest way left to join two cities.
#[derive(Debug, Clone, Default)]
pub struct Way {
    /// Every route on the way, built or not.
    pub routes: Vec<&'static Route>,
    /// Rival routes on it that would need running rights.
    pub rights: Vec<u16>,
    /// Cars still to place.
    pub cars: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub stage: Stage,
    pub host_id: Option<String>,
    pub length: GameLength,
    /// The level practice opponents are added at.
    pub ai_level: AiLevel,
    pub players: Vec<Player>,
    /// The table size the board was laid out for, fixed when the game starts.
    pub board_seats: usize,
    pub active: usize,
    pub phase: TurnPhase,
    pub deck: Vec<Card>,
    pub discard: Vec<Card>,
    pub market: Vec<Card>,
    pub ticket_deck: VecDeque<Ticket>,
    pub owners: HashMap<u16, String>,
    /// Unbuilt routes whose roadbed is washed out, and who did it.
    pub washed: HashMap<u16, String>,
    /// Who started the last round; everyone else gets one more turn.
    pub last_round_by: Option<String>,
    pub turns_left: Option<usize>,
    /// Counts every finished turn, so a client can tell one turn from the next.
    pub turn: u32,
    pub seed: u64,
    pub log: Vec<LogEntry>,
    pub winner_id: Option<String>,
    /// Who holds the longest line at the end; ties share the bonus.
    pub longest_line: Vec<String>,
    /// Who finished the most tickets; ties share the bonus.
    #[serde(default)]
    pub most_tickets: Vec<String>,
    /// The route the move just made changed, and by whom, to say what closed a ticket.
    #[serde(skip)]
    last_touch: Option<(String, u16)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Action {
    Join {
        name: String,
        avatar_url: String,
    },
    AddAi,
    RemoveAi,
    /// Give up a seat before the game starts.
    Leave,
    SetLength {
        length: GameLength,
    },
    SetAiLevel {
        level: AiLevel,
    },
    Start,
    /// Take a card from the deck (`slot` None) or a face-up slot.
    DrawCard {
        slot: Option<usize>,
    },
    /// Build a route. `color` picks which cards to pay with; None pays the
    /// best way the hand allows.
    ClaimRoute {
        route: u16,
        color: Option<Card>,
    },
    /// Pay a rival's route's cost to run over it for tickets. The rival scores its points.
    BuyRights {
        route: u16,
        color: Option<Card>,
    },
    /// Wash out an unbuilt route: building it now costs extra cards.
    Washout {
        route: u16,
    },
    DrawTickets,
    KeepTickets {
        keep: Vec<u16>,
    },
    Reset,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        Self {
            stage: Stage::Lobby,
            host_id: None,
            length: GameLength::default(),
            ai_level: AiLevel::default(),
            players: Vec::new(),
            board_seats: 0,
            active: 0,
            phase: TurnPhase::Start,
            deck: Vec::new(),
            discard: Vec::new(),
            market: Vec::new(),
            ticket_deck: VecDeque::new(),
            owners: HashMap::new(),
            washed: HashMap::new(),
            last_round_by: None,
            turns_left: None,
            turn: 0,
            seed,
            log: Vec::new(),
            winner_id: None,
            longest_line: Vec::new(),
            most_tickets: Vec::new(),
            last_touch: None,
        }
    }

    fn rng(&mut self) -> ChaCha8Rng {
        // Derive from the seed and how far the game has gone so replays are stable.
        let salt = self.deck.len() as u64 + self.discard.len() as u64 * 131 + self.turn as u64 * 17;
        ChaCha8Rng::seed_from_u64(self.seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    pub fn player(&self, id: &str) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }

    fn player_mut(&mut self, id: &str) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }

    pub fn active_player(&self) -> Option<&Player> {
        self.players.get(self.active)
    }

    pub fn is_active(&self, id: &str) -> bool {
        self.stage == Stage::Playing && self.active_player().map(|p| p.id == id).unwrap_or(false)
    }

    /// The table size the board is laid out for: fixed once the game starts,
    /// and before that whatever the seats come to.
    pub fn seats(&self) -> usize {
        if self.stage == Stage::Lobby {
            self.players.len().max(MIN_PLAYERS)
        } else {
            self.board_seats
        }
    }

    pub fn cars_per_player(&self) -> u8 {
        self.length.cars(self.seats())
    }

    /// The table size whose part of the map is in play.
    pub fn region(&self) -> usize {
        self.length.region(self.seats())
    }

    pub fn in_play(&self, route: &Route) -> bool {
        map::route_in_play(route, self.region())
    }

    pub fn routes(&self) -> impl Iterator<Item = &'static Route> + '_ {
        ROUTES.iter().filter(|r| self.in_play(r))
    }

    pub fn apply(&mut self, player_id: &str, action: Action) -> Result<()> {
        match action {
            Action::Join { name, avatar_url } => self.join(player_id, name, avatar_url, false),
            Action::AddAi => self.add_ai(player_id),
            Action::RemoveAi => self.remove_ai(player_id),
            Action::Leave => self.leave(player_id),
            Action::SetLength { length } => self.set_length(player_id, length),
            Action::SetAiLevel { level } => self.set_ai_level(player_id, level),
            Action::Start => self.start(player_id),
            Action::Reset => self.reset(player_id),
            Action::DrawCard { slot } => self.draw_card(player_id, slot),
            Action::ClaimRoute { route, color } => self.claim_route(player_id, route, color),
            Action::BuyRights { route, color } => self.buy_rights(player_id, route, color),
            Action::Washout { route } => self.washout(player_id, route),
            Action::DrawTickets => self.draw_tickets(player_id),
            Action::KeepTickets { keep } => self.keep_tickets(player_id, &keep),
        }
    }

    // ---- lobby -----------------------------------------------------------

    fn join(&mut self, id: &str, name: String, avatar_url: String, is_ai: bool) -> Result<()> {
        if self.stage != Stage::Lobby {
            return Err(anyhow!(
                "This game has already started. You can watch, and join the next one."
            ));
        }
        if self.players.iter().any(|p| p.id == id) {
            return Ok(());
        }
        if self.players.len() >= MAX_PLAYERS {
            return Err(anyhow!("All five seats are taken."));
        }
        if self.host_id.is_none() {
            self.host_id = Some(id.to_string());
        }
        self.players.push(Player::new(
            id.to_string(),
            name,
            avatar_url,
            is_ai,
            self.ai_level,
        ));
        self.log.push(LogEntry::Joined {
            player: id.to_string(),
        });
        Ok(())
    }

    fn require_host(&self, by: &str, what: &str) -> Result<()> {
        if self.host_id.as_deref() != Some(by) {
            let host = self
                .host_id
                .as_deref()
                .and_then(|id| self.player(id))
                .map(|p| p.name.as_str())
                .unwrap_or("the host");
            return Err(anyhow!("Only {host} can {what}."));
        }
        Ok(())
    }

    fn require_lobby(&self) -> Result<()> {
        if self.stage != Stage::Lobby {
            return Err(anyhow!("The game has already started."));
        }
        Ok(())
    }

    fn add_ai(&mut self, by: &str) -> Result<()> {
        self.require_host(by, "add a practice opponent")?;
        let n = (1..)
            .find(|n| self.player(&format!("ai-{n}")).is_none())
            .unwrap_or(1);
        self.join(
            &format!("ai-{n}"),
            format!("Practice AI {n}"),
            String::new(),
            true,
        )
    }

    fn remove_ai(&mut self, by: &str) -> Result<()> {
        self.require_host(by, "remove a practice opponent")?;
        self.require_lobby()?;
        if let Some(i) = self.players.iter().rposition(|p| p.is_ai) {
            self.players.remove(i);
        }
        Ok(())
    }

    fn leave(&mut self, id: &str) -> Result<()> {
        if self.stage != Stage::Lobby {
            return Err(anyhow!(
                "The game is under way, so your seat stays. The host can end the game."
            ));
        }
        self.players.retain(|p| p.id != id);
        if self.host_id.as_deref() == Some(id) {
            // The next person at the table hosts; practice opponents do not stay on alone.
            self.host_id = self.players.iter().find(|p| !p.is_ai).map(|p| p.id.clone());
            if self.host_id.is_none() {
                self.players.clear();
            }
        }
        Ok(())
    }

    fn set_length(&mut self, by: &str, length: GameLength) -> Result<()> {
        self.require_host(by, "change the game length")?;
        self.require_lobby()?;
        self.length = length;
        Ok(())
    }

    fn set_ai_level(&mut self, by: &str, level: AiLevel) -> Result<()> {
        self.require_host(by, "change how the practice opponents play")?;
        self.require_lobby()?;
        self.ai_level = level;
        for p in self.players.iter_mut().filter(|p| p.is_ai) {
            p.level = level;
        }
        Ok(())
    }

    fn reset(&mut self, by: &str) -> Result<()> {
        if self.stage == Stage::Playing {
            self.require_host(by, "end a game in progress")?;
        }
        let (length, level) = (self.length, self.ai_level);
        *self = Game::new(self.seed.wrapping_add(1));
        self.length = length;
        self.ai_level = level;
        Ok(())
    }

    fn start(&mut self, by: &str) -> Result<()> {
        self.require_lobby()?;
        self.require_host(by, "start the game")?;
        if self.players.len() < MIN_PLAYERS {
            return Err(anyhow!(
                "You need at least two players. Add a practice opponent to play alone."
            ));
        }
        let seats = self.players.len();
        let cars = self.length.cars(seats);
        let mut rng = self.rng();
        let mut deck: Vec<Card> = Vec::new();
        for card in Card::ALL {
            let copies = if card == Card::Wild {
                WILD_COPIES
            } else {
                COPIES_PER_COLOR
            };
            deck.extend(std::iter::repeat(card).take(copies));
        }
        deck.shuffle(&mut rng);
        let mut tickets: Vec<Ticket> = map::tickets_for(self.length.region(seats))
            .into_iter()
            .filter(|t| self.length == GameLength::Full || t.tier() != TicketTier::Long)
            .collect();
        tickets.shuffle(&mut rng);
        self.players.shuffle(&mut rng);
        self.deck = deck;
        self.ticket_deck = tickets.into();
        // Two short trips and a longer one to choose from: at least two are kept.
        let offer = match self.length {
            GameLength::Quick => [TicketTier::Short, TicketTier::Short, TicketTier::Medium],
            GameLength::Full => [TicketTier::Short, TicketTier::Medium, TicketTier::Long],
        };
        for i in 0..self.players.len() {
            self.players[i].cars = cars;
            // Later seats start with a card or two more, to make up for moving later.
            for _ in 0..STARTING_HAND + (i + 1) / 2 {
                if let Some(card) = self.deck.pop() {
                    self.players[i].hand.push(card);
                }
            }
            for tier in offer {
                let at = self
                    .ticket_deck
                    .iter()
                    .position(|t| t.tier() == tier)
                    .or_else(|| (!self.ticket_deck.is_empty()).then_some(0));
                if let Some(ticket) = at.and_then(|at| self.ticket_deck.remove(at)) {
                    self.players[i].ticket_offer.push(ticket);
                }
            }
            self.players[i].must_keep = OPENING_KEEP.min(self.players[i].ticket_offer.len());
        }
        self.board_seats = seats;
        self.stage = Stage::Playing;
        self.refill_market();
        self.active = 0;
        self.turn = 1;
        self.phase = TurnPhase::Start;
        Ok(())
    }

    // ---- cards -----------------------------------------------------------

    fn draw_from_deck(&mut self) -> Option<Card> {
        if self.deck.is_empty() && !self.discard.is_empty() {
            let mut rng = self.rng();
            self.deck = std::mem::take(&mut self.discard);
            self.deck.shuffle(&mut rng);
        }
        self.deck.pop()
    }

    fn refill_market(&mut self) {
        for attempt in 0..4 {
            while self.market.len() < MARKET_SLOTS {
                match self.draw_from_deck() {
                    Some(card) => self.market.push(card),
                    None => break,
                }
            }
            let wilds = self.market.iter().filter(|c| **c == Card::Wild).count();
            let others = self
                .deck
                .iter()
                .chain(&self.discard)
                .filter(|c| **c != Card::Wild)
                .count();
            // A row full of wilds would be free picks for whoever moves next.
            if wilds < MARKET_WILD_LIMIT || others < MARKET_SLOTS || attempt == 3 {
                return;
            }
            self.discard.append(&mut self.market);
            self.log.push(LogEntry::MarketCleared);
        }
    }

    pub fn cards_left(&self) -> usize {
        self.deck.len() + self.discard.len() + self.market.len()
    }

    /// Whether a card can be taken right now: after the first card of a turn
    /// a face-up wild is off limits, since a face-up wild is the whole draw.
    pub fn can_draw(&self, slot: Option<usize>) -> bool {
        match slot {
            None => !self.deck.is_empty() || !self.discard.is_empty(),
            Some(slot) => match self.market.get(slot) {
                Some(Card::Wild) => self.phase != TurnPhase::DrewOne,
                Some(_) => true,
                None => false,
            },
        }
    }

    fn any_draw(&self) -> bool {
        self.can_draw(None) || (0..self.market.len()).any(|slot| self.can_draw(Some(slot)))
    }

    fn draw_card(&mut self, player_id: &str, slot: Option<usize>) -> Result<()> {
        self.require_turn(player_id)?;
        if self.phase == TurnPhase::ChoosingTickets {
            return Err(anyhow!("Choose which tickets to keep first."));
        }
        let card = match slot {
            Some(slot) => {
                let Some(card) = self.market.get(slot).copied() else {
                    return Err(anyhow!("That card is gone. Pick another."));
                };
                if card == Card::Wild && self.phase == TurnPhase::DrewOne {
                    return Err(anyhow!(
                        "A face-up wild counts as both of a turn's cards, so it cannot be the second. Take another card or the deck."
                    ));
                }
                self.market.remove(slot);
                self.refill_market();
                card
            }
            None => self.draw_from_deck().ok_or_else(|| {
                anyhow!("The deck is empty. Take a face-up card or build a route.")
            })?,
        };
        self.player_mut(player_id)
            .expect("active player")
            .hand
            .push(card);
        self.log.push(LogEntry::TookCard {
            player: player_id.to_string(),
            card: slot.map(|_| card),
        });
        let whole_draw = slot.is_some() && card == Card::Wild;
        if whole_draw || self.phase == TurnPhase::DrewOne {
            self.end_turn();
        } else {
            self.phase = TurnPhase::DrewOne;
            if !self.any_draw() {
                self.end_turn();
            }
        }
        Ok(())
    }

    // ---- routes ------------------------------------------------------------

    fn pair_blocks(&self, player_id: &str, route: &Route) -> bool {
        route
            .twin
            .and_then(|twin| self.owners.get(&twin))
            // One player never takes both tracks of a pair, and with fewer
            // than four players the second track stays closed.
            .map(|owner| owner == player_id || self.seats() < 4)
            .unwrap_or(false)
    }

    /// Whether the player can use this route to join cities: their own track or one they hold rights over.
    pub fn runs_over(&self, player_id: &str, route: &Route) -> bool {
        self.owners
            .get(&route.id)
            .map(|o| o == player_id)
            .unwrap_or(false)
            || self
                .player(player_id)
                .map(|p| p.rights.contains(&route.id))
                .unwrap_or(false)
    }

    /// The ways the hand can cover a cost in one color, plus extra cards of any kind.
    fn payments_for(
        &self,
        player: &Player,
        color: TrackColor,
        need: usize,
        extra: usize,
    ) -> std::result::Result<Vec<Payment>, usize> {
        let wilds = player.hand_count(Card::Wild);
        let colors: Vec<Card> = match Card::for_track(color) {
            Some(card) => vec![card],
            None => Card::COLORS.to_vec(),
        };
        let enough_cards = player.hand.len() >= need + extra;
        let mut payments: Vec<Payment> = colors
            .iter()
            .filter_map(|card| {
                let have = player.hand_count(*card);
                (have > 0 && have + wilds >= need).then(|| Payment {
                    card: *card,
                    count: have.min(need),
                    wilds: need.saturating_sub(have),
                    extra,
                })
            })
            .collect();
        if wilds >= need {
            payments.push(Payment {
                card: Card::Wild,
                count: 0,
                wilds: need,
                extra,
            });
        }
        if payments.is_empty() || !enough_cards {
            let best = colors
                .iter()
                .map(|card| player.hand_count(*card))
                .max()
                .unwrap_or(0);
            let short_color = need.saturating_sub(best + wilds);
            let short_total = (need + extra).saturating_sub(player.hand.len());
            return Err(short_color.max(short_total).max(1));
        }
        // Spend the fewest wilds, then the smallest pile that covers it, so
        // big sets stay together for long routes.
        payments.sort_by_key(|p| (p.wilds, player.hand_count(p.card)));
        Ok(payments)
    }

    pub fn repair_cost(&self, route: &Route) -> usize {
        if self.washed.contains_key(&route.id) {
            WASHOUT_REPAIR
        } else {
            0
        }
    }

    pub fn route_state(&self, player_id: &str, route: &Route) -> RouteState {
        if !self.in_play(route) {
            return RouteState::OutOfPlay;
        }
        if let Some(owner) = self.owners.get(&route.id) {
            return RouteState::Owned(owner.clone());
        }
        if let Some(owner) = route.twin.and_then(|twin| self.owners.get(&twin)) {
            if owner == player_id {
                return RouteState::PairYours;
            }
            if self.seats() < 4 {
                return RouteState::PairClosed;
            }
        }
        let Some(player) = self.player(player_id) else {
            return RouteState::NeedCards {
                short: route.length as usize,
            };
        };
        if player.cars < route.length {
            return RouteState::NotEnoughCars {
                short: route.length - player.cars,
            };
        }
        match self.payments_for(
            player,
            route.color,
            route.length as usize,
            self.repair_cost(route),
        ) {
            Ok(payments) => RouteState::Affordable(payments),
            Err(short) => RouteState::NeedCards { short },
        }
    }

    pub fn payments(&self, player_id: &str, route: &Route) -> Vec<Payment> {
        match self.route_state(player_id, route) {
            RouteState::Affordable(payments) => payments,
            _ => Vec::new(),
        }
    }

    fn cost_words(&self, route: &Route) -> String {
        let base = match Card::for_track(route.color) {
            Some(card) => format!("{} {} cards", route.length, card.label()),
            None => format!("{} cards of one color", route.length),
        };
        match self.repair_cost(route) {
            0 => base,
            extra => format!("{base} plus {extra} more of any kind to repair the washout"),
        }
    }

    /// Why a build is refused, in the player's words.
    pub fn refusal(&self, player_id: &str, route: &Route) -> Option<String> {
        match self.route_state(player_id, route) {
            RouteState::Affordable(_) => None,
            RouteState::OutOfPlay => Some(format!(
                "This part of the map is out of play in this game for {} players.",
                self.seats()
            )),
            RouteState::Owned(owner) if owner == player_id => {
                Some("You already built this route.".into())
            }
            RouteState::Owned(owner) => {
                let name = self
                    .player(&owner)
                    .map(|p| p.name.as_str())
                    .unwrap_or("Someone");
                Some(format!(
                    "{name} built this route. It is closed to everyone else."
                ))
            }
            RouteState::PairYours => Some(
                "You already own the other track here. A player can only take one of a pair."
                    .into(),
            ),
            RouteState::PairClosed => {
                Some("The second track here only opens with four or more players.".into())
            }
            RouteState::NotEnoughCars { short } => Some(format!(
                "This route is {} long and you have {} cars left. You are {short} short.",
                route.length,
                self.player(player_id).map(|p| p.cars).unwrap_or(0)
            )),
            RouteState::NeedCards { short } => Some(format!(
                "This route costs {} (wild cards count as any color). You need {short} more. Take cards first.",
                self.cost_words(route)
            )),
        }
    }

    fn require_fresh_turn(&self, player_id: &str) -> Result<()> {
        self.require_turn(player_id)?;
        match self.phase {
            TurnPhase::Start => Ok(()),
            TurnPhase::DrewOne => Err(anyhow!(
                "You already took a card this turn. Take one more to finish your turn."
            )),
            TurnPhase::ChoosingTickets => Err(anyhow!("Choose which tickets to keep first.")),
        }
    }

    /// Takes the cards of a payment out of a hand: the color, the wilds, then
    /// for any extra the cards the hand has least use for.
    fn pay(&mut self, player_id: &str, payment: Payment) {
        let player = self.player_mut(player_id).expect("paying player");
        let mut spent = Vec::new();
        for (card, n) in [(payment.card, payment.count), (Card::Wild, payment.wilds)] {
            for _ in 0..n {
                if let Some(i) = player.hand.iter().position(|c| *c == card) {
                    spent.push(player.hand.remove(i));
                }
            }
        }
        for _ in 0..payment.extra {
            let pick = Card::ALL
                .iter()
                .filter(|c| player.hand_count(**c) > 0)
                .min_by_key(|c| (**c == Card::Wild, player.hand_count(**c)))
                .copied();
            if let Some(i) = pick.and_then(|card| player.hand.iter().position(|c| *c == card)) {
                spent.push(player.hand.remove(i));
            }
        }
        self.discard.extend(spent);
    }

    fn claim_route(&mut self, player_id: &str, route_id: u16, color: Option<Card>) -> Result<()> {
        self.require_fresh_turn(player_id)?;
        let route =
            map::route_by_id(route_id).ok_or_else(|| anyhow!("That route is not on this map."))?;
        if let Some(reason) = self.refusal(player_id, route) {
            return Err(anyhow!(reason));
        }
        let payments = self.payments(player_id, route);
        let payment = match color {
            Some(card) => *payments.iter().find(|p| p.card == card).ok_or_else(|| {
                anyhow!(
                    "You do not hold enough {} cards for this route. Pick another color.",
                    card.label()
                )
            })?,
            None => payments[0],
        };
        self.pay(player_id, payment);
        let repaired = self.washed.remove(&route.id).is_some();
        let points = map::route_points(route.length);
        let player = self.player_mut(player_id).expect("active player");
        player.cars -= route.length;
        player.claimed.push(route.id);
        player.route_points += points as i32;
        self.owners.insert(route.id, player_id.to_string());
        self.log.push(LogEntry::Built {
            player: player_id.to_string(),
            route: route.id,
            points,
            repaired,
        });
        self.last_touch = Some((player_id.to_string(), route.id));
        let longest = self.longest_line_for(player_id);
        self.player_mut(player_id).expect("active player").longest = longest;
        self.end_turn();
        Ok(())
    }

    /// Whether the player may buy running rights over a route, and how they could pay.
    pub fn rights_offer(
        &self,
        player_id: &str,
        route: &Route,
    ) -> std::result::Result<Vec<Payment>, String> {
        let owner = match self.owners.get(&route.id) {
            Some(owner) if owner != player_id => owner,
            Some(_) => return Err("This is your own route.".into()),
            None => return Err("Nobody has built this route. Build it instead.".into()),
        };
        let player = self
            .player(player_id)
            .ok_or("You are watching this game.")?;
        if player.rights.contains(&route.id) {
            return Err("You already hold running rights here.".into());
        }
        if player.rights_left == 0 {
            return Err("You have used your running rights for this game.".into());
        }
        let name = self
            .player(owner)
            .map(|p| p.name.as_str())
            .unwrap_or("its owner");
        self.payments_for(player, route.color, route.length as usize, 0).map_err(|short| {
            format!(
                "Running rights here cost {}, and {name} scores the route again. You need {short} more. Take cards first.",
                self.cost_words(route)
            )
        })
    }

    fn buy_rights(&mut self, player_id: &str, route_id: u16, color: Option<Card>) -> Result<()> {
        self.require_fresh_turn(player_id)?;
        let route =
            map::route_by_id(route_id).ok_or_else(|| anyhow!("That route is not on this map."))?;
        let payments = self
            .rights_offer(player_id, route)
            .map_err(|reason| anyhow!(reason))?;
        let payment = match color {
            Some(card) => *payments.iter().find(|p| p.card == card).ok_or_else(|| {
                anyhow!(
                    "You do not hold enough {} cards for this. Pick another color.",
                    card.label()
                )
            })?,
            None => payments[0],
        };
        self.pay(player_id, payment);
        let owner = self.owners.get(&route.id).cloned().expect("owned route");
        let points = map::route_points(route.length);
        if let Some(o) = self.player_mut(&owner) {
            o.route_points += points as i32;
        }
        let player = self.player_mut(player_id).expect("active player");
        player.rights.push(route.id);
        player.rights_left -= 1;
        self.log.push(LogEntry::Rights {
            player: player_id.to_string(),
            route: route.id,
            owner,
            points,
        });
        self.last_touch = Some((player_id.to_string(), route.id));
        self.end_turn();
        Ok(())
    }

    /// Why a washout is refused here, if it is.
    pub fn washout_refusal(&self, player_id: &str, route: &Route) -> Option<String> {
        let player = self.player(player_id)?;
        if player.washouts_left == 0 {
            return Some("You have used your washout for this game.".into());
        }
        if !self.in_play(route) {
            return Some("This part of the map is out of play.".into());
        }
        if self.owners.contains_key(&route.id) {
            return Some("Built track cannot be washed out.".into());
        }
        if self.washed.contains_key(&route.id) {
            return Some("This route is already washed out.".into());
        }
        if self.last_round_by.is_some() {
            return Some("No washouts in the last round.".into());
        }
        if route
            .twin
            .map(|twin| self.owners.contains_key(&twin))
            .unwrap_or(false)
        {
            return Some("The other track here is built, so this one is left alone.".into());
        }
        // A city must keep at least one sound, unbuilt way in.
        for city in [route.from, route.to] {
            let other_ways = self
                .routes()
                .filter(|r| r.id != route.id && (r.from == city || r.to == city))
                .filter(|r| !self.owners.contains_key(&r.id) && !self.washed.contains_key(&r.id))
                .count();
            if other_ways == 0 {
                let name = map::city(city).map(|c| c.name).unwrap_or("that city");
                return Some(format!(
                    "This is the last open way into {name}, so it cannot be washed out."
                ));
            }
        }
        None
    }

    fn washout(&mut self, player_id: &str, route_id: u16) -> Result<()> {
        self.require_fresh_turn(player_id)?;
        let route =
            map::route_by_id(route_id).ok_or_else(|| anyhow!("That route is not on this map."))?;
        if let Some(reason) = self.washout_refusal(player_id, route) {
            return Err(anyhow!(reason));
        }
        self.washed.insert(route.id, player_id.to_string());
        self.player_mut(player_id)
            .expect("active player")
            .washouts_left -= 1;
        self.log.push(LogEntry::Washout {
            player: player_id.to_string(),
            route: route.id,
        });
        self.last_touch = Some((player_id.to_string(), route.id));
        self.end_turn();
        Ok(())
    }

    // ---- tickets -----------------------------------------------------------

    pub fn ticket_done(&self, player_id: &str, ticket: &Ticket) -> bool {
        self.connected_cities(player_id)
            .get(ticket.from.as_str())
            .map(|set| set.contains(ticket.to.as_str()))
            .unwrap_or(false)
    }

    fn ticket_live(&self, player_id: &str, ticket: &Ticket) -> bool {
        !self.ticket_done(player_id, ticket)
            && self
                .way(player_id, &ticket.from, &ticket.to, None)
                .is_some()
    }

    pub fn can_take_tickets(&self, player_id: &str) -> Result<()> {
        self.player(player_id)
            .ok_or_else(|| anyhow!("You are not seated in this game."))?;
        if self.last_round_by.is_some() {
            return Err(anyhow!("No new tickets in the last round."));
        }
        if !self
            .ticket_deck
            .iter()
            .any(|t| self.ticket_live(player_id, t))
        {
            return Err(anyhow!(
                "There are no tickets left that you could still finish."
            ));
        }
        Ok(())
    }

    fn draw_tickets(&mut self, player_id: &str) -> Result<()> {
        self.require_fresh_turn(player_id)?;
        self.can_take_tickets(player_id)?;
        // A ticket already joined, or with no way left at all, is not a draw; it goes to the bottom.
        let mut offer = Vec::new();
        let mut skipped = Vec::new();
        while offer.len() < TICKET_OFFER {
            match self.ticket_deck.pop_front() {
                Some(ticket) if self.ticket_live(player_id, &ticket) => offer.push(ticket),
                Some(ticket) => skipped.push(ticket),
                None => break,
            }
        }
        self.ticket_deck.extend(skipped);
        let player = self.player_mut(player_id).expect("active player");
        player.must_keep = 1;
        player.ticket_offer = offer;
        self.phase = TurnPhase::ChoosingTickets;
        Ok(())
    }

    fn keep_tickets(&mut self, player_id: &str, keep: &[u16]) -> Result<()> {
        if self.stage != Stage::Playing {
            return Err(anyhow!("There are no tickets to choose from right now."));
        }
        let drawn_this_turn = self.is_active(player_id) && self.phase == TurnPhase::ChoosingTickets;
        let player = self
            .player_mut(player_id)
            .ok_or_else(|| anyhow!("You are watching this game."))?;
        if player.ticket_offer.is_empty() {
            return Err(anyhow!("There are no tickets to choose from right now."));
        }
        let kept: Vec<Ticket> = player
            .ticket_offer
            .iter()
            .filter(|t| keep.contains(&t.id))
            .cloned()
            .collect();
        if kept.len() < player.must_keep {
            return Err(anyhow!(
                "Keep at least {} of these tickets. Each one kept pays its points if you join its cities and costs them if you do not.",
                player.must_keep
            ));
        }
        let returned: Vec<Ticket> = player
            .ticket_offer
            .drain(..)
            .filter(|t| !keep.contains(&t.id))
            .collect();
        let count = kept.len();
        player.tickets.extend(kept);
        player.must_keep = 0;
        self.ticket_deck.extend(returned);
        self.log.push(LogEntry::TookTickets {
            player: player_id.to_string(),
            kept: count,
        });
        if drawn_this_turn {
            self.end_turn();
        }
        Ok(())
    }

    // ---- turns -------------------------------------------------------------

    fn require_turn(&self, player_id: &str) -> Result<()> {
        match self.stage {
            Stage::Lobby => return Err(anyhow!("The game has not started yet.")),
            Stage::Finished => return Err(anyhow!("This game is over.")),
            Stage::Playing => {}
        }
        let Some(player) = self.player(player_id) else {
            return Err(anyhow!(
                "You are watching this game. Join the next one to play."
            ));
        };
        if !self.is_active(player_id) {
            let name = self
                .active_player()
                .map(|p| p.name.as_str())
                .unwrap_or("someone else");
            return Err(anyhow!("It is {name}'s turn. Yours is coming up."));
        }
        if !player.ticket_offer.is_empty() && self.phase != TurnPhase::ChoosingTickets {
            return Err(anyhow!("Choose your opening tickets first."));
        }
        Ok(())
    }

    /// Whether the player has anything at all to do with a fresh turn.
    pub fn can_act(&self, player_id: &str) -> bool {
        let Some(player) = self.player(player_id) else {
            return false;
        };
        !player.ticket_offer.is_empty()
            || self.cards_left() > 0
            || self.can_take_tickets(player_id).is_ok()
            || self
                .routes()
                .any(|r| matches!(self.route_state(player_id, r), RouteState::Affordable(_)))
    }

    /// Notes, for each player, any ticket the move just made put beyond reach.
    fn note_lost_tickets(&mut self) {
        let touch = self.last_touch.take();
        let mut found: Vec<(usize, LostTicket)> = Vec::new();
        for (i, p) in self.players.iter().enumerate() {
            for t in &p.tickets {
                if p.lost.iter().any(|l| l.ticket == t.id) || self.ticket_done(&p.id, t) {
                    continue;
                }
                let cause = match self.way(&p.id, &t.from, &t.to, None) {
                    None => {
                        let (by, route) = touch.clone().unwrap_or_default();
                        LostCause::Closed { by, route }
                    }
                    Some(way) if way.cars > p.cars as u32 => LostCause::Cars {
                        need: way.cars,
                        have: p.cars,
                    },
                    Some(_) => continue,
                };
                found.push((
                    i,
                    LostTicket {
                        ticket: t.id,
                        turn: self.turn,
                        cause,
                    },
                ));
            }
        }
        for (i, lost) in found {
            self.players[i].lost.push(lost);
        }
    }

    pub fn lost(&self, player_id: &str, ticket: u16) -> Option<&LostTicket> {
        self.player(player_id)?
            .lost
            .iter()
            .find(|l| l.ticket == ticket)
    }

    fn end_turn(&mut self) {
        self.note_lost_tickets();
        self.turn += 1;
        if self.count_down_last_round() {
            return;
        }
        for _ in 0..self.players.len() {
            self.active = (self.active + 1) % self.players.len();
            self.phase = TurnPhase::Start;
            let id = self.players[self.active].id.clone();
            if self.can_act(&id) {
                return;
            }
            self.log.push(LogEntry::Skipped { player: id });
            if self.count_down_last_round() {
                return;
            }
        }
        // Nobody has a move left.
        self.finish();
    }

    /// Called as the active player's turn ends. True when that ended the game.
    fn count_down_last_round(&mut self) -> bool {
        let player = &self.players[self.active];
        if self.last_round_by.is_none() {
            if player.cars <= LAST_ROUND_CARS {
                self.last_round_by = Some(player.id.clone());
                self.turns_left = Some(self.players.len() - 1);
                self.log.push(LogEntry::LastRound {
                    player: player.id.clone(),
                });
            }
            return false;
        }
        let left = self.turns_left.unwrap_or(0).saturating_sub(1);
        self.turns_left = Some(left);
        if left == 0 {
            self.finish();
        }
        left == 0
    }

    fn finish(&mut self) {
        if self.stage == Stage::Finished {
            return;
        }
        for i in 0..self.players.len() {
            let id = self.players[i].id.clone();
            // A ticket nobody chose between is not a ticket held.
            let offered: Vec<Ticket> = self.players[i].ticket_offer.drain(..).collect();
            self.ticket_deck.extend(offered);
            let (mut points, mut done, mut failed) = (0i32, 0usize, 0usize);
            for ticket in &self.players[i].tickets {
                if self.ticket_done(&id, ticket) {
                    points += ticket.points as i32;
                    done += 1;
                } else {
                    points -= ticket.points as i32;
                    failed += 1;
                }
            }
            let p = &mut self.players[i];
            p.ticket_points = points;
            p.tickets_done = done;
            p.tickets_failed = failed;
        }
        let best = self.players.iter().map(|p| p.longest).max().unwrap_or(0);
        if best > 0 {
            for p in self.players.iter_mut().filter(|p| p.longest == best) {
                p.bonus_points += LONGEST_LINE_BONUS;
                self.longest_line.push(p.id.clone());
            }
        }
        let most = self
            .players
            .iter()
            .map(|p| p.tickets_done)
            .max()
            .unwrap_or(0);
        if most > 0 {
            for p in self.players.iter_mut().filter(|p| p.tickets_done == most) {
                p.bonus_points += MOST_TICKETS_BONUS;
                self.most_tickets.push(p.id.clone());
            }
        }
        for p in self.players.iter_mut() {
            p.bonus_points += p.rights_left as i32 * UNUSED_RIGHTS_POINTS;
        }
        let winner = self
            .players
            .iter()
            .max_by_key(|p| (p.score(), p.tickets_done, p.longest))
            .map(|p| p.id.clone());
        if let Some(winner) = &winner {
            self.log.push(LogEntry::Finished {
                winner: winner.clone(),
            });
        }
        self.winner_id = winner;
        self.stage = Stage::Finished;
    }

    // ---- network ---------------------------------------------------------

    fn owned_routes(&self, player_id: &str) -> Vec<&'static Route> {
        ROUTES
            .iter()
            .filter(|r| {
                self.owners
                    .get(&r.id)
                    .map(|o| o == player_id)
                    .unwrap_or(false)
            })
            .collect()
    }

    /// Every city reachable from every city over the player's own routes and
    /// the routes they hold running rights over.
    pub fn connected_cities(
        &self,
        player_id: &str,
    ) -> HashMap<&'static str, HashSet<&'static str>> {
        let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in ROUTES.iter().filter(|r| self.runs_over(player_id, r)) {
            adjacency.entry(r.from).or_default().push(r.to);
            adjacency.entry(r.to).or_default().push(r.from);
        }
        let mut out: HashMap<&'static str, HashSet<&'static str>> = HashMap::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for start in adjacency.keys().copied() {
            if seen.contains(start) {
                continue;
            }
            let mut component: HashSet<&'static str> = HashSet::new();
            let mut stack = vec![start];
            while let Some(c) = stack.pop() {
                if !component.insert(c) {
                    continue;
                }
                for next in adjacency.get(c).into_iter().flatten() {
                    stack.push(next);
                }
            }
            for c in &component {
                seen.insert(c);
                out.insert(c, component.clone());
            }
        }
        out
    }

    /// The cheapest way for the player to join two cities. Their own track is
    /// free, open routes cost their length (more if washed out), and a rival's
    /// route can be crossed with running rights while the player has any left.
    /// `without` leaves one route out, to ask what losing it would cost.
    /// None when no way is left.
    pub fn way(&self, player_id: &str, from: &str, to: &str, without: Option<u16>) -> Option<Way> {
        let rights_left = self
            .player(player_id)
            .map(|p| p.rights_left as usize)
            .unwrap_or(0);
        let start = map::city(from)?.id;
        let goal = map::city(to)?.id;
        let mut dist: HashMap<(&str, usize), u32> = HashMap::new();
        let mut prev: HashMap<(&str, usize), (&'static Route, usize)> = HashMap::new();
        let mut heap = BinaryHeap::new();
        dist.insert((start, 0), 0);
        heap.push(std::cmp::Reverse((0u32, start, 0usize)));
        let mut reached: Option<(&str, usize)> = None;
        while let Some(std::cmp::Reverse((d, at, used))) = heap.pop() {
            if at == goal {
                reached = Some((at, used));
                break;
            }
            if dist.get(&(at, used)).copied().unwrap_or(u32::MAX) < d {
                continue;
            }
            for r in self.routes() {
                if Some(r.id) == without {
                    continue;
                }
                let next = if r.from == at {
                    r.to
                } else if r.to == at {
                    r.from
                } else {
                    continue;
                };
                let (cost, uses) = if self.runs_over(player_id, r) {
                    (0, 0)
                } else if self.owners.contains_key(&r.id) {
                    // Crossing a rival costs the cards, a turn and the points it hands them.
                    (r.length as u32 + 4, 1)
                } else if self.pair_blocks(player_id, r) {
                    continue;
                } else {
                    (r.length as u32 + self.repair_cost(r) as u32, 0)
                };
                if used + uses > rights_left {
                    continue;
                }
                let key = (next, used + uses);
                let nd = d + cost;
                if nd < dist.get(&key).copied().unwrap_or(u32::MAX) {
                    dist.insert(key, nd);
                    prev.insert(key, (r, used));
                    heap.push(std::cmp::Reverse((nd, next, used + uses)));
                }
            }
        }
        let mut at = reached?;
        let mut way = Way::default();
        while at.0 != start || at.1 != 0 {
            let (r, used_before) = *prev.get(&at)?;
            if !self.runs_over(player_id, r) {
                if self.owners.contains_key(&r.id) {
                    way.rights.push(r.id);
                } else {
                    way.cars += r.length as u32;
                }
            }
            way.routes.push(r);
            at = (if r.from == at.0 { r.to } else { r.from }, used_before);
        }
        way.routes.reverse();
        Some(way)
    }

    /// Longest trail over the player's own track without reusing a route, in cars.
    pub fn longest_line_for(&self, player_id: &str) -> u32 {
        let routes = self.owned_routes(player_id);
        let mut best = 0u32;
        let mut used = vec![false; routes.len()];
        let cities: HashSet<&str> = routes.iter().flat_map(|r| [r.from, r.to]).collect();
        fn walk(at: &str, routes: &[&Route], used: &mut Vec<bool>, len: u32, best: &mut u32) {
            *best = (*best).max(len);
            for (i, r) in routes.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let next = if r.from == at {
                    r.to
                } else if r.to == at {
                    r.from
                } else {
                    continue;
                };
                used[i] = true;
                walk(next, routes, used, len + r.length as u32, best);
                used[i] = false;
            }
        }
        for c in cities {
            walk(c, &routes, &mut used, 0, &mut best);
        }
        best
    }
}
