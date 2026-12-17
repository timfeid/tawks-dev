//! Landlord: a fast card game about owning a city, district by district.
//! Lay deeds, charge rent, and be the first to hold three full districts.
//! Cash and deeds pay your debts, and every card but a deed can be banked
//! as money instead of played.

use std::collections::VecDeque;
use std::sync::OnceLock;

use rand::{SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const KEY: &str = "landlord";
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 5;
pub const HAND_AT_START: usize = 5;
pub const HAND_LIMIT: usize = 7;
pub const PLAYS_PER_TURN: u8 = 3;

pub const SETS_TO_WIN: usize = 3;
pub const TURN_SECONDS: f32 = 75.0;
pub const RESPOND_SECONDS: f32 = 20.0;
pub const PAY_SECONDS: f32 = 30.0;
pub const DISCARD_SECONDS: f32 = 20.0;
pub const RENOVATION_RENT: u8 = 2;
/// A Fundraiser collects this from every rival, plus a dollar per full district they own.
pub const FUNDRAISER_BASE: u32 = 1;
/// How far back the table can read what happened, newest first.
pub const LOG_SHOWN: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Docks,
    Cannery,
    OldTown,
    Market,
    Foundry,
    Strip,
    Parkside,
    Hilltop,
    Rails,
}

pub const GROUPS: [Group; 9] = [
    Group::Docks,
    Group::Cannery,
    Group::OldTown,
    Group::Market,
    Group::Foundry,
    Group::Strip,
    Group::Parkside,
    Group::Hilltop,
    Group::Rails,
];

impl Group {
    pub fn size(self) -> usize {
        match self {
            Group::Docks | Group::Hilltop => 2,
            Group::Market | Group::Rails => 4,
            _ => 3,
        }
    }

    pub fn value(self) -> u8 {
        match self {
            Group::Docks | Group::Cannery => 1,
            Group::OldTown | Group::Market | Group::Rails => 2,
            Group::Foundry | Group::Strip => 3,
            Group::Parkside | Group::Hilltop => 4,
        }
    }

    pub fn rents(self) -> &'static [u8] {
        match self {
            Group::Docks => &[1, 3],
            Group::Cannery => &[1, 2, 4],
            Group::OldTown => &[1, 2, 5],
            Group::Market => &[1, 2, 3, 6],
            Group::Foundry => &[2, 3, 6],
            Group::Strip => &[2, 4, 7],
            Group::Parkside => &[2, 4, 8],
            Group::Hilltop => &[4, 9],
            Group::Rails => &[1, 2, 4, 7],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Group::Docks => "The Docks",
            Group::Cannery => "Cannery Row",
            Group::OldTown => "Old Town",
            Group::Market => "Market Square",
            Group::Foundry => "Foundry District",
            Group::Strip => "Sunset Strip",
            Group::Parkside => "Parkside",
            Group::Hilltop => "Hilltop",
            Group::Rails => "Rail Lines",
        }
    }

    fn streets(self) -> &'static [&'static str] {
        match self {
            Group::Docks => &["Pier Nine", "Salt Wharf"],
            Group::Cannery => &["Cannery Row", "Net Loft", "Tide Street"],
            Group::OldTown => &["Chapel Lane", "Cobbler's Court", "Ferry Gate"],
            Group::Market => &[
                "Market Square",
                "Grain Exchange",
                "Butcher's Row",
                "Spice Arcade",
            ],
            Group::Foundry => &["Foundry Gate", "Ironworks Lane", "Furnace Street"],
            Group::Strip => &["Sunset Strip", "Neon Alley", "Marquee Row"],
            Group::Parkside => &["Parkside Terrace", "Elm Avenue", "Orchard Walk"],
            Group::Hilltop => &["Hilltop Manor", "Crown Heights"],
            Group::Rails => &["North Line", "Harbor Line", "Valley Line", "Express Line"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    Cash,
    Property {
        group: Group,
    },
    /// A deed for either of two districts, or any district when empty.
    Wild {
        groups: Vec<Group>,
    },
    /// Every rival pays the rent on one of your districts.
    RentDay,
    /// One rival pays double the rent on one of your districts.
    RentNotice,
    Takeover,
    LawyerUp,
    BackroomDeal,
    TradeUp,
    /// Takes the largest card in one rival's bank.
    RepoMan,
    Fundraiser,
    Renovation,
    Payday,
}

#[derive(Clone, Debug, Serialize)]
pub struct CardSpec {
    pub id: u8,
    pub kind: Kind,
    pub value: u8,
    pub title: String,
}

impl CardSpec {
    pub fn is_property(&self) -> bool {
        matches!(self.kind, Kind::Property { .. } | Kind::Wild { .. })
    }

    /// Districts a deed may sit in.
    pub fn groups(&self) -> Vec<Group> {
        match &self.kind {
            Kind::Property { group } => vec![*group],
            Kind::Wild { groups } if groups.is_empty() => GROUPS.to_vec(),
            Kind::Wild { groups } => groups.clone(),
            _ => Vec::new(),
        }
    }
}

/// Every card in the box, in a fixed order so ids mean the same everywhere.
pub fn catalog() -> &'static [CardSpec] {
    static CATALOG: OnceLock<Vec<CardSpec>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut cards = Vec::new();
        let mut push = |kind: Kind, value: u8, title: String| {
            cards.push(CardSpec {
                id: cards.len() as u8,
                kind,
                value,
                title,
            });
        };
        for (value, n) in [(1, 5), (2, 7), (3, 5), (5, 4)] {
            for _ in 0..n {
                push(Kind::Cash, value, format!("${value}"));
            }
        }
        for group in GROUPS {
            for street in group.streets() {
                push(Kind::Property { group }, group.value(), street.to_string());
            }
        }
        // Two-district deeds join neighbours on the map; a blank one goes anywhere.
        let wilds: [(&[Group], u8, usize); 6] = [
            (&[Group::Docks, Group::OldTown], 1, 1),
            (&[Group::OldTown, Group::Market], 2, 1),
            (&[Group::Foundry, Group::Rails], 2, 1),
            (&[Group::Strip, Group::Parkside], 3, 1),
            (&[Group::Strip, Group::Hilltop], 4, 1),
            (&[], 0, 5),
        ];
        for (groups, value, n) in wilds {
            for _ in 0..n {
                let title = if groups.is_empty() {
                    "Blank Deed".to_string()
                } else {
                    format!("Deed: {} or {}", groups[0].title(), groups[1].title())
                };
                push(
                    Kind::Wild {
                        groups: groups.to_vec(),
                    },
                    value,
                    title,
                );
            }
        }
        let actions: [(Kind, u8, usize, &str); 10] = [
            (Kind::RentDay, 1, 5, "Rent Day"),
            (Kind::RentNotice, 2, 3, "Rent Notice"),
            (Kind::Takeover, 5, 2, "Hostile Takeover"),
            (Kind::LawyerUp, 3, 4, "Lawyer Up"),
            (Kind::BackroomDeal, 3, 3, "Backroom Deal"),
            (Kind::TradeUp, 2, 2, "Trade Up"),
            (Kind::RepoMan, 3, 3, "Repo Man"),
            (Kind::Fundraiser, 2, 3, "Fundraiser"),
            (Kind::Renovation, 2, 4, "Renovation"),
            (Kind::Payday, 1, 7, "Payday"),
        ];
        for (kind, value, n, title) in actions {
            for _ in 0..n {
                push(kind.clone(), value, title.to_string());
            }
        }
        cards
    })
}

/// Plays a seat gets on a turn. Going first is worth most of a turn, so the
/// opening round ramps up: one play for the first seat, two for the second.
pub fn plays_for(seat: u8, round: u32) -> u8 {
    if round == 1 {
        (seat + 1).min(PLAYS_PER_TURN)
    } else {
        PLAYS_PER_TURN
    }
}

/// Cards a seat is dealt. The later half of the table moves after the rest
/// have already built, and starts one card up for it.
pub fn hand_at_start(seat: u8, players: usize) -> usize {
    HAND_AT_START + usize::from(seat as usize >= players.div_ceil(2))
}

/// What a Fundraiser asks of one rival: more from those already ahead.
pub fn fundraiser_due(player: &Player) -> u32 {
    FUNDRAISER_BASE + player.complete_groups().len() as u32
}

pub fn card(id: u8) -> &'static CardSpec {
    &catalog()[id as usize]
}

#[derive(Clone, Debug, Serialize)]
pub struct PropertySet {
    pub group: Group,
    pub cards: Vec<u8>,
    pub renovated: bool,
}

impl PropertySet {
    pub fn complete(&self) -> bool {
        self.cards.len() >= self.group.size()
    }

    pub fn rent(&self) -> u8 {
        let rents = self.group.rents();
        let base = rents[self.cards.len().clamp(1, rents.len()) - 1];
        base + u8::from(self.renovated) * RENOVATION_RENT
    }
}

#[derive(Clone, Debug)]
pub struct Player {
    pub seat: u8,
    pub hand: Vec<u8>,
    pub bank: Vec<u8>,
    pub sets: Vec<PropertySet>,
}

impl Player {
    pub fn bank_total(&self) -> u32 {
        self.bank.iter().map(|c| card(*c).value as u32).sum()
    }

    /// Everything that can settle a debt: the bank and every loose deed worth
    /// something. A full district is safe from debts, as it is from thieves.
    pub fn payable(&self) -> Vec<u8> {
        let mut cards = self.bank.clone();
        cards.extend(
            self.sets
                .iter()
                .filter(|s| !s.complete())
                .flat_map(|s| s.cards.iter().copied())
                .filter(|c| card(*c).value > 0),
        );
        cards
    }

    pub fn worth(&self) -> u32 {
        self.payable().iter().map(|c| card(*c).value as u32).sum()
    }

    pub fn complete_groups(&self) -> Vec<Group> {
        let mut groups: Vec<Group> = self
            .sets
            .iter()
            .filter(|s| s.complete())
            .map(|s| s.group)
            .collect();
        groups.sort_unstable();
        groups.dedup();
        groups
    }

    fn set_holding(&self, card_id: u8) -> Option<usize> {
        self.sets.iter().position(|s| s.cards.contains(&card_id))
    }

    fn take_from_sets(&mut self, card_id: u8) -> Option<u8> {
        let index = self.set_holding(card_id)?;
        let set = &mut self.sets[index];
        set.cards.retain(|c| *c != card_id);
        // A Renovation stays for as long as the district has a deed under it.
        if set.cards.is_empty() {
            self.sets.remove(index);
        }
        Some(card_id)
    }

    /// Adds a deed to the first set of that district with room, or opens one.
    fn place(&mut self, card_id: u8, group: Group) {
        if let Some(set) = self
            .sets
            .iter_mut()
            .find(|s| s.group == group && !s.complete())
        {
            set.cards.push(card_id);
            return;
        }
        self.sets.push(PropertySet {
            group,
            cards: vec![card_id],
            renovated: false,
        });
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    Charge {
        from: u8,
        to: u8,
        amount: u32,
        what: String,
    },
    Steal {
        from: u8,
        to: u8,
        card: u8,
    },
    Swap {
        from: u8,
        to: u8,
        take: u8,
        give: u8,
    },
    Takeover {
        from: u8,
        to: u8,
        group: Group,
    },
    /// The Repo Man takes the largest card in a bank.
    Seize {
        from: u8,
        to: u8,
    },
}

impl Effect {
    fn victim(&self) -> u8 {
        match self {
            Effect::Charge { from, .. }
            | Effect::Steal { from, .. }
            | Effect::Swap { from, .. }
            | Effect::Takeover { from, .. }
            | Effect::Seize { from, .. } => *from,
        }
    }

    fn actor(&self) -> u8 {
        match self {
            Effect::Charge { to, .. }
            | Effect::Steal { to, .. }
            | Effect::Swap { to, .. }
            | Effect::Takeover { to, .. }
            | Effect::Seize { to, .. } => *to,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Turn {
        seat: u8,
        plays_left: u8,
        left: f32,
    },
    /// `target` may Lawyer Up against `effect`; `cancelled` flips with each one.
    Respond {
        target: u8,
        effect: Effect,
        cancelled: bool,
        left: f32,
    },
    Pay {
        from: u8,
        to: u8,
        amount: u32,
        what: String,
        left: f32,
    },
    Discard {
        seat: u8,
        left: f32,
    },
    Over {
        winner: u8,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Bank {
        card: u8,
    },
    Place {
        card: u8,
        #[serde(default)]
        group: Option<Group>,
    },
    Move {
        card: u8,
        group: Group,
    },
    Payday {
        card: u8,
    },
    Rent {
        card: u8,
        group: Group,
        #[serde(default)]
        target: Option<u8>,
    },
    Repo {
        card: u8,
        target: u8,
    },
    Fundraiser {
        card: u8,
    },
    Backroom {
        card: u8,
        target: u8,
        take: u8,
    },
    Trade {
        card: u8,
        target: u8,
        take: u8,
        give: u8,
    },
    Takeover {
        card: u8,
        target: u8,
        group: Group,
    },
    Build {
        card: u8,
        group: Group,
    },
    EndTurn,
    Discard {
        cards: Vec<u8>,
    },
    Pay {
        cards: Vec<u8>,
    },
    Lawyer {
        card: u8,
    },
    Accept,
}

#[derive(Clone, Debug)]
pub struct Landlord {
    rng: StdRng,
    pub players: Vec<Player>,
    pub deck: Vec<u8>,
    pub discard: Vec<u8>,
    pub phase: Phase,
    /// Effects waiting their turn to be answered and applied.
    queue: VecDeque<Effect>,
    turn_seat: u8,
    plays_left: u8,
    pub round: u32,
    /// Times the discard pile has been shuffled back into the deck.
    pub reshuffles: u32,
    pub log: Vec<Value>,
}

impl Landlord {
    pub fn new(players: usize, seed: u64) -> Landlord {
        assert!((MIN_PLAYERS..=MAX_PLAYERS).contains(&players));
        let mut rng = StdRng::seed_from_u64(seed);
        let mut deck: Vec<u8> = catalog().iter().map(|c| c.id).collect();
        deck.shuffle(&mut rng);
        let seats = (0..players as u8)
            .map(|seat| Player {
                seat,
                hand: deck.drain(..hand_at_start(seat, players)).collect(),
                bank: Vec::new(),
                sets: Vec::new(),
            })
            .collect();
        let mut game = Landlord {
            rng,
            players: seats,
            deck,
            discard: Vec::new(),
            phase: Phase::Turn {
                seat: 0,
                plays_left: plays_for(0, 1),
                left: TURN_SECONDS,
            },
            queue: VecDeque::new(),
            turn_seat: 0,
            plays_left: plays_for(0, 1),
            round: 1,
            reshuffles: 0,
            log: Vec::new(),
        };
        game.draw_for_turn(0);
        game
    }

    pub fn winner(&self) -> Option<u8> {
        match self.phase {
            Phase::Over { winner } => Some(winner),
            _ => None,
        }
    }

    fn note(&mut self, event: Value) {
        self.log.push(event);
    }

    fn draw(&mut self, seat: u8, n: usize) {
        for _ in 0..n {
            if self.deck.is_empty() {
                let mut pile = std::mem::take(&mut self.discard);
                pile.shuffle(&mut self.rng);
                if !pile.is_empty() {
                    self.reshuffles += 1;
                }
                self.deck = pile;
            }
            let Some(card) = self.deck.pop() else { return };
            self.players[seat as usize].hand.push(card);
        }
    }

    fn draw_for_turn(&mut self, seat: u8) {
        let n = if self.players[seat as usize].hand.is_empty() {
            5
        } else {
            2
        };
        self.draw(seat, n);
        self.note(json!({"type": "turn", "seat": seat, "drew": n}));
    }

    fn turn(&self, seat: u8) -> Result<u8, String> {
        match self.phase {
            Phase::Turn {
                seat: current,
                plays_left,
                ..
            } if current == seat => Ok(plays_left),
            Phase::Turn { .. } => Err("It is not your turn.".into()),
            _ => Err("Not right now.".into()),
        }
    }

    fn hand_card(&self, seat: u8, card_id: u8) -> Result<&'static CardSpec, String> {
        if !self.players[seat as usize].hand.contains(&card_id) {
            return Err("That card is not in your hand.".into());
        }
        Ok(card(card_id))
    }

    fn other(&self, seat: u8, target: u8) -> Result<(), String> {
        if target == seat {
            return Err("Pick someone else.".into());
        }
        if self.players.get(target as usize).is_none() {
            return Err("There is no such player.".into());
        }
        Ok(())
    }

    fn spend(&mut self, seat: u8, card_id: u8, plays: u8) -> Result<(), String> {
        let left = self.turn(seat)?;
        if left < plays {
            return Err("You have no plays left this turn.".into());
        }
        self.players[seat as usize].hand.retain(|c| *c != card_id);
        self.plays_left = left - plays;
        self.phase = Phase::Turn {
            seat,
            plays_left: self.plays_left,
            left: TURN_SECONDS,
        };
        Ok(())
    }

    pub fn act(&mut self, seat: u8, action: Action) -> Result<(), String> {
        if self.players.get(seat as usize).is_none() {
            return Err("There is no such seat.".into());
        }
        match action {
            Action::Bank { card: id } => {
                self.turn(seat)?;
                let spec = self.hand_card(seat, id)?;
                if spec.is_property() {
                    return Err("Deeds go on the table, not in the bank.".into());
                }
                self.spend(seat, id, 1)?;
                self.players[seat as usize].bank.push(id);
                self.note(json!({"type": "bank", "seat": seat, "card": id}));
            }
            Action::Place { card: id, group } => {
                self.turn(seat)?;
                let spec = self.hand_card(seat, id)?;
                if !spec.is_property() {
                    return Err("Only deeds go on the table.".into());
                }
                let choices = spec.groups();
                let group = match group {
                    Some(g) if choices.contains(&g) => g,
                    None if choices.len() == 1 => choices[0],
                    _ => return Err("Pick a district that deed belongs to.".into()),
                };
                self.spend(seat, id, 1)?;
                self.players[seat as usize].place(id, group);
                self.note(json!({"type": "place", "seat": seat, "card": id, "group": group}));
            }
            Action::Move { card: id, group } => {
                self.turn(seat)?;
                let spec = card(id);
                if !matches!(spec.kind, Kind::Wild { .. }) || !spec.groups().contains(&group) {
                    return Err("Only a deed for that district can move there.".into());
                }
                let player = &mut self.players[seat as usize];
                player
                    .take_from_sets(id)
                    .ok_or("That deed is not on your table.")?;
                player.place(id, group);
                self.note(json!({"type": "move", "seat": seat, "card": id, "group": group}));
            }
            Action::Payday { card: id } => {
                self.turn(seat)?;
                if card(id).kind != Kind::Payday {
                    return Err("That is not a Payday card.".into());
                }
                self.hand_card(seat, id)?;
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.draw(seat, 2);
                self.note(json!({"type": "payday", "seat": seat}));
            }
            Action::Rent {
                card: id,
                group,
                target,
            } => {
                self.turn(seat)?;
                let spec = self.hand_card(seat, id)?;
                let everyone = match spec.kind {
                    Kind::RentDay => true,
                    Kind::RentNotice => false,
                    _ => return Err("That is not a rent card.".into()),
                };
                let set_rent = self.players[seat as usize]
                    .sets
                    .iter()
                    .filter(|s| s.group == group)
                    .map(|s| s.rent())
                    .max()
                    .ok_or("You hold nothing in that district.")?;
                if !everyone {
                    let t = target.ok_or("Pick who pays.")?;
                    self.other(seat, t)?;
                }
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                // A notice is served on one rival, for double.
                let amount = set_rent as u32 * if everyone { 1 } else { 2 };
                self.note(json!({"type": "rent", "seat": seat, "card": id, "group": group, "amount": amount, "everyone": everyone, "target": target.filter(|_| !everyone)}));
                let what = format!("rent for {}", group.title());
                if everyone {
                    for p in 0..self.players.len() as u8 {
                        if p != seat {
                            self.queue.push_back(Effect::Charge {
                                from: p,
                                to: seat,
                                amount,
                                what: what.clone(),
                            });
                        }
                    }
                } else {
                    self.queue.push_back(Effect::Charge {
                        from: target.unwrap(),
                        to: seat,
                        amount,
                        what: format!("double {what}"),
                    });
                }
                self.resolve();
            }
            Action::Repo { card: id, target } => {
                self.turn(seat)?;
                if card(id).kind != Kind::RepoMan {
                    return Err("That is not a Repo Man.".into());
                }
                self.hand_card(seat, id)?;
                self.other(seat, target)?;
                if self.players[target as usize].bank.is_empty() {
                    return Err("They have nothing in the bank to take.".into());
                }
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.note(json!({"type": "repo", "seat": seat, "target": target}));
                self.queue.push_back(Effect::Seize {
                    from: target,
                    to: seat,
                });
                self.resolve();
            }

            Action::Fundraiser { card: id } => {
                self.turn(seat)?;
                if card(id).kind != Kind::Fundraiser {
                    return Err("That is not a Fundraiser.".into());
                }
                self.hand_card(seat, id)?;
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.note(json!({"type": "fundraiser", "seat": seat}));
                for p in 0..self.players.len() as u8 {
                    if p != seat {
                        self.queue.push_back(Effect::Charge {
                            from: p,
                            to: seat,
                            amount: fundraiser_due(&self.players[p as usize]),
                            what: "the fundraiser".into(),
                        });
                    }
                }
                self.resolve();
            }
            Action::Backroom {
                card: id,
                target,
                take,
            } => {
                self.turn(seat)?;
                if card(id).kind != Kind::BackroomDeal {
                    return Err("That is not a Backroom Deal.".into());
                }
                self.hand_card(seat, id)?;
                self.other(seat, target)?;
                self.stealable(target, take)?;
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.note(
                    json!({"type": "backroom", "seat": seat, "target": target, "card": take}),
                );
                self.queue.push_back(Effect::Steal {
                    from: target,
                    to: seat,
                    card: take,
                });
                self.resolve();
            }
            Action::Trade {
                card: id,
                target,
                take,
                give,
            } => {
                self.turn(seat)?;
                if card(id).kind != Kind::TradeUp {
                    return Err("That is not a Trade Up.".into());
                }
                self.hand_card(seat, id)?;
                self.other(seat, target)?;
                self.stealable(target, take)?;
                if self.players[seat as usize].set_holding(give).is_none() {
                    return Err("That deed is not on your table.".into());
                }
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.note(json!({"type": "trade", "seat": seat, "target": target, "take": take, "give": give}));
                self.queue.push_back(Effect::Swap {
                    from: target,
                    to: seat,
                    take,
                    give,
                });
                self.resolve();
            }
            Action::Takeover {
                card: id,
                target,
                group,
            } => {
                self.turn(seat)?;
                if card(id).kind != Kind::Takeover {
                    return Err("That is not a Hostile Takeover.".into());
                }
                self.hand_card(seat, id)?;
                self.other(seat, target)?;
                if !self.players[target as usize]
                    .sets
                    .iter()
                    .any(|s| s.group == group && s.complete())
                {
                    return Err("They have no complete district there.".into());
                }
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.note(
                    json!({"type": "takeover", "seat": seat, "target": target, "group": group}),
                );
                self.queue.push_back(Effect::Takeover {
                    from: target,
                    to: seat,
                    group,
                });
                self.resolve();
            }
            Action::Build { card: id, group } => {
                self.turn(seat)?;
                if card(id).kind != Kind::Renovation {
                    return Err("That is not something you can build.".into());
                }
                self.hand_card(seat, id)?;
                let sets = &self.players[seat as usize].sets;
                if !sets.iter().any(|s| s.group == group) {
                    return Err("Build in a district you hold a deed in.".into());
                }
                // The fullest set there that has none yet.
                let set = (0..sets.len())
                    .filter(|i| sets[*i].group == group && !sets[*i].renovated)
                    .max_by_key(|i| sets[*i].cards.len())
                    .ok_or("That district already has a Renovation.")?;
                self.spend(seat, id, 1)?;
                self.discard.push(id);
                self.players[seat as usize].sets[set].renovated = true;
                self.note(json!({"type": "build", "seat": seat, "group": group}));
            }

            Action::EndTurn => {
                self.turn(seat)?;
                self.finish_turn();
            }
            Action::Discard { cards } => {
                let Phase::Discard { seat: who, .. } = self.phase else {
                    return Err("Not right now.".into());
                };
                if who != seat {
                    return Err("It is not your discard.".into());
                }
                let hand = &self.players[seat as usize].hand;
                let over = hand.len().saturating_sub(HAND_LIMIT);
                if cards.len() != over || !cards.iter().all(|c| hand.contains(c)) {
                    return Err(format!("Discard exactly {over} cards from your hand."));
                }
                self.players[seat as usize]
                    .hand
                    .retain(|c| !cards.contains(c));
                self.note(json!({"type": "discarded", "seat": seat, "count": cards.len()}));
                self.discard.extend(cards);
                self.next_turn();
            }
            Action::Pay { cards } => {
                let Phase::Pay {
                    from, to, amount, ..
                } = self.phase.clone()
                else {
                    return Err("Not right now.".into());
                };
                if from != seat {
                    return Err("It is not your debt.".into());
                }
                let payable = self.players[seat as usize].payable();
                if !cards.iter().all(|c| payable.contains(c))
                    || cards
                        .iter()
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        != cards.len()
                {
                    return Err("Pay with cards from your bank or your table.".into());
                }
                let total: u32 = cards.iter().map(|c| card(*c).value as u32).sum();
                let everything = cards.len() == payable.len();
                if total < amount && !everything {
                    return Err(format!("That comes to ${total}; the debt is ${amount}."));
                }
                self.transfer(from, to, &cards);
                self.note(json!({"type": "paid", "from": from, "to": to, "amount": total, "cards": cards}));
                self.after_effect();
            }
            Action::Lawyer { card: id } => {
                let Phase::Respond {
                    target,
                    effect,
                    cancelled,
                    ..
                } = self.phase.clone()
                else {
                    return Err("Not right now.".into());
                };
                if target != seat {
                    return Err("It is not your call.".into());
                }
                if card(id).kind != Kind::LawyerUp
                    || !self.players[seat as usize].hand.contains(&id)
                {
                    return Err("That is not a Lawyer Up in your hand.".into());
                }
                self.players[seat as usize].hand.retain(|c| *c != id);
                self.discard.push(id);
                self.note(json!({"type": "lawyer", "seat": seat}));
                let next = if seat == effect.victim() {
                    effect.actor()
                } else {
                    effect.victim()
                };
                if self.players[next as usize]
                    .hand
                    .iter()
                    .any(|c| card(*c).kind == Kind::LawyerUp)
                {
                    self.phase = Phase::Respond {
                        target: next,
                        effect,
                        cancelled: !cancelled,
                        left: RESPOND_SECONDS,
                    };
                } else {
                    self.settle_response(effect, !cancelled);
                }
            }
            Action::Accept => {
                let Phase::Respond {
                    target,
                    effect,
                    cancelled,
                    ..
                } = self.phase.clone()
                else {
                    return Err("Not right now.".into());
                };
                if target != seat {
                    return Err("It is not your call.".into());
                }
                self.settle_response(effect, cancelled);
            }
        }
        self.check_win();
        Ok(())
    }

    fn stealable(&self, target: u8, take: u8) -> Result<(), String> {
        let owner = &self.players[target as usize];
        let index = owner
            .set_holding(take)
            .ok_or("They do not hold that deed.")?;
        if owner.sets[index].complete() {
            return Err("A complete district can only be taken whole.".into());
        }
        Ok(())
    }

    /// Answers the first queued effect: the victim may lawyer up, or it lands.
    fn resolve(&mut self) {
        let Some(effect) = self.queue.pop_front() else {
            self.phase = Phase::Turn {
                seat: self.turn_seat,
                plays_left: self.plays_left,
                left: TURN_SECONDS,
            };
            return;
        };
        let victim = effect.victim();
        if self.players[victim as usize]
            .hand
            .iter()
            .any(|c| card(*c).kind == Kind::LawyerUp)
        {
            self.phase = Phase::Respond {
                target: victim,
                effect,
                cancelled: false,
                left: RESPOND_SECONDS,
            };
        } else {
            self.apply(effect);
        }
    }

    fn settle_response(&mut self, effect: Effect, cancelled: bool) {
        if cancelled {
            self.note(json!({"type": "blocked", "effect": effect}));
            self.after_effect();
        } else {
            self.apply(effect);
        }
    }

    fn apply(&mut self, effect: Effect) {
        match effect {
            Effect::Charge {
                from,
                to,
                amount,
                what,
            } => {
                let debtor = &self.players[from as usize];
                if debtor.worth() == 0 {
                    self.note(json!({"type": "broke", "seat": from}));
                    self.after_effect();
                } else if debtor.worth() <= amount {
                    let everything = debtor.payable();
                    self.transfer(from, to, &everything);
                    self.note(json!({
                        "type": "paid", "from": from, "to": to, "cards": everything, "everything": true,
                        "amount": everything.iter().map(|c| card(*c).value as u32).sum::<u32>(),
                    }));
                    self.after_effect();
                } else {
                    self.note(json!({"type": "owes", "from": from, "to": to, "amount": amount, "what": what}));
                    self.phase = Phase::Pay {
                        from,
                        to,
                        amount,
                        what,
                        left: PAY_SECONDS,
                    };
                }
            }
            Effect::Steal { from, to, card: id } => {
                if let Some(index) = self.players[from as usize].set_holding(id) {
                    let group = self.players[from as usize].sets[index].group;
                    self.players[from as usize].take_from_sets(id);
                    self.players[to as usize].place(id, group);
                    self.draw(from, 1);
                    self.note(
                        json!({"type": "stolen", "from": from, "to": to, "card": id, "drew": 1}),
                    );
                }
                self.after_effect();
            }
            Effect::Swap {
                from,
                to,
                take,
                give,
            } => {
                let a = self.players[from as usize]
                    .set_holding(take)
                    .map(|i| self.players[from as usize].sets[i].group);
                let b = self.players[to as usize]
                    .set_holding(give)
                    .map(|i| self.players[to as usize].sets[i].group);
                if let (Some(take_group), Some(give_group)) = (a, b) {
                    self.players[from as usize].take_from_sets(take);
                    self.players[to as usize].take_from_sets(give);
                    self.players[to as usize].place(take, take_group);
                    self.players[from as usize].place(give, give_group);
                    self.note(json!({"type": "swapped", "from": from, "to": to, "take": take, "give": give}));
                }
                self.after_effect();
            }
            Effect::Seize { from, to } => {
                let bank = &self.players[from as usize].bank;
                let best = (0..bank.len()).max_by_key(|i| card(bank[*i]).value);
                if let Some(index) = best {
                    let id = self.players[from as usize].bank.remove(index);
                    self.players[to as usize].bank.push(id);
                    self.note(json!({"type": "seized", "from": from, "to": to, "card": id}));
                }
                self.after_effect();
            }
            Effect::Takeover { from, to, group } => {
                if let Some(index) = self.players[from as usize]
                    .sets
                    .iter()
                    .position(|s| s.group == group && s.complete())
                {
                    let mut set = self.players[from as usize].sets.remove(index);
                    // The deeds change hands; what was built on them does not.
                    set.renovated = false;
                    self.players[to as usize].sets.push(set);
                    self.note(
                        json!({"type": "taken_over", "from": from, "to": to, "group": group}),
                    );
                }
                self.after_effect();
            }
        }
    }

    fn after_effect(&mut self) {
        if self.check_win() {
            return;
        }
        self.resolve();
    }

    fn transfer(&mut self, from: u8, to: u8, cards: &[u8]) {
        for id in cards {
            let spec = card(*id);
            let payer = &mut self.players[from as usize];
            if let Some(i) = payer.bank.iter().position(|c| c == id) {
                payer.bank.remove(i);
                self.players[to as usize].bank.push(*id);
            } else if let Some(index) = payer.set_holding(*id) {
                let group = payer.sets[index].group;
                payer.take_from_sets(*id);
                if spec.is_property() {
                    self.players[to as usize].place(*id, group);
                }
            }
        }
    }

    fn check_win(&mut self) -> bool {
        if matches!(self.phase, Phase::Over { .. }) {
            return true;
        }
        let winner = self
            .players
            .iter()
            .find(|p| p.complete_groups().len() >= SETS_TO_WIN)
            .map(|p| p.seat);
        if let Some(winner) = winner {
            self.note(json!({"type": "over", "winner": winner}));
            self.phase = Phase::Over { winner };
            return true;
        }
        false
    }

    fn finish_turn(&mut self) {
        let seat = self.turn_seat;
        if self.players[seat as usize].hand.len() > HAND_LIMIT {
            self.phase = Phase::Discard {
                seat,
                left: DISCARD_SECONDS,
            };
            return;
        }
        self.next_turn();
    }

    fn next_turn(&mut self) {
        if self.check_win() {
            return;
        }
        let n = self.players.len() as u8;
        let next = (self.turn_seat + 1) % n;
        if next == 0 {
            self.round += 1;
        }
        self.turn_seat = next;
        self.plays_left = plays_for(next, self.round);
        self.phase = Phase::Turn {
            seat: next,
            plays_left: self.plays_left,
            left: TURN_SECONDS,
        };
        self.draw_for_turn(next);
    }

    pub fn pending_actors(&self) -> Vec<u8> {
        match &self.phase {
            Phase::Turn { seat, .. } | Phase::Discard { seat, .. } => vec![*seat],
            Phase::Respond { target, .. } => vec![*target],
            Phase::Pay { from, .. } => vec![*from],
            Phase::Over { .. } => Vec::new(),
        }
    }

    pub fn tick(&mut self, dt: f32) {
        match &mut self.phase {
            Phase::Turn { left, .. }
            | Phase::Respond { left, .. }
            | Phase::Pay { left, .. }
            | Phase::Discard { left, .. } => {
                *left -= dt;
                if *left > 0.0 {
                    return;
                }
            }
            Phase::Over { .. } => return,
        }
        self.hurry();
    }

    /// Settles the current phase the way its clock would.
    pub fn hurry(&mut self) {
        match self.phase.clone() {
            Phase::Turn { .. } => self.finish_turn(),
            Phase::Respond {
                effect, cancelled, ..
            } => self.settle_response(effect, cancelled),
            Phase::Pay {
                from, to, amount, ..
            } => {
                let cards = self.cheapest_payment(from, to, amount);
                self.transfer(from, to, &cards);
                self.note(json!({
                    "type": "paid", "from": from, "to": to, "cards": cards,
                    "amount": cards.iter().map(|c| card(*c).value as u32).sum::<u32>(),
                }));
                self.after_effect();
            }
            Phase::Discard { seat, .. } => {
                let mut hand = self.players[seat as usize].hand.clone();
                hand.sort_by_key(|c| card(*c).value);
                let over = hand.len().saturating_sub(HAND_LIMIT);
                let cards: Vec<u8> = hand.into_iter().take(over).collect();
                self.players[seat as usize]
                    .hand
                    .retain(|c| !cards.contains(c));
                self.note(json!({"type": "discarded", "seat": seat, "count": cards.len()}));
                self.discard.extend(cards);
                self.next_turn();
            }
            Phase::Over { .. } => {}
        }
    }

    /// What a seat that ran out of time hands over: the bank cards that
    /// overpay least, and only when the bank falls short, the whole bank and
    /// then the cheapest loose deeds, keeping back the ones the creditor is
    /// collecting for as long as it can.
    fn cheapest_payment(&self, from: u8, to: u8, amount: u32) -> Vec<u8> {
        let player = &self.players[from as usize];
        let bank = &player.bank;
        if player.bank_total() >= amount {
            let mut best: Option<(u32, u32, u32)> = None;
            for mask in 1u32..(1 << bank.len().min(20)) {
                let total: u32 = (0..bank.len())
                    .filter(|i| mask >> i & 1 == 1)
                    .map(|i| card(bank[i]).value as u32)
                    .sum();
                if total < amount {
                    continue;
                }
                let key = (total, mask.count_ones(), mask);
                if best.is_none_or(|b| (key.0, key.1) < (b.0, b.1)) {
                    best = Some(key);
                }
            }
            if let Some((_, _, mask)) = best {
                return (0..bank.len())
                    .filter(|i| mask >> i & 1 == 1)
                    .map(|i| bank[i])
                    .collect();
            }
        }
        // Deeds the creditor is collecting go last among the loose ones.
        let collecting: Vec<Group> = self.players[to as usize]
            .sets
            .iter()
            .filter(|s| !s.complete())
            .map(|s| s.group)
            .collect();
        let mut deeds: Vec<(bool, u8, u8)> = player
            .sets
            .iter()
            .filter(|s| !s.complete())
            .flat_map(|s| {
                let helps = collecting.contains(&s.group);
                s.cards.iter().map(move |c| (helps, card(*c).value, *c))
            })
            .filter(|(_, value, _)| *value > 0)
            .collect();
        deeds.sort_unstable();
        let mut chosen = bank.clone();
        let mut total = player.bank_total();
        for (_, value, id) in deeds {
            if total >= amount {
                break;
            }
            total += value as u32;
            chosen.push(id);
        }
        chosen
    }

    /// A practice bot. It lays deeds, takes what its districts need, charges
    /// rent when that is worth a play, builds, and banks the rest.
    pub fn bot_act(&mut self) {
        match self.phase.clone() {
            Phase::Turn {
                seat, plays_left, ..
            } => {
                if plays_left == 0 || !self.bot_play(seat, plays_left) {
                    self.finish_turn();
                }
            }
            Phase::Respond {
                target,
                effect,
                cancelled,
                ..
            } => {
                let lawyer = self.players[target as usize]
                    .hand
                    .iter()
                    .copied()
                    .find(|c| card(*c).kind == Kind::LawyerUp);
                let worth_it = match &effect {
                    Effect::Takeover { .. } => true,
                    Effect::Charge { amount, .. } => *amount >= 4,
                    Effect::Steal { .. } | Effect::Swap { .. } => false,
                    Effect::Seize { from, .. } => self.players[*from as usize]
                        .bank
                        .iter()
                        .any(|c| card(*c).value >= 5),
                };
                match lawyer {
                    Some(id)
                        if worth_it && self.act(target, Action::Lawyer { card: id }).is_ok() => {}
                    _ => self.settle_response(effect, cancelled),
                }
            }
            _ => self.hurry(),
        }
    }

    /// One play for a bot's turn; false when it would rather stop.
    fn bot_play(&mut self, seat: u8, plays_left: u8) -> bool {
        let hand = self.players[seat as usize].hand.clone();
        let held = |kind: Kind| hand.iter().copied().find(|c| card(*c).kind == kind);
        let rivals: Vec<u8> = (0..self.players.len() as u8)
            .filter(|s| *s != seat)
            .collect();
        let building: Vec<Group> = self.players[seat as usize]
            .sets
            .iter()
            .filter(|s| !s.complete())
            .map(|s| s.group)
            .collect();
        let richest = rivals
            .iter()
            .copied()
            .filter(|r| self.players[*r as usize].worth() > 0)
            .max_by_key(|r| self.players[*r as usize].worth());
        // A rival deed that would join a district this bot has started.
        let wanted: Option<(u8, u8)> = rivals
            .iter()
            .flat_map(|r| {
                self.players[*r as usize]
                    .sets
                    .iter()
                    .filter(|s| !s.complete() && building.contains(&s.group))
                    .flat_map(move |s| s.cards.iter().map(move |c| (*r, *c)))
            })
            .next();

        if let Some(id) = held(Kind::Takeover) {
            let prize = rivals
                .iter()
                .flat_map(|r| {
                    self.players[*r as usize]
                        .sets
                        .iter()
                        .filter(|s| s.complete())
                        .map(move |s| (*r, s.group))
                })
                .max_by_key(|(_, group)| group.value());
            if let Some((target, group)) = prize {
                if self
                    .act(
                        seat,
                        Action::Takeover {
                            card: id,
                            target,
                            group,
                        },
                    )
                    .is_ok()
                {
                    return true;
                }
            }
        }
        if let Some(id) = hand.iter().copied().find(|c| card(*c).is_property()) {
            let me = &self.players[seat as usize];
            let group = card(id).groups().into_iter().max_by_key(|g| {
                let have = me
                    .sets
                    .iter()
                    .filter(|s| s.group == *g && !s.complete())
                    .map(|s| s.cards.len())
                    .max()
                    .unwrap_or(0);
                (have * 12 / g.size(), have)
            });
            if self.act(seat, Action::Place { card: id, group }).is_ok() {
                return true;
            }
        }
        if let (Some(id), Some((target, take))) = (held(Kind::BackroomDeal), wanted) {
            if self
                .act(
                    seat,
                    Action::Backroom {
                        card: id,
                        target,
                        take,
                    },
                )
                .is_ok()
            {
                return true;
            }
        }
        if let (Some(id), Some((target, take))) = (held(Kind::TradeUp), wanted) {
            let taken = self.players[target as usize]
                .set_holding(take)
                .map(|i| self.players[target as usize].sets[i].group);
            let spare = self.players[seat as usize]
                .sets
                .iter()
                .filter(|s| s.cards.len() == 1 && Some(s.group) != taken)
                .map(|s| s.cards[0])
                .next();
            if let Some(give) = spare {
                if self
                    .act(
                        seat,
                        Action::Trade {
                            card: id,
                            target,
                            take,
                            give,
                        },
                    )
                    .is_ok()
                {
                    return true;
                }
            }
        }
        if let Some(id) = held(Kind::Renovation) {
            let group = self.players[seat as usize]
                .sets
                .iter()
                .filter(|s| !s.renovated)
                .max_by_key(|s| (s.complete(), s.rent()))
                .map(|s| s.group);
            if let Some(group) = group {
                if self.act(seat, Action::Build { card: id, group }).is_ok() {
                    return true;
                }
            }
        }
        let dearest = self.players[seat as usize]
            .sets
            .iter()
            .max_by_key(|s| s.rent())
            .map(|s| (s.group, s.rent()));
        if let (Some((group, rent)), Some(rival)) = (dearest, richest) {
            let rent_card = held(Kind::RentNotice)
                .map(|id| (id, Some(rival)))
                .or_else(|| held(Kind::RentDay).map(|id| (id, None)));
            if let Some((id, target)) = rent_card.filter(|_| rent >= 2) {
                if self
                    .act(
                        seat,
                        Action::Rent {
                            card: id,
                            group,
                            target,
                        },
                    )
                    .is_ok()
                {
                    return true;
                }
            }
        }
        let top_card = |r: u8| {
            self.players[r as usize]
                .bank
                .iter()
                .map(|c| card(*c).value)
                .max()
                .unwrap_or(0)
        };
        let fattest = rivals
            .iter()
            .copied()
            .filter(|r| top_card(*r) > 0)
            .max_by_key(|r| top_card(*r));
        if let (Some(id), Some(target)) = (held(Kind::RepoMan), fattest) {
            if self.act(seat, Action::Repo { card: id, target }).is_ok() {
                return true;
            }
        }
        if let (Some(id), Some(_)) = (held(Kind::Fundraiser), richest) {
            if self.act(seat, Action::Fundraiser { card: id }).is_ok() {
                return true;
            }
        }

        if let Some(id) = held(Kind::Payday) {
            if self.act(seat, Action::Payday { card: id }).is_ok() {
                return true;
            }
        }
        let cash = hand
            .iter()
            .copied()
            .filter(|c| card(*c).kind == Kind::Cash)
            .max_by_key(|c| card(*c).value);
        if let Some(id) = cash {
            return self.act(seat, Action::Bank { card: id }).is_ok();
        }
        // Over the limit, a card it cannot use is worth more banked than discarded.
        if hand.len() > HAND_LIMIT {
            let spare = hand
                .iter()
                .copied()
                .filter(|c| !card(*c).is_property())
                .min_by_key(|c| (card(*c).kind == Kind::LawyerUp, card(*c).value));
            if let Some(id) = spare {
                return self.act(seat, Action::Bank { card: id }).is_ok();
            }
        }
        false
    }

    /// Dev stack only: `give` moves cards into this seat's hand from wherever
    /// they are, and `plays` resets how many plays its turn has left.
    pub fn rig(&mut self, seat: u8, setup: Value) -> Result<(), String> {
        let ids: Vec<u8> = setup
            .get("give")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        if ids.iter().any(|id| *id as usize >= catalog().len()) {
            return Err("There is no such card.".into());
        }
        for id in ids {
            for player in &mut self.players {
                player.hand.retain(|c| *c != id);
                player.bank.retain(|c| *c != id);
                if player.set_holding(id).is_some() {
                    player.take_from_sets(id);
                }
            }
            self.deck.retain(|c| *c != id);
            self.discard.retain(|c| *c != id);
            self.players[seat as usize].hand.push(id);
        }
        if let Some(plays) = setup.get("plays").and_then(Value::as_u64) {
            if let Phase::Turn { seat: current, .. } = self.phase {
                if current == seat {
                    self.plays_left = plays.min(PLAYS_PER_TURN as u64) as u8;
                    self.phase = Phase::Turn {
                        seat,
                        plays_left: self.plays_left,
                        left: TURN_SECONDS,
                    };
                }
            }
        }
        Ok(())
    }

    pub fn seconds_left(&self) -> f32 {
        match &self.phase {
            Phase::Turn { left, .. }
            | Phase::Respond { left, .. }
            | Phase::Pay { left, .. }
            | Phase::Discard { left, .. } => left.max(0.0),
            Phase::Over { .. } => 0.0,
        }
    }

    pub fn view_for(&self, viewer: Option<u8>) -> Value {
        let me = viewer.map(|s| &self.players[s as usize]);
        let players: Vec<Value> = self
            .players
            .iter()
            .map(|p| {
                let sets: Vec<Value> = p
                    .sets
                    .iter()
                    .map(|s| json!({"group": s.group, "cards": s.cards, "renovated": s.renovated, "complete": s.complete(), "rent": s.rent()}))
                    .collect();
                json!({
                    "seat": p.seat,
                    "hand_size": p.hand.len(),
                    "bank": p.bank,
                    "bank_total": p.bank_total(),
                    "sets": sets,
                    "complete": p.complete_groups().len(),
                })
            })
            .collect();
        let phase = match &self.phase {
            Phase::Turn {
                seat, plays_left, ..
            } => json!({"kind": "turn", "seat": seat, "plays_left": plays_left}),
            Phase::Respond {
                target,
                effect,
                cancelled,
                ..
            } => json!({
                "kind": "respond", "target": target, "effect": effect, "cancelled": cancelled,
                "can_lawyer": self.players[*target as usize].hand.iter().any(|c| card(*c).kind == Kind::LawyerUp),
            }),
            Phase::Pay {
                from,
                to,
                amount,
                what,
                ..
            } => json!({
                "kind": "pay", "from": from, "to": to, "amount": amount, "what": what,
                "options": if viewer == Some(*from) { Some(self.players[*from as usize].payable()) } else { None },
            }),
            Phase::Discard { seat, .. } => {
                json!({"kind": "discard", "seat": seat, "over": self.players[*seat as usize].hand.len().saturating_sub(HAND_LIMIT)})
            }
            Phase::Over { winner } => json!({"kind": "over", "winner": winner}),
        };
        json!({
            "players": players,
            "hand": me.map(|p| p.hand.clone()),
            "phase": phase,
            "seconds_left": self.seconds_left(),
            "seconds_total": match &self.phase {
                Phase::Turn { .. } => TURN_SECONDS,
                Phase::Respond { .. } => RESPOND_SECONDS,
                Phase::Pay { .. } => PAY_SECONDS,
                Phase::Discard { .. } => DISCARD_SECONDS,
                Phase::Over { .. } => 0.0,
            },
            "deck": self.deck.len(),
            "discard_top": self.discard.last(),
            "round": self.round,
            "queued": self.queue.len(),
            "log": self.log.iter().rev().take(LOG_SHOWN).cloned().collect::<Vec<_>>(),
            "log_total": self.log.len(),
        })
    }
}

impl crate::table::TableGame for Landlord {
    fn key(&self) -> &'static str {
        KEY
    }

    fn act(&mut self, seat: u8, action: Value) -> Result<(), String> {
        let action: Action = serde_json::from_value(action)
            .map_err(|_| "That is not a move in this game.".to_string())?;
        Landlord::act(self, seat, action)
    }

    fn tick(&mut self, dt: f32) {
        Landlord::tick(self, dt)
    }

    fn hurry(&mut self) {
        Landlord::hurry(self)
    }

    fn bot_act(&mut self) {
        Landlord::bot_act(self)
    }

    fn rig(&mut self, seat: u8, setup: Value) -> Result<(), String> {
        Landlord::rig(self, seat, setup)
    }

    fn pending_actors(&self) -> Vec<u8> {
        Landlord::pending_actors(self)
    }

    fn view_for(&self, seat: Option<u8>) -> Value {
        Landlord::view_for(self, seat)
    }

    fn log_len(&self) -> usize {
        self.log.len()
    }

    fn winners(&self) -> Option<Vec<u8>> {
        self.winner().map(|w| vec![w])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_of(kind: &Kind) -> u8 {
        catalog().iter().find(|c| &c.kind == kind).unwrap().id
    }

    fn ids_of(kind: &Kind) -> Vec<u8> {
        catalog()
            .iter()
            .filter(|c| &c.kind == kind)
            .map(|c| c.id)
            .collect()
    }

    fn street(group: Group, n: usize) -> u8 {
        ids_of(&Kind::Property { group })[n]
    }

    fn give(g: &mut Landlord, seat: u8, id: u8) {
        g.rig(seat, json!({"give": [id]})).unwrap();
    }

    fn lay(g: &mut Landlord, seat: u8, group: Group, n: usize) {
        for i in 0..n {
            let id = street(group, i);
            give(g, seat, id);
            g.players[seat as usize].hand.retain(|c| *c != id);
            g.players[seat as usize].place(id, group);
        }
    }

    fn bank(g: &mut Landlord, seat: u8, values: &[u8]) -> Vec<u8> {
        let mut used = Vec::new();
        for value in values {
            let id = ids_of(&Kind::Cash)
                .into_iter()
                .find(|c| card(*c).value == *value && !g.players.iter().any(|p| p.bank.contains(c)))
                .unwrap();
            give(g, seat, id);
            g.players[seat as usize].hand.retain(|c| *c != id);
            g.players[seat as usize].bank.push(id);
            used.push(id);
        }
        used
    }

    fn no_lawyers(g: &mut Landlord) {
        for p in &mut g.players {
            p.hand.retain(|c| card(*c).kind != Kind::LawyerUp);
        }
    }

    fn plays(g: &mut Landlord, seat: u8) {
        g.rig(seat, json!({"plays": 3})).unwrap();
    }

    /// The browser draws cards from a JSON copy of the catalog; keep it exact.
    #[test]
    fn the_browser_catalog_matches() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../canvases/src/party/landlord/catalog.json"
        );
        let expected = serde_json::to_string_pretty(catalog()).unwrap() + "\n";
        if std::env::var("UPDATE_CATALOG").is_ok() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &expected).unwrap();
        }
        let on_disk = std::fs::read_to_string(path).unwrap_or_default();
        assert_eq!(
            on_disk, expected,
            "run UPDATE_CATALOG=1 cargo test -p party the_browser_catalog_matches"
        );
    }

    #[test]
    fn the_box_holds_landlords_own_cards() {
        let cards = catalog();
        let count = |kind: Kind| cards.iter().filter(|c| c.kind == kind).count();
        assert_eq!(cards.len(), 94);
        assert_eq!(count(Kind::Cash), 21);
        assert!(
            cards
                .iter()
                .filter(|c| c.kind == Kind::Cash)
                .all(|c| [1, 2, 3, 5].contains(&c.value))
        );
        assert_eq!(
            cards
                .iter()
                .filter(|c| matches!(c.kind, Kind::Property { .. }))
                .count(),
            27
        );
        assert_eq!(GROUPS.iter().map(|g| g.size()).sum::<usize>(), 27);
        assert_eq!(
            cards
                .iter()
                .filter(|c| matches!(c.kind, Kind::Wild { .. }))
                .count(),
            10
        );
        assert_eq!(count(Kind::RentDay) + count(Kind::RentNotice), 8);
        assert_eq!(count(Kind::LawyerUp), 4);
        assert_eq!(count(Kind::Payday), 7);
        for group in GROUPS {
            assert_eq!(
                group.rents().len(),
                group.size(),
                "{group:?} has a rent for every deed"
            );
        }
        for (i, c) in cards.iter().enumerate() {
            assert_eq!(c.id as usize, i);
        }
    }

    #[test]
    fn a_turn_draws_two_and_the_opening_round_ramps_up_the_plays() {
        let mut g = Landlord::new(3, 1);
        assert_eq!(g.players[0].hand.len(), HAND_AT_START + 2);
        assert_eq!(g.players[1].hand.len(), HAND_AT_START);
        assert!(matches!(
            g.phase,
            Phase::Turn {
                seat: 0,
                plays_left: 1,
                ..
            }
        ));
        let cash = ids_of(&Kind::Cash);
        for id in &cash[..2] {
            give(&mut g, 0, *id);
        }
        g.act(0, Action::Bank { card: cash[0] }).unwrap();
        assert!(g.act(0, Action::Bank { card: cash[1] }).is_err());
        assert!(g.act(1, Action::EndTurn).is_err());
        let before = g.players[1].hand.len();
        g.act(0, Action::EndTurn).unwrap();
        if matches!(g.phase, Phase::Discard { .. }) {
            g.hurry();
        }
        assert!(matches!(
            g.phase,
            Phase::Turn {
                seat: 1,
                plays_left: 2,
                ..
            }
        ));
        assert_eq!(g.players[1].hand.len(), before + 2);
        for (seat, next) in [(1, 2), (2, 0)] {
            g.act(seat, Action::EndTurn).unwrap();
            if matches!(g.phase, Phase::Discard { .. }) {
                g.hurry();
            }
            assert!(
                matches!(g.phase, Phase::Turn { seat, plays_left: PLAYS_PER_TURN, .. } if seat == next)
            );
        }
        assert_eq!(
            hand_at_start(2, 3),
            HAND_AT_START + 1,
            "the last seat of three is dealt one more"
        );
        assert_eq!(hand_at_start(1, 2), HAND_AT_START + 1);
        assert_eq!(hand_at_start(1, 3), HAND_AT_START);
    }

    #[test]
    fn deeds_go_on_the_table_and_wilds_pick_a_district() {
        let mut g = Landlord::new(2, 2);
        plays(&mut g, 0);
        let deed = street(Group::Docks, 0);
        give(&mut g, 0, deed);
        assert!(g.act(0, Action::Bank { card: deed }).is_err());
        g.act(
            0,
            Action::Place {
                card: deed,
                group: None,
            },
        )
        .unwrap();
        assert_eq!(g.players[0].sets[0].group, Group::Docks);
        let wild = id_of(&Kind::Wild {
            groups: vec![Group::Docks, Group::OldTown],
        });
        give(&mut g, 0, wild);
        assert!(
            g.act(
                0,
                Action::Place {
                    card: wild,
                    group: Some(Group::Hilltop)
                }
            )
            .is_err()
        );
        g.act(
            0,
            Action::Place {
                card: wild,
                group: Some(Group::Docks),
            },
        )
        .unwrap();
        assert!(g.players[0].sets[0].complete());
        g.act(
            0,
            Action::Move {
                card: wild,
                group: Group::OldTown,
            },
        )
        .unwrap();
        assert!(!g.players[0].sets[0].complete());
        assert_eq!(g.players[0].sets.len(), 2);
    }

    #[test]
    fn rent_day_charges_everyone_and_a_rent_notice_doubles_for_one() {
        let mut g = Landlord::new(3, 3);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        lay(&mut g, 0, Group::Hilltop, 2);
        bank(&mut g, 1, &[5, 3, 2]);
        bank(&mut g, 2, &[5, 5, 3, 3, 2]);
        let day = id_of(&Kind::RentDay);
        let notice = id_of(&Kind::RentNotice);
        give(&mut g, 0, day);
        give(&mut g, 0, notice);
        assert!(
            g.act(
                0,
                Action::Rent {
                    card: day,
                    group: Group::Docks,
                    target: None
                }
            )
            .is_err()
        );
        g.act(
            0,
            Action::Rent {
                card: day,
                group: Group::Hilltop,
                target: None,
            },
        )
        .unwrap();
        assert!(matches!(
            g.phase,
            Phase::Pay {
                from: 1,
                to: 0,
                amount: 9,
                ..
            }
        ));
        g.hurry();
        assert!(matches!(
            g.phase,
            Phase::Pay {
                from: 2,
                to: 0,
                amount: 9,
                ..
            }
        ));
        g.hurry();
        assert_eq!(g.players[0].bank_total(), 20);
        assert!(
            g.act(
                0,
                Action::Rent {
                    card: notice,
                    group: Group::Hilltop,
                    target: None
                }
            )
            .is_err()
        );
        g.act(
            0,
            Action::Rent {
                card: notice,
                group: Group::Hilltop,
                target: Some(2),
            },
        )
        .unwrap();
        // Seat 2 has $8 left against a double rent of $18, so it all goes.
        assert_eq!(g.players[2].bank_total(), 0);
        assert_eq!(g.players[0].bank_total(), 28);
    }

    #[test]
    fn a_broke_player_pays_with_deeds() {
        let mut g = Landlord::new(2, 4);
        plays(&mut g, 0);
        lay(&mut g, 0, Group::Hilltop, 2);
        g.players[1].hand.clear();
        lay(&mut g, 1, Group::Docks, 1);
        let day = id_of(&Kind::RentDay);
        give(&mut g, 0, day);
        g.act(
            0,
            Action::Rent {
                card: day,
                group: Group::Hilltop,
                target: None,
            },
        )
        .unwrap();
        assert!(matches!(g.phase, Phase::Turn { .. }));
        assert!(g.players[1].sets.is_empty());
        assert_eq!(
            g.players[0]
                .sets
                .iter()
                .filter(|s| s.group == Group::Docks)
                .count(),
            1
        );
    }

    #[test]
    fn lawyer_up_blocks_and_can_be_countered() {
        let lawyers = ids_of(&Kind::LawyerUp);
        let fund = id_of(&Kind::Fundraiser);
        let mut g = Landlord::new(2, 5);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        give(&mut g, 1, lawyers[0]);
        give(&mut g, 0, lawyers[1]);
        give(&mut g, 0, fund);
        let one = bank(&mut g, 1, &[1])[0];
        g.act(0, Action::Fundraiser { card: fund }).unwrap();
        assert!(matches!(
            g.phase,
            Phase::Respond {
                target: 1,
                cancelled: false,
                ..
            }
        ));
        assert!(g.act(0, Action::Accept).is_err());
        g.act(1, Action::Lawyer { card: lawyers[0] }).unwrap();
        assert!(matches!(
            g.phase,
            Phase::Respond {
                target: 0,
                cancelled: true,
                ..
            }
        ));
        g.act(0, Action::Lawyer { card: lawyers[1] }).unwrap();
        assert!(
            g.players[0].bank.contains(&one),
            "the counter made the charge land"
        );

        let mut g = Landlord::new(2, 6);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        give(&mut g, 1, lawyers[0]);
        give(&mut g, 0, fund);
        let one = bank(&mut g, 1, &[1])[0];
        g.act(0, Action::Fundraiser { card: fund }).unwrap();
        g.act(1, Action::Lawyer { card: lawyers[0] }).unwrap();
        assert!(matches!(g.phase, Phase::Turn { seat: 0, .. }));
        assert!(!g.players[0].bank.contains(&one));
    }

    #[test]
    fn a_takeover_takes_the_deeds_but_not_the_renovation_and_three_districts_win() {
        let mut g = Landlord::new(2, 7);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        lay(&mut g, 0, Group::Docks, 2);
        lay(&mut g, 0, Group::Cannery, 3);
        lay(&mut g, 1, Group::Hilltop, 2);
        g.players[1].sets[0].renovated = true;
        let takeover = id_of(&Kind::Takeover);
        give(&mut g, 0, takeover);
        assert!(
            g.act(
                0,
                Action::Takeover {
                    card: takeover,
                    target: 1,
                    group: Group::Docks
                }
            )
            .is_err()
        );
        g.act(
            0,
            Action::Takeover {
                card: takeover,
                target: 1,
                group: Group::Hilltop,
            },
        )
        .unwrap();
        assert_eq!(g.winner(), Some(0));
        let taken = g.players[0]
            .sets
            .iter()
            .find(|s| s.group == Group::Hilltop)
            .unwrap();
        assert!(!taken.renovated);
        assert_eq!(taken.rent(), 9);
    }

    #[test]
    fn a_renovation_goes_on_any_district_once_and_stays_while_a_deed_does() {
        let mut g = Landlord::new(2, 8);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        lay(&mut g, 1, Group::Foundry, 3);
        lay(&mut g, 1, Group::Cannery, 1);
        let deal = id_of(&Kind::BackroomDeal);
        give(&mut g, 0, deal);
        assert!(
            g.act(
                0,
                Action::Backroom {
                    card: deal,
                    target: 1,
                    take: street(Group::Foundry, 0)
                }
            )
            .is_err()
        );
        let before = g.players[1].hand.len();
        g.act(
            0,
            Action::Backroom {
                card: deal,
                target: 1,
                take: street(Group::Cannery, 0),
            },
        )
        .unwrap();
        assert_eq!(
            g.players[1].hand.len(),
            before + 1,
            "the rival draws a card as their cut"
        );
        let renos = ids_of(&Kind::Renovation);
        give(&mut g, 0, renos[0]);
        give(&mut g, 0, renos[1]);
        assert!(
            g.act(
                0,
                Action::Build {
                    card: renos[0],
                    group: Group::Strip
                }
            )
            .is_err()
        );
        g.act(
            0,
            Action::Build {
                card: renos[0],
                group: Group::Cannery,
            },
        )
        .unwrap();
        assert_eq!(g.players[0].sets[0].rent(), 1 + RENOVATION_RENT);
        assert!(
            g.act(
                0,
                Action::Build {
                    card: renos[1],
                    group: Group::Cannery
                }
            )
            .is_err()
        );
        lay(&mut g, 0, Group::Cannery, 0);
        let second = street(Group::Cannery, 1);
        give(&mut g, 0, second);
        plays(&mut g, 0);
        g.act(
            0,
            Action::Place {
                card: second,
                group: None,
            },
        )
        .unwrap();
        g.players[0].take_from_sets(second);
        assert!(g.players[0].sets[0].renovated, "one deed is still under it");
    }

    #[test]
    fn the_repo_man_takes_the_largest_card_in_a_bank() {
        let mut g = Landlord::new(2, 20);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        let repos = ids_of(&Kind::RepoMan);
        give(&mut g, 0, repos[0]);
        assert!(
            g.act(
                0,
                Action::Repo {
                    card: repos[0],
                    target: 1
                }
            )
            .is_err(),
            "an empty bank has nothing to take"
        );
        let cash = bank(&mut g, 1, &[1, 5, 2]);
        g.act(
            0,
            Action::Repo {
                card: repos[0],
                target: 1,
            },
        )
        .unwrap();
        assert_eq!(g.players[0].bank, vec![cash[1]]);
        assert_eq!(g.players[1].bank_total(), 3);
        assert!(matches!(g.phase, Phase::Turn { seat: 0, .. }));

        let lawyer = id_of(&Kind::LawyerUp);
        give(&mut g, 1, lawyer);
        give(&mut g, 0, repos[1]);
        g.act(
            0,
            Action::Repo {
                card: repos[1],
                target: 1,
            },
        )
        .unwrap();
        assert!(matches!(g.phase, Phase::Respond { target: 1, .. }));
        g.act(1, Action::Lawyer { card: lawyer }).unwrap();
        assert_eq!(g.players[1].bank_total(), 3);
    }

    #[test]
    fn a_payment_left_to_the_clock_overpays_as_little_as_it_can() {
        let mut g = Landlord::new(2, 21);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        g.players[1].hand.clear();
        let cash = bank(&mut g, 1, &[5, 1, 1, 3]);
        lay(&mut g, 0, Group::Hilltop, 1);
        let day = id_of(&Kind::RentDay);
        give(&mut g, 0, day);
        g.act(
            0,
            Action::Rent {
                card: day,
                group: Group::Hilltop,
                target: None,
            },
        )
        .unwrap();
        assert_eq!(g.view_for(Some(1))["phase"]["what"], "rent for Hilltop");
        assert_eq!(g.view_for(Some(1))["seconds_total"], PAY_SECONDS as f64);
        g.hurry();
        assert!(g.players[1].bank.contains(&cash[0]), "the five stays");
        assert_eq!(g.players[1].bank_total(), 6, "1 + 3 covers the four");
        assert_eq!(g.players[0].bank_total(), 4);

        let mut g = Landlord::new(2, 22);
        plays(&mut g, 0);
        no_lawyers(&mut g);
        g.players[1].hand.clear();
        bank(&mut g, 1, &[1]);
        lay(&mut g, 1, Group::Hilltop, 2);
        lay(&mut g, 1, Group::Cannery, 1);
        lay(&mut g, 1, Group::Docks, 1);
        lay(&mut g, 0, Group::Cannery, 0);
        let mine = street(Group::Cannery, 2);
        give(&mut g, 0, mine);
        g.players[0].hand.retain(|c| *c != mine);
        g.players[0].place(mine, Group::Cannery);
        assert_eq!(
            g.players[1].worth(),
            3,
            "a full district is not something to pay with"
        );
        let fund = id_of(&Kind::Fundraiser);
        give(&mut g, 0, fund);
        g.act(0, Action::Fundraiser { card: fund }).unwrap();
        assert!(
            matches!(g.phase, Phase::Pay { amount: 2, .. }),
            "a dollar, and one more for the full Hilltop"
        );
        assert_eq!(
            g.view_for(Some(1))["phase"]["options"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        g.hurry();
        assert!(g.players[1].bank.is_empty());
        assert!(
            g.players[1]
                .sets
                .iter()
                .any(|s| s.group == Group::Hilltop && s.complete()),
            "the full district is safe"
        );
        assert!(
            g.players[1].sets.iter().any(|s| s.group == Group::Cannery),
            "the deed the creditor collects is kept back"
        );
        assert!(
            !g.players[1].sets.iter().any(|s| s.group == Group::Docks),
            "the other loose deed went"
        );
    }

    #[test]
    fn a_full_hand_must_discard_at_the_end_of_the_turn() {
        let mut g = Landlord::new(2, 9);
        for id in ids_of(&Kind::Cash) {
            if g.players[0].hand.len() < 10 {
                give(&mut g, 0, id);
            }
        }
        g.act(0, Action::EndTurn).unwrap();
        assert!(matches!(g.phase, Phase::Discard { seat: 0, .. }));
        let hand = g.players[0].hand.clone();
        assert!(
            g.act(
                0,
                Action::Discard {
                    cards: hand[..1].to_vec()
                }
            )
            .is_err()
        );
        g.act(
            0,
            Action::Discard {
                cards: hand[..3].to_vec(),
            },
        )
        .unwrap();
        assert_eq!(g.players[0].hand.len(), HAND_LIMIT);
        assert!(matches!(g.phase, Phase::Turn { seat: 1, .. }));
    }

    #[test]
    fn bots_play_whole_games_to_the_end_at_every_table_size() {
        for players in MIN_PLAYERS..=MAX_PLAYERS {
            for seed in 10..40 {
                let mut g = Landlord::new(players, seed);
                for _ in 0..6000 {
                    if g.winner().is_some() {
                        break;
                    }
                    g.bot_act();
                }
                assert!(
                    g.winner().is_some(),
                    "{players} players, seed {seed} stuck at round {} in {:?}",
                    g.round,
                    g.phase
                );
            }
        }
    }

    #[test]
    fn a_dev_rig_moves_cards_into_a_hand_and_resets_plays() {
        let mut g = Landlord::new(2, 12);
        let deed = street(Group::Docks, 0);
        give(&mut g, 1, deed);
        g.rig(0, json!({"give": [deed]})).unwrap();
        assert!(g.players[0].hand.contains(&deed) && !g.players[1].hand.contains(&deed));
        g.act(
            0,
            Action::Place {
                card: deed,
                group: None,
            },
        )
        .unwrap();
        g.rig(0, json!({"plays": 3})).unwrap();
        assert!(matches!(
            g.phase,
            Phase::Turn {
                seat: 0,
                plays_left: 3,
                ..
            }
        ));
        assert!(g.rig(0, json!({"give": [250]})).is_err());
    }

    #[test]
    fn views_keep_hands_private() {
        let g = Landlord::new(3, 11);
        let mine = g.view_for(Some(1));
        assert_eq!(mine["hand"].as_array().unwrap().len(), HAND_AT_START);
        assert!(g.view_for(None)["hand"].is_null());
        assert_eq!(mine["players"][0]["hand_size"], HAND_AT_START as u64 + 2);
    }
}
