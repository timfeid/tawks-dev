use super::*;

const TICK: f32 = 1.0 / 60.0;

fn clash(people: bool, seed: u64) -> PetArena {
    let contestants = (0..8).map(|seat| if people { Contestant::person(seat) }
        else { Contestant::bot(seat, 0.7) }.on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, seed);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    for player in &mut game.players { player.selected = true; }
    // The Bumper Balls duel itself, from its first tick.
    game.portal_games = &["bumper"];
    game.portal_intro = 0.0;
    game
}
fn seat_at(game: &PetArena, team: u8, position: usize) -> u8 {
    game.players.iter().find(|p| p.team == team && p.position == Some(position)).unwrap().seat
}
fn stand_on_pad(game: &mut PetArena, seat: u8) {
    let p = game.players.iter_mut().find(|p| p.seat == seat).unwrap();
    p.runner = Runner::at(PORTALS[p.team as usize].0, PORTALS[p.team as usize].1);
}
fn press(game: &mut PetArena, seat: u8) -> Vec<Value> {
    let mut events = Vec::new();
    game.step(&[(seat, Input { pitch: 1.4, ..Default::default() })], 0.1, &mut events);
    events
}
fn busy_by_team(game: &PetArena) -> [usize; 2] {
    [0, 1].map(|team| game.players.iter().filter(|p| p.team == team && p.busy).count())
}

#[test]
fn party_contests_are_on_in_clash_and_never_in_rush() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut clash = PetArena::new(1, &contestants, 3);
    assert_eq!(clash.snapshot()["portal"]["on"], true);
    clash.configure(&json!({"party_contests": false}));
    assert_eq!(clash.snapshot()["portal"]["on"], true, "a room cannot switch them off");

    let mut rush = PetArena::new_short(&contestants, 3);
    assert_eq!(rush.snapshot()["portal"]["on"], false);
    rush.configure(&json!({"party_contests": true}));
    assert_eq!(rush.snapshot()["portal"]["on"], false, "nor on");
    rush.time = DRAFT + MATCH_HOLD + 1.0;
    for player in &mut rush.players { player.selected = true; }
    stand_on_pad(&mut rush, 0);
    let events = press(&mut rush, 0);
    assert!(rush.portal_queue.is_none());
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_portal_queued"));
}

#[test]
fn a_duel_starts_only_with_one_champion_from_each_team() {
    let mut game = clash(true, 11);
    let (first, mate, enemy) = (seat_at(&game, 0, 3), seat_at(&game, 0, 0), seat_at(&game, 1, 3));
    stand_on_pad(&mut game, first);
    press(&mut game, first);
    assert_eq!(game.portal_queue.as_ref().map(|queue| queue.seat), Some(first));
    assert_eq!(busy_by_team(&game), [0, 0], "waiting is done on the map");

    stand_on_pad(&mut game, mate);
    press(&mut game, mate);
    assert!(game.side_bout.is_none(), "a teammate is not an opponent");
    assert_eq!(busy_by_team(&game), [0, 0]);

    stand_on_pad(&mut game, enemy);
    let events = press(&mut game, enemy);
    let side = game.side_bout.as_ref().expect("an enemy on their pad starts it");
    assert_eq!(side.seats, vec![first, enemy]);
    assert_eq!(busy_by_team(&game), [1, 1]);
    let started = events.iter().find(|e| e["kind"] == "crownfall_portal_match").unwrap();
    assert_eq!(started["seats"], json!([first, enemy]));
    assert_eq!(started["seconds"], PORTAL_DUEL_CAP);
}

#[test]
fn a_duel_never_starts_within_one_team_or_against_a_stand_in() {
    let mut game = clash(true, 12);
    let (first, mate) = (seat_at(&game, 0, 3), seat_at(&game, 0, 0));
    game.start_side_bout([first, mate], &mut Vec::new());
    assert!(game.side_bout.is_none());
    game.start_side_bout([first, 8], &mut Vec::new());
    assert!(game.side_bout.is_none());
    assert_eq!(busy_by_team(&game), [0, 0]);
}

#[test]
fn a_wait_nobody_answers_lapses_and_nobody_leaves_the_map() {
    let mut game = clash(true, 13);
    let seat = seat_at(&game, 0, 3);
    stand_on_pad(&mut game, seat);
    press(&mut game, seat);
    let mut events = Vec::new();
    let mut waited = 0.0;
    while game.portal_queue.is_some() {
        game.step(&[], 0.1, &mut events);
        waited += 0.1;
        assert_eq!(busy_by_team(&game), [0, 0]);
        assert!(game.side_bout.is_none());
        assert!(waited < PORTAL_WAIT + 1.0, "the wait must end");
    }
    assert!(waited > PORTAL_WAIT - 0.5);
    let lapsed = events.iter().filter(|e| e["kind"] == "crownfall_portal_lapsed").collect::<Vec<_>>();
    assert_eq!(lapsed.len(), 1);
    assert_eq!(lapsed[0]["seat"], seat);
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_portal_match"));
    assert_eq!(game.snapshot_for(Some(seat)).unwrap()["game"], "pet_teamfight");
    assert_eq!(game.report().portal_lapses, 1);

    // Both pads rest a little after a lapse, then take a wait again.
    let enemy = seat_at(&game, 1, 3);
    stand_on_pad(&mut game, enemy);
    press(&mut game, enemy);
    assert!(game.portal_queue.is_none());
    game.portal_cd = 0.05;
    game.step(&[], 0.1, &mut Vec::new());
    press(&mut game, enemy);
    assert_eq!(game.portal_queue.as_ref().map(|queue| queue.seat), Some(enemy));
}

#[test]
fn walking_off_the_pad_ends_the_wait() {
    let mut game = clash(true, 14);
    let seat = seat_at(&game, 0, 3);
    stand_on_pad(&mut game, seat);
    press(&mut game, seat);
    game.players.iter_mut().find(|p| p.seat == seat).unwrap().runner = Runner::at(PORTALS[0].0 - 12.0, PORTALS[0].1);
    let mut events = Vec::new();
    game.step(&[], 0.1, &mut events);
    assert!(game.portal_queue.is_none());
    assert!(events.iter().any(|e| e["kind"] == "crownfall_portal_lapsed"));
}

#[test]
fn the_duels_platform_shrinks_to_nothing_so_two_idle_balls_fall_before_the_cap() {
    let mut game = clash(true, 15);
    let seats = [seat_at(&game, 0, 3), seat_at(&game, 1, 3)];
    let gold = seats.map(|seat| game.players.iter().find(|p| p.seat == seat).unwrap().gold);
    let mut events = Vec::new();
    game.start_side_bout(seats, &mut events);
    let radius = |game: &PetArena| game.side_bout.as_ref().unwrap().game.snapshot()["radius"]
        .as_f64().unwrap() as f32;
    let full = radius(&game);
    assert_eq!(game.side_bout.as_ref().unwrap().game.snapshot()["limit"], PORTAL_DUEL_CAP);
    let mut seconds = 0.0;
    while game.side_bout.is_some() {
        game.tick_side_bout(&[], TICK, &mut events);
        seconds += TICK;
        if game.side_bout.is_none() { break; }
        if seconds < PORTAL_DUEL_SHRINK.0 { assert_eq!(radius(&game), full); }
        else if seconds > PORTAL_DUEL_SHRINK.0 + 1.0 { assert!(radius(&game) < full); }
        assert!(seconds < PORTAL_DUEL_SHRINK.1 + 3.0, "nothing is left to stand on by now");
    }
    assert!(seconds > PORTAL_DUEL_SHRINK.0 && seconds < PORTAL_DUEL_CAP - 4.0, "{seconds}");
    let result = events.iter().find(|e| e["kind"] == "crownfall_portal_result").unwrap();
    assert_eq!(result["capped"], false);
    assert_eq!(result["winners"], json!([]), "two that fall together draw");
    assert_eq!(busy_by_team(&game), [0, 0]);
    for (seat, before) in seats.into_iter().zip(gold) {
        let p = game.players.iter().find(|p| p.seat == seat).unwrap();
        assert_eq!(p.gold, before + 10, "a draw pays both as a loss");
    }
    let duel = game.report().portal_duels[0];
    assert_eq!((duel.seats, duel.winner), (seats, None));
}

#[test]
fn the_ball_that_stays_on_longer_wins() {
    let mut game = clash(true, 21);
    let seats = [seat_at(&game, 0, 3), seat_at(&game, 1, 3)];
    let mut events = Vec::new();
    game.start_side_bout(seats, &mut events);
    let view = game.side_bout.as_ref().unwrap().game.snapshot();
    let ball = view["balls"].as_array().unwrap().iter()
        .find(|ball| ball["seat"] == seats[1]).unwrap();
    let (x, z) = (ball["x"].as_f64().unwrap() as f32, ball["z"].as_f64().unwrap() as f32);
    let inward = Input::from_stick(Stick { x: -x / x.hypot(z), z: -z / x.hypot(z) });
    let mut ticks = 0;
    while game.side_bout.is_some() {
        let inputs = if ticks < 12 { vec![(seats[1], inward)] } else { Vec::new() };
        game.tick_side_bout(&inputs, TICK, &mut events);
        ticks += 1;
    }
    let result = events.iter().find(|e| e["kind"] == "crownfall_portal_result").unwrap();
    assert_eq!(result["capped"], false);
    assert_eq!(result["winners"], json!([seats[1]]));
    let duel = game.report().portal_duels[0];
    assert!(duel.seconds < PORTAL_DUEL_SHRINK.1 + 3.0);
    assert_eq!(duel.winner, Some(seats[1]));
}

#[test]
fn at_the_cap_the_ball_nearer_the_middle_wins_and_two_as_near_draw() {
    for (nudge, draw) in [(12, false), (0, true)] {
        let mut game = clash(true, 16);
        let seats = [seat_at(&game, 0, 3), seat_at(&game, 1, 3)];
        let mut events = Vec::new();
        game.start_side_bout(seats, &mut events);
        let view = game.side_bout.as_ref().unwrap().game.snapshot();
        let ball = view["balls"].as_array().unwrap().iter()
            .find(|ball| ball["seat"] == seats[1]).unwrap();
        let (x, z) = (ball["x"].as_f64().unwrap() as f32, ball["z"].as_f64().unwrap() as f32);
        let inward = Input::from_stick(Stick { x: -x / x.hypot(z), z: -z / x.hypot(z) });
        for _ in 0..nudge { game.tick_side_bout(&[(seats[1], inward)], TICK, &mut events); }
        // The shrinking platform ends a duel long before the cap, so the
        // backstop is reached here by moving the duel's clock.
        game.side_bout.as_mut().unwrap().elapsed = PORTAL_DUEL_CAP - TICK * 0.5;
        game.tick_side_bout(&[], TICK, &mut events);
        assert!(game.side_bout.is_none(), "the cap ends the duel");
        let result = events.iter().find(|e| e["kind"] == "crownfall_portal_result").unwrap();
        assert_eq!(result["capped"], true);
        assert_eq!(result["winners"], if draw { json!([]) } else { json!([seats[1]]) });
    }
}

#[test]
fn one_cooldown_closes_both_pads_after_a_duel() {
    let mut game = clash(true, 17);
    let seats = [seat_at(&game, 0, 3), seat_at(&game, 1, 3)];
    game.start_side_bout(seats, &mut Vec::new());
    while game.side_bout.is_some() { game.tick_side_bout(&[], TICK, &mut Vec::new()); }
    assert_eq!(game.portal_cd, PORTAL_COOLDOWN);
    assert_eq!(game.snapshot()["portal"]["cooldown"], PORTAL_COOLDOWN);
    for team in 0..2 {
        let seat = seat_at(&game, team, 0);
        stand_on_pad(&mut game, seat);
        let events = press(&mut game, seat);
        assert!(game.portal_queue.is_none(), "team {team}'s pad is closed too");
        assert!(!events.iter().any(|e| e["kind"] == "crownfall_portal_queued"));
    }
    game.portal_cd = 0.05;
    game.step(&[], 0.1, &mut Vec::new());
    let seat = seat_at(&game, 1, 0);
    press(&mut game, seat);
    assert_eq!(game.portal_queue.as_ref().map(|queue| queue.seat), Some(seat));
}

#[test]
fn only_a_roamer_bot_takes_a_portal_and_only_with_its_team_whole() {
    let mut game = clash(false, 18);
    let (roamer, laner, enemy) = (seat_at(&game, 0, 3), seat_at(&game, 0, 1), seat_at(&game, 1, 3));
    for seat in [roamer, laner] { stand_on_pad(&mut game, seat); }
    assert!(game.bot_input(roamer, TICK).pitch >= 1.35);
    assert!(game.bot_input(laner, TICK).pitch < 1.35, "a lane bot keeps its lane");

    // An enemy waiting does not pull a lane bot off its lane either.
    stand_on_pad(&mut game, enemy);
    press(&mut game, enemy);
    assert!(game.portal_queue.is_some());
    assert!(game.bot_input(laner, TICK).pitch < 1.35);
    assert!(game.bot_input(roamer, TICK).pitch >= 1.35, "the Roamer answers");

    let mate = game.players.iter().position(|p| p.seat == laner).unwrap();
    game.players[mate].respawn = 8.0;
    assert!(game.bot_input(roamer, TICK).pitch < 1.35, "not while a teammate is down");
    game.players[mate].respawn = 0.0;

    // Too far to arrive before the wait ends: it stays at its work.
    let index = game.players.iter().position(|p| p.seat == roamer).unwrap();
    game.players[index].runner = Runner::at(HUT_POS[0].0, HUT_POS[0].1);
    game.time = RIFT_UNLOCK - 60.0;
    game.portal_queue.as_mut().unwrap().remaining = 3.0;
    assert!(!game.bot_can_answer_portal(index));
    assert!(game.bot_input(roamer, TICK).pitch < 1.35);
    game.players[index].runner = Runner::at(PORTALS[0].0 - 5.0, PORTALS[0].1);
    assert!(game.bot_can_answer_portal(index));
}

#[test]
fn a_bot_whose_wait_lapsed_does_not_open_another_for_a_while() {
    let mut game = clash(false, 19);
    let roamer = seat_at(&game, 0, 3);
    stand_on_pad(&mut game, roamer);
    assert!(game.bot_input(roamer, TICK).pitch >= 1.35);
    game.portal_lapsed[0] = Some(game.time);
    assert!(game.bot_input(roamer, TICK).pitch < 1.35);
    game.time += PORTAL_BOT_RETRY + 1.0;
    game.rift = Rift::new(false);
    for p in &mut game.players {
        if p.team == 0 && p.position != Some(3) { p.level = 8; }
    }
    assert!(game.bot_needs_portal_catchup(game.players.iter().position(|p| p.seat == roamer).unwrap()));
    assert!(game.bot_input(roamer, TICK).pitch >= 1.35);
}

#[test]
fn in_a_bot_match_nobody_is_ever_away_without_an_enemy_away_too() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 20);
    let mut events = Vec::new();
    while game.time < DRAFT + 420.0 && game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        game.step(&inputs, TICK, &mut events);
        events.clear();
        let busy = busy_by_team(&game);
        let party_trial = game.side_bout.as_ref().is_some_and(|side| side.party_trial.is_some());
        assert!(busy == [0, 0] || busy == [1, 1] || (party_trial && busy == [4, 4]),
            "away by team: {busy:?}");
        assert_eq!(game.side_bout.is_some(), busy != [0, 0]);
    }
    let report = game.report();
    assert!(!report.portal_duels.is_empty(), "the Roamers meet in the opening");
    assert!(report.portal_duels.len() <= 3, "a duel is an occasional thing");
    for duel in &report.portal_duels {
        assert!(duel.seconds <= PORTAL_DUEL_CAP + 0.1);
        assert!(duel.seconds < PORTAL_DUEL_SHRINK.1 + 3.0, "the platform is gone: {duel:?}");
        let teams = duel.seats.map(|seat| game.players.iter().find(|p| p.seat == seat).unwrap().team);
        assert_ne!(teams[0], teams[1]);
    }
    for pair in report.portal_duels.windows(2) {
        assert!(pair[1].at - pair[0].at >= PORTAL_COOLDOWN, "{pair:?}");
    }
}

#[test]
fn a_person_who_leaves_mid_duel_ends_it_with_both_champions_back_on_the_map() {
    let mut game = clash(true, 22);
    let seats = [seat_at(&game, 0, 3), seat_at(&game, 1, 3)];
    game.start_side_bout(seats, &mut Vec::new());
    assert_eq!(busy_by_team(&game), [1, 1]);
    game.release_seat(seats[0]);
    assert!(game.side_bout.is_none());
    assert_eq!(busy_by_team(&game), [0, 0], "the one who stayed is not left on the platform");
    assert!(game.report().portal_duels.is_empty(), "nobody is paid for it");
    assert_eq!(game.portal_cd, PORTAL_LAPSE_COOLDOWN);
    for _ in 0..30 { game.step(&[], 0.1, &mut Vec::new()); }
    assert_eq!(busy_by_team(&game), [0, 0]);
    assert_eq!(game.snapshot_for(Some(seats[1])).unwrap()["game"], "pet_teamfight");

    // Leaving while waiting on a pad closes the wait.
    let mut game = clash(true, 23);
    let seat = seat_at(&game, 0, 3);
    stand_on_pad(&mut game, seat);
    press(&mut game, seat);
    assert!(game.portal_queue.is_some());
    game.release_seat(seat);
    assert!(game.portal_queue.is_none());
    assert_eq!(busy_by_team(&game), [0, 0]);
}
