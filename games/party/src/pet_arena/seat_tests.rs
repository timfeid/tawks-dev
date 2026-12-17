use super::*;
use crate::bout::{ArenaAction, ArenaCommand};

const TICK: f32 = 1.0 / 60.0;

fn room(short: bool, split: bool) -> PetArena {
    PetArena::new_room(short, split, 0.7, 9)
}
fn command(game: &mut PetArena, seat: u8, command: ArenaCommand) {
    game.arena_action(seat, ArenaAction::Command(command));
}
fn tick(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    tick_without(game, &[], seconds)
}
/// Ticks with a bot minding the given seats, as the room does for someone
/// whose connection dropped.
fn tick_without(game: &mut PetArena, gone: &[u8], seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds / TICK).round() as usize {
        let inputs = gone.iter().map(|seat| (*seat, game.absent_input(*seat, TICK)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
    }
    events
}
fn seat(game: &PetArena, seat: u8) -> &Fighter {
    game.players.iter().find(|p| p.seat == seat).unwrap()
}
fn join(game: &mut PetArena, seat: u8, prefer: &[u8]) -> Result<bool, SeatError> {
    game.join_seat(&Contestant::person(seat), prefer, None)
}
fn place(game: &PetArena, at: u8) -> u8 {
    let p = seat(game, at);
    p.team * 4 + p.slot as u8
}
fn people(game: &PetArena, team: u8) -> usize {
    game.players.iter().filter(|p| p.team == team && !p.is_bot).count()
}
fn has(events: &[Value], kind: &str) -> bool {
    events.iter().any(|event| event["kind"] == kind)
}
fn flow(game: &PetArena) -> Value {
    game.snapshot()["draft_flow"].clone()
}

#[test]
fn the_room_opens_with_every_seat_a_bot_and_its_clock_never_ends_the_draft() {
    for short in [false, true] {
        let mut game = room(short, false);
        let seats = if short { 6 } else { 8 };
        assert_eq!(game.players.len(), seats);
        assert!(game.players.iter().all(|p| p.is_bot && p.phantom && p.seat >= 8));
        assert_eq!(game.room_stage(), Some(RoomStage::Open));
        tick(&mut game, DRAFT + 30.0);
        assert!(game.time < DRAFT, "nothing is timed before the host begins");
        let view = flow(&game);
        assert!(view["room"] == true && view["open"] == true && view["bots_locked"] == false);
        assert!(view["last_call"].is_null() && view["ends_in"].is_null());
        assert_eq!(game.begin(), Err(SeatError::Nobody));
    }
    assert!(PetArena::new(1, &[Contestant::person(0)], 3).room_stage().is_none());
}

#[test]
fn a_joiner_is_seated_where_the_room_suggests_and_told_why() {
    // With nothing to go on: the first position the team's people lack.
    let mut game = room(false, false);
    assert_eq!(join(&mut game, 0, &[]), Ok(false));
    let events = tick(&mut game, TICK);
    let joined = events.iter().find(|e| e["kind"] == "crownfall_seat_joined").unwrap();
    assert!(joined["seat"] == 0 && joined["team"] == 0 && joined["position"] == 0
        && joined["reason"] == "team_needs" && joined["late"] == false);
    let me = seat(&game, 0);
    assert!(!me.is_bot && !me.phantom && !me.selected && me.team == 0 && me.position == Some(0));
    assert!(champion_allowed(0, me.champ), "the card opens on a champion that suits the seat");
    let view = game.snapshot();
    let entry = view["players"].as_array().unwrap().iter().find(|p| p["seat"] == 0).unwrap();
    assert!(entry["suggested"] == true && entry["reason"] == "team_needs");
    assert_eq!(game.players.len(), 8, "a bot's seat is taken over, not added");

    // The most played position that is open, in the order sent.
    assert_eq!(join(&mut game, 1, &[0, 3, 1]), Ok(false));
    assert_eq!((seat(&game, 1).position, seat(&game, 1).seating.suggested), (Some(3), Some("played")));
    assert_eq!(join(&mut game, 2, &[3, 0]), Ok(false));
    assert_eq!((seat(&game, 2).position, seat(&game, 2).seating.suggested), (Some(1), Some("team_needs")));
    // The last one left on the side people share.
    assert_eq!(join(&mut game, 3, &[0]), Ok(false));
    assert_eq!((seat(&game, 3).position, seat(&game, 3).seating.suggested), (Some(2), Some("only_open")));
    assert!((0..4).all(|at| seat(&game, at).team == 0));
    assert_eq!(join(&mut game, 4, &[]), Err(SeatError::Full { together: true }));
    assert_eq!(SeatError::Full { together: true }.to_string(),
        "Every seat on Blue is taken. The host can switch to two teams.");

    // Accepting is naming your own seat; picking another clears the suggestion too.
    let own = place(&game, 0);
    command(&mut game, 0, ArenaCommand::TradeSeat { seat: own });
    tick(&mut game, TICK);
    assert!(seat(&game, 0).seating.suggested.is_none() && place(&game, 0) == own);
    game.leave_seat(3);
    command(&mut game, 1, ArenaCommand::TradeSeat { seat: 2 });
    tick(&mut game, TICK);
    assert!(seat(&game, 1).seating.suggested.is_none() && seat(&game, 1).position == Some(2));
    // Locking a champion in accepts the seat as well.
    command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 5 });
    tick(&mut game, TICK);
    assert!(seat(&game, 2).selected && seat(&game, 2).seating.suggested.is_none());
    assert_eq!(join(&mut game, 2, &[0]), Err(SeatError::Seated));

    // A person seated by suggestion who then says what they play is moved.
    let mut game = room(false, false);
    join(&mut game, 0, &[]).unwrap();
    assert_eq!(seat(&game, 0).position, Some(0));
    assert_eq!(join(&mut game, 0, &[2, 1]), Ok(false));
    assert_eq!((seat(&game, 0).position, seat(&game, 0).seating.suggested), (Some(2), Some("played")));

    // Rush has no positions: joining seats you.
    let mut game = room(true, false);
    join(&mut game, 0, &[1]).unwrap();
    let me = seat(&game, 0);
    assert!(me.team == 0 && me.position.is_none() && me.seating.suggested == Some("seat"));
}

#[test]
fn two_teams_seat_people_on_the_side_with_fewer_and_refuse_a_move_that_unbalances() {
    let mut game = room(false, true);
    for person in 0..4 { join(&mut game, person, &[1]).unwrap(); }
    assert_eq!((people(&game, 0), people(&game, 1)), (2, 2));
    assert_eq!(seat(&game, 0).position, Some(1), "the first asks for Carry and has it");
    assert_eq!((seat(&game, 1).team, seat(&game, 1).position), (1, Some(1)));
    // An open seat on your own side is yours for the click.
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 3 });
    let events = tick(&mut game, TICK);
    assert!(has(&events, "crownfall_seat_taken") && seat(&game, 0).position == Some(3));
    // Crossing over would leave Blue 1 and Red 3.
    command(&mut game, 0, ArenaCommand::TradeSeat { seat: 4 });
    let events = tick(&mut game, TICK);
    let refused = events.iter().find(|e| e["kind"] == "crownfall_seat_refused").unwrap();
    assert!(refused["seat"] == 0 && refused["why"] == "balance" && refused["blue"] == 1
        && refused["red"] == 3);
    assert_eq!(seat(&game, 0).team, 0);
    // With five the odd one may cross: 3 and 2 becomes 2 and 3.
    join(&mut game, 4, &[]).unwrap();
    assert_eq!((people(&game, 0), people(&game, 1)), (3, 2));
    command(&mut game, 4, ArenaCommand::TradeSeat { seat: 6 });
    tick(&mut game, TICK);
    assert_eq!((people(&game, 0), people(&game, 1)), (2, 3));

    // Together: Red is the bots' side.
    let mut game = room(false, false);
    join(&mut game, 0, &[]).unwrap();
    command(&mut game, 0, ArenaCommand::TradeSeat { seat: 5 });
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_seat_refused" && e["why"] == "together"));
    assert_eq!(seat(&game, 0).team, 0);
}

#[test]
fn the_host_switches_between_together_and_two_teams() {
    let mut game = room(false, true);
    for person in 0..6 { join(&mut game, person, &[]).unwrap(); }
    assert_eq!((people(&game, 0), people(&game, 1)), (3, 3));
    let refusal = game.set_split(false).unwrap_err();
    assert_eq!(refusal, SeatError::Together { open: 1, people: 3 });
    assert_eq!(refusal.to_string(),
        "Blue has 1 open seat and Red has 3 people. Someone has to leave first.");
    assert!(flow(&game)["split"] == true && people(&game, 1) == 3, "a refusal moves nobody");
    game.leave_seat(0);
    game.leave_seat(2);
    game.leave_seat(1);
    assert_eq!((people(&game, 0), people(&game, 1)), (1, 2));
    assert_eq!(game.set_split(false), Ok(()));
    assert_eq!((people(&game, 0), people(&game, 1)), (3, 0), "Red's people moved to Blue");
    assert_eq!(flow(&game)["split"], false);
    assert_eq!(game.set_split(true), Ok(()));
    assert_eq!(flow(&game)["split"], true);
}

#[test]
fn a_swap_is_asked_answered_cancelled_or_lapses() {
    let mut game = room(false, true);
    join(&mut game, 0, &[1]).unwrap();
    join(&mut game, 1, &[2]).unwrap();
    join(&mut game, 2, &[0]).unwrap();
    assert_eq!((place(&game, 0), place(&game, 1), place(&game, 2)), (1, 6, 0));
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 5 });
    command(&mut game, 1, ArenaCommand::DraftConfirm { champion: 8 });
    tick(&mut game, 0.1);

    // Asked: the other person is shown it with ten seconds to answer.
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 6 });
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_asked" && e["from"] == 0
        && e["to"] == 1 && e["seconds"] == SWAP_SECONDS));
    let swaps = flow(&game)["swaps"].clone();
    assert!(swaps[0]["from"] == 0 && swaps[0]["to"] == 1 && swaps[0]["left"].as_f64().unwrap() > 9.0);
    // One request at a time for each of the two.
    command(&mut game, 2, ArenaCommand::SwapAsk { seat: 6 });
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 0 });
    let events = tick(&mut game, 2.0 * TICK);
    assert_eq!(events.iter().filter(|e| e["kind"] == "crownfall_swap_refused" && e["why"] == "busy")
        .count(), 2);
    assert_eq!(place(&game, 0), 1, "nothing moves until the answer");

    // No.
    command(&mut game, 1, ArenaCommand::SwapAnswer { yes: false });
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_over" && e["why"] == "no"));
    assert_eq!((place(&game, 0), place(&game, 1)), (1, 6));
    // Not again to the same person for twenty seconds; someone else is fine.
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 6 });
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_refused" && e["why"] == "cooldown"
        && e["seconds"].as_f64().unwrap() > 19.0));
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 0 });
    let events = tick(&mut game, TICK);
    assert!(has(&events, "crownfall_swap_asked"));
    // Cancelled by the asker: no cool-down.
    command(&mut game, 0, ArenaCommand::SwapCancel);
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_over" && e["why"] == "cancelled"));
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 0 });
    assert!(has(&tick(&mut game, TICK), "crownfall_swap_asked"));

    // Ten seconds of silence is a No.
    let events = tick(&mut game, SWAP_SECONDS + 0.1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_over" && e["why"] == "lapsed"));
    assert_eq!((place(&game, 0), place(&game, 2)), (1, 0));
    assert!(flow(&game)["swaps"].as_array().unwrap().is_empty());

    // Yes, across teams: seats trade and both keep their locked picks.
    tick(&mut game, SWAP_COOLDOWN);
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 6 });
    tick(&mut game, TICK);
    command(&mut game, 1, ArenaCommand::SwapAnswer { yes: true });
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_done" && e["from"] == 0 && e["to"] == 1));
    assert_eq!((place(&game, 0), place(&game, 1)), (6, 1));
    assert_eq!((seat(&game, 0).team, seat(&game, 0).position), (1, Some(2)));
    assert_eq!((seat(&game, 1).team, seat(&game, 1).position), (0, Some(1)));
    assert!(seat(&game, 0).selected && seat(&game, 0).champ == 5);
    assert!(seat(&game, 1).selected && seat(&game, 1).champ == 8);
    assert_eq!((people(&game, 0), people(&game, 1)), (2, 1), "a swap never changes the count");

    // A locked team mate on the new side holds the pick: back to choosing.
    command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 5 });
    tick(&mut game, 0.1);
    assert!(seat(&game, 2).selected && seat(&game, 2).team == 0);
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 1 });
    tick(&mut game, TICK);
    command(&mut game, 1, ArenaCommand::SwapAnswer { yes: true });
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_draft_taken" && e["seat"] == 0
        && e["why"] == "swap"));
    assert!(!seat(&game, 0).selected && seat(&game, 0).team == 0);
    assert!(seat(&game, 1).selected && seat(&game, 1).team == 1);

    // A request to someone who drops lapses as a No.
    tick(&mut game, SWAP_COOLDOWN);
    command(&mut game, 0, ArenaCommand::SwapAsk { seat: 0 });
    tick(&mut game, TICK);
    let events = tick_without(&mut game, &[2], 0.1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_swap_over" && e["why"] == "away"));
    // A bot never answers: its seat is taken with the click.
    command(&mut game, 1, ArenaCommand::SwapAsk { seat: 7 });
    let events = tick(&mut game, TICK);
    assert!(has(&events, "crownfall_seat_taken") && !has(&events, "crownfall_swap_asked"));
}

#[test]
fn start_goes_to_last_call_or_straight_to_three_seconds() {
    for short in [false, true] {
        let call = if short { LAST_CALL_RUSH } else { LAST_CALL_CLASH };
        // Everyone locked in: Starting in 3.
        let mut game = room(short, false);
        join(&mut game, 0, &[]).unwrap();
        command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
        tick(&mut game, 20.0);
        assert!(game.time < DRAFT, "no clock before Start, locked in or not");
        assert_eq!(game.begin(), Ok(()));
        let events = tick(&mut game, TICK);
        assert!(events.iter().any(|e| e["kind"] == "crownfall_starting" && e["seconds"] == 3.0));
        assert_eq!(game.room_stage(), Some(RoomStage::Call));
        let view = flow(&game);
        assert!(view["open"] == false && view["last_call"].is_null()
            && view["ends_in"].as_f64().unwrap() > 2.9);
        tick(&mut game, DRAFT_SETTLE - 0.2);
        assert!(game.time < DRAFT);
        tick(&mut game, 0.3);
        assert!(game.time >= DRAFT && game.room_stage() == Some(RoomStage::Match), "short {short}");

        // Someone still choosing: Last call, and three seconds after the last lock.
        let mut game = room(short, false);
        join(&mut game, 0, &[]).unwrap();
        join(&mut game, 1, &[]).unwrap();
        command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
        tick(&mut game, 0.1);
        game.begin().unwrap();
        let events = tick(&mut game, TICK);
        assert!(events.iter().any(|e| e["kind"] == "crownfall_last_call" && e["seconds"] == call));
        let view = flow(&game);
        assert!((view["last_call"].as_f64().unwrap() as f32 - call).abs() < 0.1 && view["ends_in"].is_null());
        tick(&mut game, 5.0);
        assert!((flow(&game)["last_call"].as_f64().unwrap() as f32 - (call - 5.0)).abs() < 0.2);
        command(&mut game, 1, ArenaCommand::DraftConfirm { champion: 5 });
        tick(&mut game, 0.1);
        assert!(flow(&game)["last_call"].is_null() && flow(&game)["ends_in"].as_f64().unwrap() > 2.5);
        // Taking a lock back stops the three seconds; the Last call clock kept running.
        command(&mut game, 1, ArenaCommand::DraftUnconfirm);
        tick(&mut game, 4.0);
        assert!(game.time < DRAFT);
        assert!((flow(&game)["last_call"].as_f64().unwrap() as f32 - (call - 9.2)).abs() < 0.3);
        command(&mut game, 1, ArenaCommand::DraftConfirm { champion: 5 });
        tick(&mut game, DRAFT_SETTLE - 0.3);
        assert!(game.time < DRAFT);
        tick(&mut game, 0.5);
        assert!(game.time >= DRAFT, "short {short}: three seconds after the last lock");

        // The clock runs out: whoever is still choosing plays the card.
        let mut game = room(short, false);
        join(&mut game, 0, &[]).unwrap();
        game.begin().unwrap();
        let card = seat(&game, 0).champ;
        tick(&mut game, call - 0.5);
        assert!(game.time < DRAFT && !seat(&game, 0).selected);
        let events = tick(&mut game, 0.7);
        assert!(events.iter().any(|e| e["kind"] == "crownfall_auto_pick" && e["seat"] == 0
            && e["champ"] == card));
        assert!(game.time >= DRAFT && seat(&game, 0).selected, "short {short}");
    }
    // Someone who joins during the three seconds makes it a Last call.
    let mut game = room(false, false);
    join(&mut game, 0, &[]).unwrap();
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    tick(&mut game, 0.1);
    game.begin().unwrap();
    tick(&mut game, 1.0);
    join(&mut game, 1, &[]).unwrap();
    tick(&mut game, 5.0);
    assert!(game.time < DRAFT);
    assert!((flow(&game)["last_call"].as_f64().unwrap() as f32 - (LAST_CALL_CLASH - 5.0)).abs() < 0.2);
    // Everyone gets up again: the room is open until the host begins anew.
    game.leave_seat(0);
    game.leave_seat(1);
    tick(&mut game, 0.1);
    assert_eq!(game.room_stage(), Some(RoomStage::Open));
    assert!(flow(&game)["bots_locked"] == false);
    tick(&mut game, LAST_CALL_CLASH + 5.0);
    assert!(game.time < DRAFT);

    // Solo practice begins by itself on the lock.
    let mut game = room(true, false);
    game.start_when_ready(true);
    join(&mut game, 0, &[]).unwrap();
    tick(&mut game, 10.0);
    assert_eq!(game.room_stage(), Some(RoomStage::Open));
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    tick(&mut game, DRAFT_SETTLE + 0.3);
    assert!(game.time >= DRAFT);
}

#[test]
fn bots_pick_at_last_call_and_fill_what_the_people_lack() {
    for seed in 0..30 {
        let mut game = PetArena::new_room(false, false, 0.7, seed);
        join(&mut game, 0, &[]).unwrap();
        join(&mut game, 1, &[]).unwrap();
        // Two Casters: the people lack a Frontline, a Carry and a Support.
        command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 0 });
        command(&mut game, 1, ArenaCommand::DraftConfirm { champion: 2 });
        tick(&mut game, 5.0);
        assert_eq!(flow(&game)["bots_locked"], false, "no bot has picked before the call");
        let before = game.players.iter().filter(|p| p.is_bot).map(|p| (p.seat, p.champ))
            .collect::<Vec<_>>();
        tick(&mut game, 5.0);
        assert_eq!(before, game.players.iter().filter(|p| p.is_bot).map(|p| (p.seat, p.champ))
            .collect::<Vec<_>>());
        game.begin().unwrap();
        tick(&mut game, TICK);
        assert_eq!(flow(&game)["bots_locked"], true);
        let team = game.players.iter().filter(|p| p.team == 0).collect::<Vec<_>>();
        let classes = team.iter().map(|p| class_of(p.champ)).collect::<Vec<_>>();
        assert!(classes.contains(&Class::Frontline) && classes.contains(&Class::Carry),
            "seed {seed}: {classes:?}");
        let mut champions = team.iter().map(|p| p.champ).collect::<Vec<_>>();
        champions.sort_unstable();
        champions.dedup();
        assert_eq!(champions.len(), 4, "seed {seed}: nobody doubles up");
    }
    // A person who locks a bot's champion afterwards gets it; the bot picks again.
    let mut game = room(false, false);
    join(&mut game, 0, &[]).unwrap();
    join(&mut game, 1, &[]).unwrap();
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 0 });
    tick(&mut game, 0.1);
    game.begin().unwrap();
    tick(&mut game, 0.1);
    let held = game.players.iter().find(|p| p.team == 0 && p.is_bot).unwrap().champ;
    command(&mut game, 1, ArenaCommand::DraftConfirm { champion: held as u8 });
    let events = tick(&mut game, 0.2);
    assert!(seat(&game, 1).selected && seat(&game, 1).champ == held);
    assert_eq!(game.players.iter().filter(|p| p.team == 0 && p.champ == held).count(), 1);
    assert!(has(&events, "crownfall_bot_pick"));
}

#[test]
fn a_drop_in_the_open_room_holds_the_seat_a_minute_and_in_last_call_for_the_match() {
    let mut game = room(false, false);
    join(&mut game, 0, &[]).unwrap();
    join(&mut game, 1, &[]).unwrap();
    command(&mut game, 1, ArenaCommand::DraftPreview { champion: 5 });
    tick(&mut game, 0.1);
    let events = tick_without(&mut game, &[1], 30.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_player_left" && e["seat"] == 1
        && e["why"].is_null()), "the drop is told once, as a drop");
    let entry = |game: &PetArena, at: u8| game.snapshot()["players"].as_array().unwrap().iter()
        .find(|p| p["seat"] == at).cloned();
    let away = entry(&game, 1).unwrap();
    assert!(away["absent"] == true && (away["away_left"].as_f64().unwrap() - 30.0).abs() < 0.5);
    assert!(!seat(&game, 1).selected && seat(&game, 1).champ == 5, "pick and lock are kept as they were");
    // Back inside the minute: the seat is theirs and the count starts over.
    tick(&mut game, 0.2);
    assert!(entry(&game, 1).unwrap()["absent"] == false && entry(&game, 1).unwrap()["away_left"].is_null());
    tick_without(&mut game, &[1], AWAY_HOLD - 1.0);
    assert!(entry(&game, 1).is_some());
    let events = tick_without(&mut game, &[1], 1.2);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_player_left" && e["seat"] == 1
        && e["why"] == "away"));
    assert!(entry(&game, 1).is_none(), "after a minute the seat is open again");
    assert_eq!(game.players.iter().filter(|p| !p.is_bot).count(), 1);
    assert_eq!(join(&mut game, 1, &[]), Ok(false), "coming back later is a normal join");

    // In Last call the seat is held, the room does not wait for them, and a
    // bot plays the champion on their card from the gates until they return.
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    command(&mut game, 1, ArenaCommand::DraftPreview { champion: 5 });
    tick(&mut game, 0.1);
    game.begin().unwrap();
    tick(&mut game, 1.0);
    let events = tick_without(&mut game, &[1], DRAFT_SETTLE + 0.5);
    assert!(game.time >= DRAFT, "a missing person does not hold the start");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_auto_pick" && e["seat"] == 1 && e["champ"] == 5));
    let held = seat(&game, 1);
    assert!(!held.is_bot && held.selected && held.absent());
    let from = (held.runner.x, held.runner.z);
    tick_without(&mut game, &[1], MATCH_HOLD + 6.0);
    let held = seat(&game, 1);
    assert!((held.runner.x - from.0).hypot(held.runner.z - from.1) > 1.0, "the bot plays it");
    assert!(entry(&game, 1).unwrap()["away_left"].is_null());
    let events = tick(&mut game, 0.1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_player_back" && e["seat"] == 1));
    assert!(game.snapshot_for(Some(1)).unwrap()["back_in_control"].as_f64().unwrap() > 2.0);
}

/// Out of the hut and well short of the lanes: nothing fights here early on.
const QUIET_SPOT: (f32, f32) = (HUT_POS[0].0 + 9.0, HUT_POS[0].1);

fn running(split: bool) -> PetArena {
    let mut game = room(false, split);
    join(&mut game, 0, &[]).unwrap();
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    tick(&mut game, 0.1);
    game.begin().unwrap();
    tick(&mut game, DRAFT_SETTLE + MATCH_HOLD + 1.0);
    assert_eq!(game.room_stage(), Some(RoomStage::Match));
    game
}

#[test]
fn a_late_joiner_is_offered_bot_seats_only_and_takes_over_where_it_is_safe() {
    let mut game = running(false);
    assert_eq!(game.snapshot()["late_join"]["open"], true);
    // Out of the hut and in a fight: the takeover waits.
    let bot = game.players.iter().position(|p| p.is_bot && p.team == 0 && p.position == Some(1)).unwrap();
    {
        let p = &mut game.players[bot];
        p.runner = Runner::at(QUIET_SPOT.0, QUIET_SPOT.1).with_width(p.width);
        p.level = 6;
        p.gold = 640;
        p.items[0] = 4;
        p.refit();
        p.hp = p.stats().health;
        p.seating.quiet = 0.0;
    }
    let bot_seat = game.players[bot].seat;
    let champion = game.players[bot].champ;
    assert_eq!(game.join_seat(&Contestant::person(1), &[1], None), Ok(true));
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_seat_joining" && e["seat"] == 1
        && e["bot_seat"] == bot_seat && e["champ"] == champion));
    let waiting = game.snapshot()["players"].as_array().unwrap().iter()
        .find(|p| p["seat"] == bot_seat).cloned().unwrap();
    assert!(waiting["joining"] == 1 && waiting["bot"] == true);
    assert!(game.players[bot].is_bot && !game.players.iter().any(|p| p.seat == 1));
    // Keep it fighting: every tick it has just taken champion damage.
    for _ in 0..(3.0 / TICK) as usize {
        game.players[bot].seating.quiet = 0.0;
        game.players[bot].runner = Runner::at(QUIET_SPOT.0, QUIET_SPOT.1);
        tick(&mut game, TICK);
    }
    assert!(game.players[bot].is_bot, "still in the fight after three seconds");
    // Five quiet seconds later the seat is theirs, with everything the bot had.
    let mut events = Vec::new();
    for _ in 0..((JOIN_QUIET + 0.2) / TICK) as usize {
        game.players[bot].runner = Runner::at(QUIET_SPOT.0, QUIET_SPOT.1);
        game.step(&[], TICK, &mut events);
        if !game.players[bot].is_bot { break; }
    }
    let joined = events.iter().find(|e| e["kind"] == "crownfall_seat_joined").unwrap();
    assert!(joined["seat"] == 1 && joined["late"] == true && joined["champ"] == champion
        && joined["position"] == 1, "the feed is told who took which seat");
    let me = seat(&game, 1);
    assert!(!me.is_bot && !me.phantom && me.selected);
    assert_eq!((me.champ, me.items[0]), (champion, 4));
    assert!(me.level >= 6 && (640..700).contains(&me.gold), "{} {}", me.level, me.gold);
    assert!(game.snapshot_for(Some(1)).unwrap()["back_in_control"].as_f64().unwrap() > 2.0);

    // Never a seat held for someone who dropped; and a waiting seat is not offered twice.
    tick_without(&mut game, &[1], 0.5);
    assert!(seat(&game, 1).absent());
    assert_eq!(game.join_seat(&Contestant::person(2), &[], Some(place(&game, 1))),
        Err(SeatError::NotOpen));
    assert_eq!(game.join_seat(&Contestant::person(2), &[], Some(2)), Ok(true));
    assert_eq!(game.join_seat(&Contestant::person(3), &[], Some(2)), Err(SeatError::NotOpen));
    // Together against bots: only the people's side.
    assert_eq!(game.join_seat(&Contestant::person(3), &[], Some(5)), Err(SeatError::NotOpen));
    // Cancelling while waiting frees the bot.
    assert_eq!(game.leave_seat(2), None);
    let events = tick(&mut game, TICK);
    assert!(has(&events, "crownfall_join_cancelled"));
    assert!(game.players.iter().all(|p| p.seating.joining.is_none()));

    // At the hut, or knocked out, it is at once; after twenty seconds regardless.
    for case in 0..3 {
        let mut game = running(false);
        let bot = game.players.iter().position(|p| p.is_bot && p.team == 0).unwrap();
        game.join_seat(&Contestant::person(1), &[], Some(game.players[bot].team * 4
            + game.players[bot].slot as u8)).unwrap();
        let mut waited = 0.0;
        while game.players[bot].is_bot && waited < JOIN_WAIT + 1.0 {
            let p = &mut game.players[bot];
            p.seating.quiet = 0.0;
            match case {
                0 => p.runner = Runner::at(HUT_POS[0].0, HUT_POS[0].1),
                1 => { p.runner = Runner::at(QUIET_SPOT.0, QUIET_SPOT.1); p.respawn = 5.0; }
                _ => p.runner = Runner::at(QUIET_SPOT.0, QUIET_SPOT.1),
            }
            tick(&mut game, TICK);
            waited += TICK;
        }
        assert!(!game.players[bot].is_bot, "case {case}");
        if case < 2 { assert!(waited < 0.1, "case {case}: {waited}"); }
        else { assert!((waited - JOIN_WAIT).abs() < 0.2, "{waited}"); }
    }

    // Two teams: the side with fewer people, or either when level.
    let mut game = running(true);
    assert_eq!(game.snapshot()["late_join"]["sides"], json!([1]));
    assert_eq!(game.join_seat(&Contestant::person(1), &[], Some(1)), Err(SeatError::NotOpen));
    assert_eq!(game.join_seat(&Contestant::person(1), &[], None), Ok(true));
    assert!(game.players.iter().any(|p| p.team == 1 && p.seating.joining.is_some()));

    // Closed once a Crown is under a fifth of its health.
    let mut game = running(false);
    game.crown_hp[1] = game.crown_max_hp() * 0.19;
    assert_eq!(game.join_seat(&Contestant::person(1), &[], None), Err(SeatError::Closed));
    assert_eq!(game.snapshot()["late_join"]["open"], false);
}

#[test]
fn someone_who_left_is_offered_their_old_seat_first() {
    let mut game = room(false, false);
    join(&mut game, 0, &[]).unwrap();
    join(&mut game, 1, &[3]).unwrap();
    for person in [0, 1] { command(&mut game, person, ArenaCommand::DraftConfirm { champion: 3 + person * 2 }); }
    tick(&mut game, 0.1);
    game.begin().unwrap();
    tick(&mut game, DRAFT_SETTLE + MATCH_HOLD + 1.0);
    let before = (seat(&game, 1).champ, seat(&game, 1).position);
    let bot_seat = game.leave_seat(1).unwrap();
    tick(&mut game, 0.5);
    assert_eq!(game.join_seat(&Contestant::person(1), &[0, 1, 2], None), Ok(true));
    assert_eq!(seat(&game, bot_seat).seating.joining.map(|(who, _)| who), Some(1));
    tick(&mut game, JOIN_WAIT + 0.5);
    assert_eq!((seat(&game, 1).champ, seat(&game, 1).position), before);
}
