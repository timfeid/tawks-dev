//! The practice opponent, and the move suggested to a player who asks for
//! one. It plays from what a person at the table could know: its own hand
//! and tickets, and everyone's built track and face-up draws. It never looks
//! at a rival's tickets.

use std::collections::{HashMap, HashSet};

use crate::game::{Action, AiLevel, Card, Game, LAST_ROUND_CARS, LogEntry, Stage, TurnPhase};
use crate::map::{self, Route, Ticket};

/// A hand this big is better spent on any route than grown further.
const FULL_HAND: usize = 10;
/// Cars kept free on top of what tickets need, for detours around other players' track.
const MARGIN: u32 = 2;

pub fn next_action(game: &Game, player_id: &str) -> Option<Action> {
    let level = game
        .player(player_id)
        .map(|p| if p.is_ai { p.level } else { AiLevel::Steady })?;
    next_action_at(game, player_id, level)
}

pub fn next_action_at(game: &Game, player_id: &str, level: AiLevel) -> Option<Action> {
    if game.stage != Stage::Playing {
        return None;
    }
    let player = game.player(player_id)?;
    if !player.ticket_offer.is_empty() {
        return Some(Action::KeepTickets {
            keep: tickets_to_keep(game, player_id, level),
        });
    }
    if !game.is_active(player_id) {
        return None;
    }
    let wanted = wanted_routes(game, player_id);
    match game.phase {
        TurnPhase::ChoosingTickets => None,
        TurnPhase::DrewOne => draw_for(game, player_id, &wanted, level),
        TurnPhase::Start => {
            let build = |route: &Route| Action::ClaimRoute {
                route: route.id,
                color: None,
            };
            if game.last_round_by.is_some() {
                // The last turn of the game: cards in hand are worth nothing, so cash them in.
                if let Some(action) = best_final_move(game, player_id) {
                    return Some(action);
                }
            }
            // Build what the tickets need, shortest first: the short links are the ones a rival takes in passing.
            let mut ready: Vec<&&Route> = wanted
                .iter()
                .filter(|r| {
                    !game.owners.contains_key(&r.id) && !game.payments(player_id, r).is_empty()
                })
                .collect();
            ready.sort_by_key(|r| r.length);
            if level == AiLevel::Sharp {
                // A sharp player builds first where losing the route would cost the most to go round.
                ready.sort_by_key(|r| {
                    std::cmp::Reverse((detour_if_lost(game, player_id, r), r.length))
                });
            }
            if let Some(route) = ready.first() {
                return Some(build(route));
            }
            if let Some(route) = wanted.iter().find(|r| {
                game.owners.contains_key(&r.id) && game.rights_offer(player_id, r).is_ok()
            }) {
                return Some(Action::BuyRights {
                    route: route.id,
                    color: None,
                });
            }
            let spare = spare_cars(game, player_id, &wanted);
            // Bot games show a block only pays head to head; at a bigger table the turn it costs helps everyone else.
            if level == AiLevel::Sharp && game.players.len() == 2 {
                if let Some(action) = denial(game, player_id, spare) {
                    return Some(action);
                }
            }
            let tickets_settled = wanted.is_empty();
            let rushing = level == AiLevel::Sharp && tickets_settled && ahead(game, player_id);
            if level != AiLevel::Easy
                && tickets_settled
                && !rushing
                && !ending_soon(game)
                && spare >= 8
                && game.can_take_tickets(player_id).is_ok()
            {
                return Some(Action::DrawTickets);
            }
            let longest_in_reach = || {
                game.routes()
                    .filter(|r| !game.payments(player_id, r).is_empty())
                    .max_by_key(|r| r.length)
                    .map(build)
            };
            // Nothing left to chase: spend cars on the biggest routes, which also brings the end closer.
            if tickets_settled || player.hand.len() >= FULL_HAND {
                if let Some(action) = longest_in_reach() {
                    return Some(action);
                }
            }
            draw_for(game, player_id, &wanted, level)
                .or_else(longest_in_reach)
                .or_else(|| {
                    game.can_take_tickets(player_id)
                        .is_ok()
                        .then_some(Action::DrawTickets)
                })
        }
    }
}

/// Whether this player leads by what the table can see: their own sure total
/// against each rival's built points, with a few points allowed per rival ticket.
fn ahead(game: &Game, player_id: &str) -> bool {
    let Some(me) = game.player(player_id) else {
        return false;
    };
    let joined: i32 = me
        .tickets
        .iter()
        .map(|t| {
            if game.ticket_done(player_id, t) {
                t.points as i32
            } else {
                -(t.points as i32)
            }
        })
        .sum();
    let mine = me.route_points + joined;
    game.players
        .iter()
        .filter(|p| p.id != player_id)
        .all(|p| mine > p.route_points + 4 * p.tickets.len() as i32 + 6)
}

fn ending_soon(game: &Game) -> bool {
    game.last_round_by.is_some() || game.players.iter().any(|p| p.cars <= LAST_ROUND_CARS + 7)
}

fn open_tickets<'a>(game: &Game, player_id: &str, tickets: &'a [Ticket]) -> Vec<&'a Ticket> {
    tickets
        .iter()
        .filter(|t| !game.ticket_done(player_id, t))
        .collect()
}

/// Routes still to build, or to buy rights over, for the tickets in hand:
/// nearest ticket first, and only as far as the cars reach, so a ticket out
/// of reach is not chased at the expense of one that can be finished.
pub fn wanted_routes(game: &Game, player_id: &str) -> Vec<&'static Route> {
    let Some(player) = game.player(player_id) else {
        return Vec::new();
    };
    let mut ways: Vec<_> = open_tickets(game, player_id, &player.tickets)
        .into_iter()
        .filter_map(|t| game.way(player_id, &t.from, &t.to, None))
        .collect();
    ways.sort_by_key(|way| way.cars + 4 * way.rights.len() as u32);
    let mut out: Vec<&'static Route> = Vec::new();
    let mut cars = player.cars as u32;
    let mut rights = player.rights_left as usize;
    for way in ways {
        let fresh: Vec<&'static Route> = way
            .routes
            .iter()
            .copied()
            .filter(|r| !game.runs_over(player_id, r) && !out.iter().any(|o| o.id == r.id))
            .collect();
        let need: u32 = fresh
            .iter()
            .filter(|r| !game.owners.contains_key(&r.id))
            .map(|r| r.length as u32)
            .sum();
        let crossings = fresh
            .iter()
            .filter(|r| game.owners.contains_key(&r.id))
            .count();
        if need > cars || crossings > rights {
            continue;
        }
        cars -= need;
        rights -= crossings;
        out.extend(fresh);
    }
    out
}

fn spare_cars(game: &Game, player_id: &str, wanted: &[&Route]) -> u32 {
    let cars = game.player(player_id).map(|p| p.cars as u32).unwrap_or(0);
    let need: u32 = wanted
        .iter()
        .filter(|r| !game.owners.contains_key(&r.id))
        .map(|r| r.length as u32)
        .sum();
    cars.saturating_sub(need)
}

/// Which of an offer to keep: the set worth the most that the cars can
/// cover with some to spare, counting shared track once.
fn tickets_to_keep(game: &Game, player_id: &str, level: AiLevel) -> Vec<u16> {
    let Some(player) = game.player(player_id) else {
        return Vec::new();
    };
    let offer = &player.ticket_offer;
    let held = wanted_routes(game, player_id);
    let budget = (player.cars as u32).saturating_sub(MARGIN);
    let cars_for = |set: &[&Ticket]| -> Option<u32> {
        let mut routes: HashSet<u16> = held
            .iter()
            .filter(|r| !game.owners.contains_key(&r.id))
            .map(|r| r.id)
            .collect();
        for t in set {
            let way = game.way(player_id, &t.from, &t.to, None)?;
            if !way.rights.is_empty() {
                return None;
            }
            routes.extend(
                way.routes
                    .iter()
                    .filter(|r| !game.runs_over(player_id, r))
                    .map(|r| r.id),
            );
        }
        Some(
            routes
                .iter()
                .filter_map(|id| map::route_by_id(*id))
                .map(|r| r.length as u32)
                .sum(),
        )
    };
    let cautious = level == AiLevel::Easy || ending_soon(game);
    let mut best: Option<(Vec<u16>, (bool, i64))> = None;
    for mask in 1u32..(1 << offer.len()) {
        let set: Vec<&Ticket> = offer
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, t)| t)
            .collect();
        if set.len() < player.must_keep {
            continue;
        }
        let points: i64 = set.iter().map(|t| t.points as i64).sum();
        let cars = cars_for(&set);
        let fits = cars.map(|c| c <= budget).unwrap_or(false);
        // Among sets the cars cover, the most points; otherwise the least exposure.
        let rank = match (fits, cautious) {
            (true, false) => (true, points),
            _ => (fits, -points - cars.map(|c| c as i64).unwrap_or(100)),
        };
        if best.as_ref().map(|(_, b)| rank > *b).unwrap_or(true) {
            best = Some((set.iter().map(|t| t.id).collect(), rank));
        }
    }
    best.map(|(keep, _)| keep).unwrap_or_default()
}

/// The move worth the most on the last turn: a route's own points, plus for
/// any ticket it would finish both the payout and the cost that no longer falls due.
fn best_final_move(game: &Game, player_id: &str) -> Option<Action> {
    let player = game.player(player_id)?;
    let open = open_tickets(game, player_id, &player.tickets);
    let finishes = |route: &Route| -> u32 {
        open.iter()
            .filter(|t| {
                game.way(player_id, &t.from, &t.to, None)
                    .map(|way| {
                        way.routes
                            .iter()
                            .filter(|r| !game.runs_over(player_id, r))
                            .all(|r| r.id == route.id)
                    })
                    .unwrap_or(false)
            })
            .map(|t| 2 * t.points as u32)
            .sum()
    };
    let build = game
        .routes()
        .filter(|r| !game.payments(player_id, r).is_empty())
        .map(|r| {
            (
                map::route_points(r.length) as u32 + finishes(r),
                Action::ClaimRoute {
                    route: r.id,
                    color: None,
                },
            )
        })
        .max_by_key(|(value, _)| *value);
    let cross = game
        .routes()
        .filter(|r| game.rights_offer(player_id, r).is_ok())
        .map(|r| {
            (
                finishes(r),
                Action::BuyRights {
                    route: r.id,
                    color: None,
                },
            )
        })
        .filter(|(value, _)| *value > 0)
        .max_by_key(|(value, _)| *value);
    match (build, cross) {
        (Some(b), Some(c)) if c.0 > b.0 => Some(c.1),
        (Some(b), _) => Some(b.1),
        (None, c) => c.map(|c| c.1),
    }
}

/// Where a rival's track is plainly trying to join up, read from the board
/// alone: one city from each of the separate pieces of their network.
fn rival_gaps(game: &Game, rival: &str) -> Vec<(&'static str, &'static str)> {
    let connected = game.connected_cities(rival);
    let mut pieces: Vec<Vec<&'static str>> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut cities: Vec<&&'static str> = connected.keys().collect();
    cities.sort();
    for city in cities {
        if seen.contains(*city) {
            continue;
        }
        let mut piece: Vec<&'static str> = connected[*city].iter().copied().collect();
        piece.sort();
        seen.extend(piece.iter().copied());
        pieces.push(piece);
    }
    pieces.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut pairs = Vec::new();
    for i in 0..pieces.len().min(3) {
        for j in i + 1..pieces.len().min(3) {
            pairs.push((pieces[i][0], pieces[j][0]));
        }
    }
    pairs
}

/// A cheap route to take, or wash out, because a rival visibly needs it and
/// has no easy way round. Only worth a turn when it costs them real cars.
fn denial(game: &Game, player_id: &str, spare: u32) -> Option<Action> {
    let me = game.player(player_id)?;
    let mut best: Option<(u32, &'static Route, bool)> = None;
    for rival in game.players.iter().filter(|p| p.id != player_id) {
        for (from, to) in rival_gaps(game, &rival.id) {
            let Some(way) = game.way(&rival.id, from, to, None) else {
                continue;
            };
            let gaps: Vec<&&Route> = way
                .routes
                .iter()
                .filter(|r| !game.owners.contains_key(&r.id))
                .collect();
            // Only a join that is about to happen is worth a turn to stop.
            if gaps.is_empty() || gaps.len() > 2 || way.cars > rival.cars as u32 {
                continue;
            }
            for route in gaps.into_iter().filter(|r| r.length <= 3) {
                let detour = match game.way(&rival.id, from, to, Some(route.id)) {
                    Some(other) => {
                        (other.cars + 4 * other.rights.len() as u32).saturating_sub(way.cars)
                    }
                    None => 12,
                };
                if detour >= 4 && best.map(|(d, _, _)| detour > d).unwrap_or(true) {
                    best = Some((detour, route, way.cars == route.length as u32));
                }
            }
        }
    }
    let (_, route, last_gap) = best?;
    if !game.payments(player_id, route).is_empty() && spare >= route.length as u32 + MARGIN {
        return Some(Action::ClaimRoute {
            route: route.id,
            color: None,
        });
    }
    // A washout only buys time, so it is kept for the last link a rival needs.
    if last_gap && me.washouts_left > 0 && game.washout_refusal(player_id, route).is_none() {
        return Some(Action::Washout { route: route.id });
    }
    None
}

/// How many more cars the player's open tickets would need if this route were gone.
fn detour_if_lost(game: &Game, player_id: &str, route: &Route) -> u32 {
    let Some(player) = game.player(player_id) else {
        return 0;
    };
    open_tickets(game, player_id, &player.tickets)
        .into_iter()
        .filter_map(|t| {
            let way = game.way(player_id, &t.from, &t.to, None)?;
            if !way.routes.iter().any(|r| r.id == route.id) {
                return Some(0);
            }
            Some(match game.way(player_id, &t.from, &t.to, Some(route.id)) {
                Some(other) => {
                    (other.cars + 4 * other.rights.len() as u32).saturating_sub(way.cars)
                }
                None => 2 * t.points as u32,
            })
        })
        .sum()
}

/// The colors rivals have been taking face up lately.
fn rival_colors(game: &Game, player_id: &str) -> HashMap<Card, i32> {
    let mut seen = HashMap::new();
    for entry in game.log.iter().rev().take(4 * game.players.len()) {
        if let LogEntry::TookCard {
            player,
            card: Some(card),
        } = entry
        {
            if player != player_id && *card != Card::Wild {
                *seen.entry(*card).or_insert(0) += 1;
            }
        }
    }
    seen
}

fn draw_for(game: &Game, player_id: &str, wanted: &[&Route], level: AiLevel) -> Option<Action> {
    let player = game.player(player_id)?;
    let contested = if level == AiLevel::Sharp {
        rival_colors(game, player_id)
    } else {
        HashMap::new()
    };
    // How much a card of each color helps: the wanted route it brings closest to paid for.
    let value = |card: Card| -> i32 {
        if card == Card::Wild {
            // A face-up wild is the whole draw, so it has to be worth two cards.
            return if wanted.is_empty() { 0 } else { 11 };
        }
        let held = player.hand_count(card) as i32;
        let needed = wanted
            .iter()
            .filter(|r| Card::for_track(r.color).map(|c| c == card).unwrap_or(true))
            .map(|r| (r.length as i32 - held).max(0))
            .filter(|missing| *missing > 0)
            .min();
        let denies = if contested.get(&card).copied().unwrap_or(0) >= 2 {
            4
        } else {
            0
        };
        match needed {
            Some(missing) => 20 - missing + held,
            None => held + denies,
        }
    };
    let best = game
        .market
        .iter()
        .enumerate()
        .filter(|(slot, _)| game.can_draw(Some(*slot)))
        .map(|(slot, card)| (slot, value(*card)))
        .max_by_key(|(_, v)| *v);
    let threshold = if level == AiLevel::Easy { 16 } else { 10 };
    match best {
        Some((slot, v)) if v >= threshold || !game.can_draw(None) => {
            Some(Action::DrawCard { slot: Some(slot) })
        }
        _ if game.can_draw(None) => Some(Action::DrawCard { slot: None }),
        _ => None,
    }
}

/// Unbuilt routes on the cheapest way of each of a player's open tickets.
/// This reads hidden tickets, so it is for measuring games, never for playing them.
pub fn needed_routes(game: &Game, player_id: &str) -> HashSet<u16> {
    let Some(player) = game.player(player_id) else {
        return HashSet::new();
    };
    open_tickets(game, player_id, &player.tickets)
        .into_iter()
        .filter_map(|t| game.way(player_id, &t.from, &t.to, None))
        .flat_map(|way| {
            way.routes
                .into_iter()
                .filter(|r| !game.owners.contains_key(&r.id))
                .map(|r| r.id)
                .collect::<Vec<_>>()
        })
        .collect()
}
