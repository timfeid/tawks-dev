use std::time::Duration;

use game_framework::GameLogic;

use crate::ai;
use crate::game::{
    Action, AiLevel, Card, Game, GameLength, LAST_ROUND_CARS, LONGEST_LINE_BONUS, LogEntry,
    LostCause, MOST_TICKETS_BONUS, OPENING_KEEP, OPENING_OFFER, Stage, TurnPhase,
    UNUSED_RIGHTS_POINTS, WASHOUT_REPAIR,
};
use crate::logic::{TracklinesAction, TracklinesInitArgs, TracklinesState};
use crate::map::{self, CITIES, ROUTES, Ticket};

fn table(n: usize) -> Game {
    let mut g = Game::new(7);
    for i in 0..n {
        g.apply(
            &format!("p{i}"),
            Action::Join {
                name: format!("Player {i}"),
                avatar_url: String::new(),
            },
        )
        .unwrap();
    }
    g
}

/// Every player keeps the first tickets they are offered, so turns can begin.
fn keep_openings(g: &mut Game) {
    for i in 0..g.players.len() {
        let id = g.players[i].id.clone();
        let keep: Vec<u16> = g.players[i]
            .ticket_offer
            .iter()
            .take(g.players[i].must_keep)
            .map(|t| t.id)
            .collect();
        g.apply(&id, Action::KeepTickets { keep }).unwrap();
    }
}

fn started(n: usize) -> Game {
    let mut g = table(n);
    g.apply("p0", Action::Start).unwrap();
    keep_openings(&mut g);
    g
}

fn seat(g: &Game, i: usize) -> String {
    g.players[i].id.clone()
}

fn player<'a>(g: &'a mut Game, id: &str) -> &'a mut crate::game::Player {
    g.players.iter_mut().find(|p| p.id == id).unwrap()
}

fn give(g: &mut Game, id: &str, hand: Vec<Card>) {
    player(g, id).hand = hand;
}

fn ticket(id: u16, from: &str, to: &str, seats: usize) -> Ticket {
    Ticket {
        id,
        from: from.into(),
        to: to.into(),
        points: map::shortest_length(from, to, seats).unwrap() as u16,
    }
}

fn set_tickets(g: &mut Game, id: &str, tickets: Vec<Ticket>) {
    player(g, id).tickets = tickets;
}

fn refused(g: &mut Game, id: &str, action: Action) -> String {
    g.apply(id, action)
        .expect_err("should be refused")
        .to_string()
}

fn take_two(g: &mut Game, id: &str) {
    g.apply(id, Action::DrawCard { slot: None }).unwrap();
    g.apply(id, Action::DrawCard { slot: None }).unwrap();
}

fn own(g: &mut Game, id: &str, route: u16) {
    g.owners.insert(route, id.to_string());
    player(g, id).claimed.push(route);
}

// ---- the board by table size ------------------------------------------------

#[test]
fn the_board_opens_up_as_seats_are_added() {
    let mut previous = 0;
    for seats in 2..=5 {
        let cities: Vec<_> = CITIES
            .iter()
            .filter(|c| map::city_in_play(c.id, seats))
            .collect();
        assert!(
            cities.len() >= previous,
            "{seats} seats: the board never shrinks as seats are added"
        );
        previous = cities.len();
        // Every city in play reaches every other over routes in play.
        let first = cities[0].id;
        for c in &cities {
            assert!(
                map::shortest_length(first, c.id, seats).is_some(),
                "{seats} seats: {} is cut off",
                c.name
            );
        }
        for r in ROUTES.iter().filter(|r| map::route_in_play(r, seats)) {
            assert!(map::city_in_play(r.from, seats) && map::city_in_play(r.to, seats));
        }
        // Tickets only name cities in play.
        let tickets = map::tickets_for(seats);
        assert!(
            tickets.len() >= 30,
            "{seats} seats: only {} tickets",
            tickets.len()
        );
        for t in &tickets {
            assert!(map::city_in_play(&t.from, seats) && map::city_in_play(&t.to, seats));
        }
        // Never room for everyone: the cars at the table cover a large share of the track in play.
        let track: u32 = ROUTES
            .iter()
            .filter(|r| {
                map::route_in_play(r, seats)
                    && r.twin.map(|t| seats >= 4 || r.id < t).unwrap_or(true)
            })
            .map(|r| r.length as u32)
            .sum();
        let cars = GameLength::Quick.cars(seats) as u32 * seats as u32;
        assert!(
            cars * 100 >= track * 50,
            "{seats} seats: {cars} cars for {track} of track"
        );
    }
    assert!(CITIES.iter().filter(|c| map::city_in_play(c.id, 2)).count() < CITIES.len());
    assert_eq!(
        CITIES.iter().filter(|c| map::city_in_play(c.id, 5)).count(),
        CITIES.len()
    );
}

fn routes_at(city: &str) -> usize {
    ROUTES
        .iter()
        .filter(|r| r.from == city || r.to == city)
        .count()
}

#[test]
fn chicago_and_pittsburgh_keep_few_enough_routes_to_read() {
    assert!(
        routes_at("glassmoor") <= 4,
        "Chicago has {}",
        routes_at("glassmoor")
    );
    assert!(
        routes_at("ravenmoor") <= 5,
        "Pittsburgh has {}",
        routes_at("ravenmoor")
    );
    for (i, a) in ROUTES.iter().enumerate() {
        for b in ROUTES.iter().skip(i + 1) {
            let same = (a.from == b.from && a.to == b.to) || (a.from == b.to && a.to == b.from);
            assert!(
                !same || a.twin == Some(b.id),
                "routes {} and {} join the same cities without being twins",
                a.id,
                b.id
            );
        }
    }
}

#[test]
fn no_single_blocked_route_cuts_a_city_off() {
    for seats in 2..=5 {
        let in_play: Vec<_> = ROUTES
            .iter()
            .filter(|r| map::route_in_play(r, seats))
            .collect();
        let cities: Vec<_> = CITIES
            .iter()
            .filter(|c| map::city_in_play(c.id, seats))
            .map(|c| c.id)
            .collect();
        for closed in &in_play {
            let mut reached = vec![cities[0]];
            let mut next = 0;
            while next < reached.len() {
                let at = reached[next];
                next += 1;
                for r in in_play.iter().filter(|r| r.id != closed.id) {
                    let other = if r.from == at {
                        r.to
                    } else if r.to == at {
                        r.from
                    } else {
                        continue;
                    };
                    if !reached.contains(&other) {
                        reached.push(other);
                    }
                }
            }
            assert_eq!(
                reached.len(),
                cities.len(),
                "{seats} seats: losing route {} cuts the board in two",
                closed.id
            );
        }
    }
}

#[test]
fn every_ticket_can_be_completed_by_one_player_on_an_open_board() {
    for seats in 2..=5 {
        for length in [GameLength::Quick, GameLength::Full] {
            let region = length.region(seats);
            let cars = length.cars(seats) as u32;
            for t in map::tickets_for(region) {
                let way = map::shortest_length(&t.from, &t.to, region)
                    .unwrap_or_else(|| panic!("{} to {} has no way", t.from, t.to));
                assert_eq!(way, t.points as u32);
                assert!(
                    way <= cars,
                    "{seats} seats {length:?}: {} to {} needs {way} cars of {cars}",
                    t.from,
                    t.to
                );
            }
        }
    }
}

#[test]
fn the_waiting_board_follows_the_seats_and_locks_at_the_start() {
    let mut g = table(2);
    assert_eq!(g.seats(), 2);
    let west = ROUTES.iter().find(|r| r.id == 57).unwrap();
    assert!(!g.in_play(west), "Seattle is closed with two players");
    for _ in 0..3 {
        g.apply("p0", Action::AddAi).unwrap();
    }
    assert_eq!(g.seats(), 5);
    assert!(g.in_play(west));
    for _ in 0..3 {
        g.apply("p0", Action::RemoveAi).unwrap();
    }
    g.apply("p0", Action::Start).unwrap();
    keep_openings(&mut g);
    assert_eq!(g.board_seats, 2);
    let a = g.active_player().unwrap().id.clone();
    give(&mut g, &a, vec![Card::Green; 6]);
    assert!(
        refused(
            &mut g,
            &a,
            Action::ClaimRoute {
                route: 57,
                color: None
            }
        )
        .contains("out of play in this game for 2 players")
    );
    assert!(refused(&mut g, &a, Action::Leave).contains("under way"));
}

#[test]
fn the_second_track_of_a_pair_opens_only_at_four_or_more() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = seat(&g, 0);
        let b = seat(&g, 1);
        let second = map::route_by_id(4).unwrap();
        if seats < 4 {
            assert!(
                g.refusal(&a, second).unwrap().contains("out of play"),
                "{seats} players have no double tracks"
            );
            continue;
        }
        own(&mut g, &a, 3);
        assert!(
            g.refusal(&a, second)
                .unwrap()
                .contains("only take one of a pair")
        );
        give(&mut g, &b, vec![Card::Red; 2]);
        let open = g.refusal(&b, second).is_none();
        assert_eq!(open, seats >= 4, "{seats} seats");
    }
}

#[test]
fn long_routes_pay_far_more_per_car() {
    let per_car: Vec<f32> = (1..=6)
        .map(|n| map::route_points(n) as f32 / n as f32)
        .collect();
    assert!(
        per_car.windows(2).all(|w| w[1] >= w[0]) && per_car[2] > per_car[1],
        "{per_car:?}"
    );
    assert!(per_car[5] >= 2.5 * per_car[1]);
}

// ---- tickets ---------------------------------------------------------------

#[test]
fn the_opening_deal_is_a_choice_and_turns_wait_for_it() {
    for seats in 2..=5 {
        let mut g = table(seats);
        g.apply("p0", Action::Start).unwrap();
        for p in &g.players {
            assert_eq!(p.ticket_offer.len(), OPENING_OFFER);
            assert_eq!(p.must_keep, OPENING_KEEP);
            assert!(p.tickets.is_empty());
        }
        let a = g.active_player().unwrap().id.clone();
        assert!(
            refused(&mut g, &a, Action::DrawCard { slot: None }).contains("opening tickets first")
        );
        let one = vec![g.player(&a).unwrap().ticket_offer[0].id];
        assert!(refused(&mut g, &a, Action::KeepTickets { keep: one }).contains("Keep at least 2"));
        let all: Vec<u16> = g
            .player(&a)
            .unwrap()
            .ticket_offer
            .iter()
            .map(|t| t.id)
            .collect();
        g.apply(&a, Action::KeepTickets { keep: all }).unwrap();
        assert_eq!(g.player(&a).unwrap().tickets.len(), 3);
        assert!(
            g.is_active(&a),
            "choosing the opening tickets is not a turn"
        );
    }
}

#[test]
fn a_later_draw_is_two_tickets_and_at_least_one_is_kept() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = g.active_player().unwrap().id.clone();
        let held = g.player(&a).unwrap().tickets.len();
        g.apply(&a, Action::DrawTickets).unwrap();
        assert_eq!(g.phase, TurnPhase::ChoosingTickets);
        let offer: Vec<u16> = g
            .player(&a)
            .unwrap()
            .ticket_offer
            .iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(offer.len(), 2);
        for t in &g.player(&a).unwrap().ticket_offer {
            assert!(
                !g.ticket_done(&a, t) && g.way(&a, &t.from, &t.to, None).is_some(),
                "only live tickets are dealt"
            );
        }
        assert!(
            refused(&mut g, &a, Action::KeepTickets { keep: vec![] }).contains("Keep at least 1")
        );
        g.apply(
            &a,
            Action::KeepTickets {
                keep: vec![offer[1]],
            },
        )
        .unwrap();
        assert_eq!(g.player(&a).unwrap().tickets.len(), held + 1);
        assert!(!g.is_active(&a), "taking tickets is the turn");
        assert!(
            g.ticket_deck.iter().any(|t| t.id == offer[0]),
            "the other goes back under the deck"
        );
    }
}

#[test]
fn no_tickets_in_the_last_round() {
    let mut g = started(3);
    g.last_round_by = Some(seat(&g, 2));
    g.turns_left = Some(2);
    let a = g.active_player().unwrap().id.clone();
    assert!(refused(&mut g, &a, Action::DrawTickets).contains("last round"));
}

#[test]
fn tickets_settle_at_the_end_joined_add_and_open_cost() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = seat(&g, 0);
        let b = seat(&g, 1);
        // Boston to Pittsburgh by way of New York: joined. Atlanta to Miami: open.
        let joined = ticket(901, "kestrel_bay", "ravenmoor", seats);
        let open = ticket(902, "umberly", "zephyr_point", seats);
        set_tickets(&mut g, &a, vec![joined.clone(), open.clone()]);
        set_tickets(&mut g, &b, vec![]);
        own(&mut g, &a, 10);
        own(&mut g, &a, 22);
        for p in g.players.iter_mut() {
            p.rights_left = 0;
        }
        g.last_round_by = Some(b.clone());
        g.turns_left = Some(1);
        let active = g.active_player().unwrap().id.clone();
        take_two(&mut g, &active);
        assert_eq!(g.stage, Stage::Finished, "{seats} seats");
        let p = g.player(&a).unwrap();
        assert_eq!(p.ticket_points, joined.points as i32 - open.points as i32);
        assert_eq!((p.tickets_done, p.tickets_failed), (1, 1));
        assert!(g.most_tickets == vec![a.clone()]);
        assert_eq!(
            p.bonus_points,
            MOST_TICKETS_BONUS
                + if g.longest_line.contains(&a) {
                    LONGEST_LINE_BONUS
                } else {
                    0
                }
        );
    }
}

#[test]
fn rivals_see_how_many_tickets_and_only_built_points_until_the_reveal() {
    for seats in 2..=5 {
        let mut state = engine(None);
        for i in 0..seats {
            join(&mut state, &format!("u{i}"));
        }
        state.update("u0", TracklinesAction::Start).unwrap();
        keep_openings(&mut state.game);
        let a = seat(&state.game, 0);
        let b = seat(&state.game, 1);
        let t = ticket(901, "kestrel_bay", "ironvale", seats);
        set_tickets(&mut state.game, &a, vec![t.clone()]);
        own(&mut state.game, &a, 10);
        player(&mut state.game, &a).route_points = 2;
        let theirs = state.view_for(&b);
        let seen = theirs.players.iter().find(|p| p.id == a).unwrap();
        assert_eq!(seen.tickets, 1);
        assert!(seen.revealed.is_empty());
        assert_eq!(seen.score, 2, "a rival's score is their built points only");
        assert!(theirs.viewer.tickets.iter().all(|v| v.id != 901));
        let json = serde_json::to_string(&theirs).unwrap();
        assert!(
            !json.contains("\"id\":901"),
            "the ticket itself never reaches a rival"
        );
        let mine = state.view_for(&a);
        assert_eq!(mine.viewer.tickets[0].points, t.points);
        assert_eq!(mine.viewer.projection.tickets_joined, t.points as i32);
        assert_eq!(
            mine.viewer.projection.total,
            2 + t.points as i32 + mine.viewer.projection.longest
        );

        state.game.last_round_by = Some(b.clone());
        state.game.turns_left = Some(1);
        let active = state.game.active_player().unwrap().id.clone();
        take_two(&mut state.game, &active);
        let reveal = state.view_for(&b);
        let seen = reveal.players.iter().find(|p| p.id == a).unwrap();
        assert_eq!(seen.revealed.len(), 1);
        assert!(seen.revealed[0].done);
        assert_eq!(
            seen.score,
            seen.route_points + seen.ticket_points + seen.bonus_points
        );
        assert_eq!(
            seen.bonus_points,
            seen.longest_bonus + seen.most_tickets_bonus + seen.rights_bonus
        );
    }
}

#[test]
fn a_ticket_that_becomes_impossible_stays_and_says_when_and_why() {
    for seats in 2..=5 {
        let mut state = engine(None);
        for i in 0..seats {
            join(&mut state, &format!("u{i}"));
        }
        state.update("u0", TracklinesAction::Start).unwrap();
        keep_openings(&mut state.game);
        let g = &mut state.game;
        let a = g.active_player().unwrap().id.clone();
        let b = g.players.iter().find(|p| p.id != a).unwrap().id.clone();
        // Miami's other two ways in are already a's.
        own(g, &a, 56);
        own(g, &a, 60);
        set_tickets(g, &b, vec![ticket(902, "umberly", "zephyr_point", seats)]);
        player(g, &b).rights_left = 0;
        give(g, &a, vec![Card::Green; 3]);
        let turn = g.turn;
        g.apply(
            &a,
            Action::ClaimRoute {
                route: 52,
                color: None,
            },
        )
        .unwrap();
        let lost = g.lost(&b, 902).expect("noted");
        assert_eq!(lost.turn, turn);
        assert_eq!(
            lost.cause,
            LostCause::Closed {
                by: a.clone(),
                route: 52
            }
        );
        assert_eq!(g.player(&b).unwrap().tickets.len(), 1, "it stays in hand");
        let words = state.view_for(&b).viewer.tickets[0].lost.clone().unwrap();
        assert!(
            words.contains(&format!("turn {turn}")) && words.contains("built Atlanta to Miami"),
            "{words}"
        );
        assert!(
            state
                .view_for(&a)
                .viewer
                .tickets
                .iter()
                .all(|t| t.lost.is_none())
        );
    }
}

#[test]
fn a_ticket_out_of_cars_is_noted_too() {
    let mut g = started(2);
    let a = g.active_player().unwrap().id.clone();
    set_tickets(
        &mut g,
        &a,
        vec![ticket(903, "kestrel_bay", "zephyr_point", 2)],
    );
    player(&mut g, &a).cars = 3;
    take_two(&mut g, &a);
    assert!(matches!(
        g.lost(&a, 903).unwrap().cause,
        LostCause::Cars { have: 3, .. }
    ));
}

// ---- cards -------------------------------------------------------------------

#[test]
fn a_face_up_wild_is_the_whole_draw_and_never_the_second_card() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = g.active_player().unwrap().id.clone();
        g.market = vec![Card::Wild, Card::Red, Card::Blue, Card::Green, Card::Yellow];
        g.apply(&a, Action::DrawCard { slot: Some(1) }).unwrap();
        assert!(!g.can_draw(Some(0)));
        assert!(
            refused(&mut g, &a, Action::DrawCard { slot: Some(0) })
                .contains("cannot be the second")
        );
        g.apply(&a, Action::DrawCard { slot: None }).unwrap();
        let b = g.active_player().unwrap().id.clone();
        assert_ne!(a, b);
        let at = g
            .market
            .iter()
            .position(|c| *c == Card::Wild)
            .unwrap_or_else(|| {
                g.market[0] = Card::Wild;
                0
            });
        g.apply(&b, Action::DrawCard { slot: Some(at) }).unwrap();
        assert!(!g.is_active(&b), "one face-up wild ends the draw");
        let seen = g.log.iter().rev().find_map(|e| match e {
            LogEntry::TookCard { player, card } if *player == b => Some(*card),
            _ => None,
        });
        assert_eq!(
            seen,
            Some(Some(Card::Wild)),
            "the feed shows face-up cards taken"
        );
    }
}

#[test]
fn three_face_up_wilds_clear_the_row() {
    let mut g = started(2);
    let a = g.active_player().unwrap().id.clone();
    g.market = vec![Card::Wild, Card::Wild, Card::Red, Card::Blue, Card::Green];
    let at = g.deck.len() - 1;
    g.deck[at] = Card::Wild;
    let before = g
        .log
        .iter()
        .filter(|e| matches!(e, LogEntry::MarketCleared))
        .count();
    g.apply(&a, Action::DrawCard { slot: Some(2) }).unwrap();
    assert!(
        g.log
            .iter()
            .filter(|e| matches!(e, LogEntry::MarketCleared))
            .count()
            > before
    );
    assert_eq!(g.market.len(), 5);
}

// ---- building, the counter and the washout ----------------------------------

#[test]
fn running_rights_cross_a_rival_route_once_and_pay_them() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = g.active_player().unwrap().id.clone();
        let b = g.players.iter().find(|p| p.id != a).unwrap().id.clone();
        own(&mut g, &b, 10);
        own(&mut g, &a, 22);
        let t = ticket(904, "kestrel_bay", "ravenmoor", seats);
        set_tickets(&mut g, &a, vec![t.clone()]);
        give(&mut g, &a, vec![Card::Red; 4]);
        let before = g.player(&b).unwrap().route_points;
        g.apply(
            &a,
            Action::BuyRights {
                route: 10,
                color: None,
            },
        )
        .unwrap();
        assert!(g.ticket_done(&a, &t), "{seats} seats");
        assert_eq!(
            g.player(&b).unwrap().route_points,
            before + map::route_points(2) as i32
        );
        assert_eq!(g.player(&a).unwrap().rights_left, 0);
        assert_eq!(g.player(&a).unwrap().hand.len(), 2);
        assert!(g.owners.get(&10) == Some(&b), "the route stays theirs");
        assert!(
            g.longest_line_for(&a) == 2,
            "rights do not count toward the longest line"
        );
    }
}

#[test]
fn an_unused_counter_piece_scores_a_little() {
    let mut g = started(2);
    let a = seat(&g, 0);
    player(&mut g, &a).rights_left = 1;
    set_tickets(&mut g, &a, vec![]);
    g.last_round_by = Some(a.clone());
    g.turns_left = Some(1);
    let active = g.active_player().unwrap().id.clone();
    take_two(&mut g, &active);
    let p = g.player(&a).unwrap();
    assert!(p.bonus_points >= UNUSED_RIGHTS_POINTS);
}

#[test]
fn a_washout_makes_a_route_dearer_for_whoever_builds_it() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = g.active_player().unwrap().id.clone();
        g.apply(&a, Action::Washout { route: 21 }).unwrap();
        assert_eq!(g.washed.get(&21), Some(&a));
        assert!(!g.is_active(&a), "it is the turn");
        let b = g.active_player().unwrap().id.clone();
        give(&mut g, &b, vec![Card::Blue, Card::Blue, Card::Red]);
        let route = map::route_by_id(21).unwrap();
        assert!(g.refusal(&b, route).unwrap().contains("repair the washout"));
        give(
            &mut g,
            &b,
            vec![Card::Blue, Card::Blue, Card::Red, Card::Yellow],
        );
        g.apply(
            &b,
            Action::ClaimRoute {
                route: 21,
                color: None,
            },
        )
        .unwrap();
        assert!(
            g.player(&b).unwrap().hand.is_empty(),
            "two plus {WASHOUT_REPAIR} to repair"
        );
        assert!(!g.washed.contains_key(&21));
        assert!(
            matches!(g.log.last(), Some(LogEntry::Built { repaired: true, .. }))
                || g.log
                    .iter()
                    .any(|e| matches!(e, LogEntry::Built { repaired: true, .. }))
        );
    }
}

#[test]
fn a_washout_leaves_the_second_track_of_a_built_pair_alone() {
    let mut g = started(4);
    let a = g.active_player().unwrap().id.clone();
    let b = g.players.iter().find(|p| p.id != a).unwrap().id.clone();
    own(&mut g, &b, 3);
    assert!(
        g.washout_refusal(&a, map::route_by_id(4).unwrap())
            .unwrap()
            .contains("other track")
    );
}

#[test]
fn a_washout_has_limits_against_spite() {
    let mut g = started(2);
    let a = g.active_player().unwrap().id.clone();
    let b = g.players.iter().find(|p| p.id != a).unwrap().id.clone();
    own(&mut g, &b, 56);
    own(&mut g, &b, 60);
    let route = |id| map::route_by_id(id).unwrap();
    assert!(
        g.washout_refusal(&a, route(52))
            .unwrap()
            .contains("last open way into Miami")
    );
    assert!(
        g.washout_refusal(&a, route(56))
            .unwrap()
            .contains("Built track")
    );
    g.last_round_by = Some(b.clone());
    assert!(
        g.washout_refusal(&a, route(21))
            .unwrap()
            .contains("last round")
    );
    g.last_round_by = None;
    g.apply(&a, Action::Washout { route: 21 }).unwrap();
    take_two(&mut g, &b);
    assert!(refused(&mut g, &a, Action::Washout { route: 23 }).contains("used your washout"));
    assert!(
        g.washout_refusal(&b, route(21))
            .unwrap()
            .contains("already washed out")
    );
}

// ---- the end -----------------------------------------------------------------

#[test]
fn low_cars_start_the_last_round_and_everyone_else_gets_one_turn() {
    for seats in 2..=5 {
        let mut g = started(seats);
        let a = g.active_player().unwrap().id.clone();
        player(&mut g, &a).cars = LAST_ROUND_CARS + 2;
        give(&mut g, &a, vec![Card::Blue; 2]);
        g.apply(
            &a,
            Action::ClaimRoute {
                route: 21,
                color: None,
            },
        )
        .unwrap();
        assert_eq!(g.last_round_by.as_deref(), Some(a.as_str()));
        for _ in 1..seats {
            assert_eq!(g.stage, Stage::Playing);
            let next = g.active_player().unwrap().id.clone();
            take_two(&mut g, &next);
        }
        assert_eq!(g.stage, Stage::Finished, "{seats} seats");
    }
}

#[test]
fn tied_bonuses_are_shared() {
    let mut g = started(2);
    let a = seat(&g, 0);
    let b = seat(&g, 1);
    own(&mut g, &a, 21);
    own(&mut g, &b, 23);
    for id in [&a, &b] {
        let longest = g.longest_line_for(id);
        player(&mut g, id).longest = longest;
        set_tickets(&mut g, id, vec![]);
    }
    g.last_round_by = Some(a.clone());
    g.turns_left = Some(1);
    let active = g.active_player().unwrap().id.clone();
    take_two(&mut g, &active);
    assert_eq!(g.longest_line.len(), 2);
    assert!(g.most_tickets.is_empty(), "no bonus for finishing nothing");
}

fn play_out(g: &mut Game, level: AiLevel) -> usize {
    let mut steps = 0;
    while g.stage == Stage::Playing && steps < 6000 {
        steps += 1;
        let id = g
            .players
            .iter()
            .find(|p| !p.ticket_offer.is_empty())
            .or(g.active_player())
            .unwrap()
            .id
            .clone();
        let action = ai::next_action_at(g, &id, level)
            .unwrap_or_else(|| panic!("no move at step {steps}, phase {:?}, for {id}", g.phase));
        g.apply(&id, action).unwrap();
    }
    steps
}

#[test]
fn practice_opponents_finish_games_of_every_size_length_and_level() {
    for length in [GameLength::Quick, GameLength::Full] {
        for seats in 2..=5 {
            for level in [AiLevel::Easy, AiLevel::Steady, AiLevel::Sharp] {
                for seed in 0..3u64 {
                    let mut g = bot_table(seats, length, level, seed * 977 + seats as u64);
                    let steps = play_out(&mut g, level);
                    assert_eq!(
                        g.stage,
                        Stage::Finished,
                        "{length:?} {seats} seats {level:?} seed {seed}: not over after {steps} steps"
                    );
                    let done: usize = g.players.iter().map(|p| p.tickets_done).sum();
                    assert!(
                        done >= 1,
                        "{length:?} {seats} {level:?} seed {seed}: nobody finished a ticket"
                    );
                    for p in &g.players {
                        assert!(!p.claimed.is_empty(), "{} never built", p.name);
                        assert_eq!(p.tickets_done + p.tickets_failed, p.tickets.len());
                    }
                }
            }
        }
    }
}

#[test]
fn on_the_last_turn_the_practice_opponent_cashes_in() {
    let mut g = started(2);
    let a = seat(&g, 0);
    let b = seat(&g, 1);
    set_tickets(&mut g, &a, vec![]);
    set_tickets(&mut g, &b, vec![ticket(905, "kestrel_bay", "ravenmoor", 2)]);
    own(&mut g, &b, 22);
    player(&mut g, &b).rights_left = 0;
    g.active = 1;
    g.last_round_by = Some(a.clone());
    g.turns_left = Some(1);
    give(&mut g, &b, vec![Card::Red; 4]);
    // Four reds build New Orleans to Atlanta for 7; two finish the ticket for 2, its 4, and the 4 it no longer costs.
    assert!(matches!(
        ai::next_action(&g, &b),
        Some(Action::ClaimRoute { route: 10, .. })
    ));
    set_tickets(&mut g, &b, vec![]);
    let Some(Action::ClaimRoute { route, .. }) = ai::next_action(&g, &b) else {
        panic!("the last turn should be a build")
    };
    assert_eq!(
        map::route_by_id(route).unwrap().length,
        4,
        "with nothing at stake the long route wins"
    );
}

#[test]
fn the_sharp_opponent_cuts_off_a_visible_gap() {
    // a has track on both sides of Atlanta to Miami; that one cheap route joins them, and b's track closes the short ways round.
    let mut g = started(2);
    let a = seat(&g, 0);
    let b = seat(&g, 1);
    own(&mut g, &a, 41);
    own(&mut g, &a, 56);
    for route in [43, 51, 60] {
        own(&mut g, &b, route);
    }
    set_tickets(&mut g, &b, vec![]);
    g.active = 1;
    give(&mut g, &b, vec![Card::Green; 3]);
    let action = ai::next_action_at(&g, &b, AiLevel::Sharp);
    assert!(
        matches!(
            action,
            Some(Action::ClaimRoute { route: 52, .. }) | Some(Action::Washout { route: 52 })
        ),
        "{action:?}"
    );
}

// ---- the engine wrapper ------------------------------------------------------

fn engine(turn_limit: Option<Duration>) -> TracklinesState {
    TracklinesState::new(TracklinesInitArgs {
        seed: Some(11),
        ai_delay: Duration::ZERO,
        turn_limit,
    })
}

fn join(state: &mut TracklinesState, id: &str) {
    state
        .update(
            id,
            TracklinesAction::Join {
                name: id.to_uppercase(),
                avatar_url: String::new(),
                instance_id: format!("i-{id}"),
            },
        )
        .unwrap();
}

fn pass_turn(state: &mut TracklinesState, id: &str) {
    state
        .update(id, TracklinesAction::DrawCard { slot: None })
        .unwrap();
    state
        .update(id, TracklinesAction::DrawCard { slot: None })
        .unwrap();
}

#[test]
fn a_refusal_lands_in_the_view_of_the_player_who_was_refused() {
    let mut state = engine(None);
    join(&mut state, "ann");
    join(&mut state, "bob");
    state.update("bob", TracklinesAction::Start).unwrap();
    let text = state
        .view_for("bob")
        .viewer
        .refusal
        .expect("bob is told why")
        .text;
    assert!(text.contains("Only ANN can start the game"), "{text}");
    assert!(state.view_for("ann").viewer.refusal.is_none());
    state.update("ann", TracklinesAction::Start).unwrap();
    keep_openings(&mut state.game);
    let active = state.game.active_player().unwrap().id.clone();
    let waiting = state
        .game
        .players
        .iter()
        .find(|p| p.id != active)
        .unwrap()
        .id
        .clone();
    state
        .update(&waiting, TracklinesAction::DrawCard { slot: None })
        .unwrap();
    let first = state.view_for(&waiting).viewer.refusal.unwrap();
    assert!(first.text.contains("Yours is coming up"));
    state
        .update(&waiting, TracklinesAction::DrawCard { slot: None })
        .unwrap();
    assert!(
        state.view_for(&waiting).viewer.refusal.unwrap().seq > first.seq,
        "the same refusal twice is shown twice"
    );
    pass_turn(&mut state, &active);
    state
        .update(&waiting, TracklinesAction::DrawCard { slot: None })
        .unwrap();
    assert!(
        state.view_for(&waiting).viewer.refusal.is_none(),
        "a move that goes through clears it"
    );
}

#[test]
fn the_view_explains_every_route_in_play_and_suggests_a_move() {
    let mut state = engine(None);
    join(&mut state, "ann");
    join(&mut state, "bob");
    state.update("ann", TracklinesAction::Start).unwrap();
    let opening = state.view_for("ann");
    assert_eq!(opening.viewer.ticket_offer.len(), OPENING_OFFER);
    assert!(
        opening
            .viewer
            .ticket_offer
            .iter()
            .all(|t| t.cars_needed > 0 && !t.path.is_empty())
    );
    keep_openings(&mut state.game);
    let active = state.game.active_player().unwrap().id.clone();
    let waiting = state
        .game
        .players
        .iter()
        .find(|p| p.id != active)
        .unwrap()
        .id
        .clone();
    let view = state.view_for(&active);
    assert_eq!(view.viewer.offers.len(), state.game.routes().count());
    assert!(view.viewer.offers.len() < ROUTES.len());
    assert!(view.routes.iter().any(|r| !r.in_play) && view.cities.iter().any(|c| !c.in_play));
    assert!(
        view.viewer
            .offers
            .iter()
            .all(|o| o.payments.is_empty() != o.refusal.is_none())
    );
    assert_eq!(view.viewer.cards_to_take, 2);
    assert!(view.viewer.suggestion.is_some());
    assert_eq!(view.viewer.tickets.len(), OPENING_KEEP);
    let other = state.view_for(&waiting);
    assert_eq!(other.viewer.cards_to_take, 0);
    assert!(
        other.viewer.suggestion.is_none()
            && !other.viewer.can_build
            && !other.viewer.can_take_tickets
    );
    assert!(
        other.players.iter().all(|p| p.hand_size > 0),
        "everyone's hand size shows"
    );
    assert!(state.view_for("stranger").viewer.offers.is_empty());
}

fn against_one_opponent(ai_delay: Duration) -> TracklinesState {
    let mut state = TracklinesState::new(TracklinesInitArgs {
        seed: Some(3),
        ai_delay,
        turn_limit: None,
    });
    join(&mut state, "ann");
    state.update("ann", TracklinesAction::AddAi).unwrap();
    state.update("ann", TracklinesAction::Start).unwrap();
    let keep: Vec<u16> = state
        .game
        .player("ann")
        .unwrap()
        .ticket_offer
        .iter()
        .take(2)
        .map(|t| t.id)
        .collect();
    state
        .update("ann", TracklinesAction::KeepTickets { keep })
        .unwrap();
    // The practice opponent chooses its opening tickets without waiting for its turn.
    for action in state.tick() {
        state.update("ai-1", action).unwrap();
    }
    assert!(state.game.player("ai-1").unwrap().ticket_offer.is_empty());
    if state.game.is_active("ann") {
        pass_turn(&mut state, "ann");
    }
    assert!(state.game.is_active("ai-1"));
    state
}

#[test]
fn practice_opponents_move_one_step_at_a_time_after_a_pause() {
    let mut slow = against_one_opponent(Duration::from_secs(60));
    assert!(
        slow.tick().is_empty(),
        "the opponent waits so its move can be followed"
    );
    let mut state = against_one_opponent(Duration::ZERO);
    let moves = state.tick();
    assert_eq!(moves.len(), 1, "one step per tick");
    let turn = state.game.turn;
    let hand = state.game.player("ai-1").unwrap().hand.len();
    for action in moves {
        state.update("ai-1", action).unwrap();
    }
    assert!(state.game.turn != turn || state.game.player("ai-1").unwrap().hand.len() != hand);
}

#[test]
fn a_turn_left_too_long_is_played_only_while_someone_else_waits() {
    let mut state = engine(Some(Duration::ZERO));
    join(&mut state, "ann");
    join(&mut state, "bob");
    state.update("ann", TracklinesAction::Start).unwrap();
    keep_openings(&mut state.game);
    let away = state.game.active_player().unwrap().id.clone();
    assert_eq!(state.view_for(&away).turn_seconds_left, Some(0));
    let turn = state.game.turn;
    let mut steps = 0;
    while state.game.turn == turn && steps < 4 {
        steps += 1;
        for action in state.tick() {
            assert!(matches!(action, TracklinesAction::Autoplay { .. }));
            state.update(&away, action).unwrap();
        }
    }
    assert!(
        !state.game.is_active(&away),
        "the turn was played and passed on"
    );
    let noted = state
        .game
        .log
        .iter()
        .filter(|e| matches!(e, LogEntry::Autoplayed { player } if *player == away))
        .count();
    assert_eq!(noted, 1);
    assert!(
        state
            .view_for(&away)
            .players
            .iter()
            .any(|p| p.id == away && p.away)
    );
}

#[test]
fn a_finished_table_stays_until_someone_asks_for_a_new_game() {
    let mut state = engine(None);
    join(&mut state, "ann");
    state.update("ann", TracklinesAction::AddAi).unwrap();
    state
        .update(
            "ann",
            TracklinesAction::SetLength {
                length: GameLength::Full,
            },
        )
        .unwrap();
    state.update("ann", TracklinesAction::Start).unwrap();
    play_out(&mut state.game, AiLevel::Steady);
    assert_eq!(state.game.stage, Stage::Finished);
    let view = state.view_for("cat");
    assert_eq!(view.winner_id, state.game.winner_id);
    assert!(
        view.players
            .iter()
            .all(|p| p.score == p.route_points + p.ticket_points + p.bonus_points)
    );
    state.update("cat", TracklinesAction::Reset).unwrap();
    assert_eq!(state.game.stage, Stage::Lobby);
    assert_eq!(
        state.game.length,
        GameLength::Full,
        "the table keeps its length"
    );
}

#[test]
fn a_seat_can_be_given_up_before_the_game_starts() {
    let mut g = table(2);
    g.apply("p0", Action::AddAi).unwrap();
    g.apply("p1", Action::Leave).unwrap();
    assert_eq!(g.players.len(), 2);
    g.apply("p0", Action::Leave).unwrap();
    assert!(
        g.players.is_empty() && g.host_id.is_none(),
        "practice opponents do not stay on alone"
    );
}

// ---- measuring ----------------------------------------------------------------
// The figures behind the rules: `cargo test --release -p tracklines -- --ignored --nocapture measure`.

pub(crate) fn bot_table(seats: usize, length: GameLength, level: AiLevel, seed: u64) -> Game {
    let mut g = Game::new(seed);
    g.apply(
        "p0",
        Action::Join {
            name: "Host".into(),
            avatar_url: String::new(),
        },
    )
    .unwrap();
    g.apply("p0", Action::SetAiLevel { level }).unwrap();
    for _ in 1..seats {
        g.apply("p0", Action::AddAi).unwrap();
    }
    g.apply("p0", Action::SetLength { length }).unwrap();
    g.apply("p0", Action::Start).unwrap();
    g
}

fn next_mover(g: &Game) -> String {
    g.players
        .iter()
        .find(|p| !p.ticket_offer.is_empty())
        .or(g.active_player())
        .map(|p| p.id.clone())
        .unwrap()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Style {
    Level(AiLevel),
    /// Builds the longest route it can pay for and hoards one color.
    Rusher,
    /// Takes tickets whenever it has nothing ready to build.
    Collector,
    /// Steady, but builds or washes out whatever a rival visibly needs first.
    Blocker,
}

fn style_action(g: &Game, id: &str, style: Style) -> Option<Action> {
    let p = g.player(id)?;
    match style {
        Style::Level(level) => ai::next_action_at(g, id, level),
        Style::Blocker => ai::next_action_at(g, id, AiLevel::Sharp),
        Style::Collector => {
            if p.ticket_offer.is_empty()
                && g.is_active(id)
                && g.phase == TurnPhase::Start
                && g.last_round_by.is_none()
            {
                let wanted = ai::wanted_routes(g, id);
                if p.cars > 9
                    && g.can_take_tickets(id).is_ok()
                    && !wanted.iter().any(|r| !g.payments(id, r).is_empty())
                {
                    return Some(Action::DrawTickets);
                }
            }
            ai::next_action_at(g, id, AiLevel::Steady)
        }
        Style::Rusher => {
            if !p.ticket_offer.is_empty() || g.phase == TurnPhase::ChoosingTickets {
                return ai::next_action_at(g, id, AiLevel::Easy);
            }
            if !g.is_active(id) {
                return None;
            }
            if g.phase == TurnPhase::Start {
                let best = g
                    .routes()
                    .filter(|r| !g.payments(id, r).is_empty())
                    .max_by_key(|r| r.length);
                if let Some(r) = best {
                    if r.length >= 4
                        || p.hand.len() >= 9
                        || g.last_round_by.is_some()
                        || p.cars <= 6
                    {
                        return Some(Action::ClaimRoute {
                            route: r.id,
                            color: None,
                        });
                    }
                }
            }
            let slot = g
                .market
                .iter()
                .enumerate()
                .filter(|(s, c)| g.can_draw(Some(*s)) && **c != Card::Wild)
                .max_by_key(|(_, c)| p.hand_count(**c))
                .filter(|(_, c)| p.hand_count(**c) >= 1)
                .map(|(s, _)| s);
            if let Some(s) = slot {
                return Some(Action::DrawCard { slot: Some(s) });
            }
            if g.can_draw(None) {
                return Some(Action::DrawCard { slot: None });
            }
            ai::next_action_at(g, id, AiLevel::Steady)
        }
    }
}

#[derive(Default)]
struct Tally {
    games: usize,
    turns: u32,
    share: f32,
    contested: usize,
    done: usize,
    failed: usize,
    closed: usize,
    stalls: usize,
    washouts: usize,
    rights: usize,
    clears: usize,
    wins: Vec<usize>,
    block_flips: usize,
    strand_flips: usize,
    wash_flips: usize,
}

fn run(seats: usize, length: GameLength, styles: &[Style], n: u64, tally: &mut Tally) {
    use std::collections::HashSet;
    tally.wins.resize(seats, 0);
    for seed in 0..n {
        let mut g = bot_table(
            seats,
            length,
            AiLevel::Steady,
            seed * 131 + 7 + seats as u64 * 1000,
        );
        let style_of = |g: &Game, id: &str| {
            styles[g.players.iter().position(|p| p.id == id).unwrap() % styles.len()]
        };
        let mut hit: HashSet<(String, u16)> = HashSet::new();
        let mut washed_hit: HashSet<(String, u16)> = HashSet::new();
        let mut steps = 0;
        let mut stalled = false;
        while g.stage == Stage::Playing && steps < 6000 {
            steps += 1;
            let id = next_mover(&g);
            let Some(action) = style_action(&g, &id, style_of(&g, &id)) else {
                stalled = true;
                break;
            };
            if let Action::ClaimRoute { route, .. } | Action::Washout { route } = &action {
                let wash = matches!(action, Action::Washout { .. });
                let mut any = false;
                for p in g.players.iter().filter(|p| p.id != id) {
                    for t in p.tickets.iter().filter(|t| !g.ticket_done(&p.id, t)) {
                        if g.way(&p.id, &t.from, &t.to, None)
                            .map(|w| w.routes.iter().any(|r| r.id == *route))
                            .unwrap_or(false)
                        {
                            any = true;
                            if wash {
                                washed_hit.insert((p.id.clone(), t.id));
                            } else {
                                hit.insert((p.id.clone(), t.id));
                            }
                        }
                    }
                }
                if any && !wash {
                    tally.contested += 1;
                }
            }
            if g.apply(&id, action).is_err() {
                stalled = true;
                break;
            }
        }
        if stalled || g.stage != Stage::Finished {
            tally.stalls += 1;
            continue;
        }
        tally.games += 1;
        tally.turns += g.turn / seats as u32;
        let total: u32 = g
            .routes()
            .filter(|r| r.twin.map(|t| seats >= 4 || r.id < t).unwrap_or(true))
            .map(|r| r.length as u32)
            .sum();
        let claimed: u32 = g
            .routes()
            .filter(|r| g.owners.contains_key(&r.id))
            .map(|r| r.length as u32)
            .sum();
        tally.share += claimed as f32 / total as f32;
        tally.washouts += g
            .log
            .iter()
            .filter(|e| matches!(e, LogEntry::Washout { .. }))
            .count();
        tally.rights += g
            .log
            .iter()
            .filter(|e| matches!(e, LogEntry::Rights { .. }))
            .count();
        tally.clears += g
            .log
            .iter()
            .filter(|e| matches!(e, LogEntry::MarketCleared))
            .count();
        let (mut unblocked, mut unstranded, mut unwashed) = (Vec::new(), Vec::new(), Vec::new());
        for p in &g.players {
            tally.done += p.tickets_done;
            tally.failed += p.tickets_failed;
            tally.closed += p
                .lost
                .iter()
                .filter(|l| matches!(l.cause, LostCause::Closed { .. }))
                .count();
            let failed: Vec<&Ticket> = p
                .tickets
                .iter()
                .filter(|t| !g.ticket_done(&p.id, t))
                .collect();
            let worth = |pred: &dyn Fn(&Ticket) -> bool| -> i32 {
                failed
                    .iter()
                    .filter(|t| pred(t))
                    .map(|t| 2 * t.points as i32)
                    .sum()
            };
            let blocked = worth(&|t| hit.contains(&(p.id.clone(), t.id)));
            let washed = worth(&|t| washed_hit.contains(&(p.id.clone(), t.id)));
            // Stranded: still possible when the game ended on them.
            let stranded = if g.last_round_by.as_deref() == Some(&p.id) {
                0
            } else {
                worth(&|t| {
                    g.way(&p.id, &t.from, &t.to, None)
                        .map(|w| w.cars <= p.cars as u32)
                        .unwrap_or(false)
                })
            };
            unblocked.push((p.score() + blocked, p.id.clone()));
            unwashed.push((p.score() + washed, p.id.clone()));
            unstranded.push((p.score() + stranded, p.id.clone()));
        }
        let top =
            |v: &Vec<(i32, String)>| v.iter().max_by_key(|(s, _)| *s).map(|(_, id)| id.clone());
        tally.block_flips += (top(&unblocked) != g.winner_id) as usize;
        tally.wash_flips += (top(&unwashed) != g.winner_id) as usize;
        tally.strand_flips += (top(&unstranded) != g.winner_id) as usize;
        if let Some(w) = &g.winner_id {
            tally.wins[g.players.iter().position(|p| &p.id == w).unwrap()] += 1;
        }
    }
}

#[test]
#[ignore]
fn measure_tables() {
    let n: u64 = std::env::var("ZN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(150);
    for length in [GameLength::Quick, GameLength::Full] {
        for seats in 2..=5usize {
            for level in [AiLevel::Steady, AiLevel::Sharp] {
                let mut t = Tally::default();
                run(seats, length, &[Style::Level(level)], n, &mut t);
                let g = t.games.max(1) as f32;
                let players = g * seats as f32;
                println!(
                    "AFTER {length:?} {seats}p {level:?}: turns/player {:.1} share {:.0}% contested/game {:.1} done/p {:.2} failed/p {:.2} closed/p {:.2} block flips {:.0}% strand flips {:.0}% washouts/game {:.2} wash flips {:.0}% rights/game {:.2} clears/game {:.2} wins {:?} stalls {}",
                    t.turns as f32 / g,
                    t.share * 100.0 / g,
                    t.contested as f32 / g,
                    t.done as f32 / players,
                    t.failed as f32 / players,
                    t.closed as f32 / players,
                    t.block_flips as f32 * 100.0 / g,
                    t.strand_flips as f32 * 100.0 / g,
                    t.washouts as f32 / g,
                    t.wash_flips as f32 * 100.0 / g,
                    t.rights as f32 / g,
                    t.clears as f32 / g,
                    t.wins,
                    t.stalls
                );
            }
        }
    }
}

#[test]
#[ignore]
fn measure_sharp() {
    let n: u64 = std::env::var("ZN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(200);
    for seats in [2usize, 3, 4] {
        let mut wins = [0usize; 2];
        for (order, styles) in [
            [Style::Level(AiLevel::Steady), Style::Level(AiLevel::Sharp)],
            [Style::Level(AiLevel::Sharp), Style::Level(AiLevel::Steady)],
        ]
        .iter()
        .enumerate()
        {
            let mut t = Tally::default();
            run(seats, GameLength::Quick, styles, n / 2, &mut t);
            for (s, w) in t.wins.iter().enumerate() {
                wins[if s % 2 == 0 { order } else { 1 - order }] += w;
            }
        }
        let mut t = Tally::default();
        run(
            seats,
            GameLength::Quick,
            &[Style::Level(AiLevel::Sharp)],
            n,
            &mut t,
        );
        println!(
            "SHARP {seats}p Steady vs Sharp {} - {}; Sharp table wins by seat {:?}",
            wins[0], wins[1], t.wins
        );
    }
}

#[test]
#[ignore]
fn measure_styles() {
    let n: u64 = std::env::var("ZN")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(150);
    let all = [
        Style::Level(AiLevel::Easy),
        Style::Level(AiLevel::Steady),
        Style::Level(AiLevel::Sharp),
        Style::Rusher,
        Style::Collector,
        Style::Blocker,
    ];
    for seats in [2usize, 4] {
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                let mut wins = [0usize; 2];
                for (order, styles) in [[*a, *b], [*b, *a]].iter().enumerate() {
                    let mut t = Tally::default();
                    run(seats, GameLength::Quick, styles, n / 2, &mut t);
                    for (s, w) in t.wins.iter().enumerate() {
                        let side = if s % 2 == 0 { order } else { 1 - order };
                        wins[side] += w;
                    }
                }
                println!("STYLE {seats}p {a:?} vs {b:?}: {} - {}", wins[0], wins[1]);
            }
        }
    }
}
