use super::*;

fn clash() -> PetArena {
    let contestants = (0..8).map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 5);
    game.party_contests = false;
    game.time = RIFT_UNLOCK - 0.01;
    game.minion_wave = f32::MAX;
    for p in &mut game.players {
        p.selected = true;
        p.shopped = true;
        p.runner = Runner::at(if p.team == 0 { -30.0 } else { 30.0 }, 0.0);
    }
    game
}
fn place(game: &mut PetArena, team: u8, count: usize) {
    let side = if team == 0 { -1.0 } else { 1.0 };
    let mut placed = 0;
    for p in game.players.iter_mut().filter(|p| p.team == team) {
        p.runner = if placed < count { Runner::at(side * 4.0, placed as f32 * 1.5 - 2.0) }
            else { Runner::at(side * 30.0, 0.0) };
        placed += 1;
    }
}
fn run(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 20.0).round() as usize {
        game.time += 0.05;
        game.step_rift(0.05, &mut events);
    }
    events
}
fn open(game: &mut PetArena) {
    let events = run(game, 0.05);
    assert!(game.rift.open && events.iter().any(|event| event["kind"] == "crownfall_rift_open"));
}

#[test]
fn the_rift_warns_thirty_seconds_ahead_and_opens_five_minutes_in() {
    let mut game = clash();
    game.time = RIFT_UNLOCK - RIFT_WARNING - 0.1;
    assert_eq!(RIFT_UNLOCK, DRAFT + 300.0);
    let events = run(&mut game, 0.2);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_rift_soon"
        && event["first"] == true));
    assert!(!game.rift.open);
    assert_eq!(run(&mut game, RIFT_WARNING - 1.0).len(), 0, "one warning for each opening");
    let events = run(&mut game, 1.0);
    assert!(game.rift.open && events.iter().any(|event| event["kind"] == "crownfall_rift_open"));
    assert_eq!(game.snapshot()["rift"]["open"], true);
}
#[test]
fn rush_and_staged_duels_have_no_rift() {
    let mut duel = PetArena::new_crown_duel(&[Contestant::person(0).on_team(0)], 3);
    duel.time = RIFT_UNLOCK + 60.0;
    assert!(run(&mut duel, 1.0).is_empty() && !duel.rift.open);
    assert_eq!(duel.snapshot()["rift"]["live"], false);

    // 3v3 Snowdrift Rush runs the live Roaming Crown Hill objective.
    let mut rush = PetArena::new_short(&[Contestant::person(0).on_team(0)], 3);
    assert_eq!(rush.snapshot()["rift"]["live"], true);
    rush.time = DRAFT + SHORT_RIFT_FIRST - 0.1;
    assert!(!rush.rift.open);
    let events = run(&mut rush, 0.2);
    assert!(rush.rift.open && events.iter().any(|e| e["kind"] == "crownfall_rift_open"));
    let start_pos = rush.rift_pos();
    assert!(SHORT_RIFT_SPOTS.contains(&start_pos), "opens on a valid hill spot: {start_pos:?}");
    run(&mut rush, SHORT_RIFT_SHIFT + 1.5);
    let moved_pos = rush.rift_pos();
    assert_ne!(moved_pos, start_pos, "hill shifts across spots while open");
}
#[test]
fn the_marker_moves_by_the_difference_between_the_pulls() {
    for (blue, red, rate) in [(1, 0, 5.0), (2, 0, 8.0), (3, 0, 10.0), (4, 0, 11.0),
        (0, 1, -5.0), (2, 1, 3.0), (4, 3, 1.0), (1, 4, -6.0), (2, 2, 0.0), (4, 4, 0.0)] {
        let mut game = clash();
        open(&mut game);
        place(&mut game, 0, blue);
        place(&mut game, 1, red);
        run(&mut game, 2.0);
        assert!((game.rift.marker - rate * 2.0).abs() < 0.01,
            "{blue} against {red}: {}", game.rift.marker);
        assert_eq!(game.rift.inside, [blue, red]);
    }
    assert_eq!((rift_pull(0), rift_pull(1), rift_pull(4), rift_pull(7)), (0.0, 5.0, 11.0, 11.0));
}
#[test]
fn alone_and_unopposed_the_capture_times_are_the_designs() {
    for (count, seconds) in [(1, 20.0), (2, 12.5), (4, 100.0 / 11.0)] {
        let mut game = clash();
        open(&mut game);
        place(&mut game, 1, count);
        run(&mut game, seconds - 0.2);
        assert!(game.rift.open, "{count} champions capture no sooner than {seconds} s");
        run(&mut game, 0.3);
        assert!(!game.rift.open && game.rift.claims == [0, 1]);
    }
}
#[test]
fn a_stunned_knocked_untouchable_or_fallen_champion_does_not_pull() {
    for kind in [EffectKind::Stun, EffectKind::Knock, EffectKind::Untouchable] {
        let mut game = clash();
        open(&mut game);
        place(&mut game, 0, 2);
        let puller = game.players.iter().position(|p| p.team == 0
            && p.runner.x.hypot(p.runner.z) < RIFT_RADIUS).unwrap();
        game.players[puller].effects.apply(Effect::timed(kind, 30.0));
        run(&mut game, 1.0);
        assert!((game.rift.marker - 5.0).abs() < 0.01, "{kind:?}: {}", game.rift.marker);
    }
    let mut game = clash();
    open(&mut game);
    place(&mut game, 0, 1);
    let puller = game.players.iter().position(|p| p.team == 0
        && p.runner.x.hypot(p.runner.z) < RIFT_RADIUS).unwrap();
    game.players[puller].respawn = 10.0;
    run(&mut game, 1.0);
    assert_eq!(game.rift.marker, 0.0);
}
#[test]
fn the_edge_of_the_circle_counts_and_just_outside_does_not() {
    let mut game = clash();
    open(&mut game);
    game.players[0].runner = Runner::at(0.0, RIFT_RADIUS);
    run(&mut game, 1.0);
    assert!((game.rift.marker - 5.0).abs() < 0.01);
    game.players[0].runner = Runner::at(0.0, RIFT_RADIUS + 0.05);
    let before = game.rift.marker;
    run(&mut game, 0.5);
    assert!(game.rift.marker < before, "nobody inside: it slides back");
}
#[test]
fn an_empty_circle_lets_the_marker_slide_back_to_the_middle() {
    let mut game = clash();
    open(&mut game);
    game.rift.marker = -30.0;
    run(&mut game, 5.0);
    assert!((game.rift.marker + 30.0 - RIFT_DRIFT * 5.0).abs() < 0.01);
    run(&mut game, 10.0);
    assert_eq!(game.rift.marker, 0.0, "it stops in the middle");
    assert!(game.rift.open);
}
#[test]
fn the_team_with_fewer_towers_pulls_a_fifth_faster() {
    let mut game = clash();
    open(&mut game);
    let lost = game.towers.iter().position(|tower| tower.team == 1 && tower.tier == 0).unwrap();
    game.towers[lost].hp = 0.0;
    place(&mut game, 0, 1);
    place(&mut game, 1, 1);
    run(&mut game, 2.0);
    assert!((game.rift.marker + (5.0 * RIFT_TRAILING_PULL - 5.0) * 2.0).abs() < 0.01,
        "red is a tower down and wins the even pull: {}", game.rift.marker);
}
#[test]
fn champions_in_an_open_circle_are_revealed() {
    let mut game = clash();
    place(&mut game, 0, 1);
    run(&mut game, 0.0);
    let inside = game.players.iter().position(|p| p.team == 0
        && p.runner.x.hypot(p.runner.z) < RIFT_RADIUS).unwrap();
    assert!(!game.players[inside].effects.has(EffectKind::Reveal), "not before it opens");
    open(&mut game);
    assert!(game.players[inside].effects.has(EffectKind::Reveal));
    assert!(!game.players.iter().any(|p| p.team == 1 && p.effects.has(EffectKind::Reveal)));
}
#[test]
fn a_capture_pays_the_team_empowers_its_pets_and_closes_the_rift() {
    let mut game = clash();
    open(&mut game);
    place(&mut game, 0, 4);
    let pet = |team: u8, id: u32| Minion { kind: PetKind::Guard, id, team, lane: 0,
        x: 0.0, z: -31.0, hp: 200.0, max_hp: 420.0, attack: 0.0, held: 0.0, aggro: None,
        chase: None, surged: false, camp: None };
    game.minions = vec![pet(0, 1), pet(1, 2)];
    let gold = game.players[0].gold;
    let events = run(&mut game, 9.2);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_rift_result"
        && event["team"] == 0 && event["capture"] == 1));
    assert!(!game.rift.open && game.rift.marker == 0.0);
    assert!((game.rift.opens_at - game.time - RIFT_RETURN).abs() < 0.2);
    assert!(game.rift.surge[0] > SURGE_SECONDS[0] - 0.2 && game.rift.surge[1] == 0.0);
    for p in &game.players {
        assert_eq!(p.gold, gold + if p.team == 0 { RIFT_GOLD } else { 0 });
    }
    assert_eq!((game.minions[0].max_hp, game.minions[0].hp), (630.0, 300.0));
    assert_eq!((game.minions[1].max_hp, game.minions[1].hp), (420.0, 200.0));
    let record = game.rift.records[0];
    assert!((record.opened - RIFT_FIRST).abs() < 0.1 && record.captured.is_some());
    assert_eq!((record.team, record.contested, game.rift.records.len()), (Some(0), false, 1));
    // It warns and opens again three and a half minutes later.
    let events = run(&mut game, RIFT_RETURN + 0.2);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_rift_soon"
        && event["first"] == false));
    assert!(game.rift.open);
}
#[test]
fn surged_waves_bring_a_plow_and_hit_half_as_hard_again_until_the_surge_ends() {
    let mut game = clash();
    game.time = DRAFT + 30.0;
    game.rift.surge[0] = 2.0;
    game.minion_wave = 0.0;
    game.wave_count = 0;
    game.step_minions(0.01, &mut Vec::new());
    let blue = game.minions.iter().filter(|m| m.team == 0 && m.lane == 0).collect::<Vec<_>>();
    let red = game.minions.iter().filter(|m| m.team == 1 && m.lane == 0).collect::<Vec<_>>();
    assert!(blue.iter().any(|m| m.kind == PetKind::Plow) && blue.iter().all(|m| m.surged));
    assert!(!red.iter().any(|m| m.kind == PetKind::Plow) && !red.iter().any(|m| m.surged));
    assert_eq!(blue[0].max_hp, PetKind::Guard.max_health(0.5) * SURGE_PET);
    let events = run(&mut game, 2.1);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_surge_over"
        && event["team"] == 0));
    assert!(game.minions.iter().all(|m| !m.surged
        && m.max_hp == m.kind.max_health(0.5) && m.hp == m.max_hp));
}
#[test]
fn surge_grows_with_each_capture_and_a_second_one_extends_the_first() {
    assert_eq!((surge_seconds(0), surge_seconds(1), surge_seconds(2), surge_seconds(9)),
        (60.0, 75.0, 90.0, 90.0));
    let mut game = clash();
    let mut events = Vec::new();
    game.capture_rift(1, &mut events);
    assert_eq!(game.rift.surge, [0.0, 60.0]);
    game.capture_rift(1, &mut events);
    assert_eq!(game.rift.surge, [0.0, 135.0], "extended by the second capture's length");
    game.capture_rift(0, &mut events);
    assert_eq!(game.rift.surge, [90.0, 135.0]);
    assert_eq!(game.rift.claims, [1, 2]);
}
#[test]
fn a_contested_opening_is_recorded() {
    let mut game = clash();
    open(&mut game);
    place(&mut game, 0, 1);
    run(&mut game, 1.0);
    assert!(!game.rift.records[0].contested);
    place(&mut game, 0, 0);
    place(&mut game, 1, 2);
    run(&mut game, 1.0);
    assert!(game.rift.records[0].contested, "both teams have stood in it");
}
#[test]
fn breach_sends_a_plow_with_every_wave_down_the_lane_of_a_fallen_inner_tower() {
    let mut game = clash();
    game.time = DRAFT + 30.0;
    let inner = game.towers.iter().position(|tower| tower.team == 1 && tower.lane == Some(1)
        && tower.tier == 1).unwrap();
    game.towers[inner].hp = 0.0;
    assert!(game.breached(0, 1) && !game.breached(0, 0) && !game.breached(1, 1));
    game.wave_count = 0;
    game.minion_wave = 0.0;
    game.step_minions(0.01, &mut Vec::new());
    let plows = |team: u8, lane: usize| game.minions.iter()
        .filter(|m| m.team == team && m.lane == lane && m.kind == PetKind::Plow).count();
    assert_eq!((plows(0, 1), plows(0, 0), plows(1, 1), plows(1, 0)), (1, 0, 0, 0));
}
#[test]
fn a_bot_walks_to_the_rift_stands_in_it_and_fights_there() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = RIFT_UNLOCK - 5.0;
    game.minion_wave = f32::MAX;
    for p in &mut game.players {
        p.runner = Runner::at(if p.team == 0 { -14.0 } else { 14.0 }, -31.0);
    }
    for _ in 0..(20.0 * 60.0) as usize {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut Vec::new());
    }
    assert!(game.rift.open || game.rift.captures > 0);
    assert!(game.rift.records[0].contested, "both teams came to the circle");
    assert!(game.players.iter().any(|p| !p.touched.is_empty() || p.respawn > 0.0),
        "they fought in it");
}

fn bots() -> (Vec<Contestant>, PetArena) {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = DRAFT + 400.0;
    game.minion_wave = f32::MAX;
    game.rift = Rift::new(false);
    (contestants, game)
}
#[test]
fn bots_go_home_when_the_enemy_is_at_their_exposed_last_tower() {
    let (_, mut game) = bots();
    for p in &mut game.players {
        p.runner = Runner::at(if p.team == 0 { 10.0 } else { 20.0 }, LANE_Z[0]);
    }
    assert!(!game.base_threatened(1));
    let raider = game.players.iter().position(|p| p.team == 0).unwrap();
    game.players[raider].runner = Runner::at(30.0, 0.0);
    assert!(!game.base_threatened(1), "the last tower is not exposed yet");
    let inner = game.towers.iter().position(|tower| tower.team == 1 && tower.tier == 1).unwrap();
    game.towers[inner].hp = 0.0;
    assert!(game.base_threatened(1) && !game.base_threatened(0));
    for seat in (0..8u8).filter(|seat| seat % 2 == 1) {
        let input = game.bot_input(seat, 1.0 / 60.0);
        assert!((0.56..0.64).contains(&input.pitch), "seat {seat} recalls: {input:?}");
    }
    // One with an enemy on it walks instead of standing to channel.
    let chaser = game.players.iter().position(|p| p.team == 0 && p.seat != game.players[raider].seat)
        .unwrap();
    game.players[chaser].runner = Runner::at(16.0, LANE_Z[0]);
    let input = game.bot_input(1, 1.0 / 60.0);
    assert!(input.pitch == 0.0 && input.stick.x.hypot(input.stick.z) > 0.5, "{input:?}");
    // A defender in the hut leaves at half health.
    let defender = game.players.iter().position(|p| p.seat == 1).unwrap();
    game.players[defender].runner = Runner::at(HUT_POS[1].0, 0.0);
    game.players[defender].hp = game.players[defender].stats().health * 0.6;
    let input = game.bot_input(1, 1.0 / 60.0);
    assert!(input.stick.x.hypot(input.stick.z) > 0.5
        || matches!(input.arena_target, Some(ArenaTarget::Champion { .. })), "{input:?}");
}
#[test]
fn a_worn_bot_recalls_ahead_of_the_rift_to_be_fit_for_it() {
    let (_, mut game) = bots();
    game.rift = Rift::new(true);
    game.rift.opens_at = game.time + 35.0;
    for p in &mut game.players {
        p.runner = Runner::at(if p.team == 0 { -6.0 } else { 26.0 }, -33.0);
        p.shopped = true;
    }
    game.players[0].hp = game.players[0].stats().health * 0.6;
    assert!((0.56..0.64).contains(&game.bot_input(0, 1.0 / 60.0).pitch));
    game.rift.opens_at = game.time + 120.0;
    assert_eq!(game.bot_input(0, 1.0 / 60.0).pitch, 0.0, "not with two minutes to go");
}
#[test]
fn the_harness_can_retune_a_match_before_it_starts() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    let plain = Tuning::default();
    assert_eq!((plain.tower_hp, plain.crown_hp, plain.surge_seconds),
        (TOWER_HP, CROWN_HP, SURGE_SECONDS));
    assert_eq!(game.towers[0].max_hp, TOWER_HP[0]);
    game.retune(Tuning { tower_hp: [100.0, 200.0, 300.0], crown_hp: 400.0,
        surge_seconds: [10.0, 20.0, 30.0], rift_first: 60.0, ..plain });
    assert_eq!(game.towers.iter().map(|tower| tower.max_hp).take(5).collect::<Vec<_>>(),
        vec![100.0, 200.0, 100.0, 200.0, 300.0]);
    assert_eq!((game.crown_hp, game.crown_max_hp()), ([400.0; 2], 400.0));
    assert_eq!(game.rift.opens_at, DRAFT + 60.0);
    game.capture_rift(0, &mut Vec::new());
    assert_eq!(game.rift.surge[0], 10.0);
}
