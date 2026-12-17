//! What each player sees: the board for this table size, everyone's public
//! standing, and for themselves their hand, their hidden tickets with
//! progress, what every route would cost them, and where they would finish
//! if the game ended now. A rival's tickets stay hidden until the end.

use std::collections::HashSet;

use serde::Serialize;

use crate::ai;
use crate::game::{
    Action, AiLevel, Card, Game, GameLength, LAST_ROUND_CARS, LONGEST_LINE_BONUS, LogEntry,
    LostCause, MOST_TICKETS_BONUS, Payment, Stage, TurnPhase, UNUSED_RIGHTS_POINTS, WASHOUT_REPAIR,
};
use crate::logic::TracklinesState;
use crate::map::{self, CITIES, ROUTES, Ticket, TrackColor};

const LOG_LINES: usize = 20;

#[derive(Clone, Debug, Serialize)]
pub struct CityView {
    pub id: &'static str,
    pub name: &'static str,
    pub longitude: f32,
    pub latitude: f32,
    pub in_play: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct RouteView {
    pub id: u16,
    pub from: &'static str,
    pub to: &'static str,
    pub length: u8,
    pub color: TrackColor,
    pub twin: Option<u16>,
    pub owner: Option<String>,
    pub points: u16,
    pub in_play: bool,
    /// Who washed this unbuilt route out, if anyone.
    pub washed_by: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TicketReveal {
    pub from_name: &'static str,
    pub to_name: &'static str,
    pub points: u16,
    pub done: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlayerView {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
    pub is_ai: bool,
    pub level: AiLevel,
    pub is_host: bool,
    pub is_active: bool,
    /// The practice AI played this player's last turn; their clock runs short until they move.
    pub away: bool,
    /// Still choosing which opening tickets to keep.
    pub choosing: bool,
    pub seat: usize,
    pub cars: u8,
    pub hand_size: usize,
    /// How many tickets this player holds. Which, and whether they are joined, is theirs to know.
    pub tickets: usize,
    pub rights_left: u8,
    pub washouts_left: u8,
    pub rights: Vec<u16>,
    /// What everyone can see: route points during the game, the full score once it is over.
    pub score: i32,
    pub route_points: i32,
    pub ticket_points: i32,
    pub tickets_done: usize,
    pub tickets_failed: usize,
    pub bonus_points: i32,
    /// The parts of the bonus, set when the game ends.
    pub longest_bonus: i32,
    pub most_tickets_bonus: i32,
    pub rights_bonus: i32,
    pub longest: u32,
    pub claimed: Vec<u16>,
    /// Every ticket, shown to all once the game is over.
    pub revealed: Vec<TicketReveal>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HandCard {
    pub card: Card,
    pub count: usize,
}

/// What a route would take from this player: the ways they could pay to
/// build it or to run over it, or the reason they cannot, and whether they
/// could wash it out.
#[derive(Clone, Debug, Serialize)]
pub struct RouteOffer {
    pub route: u16,
    pub payments: Vec<Payment>,
    pub refusal: Option<String>,
    pub rights: Vec<Payment>,
    pub rights_refusal: Option<String>,
    pub can_wash: bool,
    pub wash_refusal: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TicketView {
    pub id: u16,
    pub from: String,
    pub from_name: &'static str,
    pub to: String,
    pub to_name: &'static str,
    pub points: u16,
    pub done: bool,
    /// Every route on the cheapest way still open, built or not.
    pub path: Vec<u16>,
    /// The routes on that way the player has yet to build.
    pub missing: Vec<u16>,
    /// Rival routes on that way, which would need running rights.
    pub rights: Vec<u16>,
    pub cars_needed: u32,
    /// Cars of that way shared with the player's other tickets, held or on offer.
    pub shared_cars: u32,
    /// The way left needs more cars than the player has.
    pub out_of_reach: bool,
    /// No way is left at all, even with running rights.
    pub blocked: bool,
    /// When and why this ticket could no longer be finished, in plain words.
    pub lost: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Suggestion {
    Build { route: u16 },
    BuyRights { route: u16 },
    Washout { route: u16 },
    TakeCard { slot: Option<usize> },
    TakeTickets,
    KeepTickets { keep: Vec<u16> },
}

#[derive(Clone, Debug, Serialize)]
pub struct Refusal {
    /// Goes up with every refusal, so the same words twice still show twice.
    pub seq: u64,
    pub text: String,
}

/// Where the player would finish if the game ended now.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Projection {
    pub routes: i32,
    pub tickets_joined: i32,
    pub tickets_open: i32,
    pub longest: i32,
    pub total: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct ViewerView {
    pub id: String,
    pub seated: bool,
    pub is_host: bool,
    pub is_active: bool,
    pub hand: Vec<HandCard>,
    pub tickets: Vec<TicketView>,
    pub ticket_offer: Vec<TicketView>,
    pub must_keep: usize,
    pub offers: Vec<RouteOffer>,
    /// Cards still to take this turn: two on a fresh turn, one after the first.
    pub cards_to_take: u8,
    /// Which face-up cards can be taken right now; a wild cannot be a second card.
    pub market_open: Vec<bool>,
    pub can_build: bool,
    pub can_take_tickets: bool,
    pub ticket_refusal: Option<String>,
    pub projection: Projection,
    pub suggestion: Option<Suggestion>,
    pub refusal: Option<Refusal>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LastRound {
    pub by: String,
    pub turns_left: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct LogLine {
    pub seq: usize,
    #[serde(flatten)]
    pub entry: LogEntry,
}

#[derive(Clone, Debug, Serialize)]
pub struct TracklinesView {
    pub stage: Stage,
    pub phase: TurnPhase,
    pub turn: u32,
    pub length: GameLength,
    pub ai_level: AiLevel,
    /// The table size the board is laid out for.
    pub seats: usize,
    /// The table size whose part of the map is in play: a full game plays one size up.
    pub region: usize,
    /// Cities west of this longitude are out of play at this table size.
    pub west_edge: f32,
    pub cars_per_player: u8,
    pub last_round_cars: u8,
    pub longest_line_bonus: i32,
    pub most_tickets_bonus: i32,
    pub unused_rights_points: i32,
    pub washout_repair: usize,
    pub host_id: Option<String>,
    pub active_player_id: Option<String>,
    pub last_round: Option<LastRound>,
    /// Seconds before the practice AI plays this turn for a player who has stepped away.
    pub turn_seconds_left: Option<u64>,
    pub players: Vec<PlayerView>,
    pub viewer: ViewerView,
    pub market: Vec<Card>,
    pub deck_count: usize,
    pub ticket_deck_count: usize,
    pub cities: Vec<CityView>,
    pub routes: Vec<RouteView>,
    pub winner_id: Option<String>,
    /// Who holds the longest line: the leaders so far, or at the end whoever took the bonus.
    pub longest_line: Vec<String>,
    pub log: Vec<LogLine>,
}

fn city_name(id: &str) -> &'static str {
    map::city(id).map(|c| c.name).unwrap_or("?")
}

fn player_name(g: &Game, id: &str, viewer: &str) -> String {
    if id == viewer {
        return "you".into();
    }
    g.player(id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "someone".into())
}

fn lost_words(g: &Game, player_id: &str, ticket: u16) -> Option<String> {
    let lost = g.lost(player_id, ticket)?;
    Some(match &lost.cause {
        LostCause::Closed { by, route } if !by.is_empty() => {
            let r = map::route_by_id(*route);
            let what = r
                .map(|r| format!("{} to {}", city_name(r.from), city_name(r.to)))
                .unwrap_or_else(|| "a route".into());
            let did = if g.owners.get(route) == Some(by) {
                "built"
            } else if g.washed.get(route) == Some(by) {
                "washed out"
            } else {
                "crossed"
            };
            format!(
                "No way left since turn {}, when {} {did} {what}. It stays in your hand and costs its points at the end.",
                lost.turn,
                player_name(g, by, player_id)
            )
        }
        LostCause::Closed { .. } => format!(
            "No way left since turn {}. It stays in your hand and costs its points at the end.",
            lost.turn
        ),
        LostCause::Cars { need, have } => format!(
            "Out of reach since turn {}: the cheapest way left needed {need} cars and you had {have}. It costs its points at the end.",
            lost.turn
        ),
    })
}

fn ticket_view(g: &Game, player_id: &str, t: &Ticket, others: &HashSet<u16>) -> TicketView {
    let done = g.ticket_done(player_id, t);
    let way = if done {
        None
    } else {
        g.way(player_id, &t.from, &t.to, None)
    };
    let blocked = !done && way.is_none();
    let way = way.unwrap_or_default();
    let cars = g.player(player_id).map(|p| p.cars as u32).unwrap_or(0);
    let missing: Vec<&map::Route> = way
        .routes
        .iter()
        .copied()
        .filter(|r| !g.owners.contains_key(&r.id))
        .collect();
    TicketView {
        id: t.id,
        from: t.from.clone(),
        from_name: city_name(&t.from),
        to: t.to.clone(),
        to_name: city_name(&t.to),
        points: t.points,
        done,
        path: way.routes.iter().map(|r| r.id).collect(),
        missing: missing.iter().map(|r| r.id).collect(),
        rights: way.rights.clone(),
        cars_needed: way.cars,
        shared_cars: missing
            .iter()
            .filter(|r| others.contains(&r.id))
            .map(|r| r.length as u32)
            .sum(),
        out_of_reach: !done && !blocked && way.cars > cars,
        blocked,
        lost: if done {
            None
        } else {
            lost_words(g, player_id, t.id)
        },
    }
}

/// Each ticket seen against the unbuilt track the others in the same list need.
fn ticket_views(g: &Game, player_id: &str, tickets: &[Ticket], also: &[Ticket]) -> Vec<TicketView> {
    let needs = |t: &Ticket| -> HashSet<u16> {
        g.way(player_id, &t.from, &t.to, None)
            .map(|way| {
                way.routes
                    .iter()
                    .filter(|r| !g.owners.contains_key(&r.id))
                    .map(|r| r.id)
                    .collect()
            })
            .unwrap_or_default()
    };
    tickets
        .iter()
        .map(|t| {
            let others: HashSet<u16> = tickets
                .iter()
                .chain(also)
                .filter(|o| o.id != t.id && !g.ticket_done(player_id, o))
                .flat_map(needs)
                .collect();
            ticket_view(g, player_id, t, &others)
        })
        .collect()
}

fn suggestion(g: &Game, player_id: &str) -> Option<Suggestion> {
    Some(match ai::next_action(g, player_id)? {
        Action::ClaimRoute { route, .. } => Suggestion::Build { route },
        Action::BuyRights { route, .. } => Suggestion::BuyRights { route },
        Action::Washout { route } => Suggestion::Washout { route },
        Action::DrawCard { slot } => Suggestion::TakeCard { slot },
        Action::DrawTickets => Suggestion::TakeTickets,
        Action::KeepTickets { keep } => Suggestion::KeepTickets { keep },
        _ => return None,
    })
}

fn projection(g: &Game, player_id: &str) -> Projection {
    let Some(p) = g.player(player_id) else {
        return Projection::default();
    };
    if g.stage == Stage::Finished {
        let joined: i32 = p
            .tickets
            .iter()
            .filter(|t| g.ticket_done(player_id, t))
            .map(|t| t.points as i32)
            .sum();
        return Projection {
            routes: p.route_points,
            tickets_joined: joined,
            tickets_open: joined - p.ticket_points,
            longest: p.bonus_points,
            total: p.score(),
        };
    }
    let (mut joined, mut open) = (0, 0);
    for t in &p.tickets {
        if g.ticket_done(player_id, t) {
            joined += t.points as i32;
        } else {
            open += t.points as i32;
        }
    }
    let best = g.players.iter().map(|o| o.longest).max().unwrap_or(0);
    let longest = if best > 0 && p.longest == best {
        LONGEST_LINE_BONUS
    } else {
        0
    };
    Projection {
        routes: p.route_points,
        tickets_joined: joined,
        tickets_open: open,
        longest,
        total: p.route_points + joined - open + longest,
    }
}

fn viewer_view(state: &TracklinesState, player_id: &str) -> ViewerView {
    let g = &state.game;
    let refusal = state.refusals.get(player_id).map(|(seq, text)| Refusal {
        seq: *seq,
        text: text.clone(),
    });
    let Some(p) = g.player(player_id) else {
        return ViewerView {
            id: player_id.to_string(),
            seated: false,
            is_host: false,
            is_active: false,
            hand: Vec::new(),
            tickets: Vec::new(),
            ticket_offer: Vec::new(),
            must_keep: 0,
            offers: Vec::new(),
            cards_to_take: 0,
            market_open: Vec::new(),
            can_build: false,
            can_take_tickets: false,
            ticket_refusal: None,
            projection: Projection::default(),
            suggestion: None,
            refusal,
        };
    };
    let playing = g.stage == Stage::Playing;
    let is_active = g.is_active(&p.id);
    let fresh_turn = is_active && g.phase == TurnPhase::Start && p.ticket_offer.is_empty();
    let offers: Vec<RouteOffer> = if playing {
        g.routes()
            .map(|r| {
                let owned = g.owners.contains_key(&r.id);
                let rights = if owned {
                    g.rights_offer(&p.id, r)
                } else {
                    Err(String::new())
                };
                let wash = if owned {
                    Some(String::new())
                } else {
                    g.washout_refusal(&p.id, r)
                };
                RouteOffer {
                    route: r.id,
                    payments: g.payments(&p.id, r),
                    refusal: g.refusal(&p.id, r),
                    rights_refusal: rights
                        .as_ref()
                        .err()
                        .filter(|e| !e.is_empty() && g.owners.get(&r.id) != Some(&p.id))
                        .cloned(),
                    rights: rights.unwrap_or_default(),
                    can_wash: wash.is_none(),
                    wash_refusal: wash.filter(|w| !w.is_empty()),
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    let drawing = is_active && p.ticket_offer.is_empty() && g.phase != TurnPhase::ChoosingTickets;
    let market_open: Vec<bool> = (0..g.market.len())
        .map(|slot| drawing && g.can_draw(Some(slot)))
        .collect();
    ViewerView {
        id: p.id.clone(),
        seated: true,
        is_host: g.host_id.as_deref() == Some(&p.id),
        is_active,
        hand: Card::ALL
            .iter()
            .map(|c| HandCard {
                card: *c,
                count: p.hand_count(*c),
            })
            .filter(|h| h.count > 0)
            .collect(),
        tickets: ticket_views(g, &p.id, &p.tickets, &[]),
        ticket_offer: ticket_views(g, &p.id, &p.ticket_offer, &p.tickets),
        must_keep: p.must_keep,
        can_build: fresh_turn && offers.iter().any(|o| !o.payments.is_empty()),
        offers,
        cards_to_take: match (
            drawing && (g.can_draw(None) || market_open.iter().any(|open| *open)),
            g.phase,
        ) {
            (true, TurnPhase::Start) => 2,
            (true, TurnPhase::DrewOne) => 1,
            _ => 0,
        },
        market_open,
        can_take_tickets: fresh_turn && g.can_take_tickets(&p.id).is_ok(),
        ticket_refusal: g.can_take_tickets(&p.id).err().map(|e| e.to_string()),
        projection: projection(g, &p.id),
        suggestion: suggestion(g, &p.id),
        refusal,
    }
}

pub fn build(state: &TracklinesState, player_id: &str) -> TracklinesView {
    let g = &state.game;
    let seats = g.seats();
    let cars_per_player = g.cars_per_player();
    let over = g.stage == Stage::Finished;
    let players: Vec<PlayerView> = g
        .players
        .iter()
        .enumerate()
        .map(|(seat, p)| PlayerView {
            id: p.id.clone(),
            name: p.name.clone(),
            avatar_url: p.avatar_url.clone(),
            is_ai: p.is_ai,
            level: p.level,
            is_host: g.host_id.as_deref() == Some(&p.id),
            is_active: g.is_active(&p.id),
            away: state.is_away(&p.id),
            choosing: g.stage == Stage::Playing
                && !p.ticket_offer.is_empty()
                && !(g.is_active(&p.id) && g.phase == TurnPhase::ChoosingTickets),
            seat,
            cars: if g.stage == Stage::Lobby {
                cars_per_player
            } else {
                p.cars
            },
            hand_size: p.hand.len(),
            tickets: p.tickets.len(),
            rights_left: p.rights_left,
            washouts_left: p.washouts_left,
            rights: p.rights.clone(),
            score: if over { p.score() } else { p.route_points },
            route_points: p.route_points,
            ticket_points: p.ticket_points,
            tickets_done: p.tickets_done,
            tickets_failed: p.tickets_failed,
            bonus_points: p.bonus_points,
            longest_bonus: if over && g.longest_line.contains(&p.id) {
                LONGEST_LINE_BONUS
            } else {
                0
            },
            most_tickets_bonus: if over && g.most_tickets.contains(&p.id) {
                MOST_TICKETS_BONUS
            } else {
                0
            },
            rights_bonus: if over {
                p.rights_left as i32 * UNUSED_RIGHTS_POINTS
            } else {
                0
            },
            longest: p.longest,
            claimed: p.claimed.clone(),
            revealed: if over {
                p.tickets
                    .iter()
                    .map(|t| TicketReveal {
                        from_name: city_name(&t.from),
                        to_name: city_name(&t.to),
                        points: t.points,
                        done: g.ticket_done(&p.id, t),
                    })
                    .collect()
            } else {
                Vec::new()
            },
        })
        .collect();
    let longest_line = if over {
        g.longest_line.clone()
    } else {
        let best = g.players.iter().map(|p| p.longest).max().unwrap_or(0);
        g.players
            .iter()
            .filter(|p| best > 0 && p.longest == best)
            .map(|p| p.id.clone())
            .collect()
    };
    let first_line = g.log.len().saturating_sub(LOG_LINES);
    TracklinesView {
        stage: g.stage,
        phase: g.phase,
        turn: g.turn,
        length: g.length,
        ai_level: g.ai_level,
        seats,
        region: g.region(),
        west_edge: map::west_edge(g.region()),
        cars_per_player,
        last_round_cars: LAST_ROUND_CARS,
        longest_line_bonus: LONGEST_LINE_BONUS,
        most_tickets_bonus: MOST_TICKETS_BONUS,
        unused_rights_points: UNUSED_RIGHTS_POINTS,
        washout_repair: WASHOUT_REPAIR,
        host_id: g.host_id.clone(),
        active_player_id: g
            .active_player()
            .filter(|_| g.stage == Stage::Playing)
            .map(|p| p.id.clone()),
        last_round: g.last_round_by.as_ref().map(|by| LastRound {
            by: by.clone(),
            turns_left: g.turns_left.unwrap_or(0),
        }),
        turn_seconds_left: state.turn_seconds_left(),
        players,
        viewer: viewer_view(state, player_id),
        market: g.market.clone(),
        deck_count: g.deck.len() + g.discard.len(),
        ticket_deck_count: g.ticket_deck.len(),
        cities: CITIES
            .iter()
            .map(|c| CityView {
                id: c.id,
                name: c.name,
                longitude: c.longitude,
                latitude: c.latitude,
                in_play: map::city_in_play(c.id, g.region()),
            })
            .collect(),
        routes: ROUTES
            .iter()
            .map(|r| RouteView {
                id: r.id,
                from: r.from,
                to: r.to,
                length: r.length,
                color: r.color,
                twin: r.twin,
                owner: g.owners.get(&r.id).cloned(),
                points: map::route_points(r.length),
                in_play: g.in_play(r),
                washed_by: g.washed.get(&r.id).cloned(),
            })
            .collect(),
        winner_id: g.winner_id.clone(),
        longest_line,
        log: g
            .log
            .iter()
            .cloned()
            .enumerate()
            .skip(first_line)
            .map(|(seq, entry)| LogLine { seq, entry })
            .collect(),
    }
}
