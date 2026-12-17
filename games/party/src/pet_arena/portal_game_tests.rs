use super::*;
use crate::bout::BOUTS;

const TICK: f32 = 1.0 / 60.0;

fn duel_game(key: &'static str, seed: u64) -> PetArena {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, seed);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    for player in &mut game.players { player.selected = true; }
    game.portal_games = std::slice::from_ref(PORTAL_GAMES.iter().find(|k| **k == key).unwrap());
    game
}

#[test]
fn every_portal_game_is_a_native_bout_for_two_with_its_own_clock() {
    for key in PORTAL_GAMES {
        let spec = BOUTS.iter().find(|spec| spec.key == *key).unwrap();
        assert!(crate::room::NATIVE_BOUTS.contains(key), "{key} runs in the native client");
        assert!(spec.fits(2), "{key} fits a 1v1 duel");
        assert!(!spec.rules.is_empty(), "{key} has a line of how to play");
        let contestants = [Contestant::bot(0, 0.7), Contestant::bot(1, 0.7)];
        let mut bout = crate::bout::create(key, &contestants, 5).unwrap();
        bout.configure(&portal_options(key));
        if *key != "bumper" {
            assert_eq!(bout.snapshot()["limit"], json!(PORTAL_GAME_SECONDS), "{key} takes the duel's clock");
        }
    }
}

#[test]
fn every_portal_game_ends_inside_the_cap_and_sends_both_back_with_their_pay() {
    for key in PORTAL_GAMES {
        for seed in [3u64, 11, 29] {
            let mut game = duel_game(key, seed);
            let mut events = Vec::new();
            game.start_side_bout([1, 2], &mut events);
            assert!(events.iter().any(|e| e["kind"] == "crownfall_portal_match" && e["game"] == *key
                && e["name"].is_string() && e["intro"] == json!(PORTAL_INTRO)));
            let view = game.snapshot_for_seat(Some(1)).unwrap();
            assert_eq!(view["game"], *key);
            assert_eq!(view["crownfall_side_game"]["key"], *key);
            assert!(game.snapshot_for_seat(Some(3)).unwrap()["crownfall_side"].is_null(),
                "nobody else is sent the duel");
            let levels = [1usize, 2].map(|seat| (game.players[seat].level, game.players[seat].xp));
            let mut seconds = 0.0;
            let mut result = None;
            while seconds < PORTAL_INTRO + PORTAL_DUEL_CAP + 1.0 {
                let mut stepped = Vec::new();
                game.tick_side_bout(&[], TICK, &mut stepped);
                seconds += TICK;
                if let Some(event) = stepped.iter().find(|e| e["kind"] == "crownfall_portal_result") {
                    result = Some(event.clone());
                    break;
                }
            }
            let result = result.unwrap_or_else(|| panic!("{key} seed {seed} never ended"));
            let duel_elapsed = game.portal_duels.last().map_or(0.0, |d| d.seconds);
            assert!(game.side_bout.is_none() && game.players.iter().all(|p| !p.busy));
            assert!(seconds <= PORTAL_INTRO + PORTAL_DUEL_CAP + TICK, "{key} ran {seconds} s");
            let winners = result["winners"].as_array().unwrap();
            assert!(winners.len() <= 1, "{key}: one winner or a draw");
            for (at, seat) in [1u8, 2].into_iter().enumerate() {
                let won = winners.iter().any(|w| w.as_u64() == Some(u64::from(seat)));
                let reward = result["rewards"].as_array().unwrap().iter()
                    .find(|r| r["seat"].as_u64() == Some(u64::from(seat))).unwrap();
                let base_flat = if won { PORTAL_XP.0 } else { PORTAL_XP.1 };
                let duration_xp = (duel_elapsed.max(0.0) * PORTAL_XP_PER_SECOND).round() as u16;
                let expected = if game.players[seat as usize].position == Some(3) {
                    base_flat + duration_xp
                } else {
                    (base_flat + duration_xp) / 2
                };
                assert_eq!(reward["xp"].as_u64(), Some(u64::from(expected)),
                    "{key}: the duel pays duration-scaled experience");
                assert!((game.players[seat as usize].level, game.players[seat as usize].xp) > levels[at]);
            }
            let back = game.snapshot_for_seat(Some(1)).unwrap();
            assert!(back["crownfall_side"].is_null() && is_crownfall(back["game"].as_str().unwrap()));
        }
    }
}

#[test]
fn a_bot_duel_has_a_winner_most_of_the_time() {
    let mut failures = Vec::new();
    for key in PORTAL_GAMES {
        let decided = (0..12u64).filter(|seed| {
            let mut game = duel_game(key, 100 + seed);
            game.start_side_bout([1, 2], &mut Vec::new());
            for _ in 0..((PORTAL_INTRO + PORTAL_DUEL_CAP + 1.0) / TICK) as usize {
                let mut events = Vec::new();
                game.tick_side_bout(&[], TICK, &mut events);
                if let Some(result) = events.iter().find(|e| e["kind"] == "crownfall_portal_result") {
                    return result["winners"].as_array().is_some_and(|w| w.len() == 1);
                }
            }
            false
        }).count();
        if decided < 9 {
            failures.push(format!("{key}: only {decided} of 12 bot duels had a winner"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_minigame_waits_out_its_name_before_it_starts() {
    let mut game = duel_game("coins", 7);
    game.start_side_bout([1, 2], &mut Vec::new());
    for _ in 0..((PORTAL_INTRO - 0.1) / TICK) as usize {
        game.tick_side_bout(&[], TICK, &mut Vec::new());
    }
    let view = game.snapshot_for_seat(Some(1)).unwrap();
    assert!(view["crownfall_side_game"]["intro"].as_f64().unwrap() > 0.0);
    assert_eq!(view["time"], json!(0.0), "the minigame has not started");
    assert_eq!(view["crownfall_side_game"]["name"], "Coin Scramble");
}

#[test]
fn the_pick_is_the_seeds_and_never_the_last_one_again() {
    for seed in [1u64, 2, 99, 12345] {
        let picks = |seed: u64| {
            let mut last = None;
            (0..12u32).map(|duel| {
                let key = portal_pick(seed, duel, last, PORTAL_GAMES);
                last = Some(key);
                key
            }).collect::<Vec<_>>()
        };
        assert_eq!(picks(seed), picks(seed), "the same seed picks the same games");
        assert!(picks(seed).windows(2).all(|pair| pair[0] != pair[1]), "no repeat: {:?}", picks(seed));
    }
    let firsts = (0..512u64).map(|seed| portal_pick(seed, 0, None, PORTAL_GAMES))
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(firsts.len(), PORTAL_GAMES.len(), "every game comes up");
    assert_eq!(portal_pick(5, 3, Some("bumper"), &["bumper"]), "bumper", "one game repeats");
    let mut game = duel_game("bumper", 4);
    game.portal_games = PORTAL_GAMES;
    let mut events = Vec::new();
    game.start_side_bout([1, 2], &mut events);
    let first = game.side_bout.as_ref().unwrap().key;
    assert_eq!(first, portal_pick(game.seed, 0, None, PORTAL_GAMES));
    assert_eq!(game.snapshot_for_seat(Some(1)).unwrap()["crownfall_side_game"]["key"],
        game.snapshot_for_seat(Some(2)).unwrap()["crownfall_side_game"]["key"],
        "both duellists play the same game");
}

#[test]
fn snowdrift_never_repeats_a_minigame_until_pool_exhausted_and_trials_use_long_form() {
    let mut played: Vec<&'static str> = Vec::new();
    let mut last: Option<&'static str> = None;
    for round in 0..PORTAL_GAMES.len() as u32 {
        let key = portal_pick_fresh(77, round, &played, last, PORTAL_GAMES);
        assert!(!played.contains(&key), "minigame {key} repeated on round {round}: {played:?}");
        played.push(key);
        last = Some(key);
    }
    assert_eq!(played.len(), PORTAL_GAMES.len());
    // 1v1 Portal Duels stay short (20s), while Team Rift Party Trials run their longer form (90s).
    assert_eq!(portal_options("soccer")["seconds"], json!(PORTAL_GAME_SECONDS));
    assert_eq!(party_trial_options("soccer")["seconds"], json!(PARTY_TRIAL_GAME_SECONDS));
    assert!(PARTY_TRIAL_GAME_SECONDS > PORTAL_GAME_SECONDS);
}

#[test]
fn winning_rift_triggers_ten_second_whole_party_trial_freezing_map() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 7);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    for player in &mut game.players {
        player.selected = true;
    }
    game.portal_games = &["bumper"];
    game.portal_intro = 0.0;

    let roamer = game.players.iter().position(|p| p.team == 0 && p.position == Some(3)).unwrap();
    let roamer_seat = game.players[roamer].seat;
    let mate = game.players.iter().position(|p| p.team == 0 && p.position != Some(3)).unwrap();
    let enemy = game.players.iter().position(|p| p.team == 1).unwrap();
    for p in &mut game.players {
        p.is_bot = false;
    }

    // Clearing camps builds Rift Shards; hitting 10/10 activates the Rift (15 s warning)
    // and grants the activating team a small Activation Buff (Rallied + Haste).
    // Shards hold at 10/10 until the Rift is captured, then reset to [0, 0].
    let mut events = Vec::new();
    game.camps[0].returns_at = None;
    let camp0_at = (game.camps[0].x, game.camps[0].z);
    game.camp_cleared(0, roamer, camp0_at, &mut events);
    assert_eq!(game.party_shards[0], 1);
    assert!(!game.can_ring_party_trial(roamer));

    let buff_camp = game.camps.iter().position(|c| c.kind == CampKind::Emberhorn).unwrap();
    let buff_at = (game.camps[buff_camp].x, game.camps[buff_camp].z);
    game.camp_cleared(buff_camp, roamer, buff_at, &mut events);
    assert_eq!(game.party_shards[0], 3);
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_rift_soon"), "3 shards is below 10");

    game.award_party_shards(0, PARTY_TRIAL_SHARDS - 3, &mut events);
    assert_eq!(game.party_shards[0], PARTY_TRIAL_SHARDS, "holds at 10/10 until Rift capture");
    assert!((game.rift.opens_at - (game.time + RIFT_SHARD_WARN)).abs() < 0.01);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_rift_soon"
        && e["activated_by"] == 0));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_party_shard"
        && e["team"] == 0 && e["triggered"] == true));
    assert!(game.players[mate].effects.has(EffectKind::Rallied));
    assert!(game.players[mate].effects.has(EffectKind::Haste));
    assert!(!game.players[enemy].effects.has(EffectKind::Rallied));

    // Winning the Rift resets shards to [0, 0] and schedules the whole-lobby Party Trial 10 s later.
    events.clear();
    game.capture_rift(0, &mut events);
    assert_eq!(game.party_shards, [0, 0], "shards reset after Rift capture");
    assert_eq!(PARTY_TRIAL_WARN, 10.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_party_trial_called"
        && e["team"] == 0 && e["seat"] == roamer_seat && e["seconds"] == PARTY_TRIAL_WARN));
    assert_eq!(game.snapshot()["portal"]["party_call"]["seat"], roamer_seat);
    assert_eq!(game.snapshot()["portal"]["party_call"]["caller_team"], 0);
    assert_eq!(game.snapshot()["portal"]["party_call"]["total"], PARTY_TRIAL_WARN);

    // Advance out the 10 s countdown.
    events.clear();
    for _ in 0..102 {
        game.step(&[], 0.1, &mut events);
        if game.side_bout.is_some() { break; }
    }
    let side = game.side_bout.as_ref().expect("whole-party trial started after 10 s");
    assert!(side.party_trial.is_some());
    assert_eq!(side.seats.len(), 8);
    assert!(game.players.iter().all(|p| p.busy));
    for p in &game.players {
        let view = game.snapshot_for_seat(Some(p.seat)).unwrap();
        assert_eq!(view["crownfall_side"], "portal");
        assert_eq!(view["crownfall_side_game"]["party_trial"], true);
    }
    assert!(events.iter().any(|e| e["kind"] == "crownfall_portal_match"
        && e["party_trial"] == true && e["caller"] == roamer_seat && e["caller_team"] == 0));

    // Record arena state and a minion's position, then run the minigame to completion.
    game.minions.push(Minion {
        kind: PetKind::Guard,
        id: 9999,
        team: 0,
        lane: 0,
        x: -10.0,
        z: -5.0,
        hp: 100.0,
        max_hp: 100.0,
        attack: 0.0,
        held: 0.0,
        aggro: None,
        chase: None,
        surged: false,
        camp: None,
    });
    let frozen_time = game.time;
    let frozen_wave = game.minion_wave;
    let frozen_minion = game.minions.iter().find(|m| m.id == 9999).map(|m| (m.x, m.z)).unwrap();
    let before_xp = game.players.iter().map(|p| (p.level, p.xp)).collect::<Vec<_>>();
    let before_gold = game.players.iter().map(|p| p.gold).collect::<Vec<_>>();

    // Steer team 0 balls toward the center so team 0 stays on and wins decisively.
    let mut result = None;
    let mut elapsed = 0.0;
    while elapsed < PARTY_TRIAL_CAP + 2.0 {
        let trial_view = game.side_bout.as_ref().unwrap().game.snapshot();
        let trial_inputs: Vec<(u8, Input)> = game.players.iter().filter(|p| p.team == 0).filter_map(|p| {
            let ball = trial_view["balls"].as_array()?.iter()
                .find(|b| b["seat"] == p.seat)?;
            let (bx, bz) = (ball["x"].as_f64()? as f32, ball["z"].as_f64()? as f32);
            let d = bx.hypot(bz).max(0.01);
            Some((p.seat, Input::from_stick(Stick { x: -bx / d, z: -bz / d })))
        }).collect();
        let mut stepped = Vec::new();
        game.step(&trial_inputs, TICK, &mut stepped);
        elapsed += TICK;
        assert_eq!(game.time, frozen_time, "arena time stays frozen during party trial");
        assert_eq!(game.minion_wave, frozen_wave, "minion_wave stays frozen during party trial");
        assert_eq!(game.minions.iter().find(|m| m.id == 9999).map(|m| (m.x, m.z)), Some(frozen_minion),
            "minions stay frozen during party trial");
        if let Some(ev) = stepped.iter().find(|e| e["kind"] == "crownfall_portal_result") {
            result = Some(ev.clone());
            break;
        }
    }
    let result = result.expect("party trial finished");
    // Results + resume countdown now stay INSIDE the minigame so Snowdrift resumes instantly after!
    assert!(game.side_bout.is_some(), "side_bout stays open inside minigame for results countdown");
    assert!(game.trial_resume.is_none(), "no frozen map delay on Snowdrift after returning");
    let res_view = game.snapshot_for_seat(Some(game.players[mate].seat)).unwrap();
    assert!(res_view["crownfall_side_game"]["resume_left"].as_f64().unwrap() > 0.0);
    assert_eq!(res_view["crownfall_side_game"]["results"]["winning_team"], 0);
    assert_eq!(result["party_trial"], true);
    assert_eq!(result["winning_team"], 0);
    assert_eq!(result["baron_seconds"], PARTY_TRIAL_BARON_SECONDS);
    assert!(result["team_scores"][0].as_u64().unwrap() > result["team_scores"][1].as_u64().unwrap());
    assert_eq!(game.party_trial_cd, PARTY_TRIAL_COOLDOWN);

    // Winner gets Baron wave surge + 60s Rallied/Haste/Fortify + +140 XP + +150g (+40g caller).
    assert!(game.surging(0));
    assert!(!game.surging(1));
    assert!((game.players[mate].effects.left(EffectKind::Rallied) - PARTY_TRIAL_BARON_SECONDS).abs() < 0.1);
    assert!((game.players[mate].effects.left(EffectKind::Haste) - PARTY_TRIAL_BARON_SECONDS).abs() < 0.1);
    assert!((game.players[mate].effects.left(EffectKind::Fortify) - PARTY_TRIAL_BARON_SECONDS).abs() < 0.1);
    assert_eq!(game.players[roamer].gold, before_gold[roamer] + PARTY_TRIAL_WIN_GOLD + PARTY_TRIAL_CALLER_BONUS_GOLD);
    assert_eq!(game.players[mate].gold, before_gold[mate] + PARTY_TRIAL_WIN_GOLD);
    assert!((game.players[mate].level, game.players[mate].xp) > before_xp[mate]);

    // Losing team gets 0 XP, 0 gold, no Baron buff, and no wave surge.
    assert_eq!(game.players[enemy].gold, before_gold[enemy]);
    assert_eq!((game.players[enemy].level, game.players[enemy].xp), before_xp[enemy]);
    assert!(!game.players[enemy].effects.has(EffectKind::Rallied));
    assert!(!game.players[enemy].effects.has(EffectKind::Haste));
    assert!(!game.players[enemy].effects.has(EffectKind::Fortify));

    // Tick through the in-minigame results countdown; once done, Snowdrift resumes INSTANTLY!
    let mut resume_events = Vec::new();
    for _ in 0..((PARTY_TRIAL_RESUME + 0.2) / TICK) as usize {
        game.step(&[], TICK, &mut resume_events);
    }
    assert!(game.side_bout.is_none(), "side_bout closes after results countdown");
    assert!(game.trial_resume.is_none(), "instant resume on Snowdrift");
    assert!(game.players.iter().all(|p| !p.busy));
    assert!(resume_events.iter().any(|e| e["kind"] == "crownfall_trial_resumed"));
    let start_pos = (game.players[mate].runner.x, game.players[mate].runner.z);
    game.arena_action(
        game.players[mate].seat,
        ArenaAction::Order {
            seq: 99,
            order: crate::bout::ArenaOrder::Move {
                x: start_pos.0 + 8.0,
                z: start_pos.1 + 4.0,
            },
        },
    );
    game.step(&[], TICK, &mut resume_events);
    assert!(
        game.players[mate].orders.current.is_some(),
        "move orders work immediately upon returning to Snowdrift"
    );
}

#[test]
fn every_portal_game_runs_cleanly_as_an_eight_player_party_trial() {
    for key in PORTAL_GAMES {
        let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
            .collect::<Vec<_>>();
        let mut game = PetArena::new(1, &contestants, 21);
        game.time = DRAFT + MATCH_HOLD + 5.0;
        for player in &mut game.players { player.selected = true; }
        game.portal_games = std::slice::from_ref(PORTAL_GAMES.iter().find(|k| **k == *key).unwrap());
        let caller = game.players.iter().find(|p| p.team == 0 && p.position == Some(3)).unwrap().seat;
        let mut events = Vec::new();
        game.start_party_trial(PartyTrialCall { team: 0, caller, key, remaining: 0.0 }, &mut events);
        assert_eq!(game.side_bout.as_ref().unwrap().seats.len(), 8);

        let mut seconds = 0.0;
        let mut result = None;
        while seconds < PORTAL_INTRO + PARTY_TRIAL_CAP + 1.0 {
            let mut stepped = Vec::new();
            game.step(&[], TICK, &mut stepped);
            seconds += TICK;
            if let Some(ev) = stepped.iter().find(|e| e["kind"] == "crownfall_portal_result") {
                result = Some(ev.clone());
                break;
            }
        }
        let result = result.unwrap_or_else(|| panic!("{key} party trial did not finish"));
        assert_eq!(result["party_trial"], true);
        assert!(seconds <= PORTAL_INTRO + PARTY_TRIAL_CAP + TICK, "{key} ran {seconds} s");
        assert!(game.side_bout.is_some(), "{key} stays in results countdown");
        for _ in 0..((PARTY_TRIAL_RESUME + 0.2) / TICK) as usize {
            game.step(&[], TICK, &mut Vec::new());
        }
        assert!(game.side_bout.is_none() && game.players.iter().all(|p| !p.busy));
    }
}

#[test]
fn every_portal_game_runs_cleanly_as_a_ten_player_summit_party_trial() {
    for key in PORTAL_GAMES {
        let contestants = (0..10).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
            .collect::<Vec<_>>();
        let mut game = PetArena::new_summit(&contestants, 21);
        game.time = DRAFT + MATCH_HOLD + 5.0;
        for player in &mut game.players { player.selected = true; }
        game.portal_games = std::slice::from_ref(PORTAL_GAMES.iter().find(|k| **k == *key).unwrap());
        let caller = game.players.iter().find(|p| p.team == 0 && p.position == Some(3)).unwrap().seat;
        let mut events = Vec::new();
        game.start_party_trial(PartyTrialCall { team: 0, caller, key, remaining: 0.0 }, &mut events);
        assert_eq!(game.side_bout.as_ref().unwrap().seats.len(), 10);

        let mut seconds = 0.0;
        let mut result = None;
        while seconds < PORTAL_INTRO + PARTY_TRIAL_CAP + 1.0 {
            let mut stepped = Vec::new();
            game.step(&[], TICK, &mut stepped);
            seconds += TICK;
            if let Some(ev) = stepped.iter().find(|e| e["kind"] == "crownfall_portal_result") {
                result = Some(ev.clone());
                break;
            }
        }
        let result = result.unwrap_or_else(|| panic!("{key} summit party trial did not finish"));
        assert_eq!(result["party_trial"], true);
        assert!(seconds <= PORTAL_INTRO + PARTY_TRIAL_CAP + TICK, "{key} ran {seconds} s");
        assert!(game.side_bout.is_some(), "{key} stays in results countdown");
        for _ in 0..((PARTY_TRIAL_RESUME + 0.2) / TICK) as usize {
            game.step(&[], TICK, &mut Vec::new());
        }
        assert!(game.side_bout.is_none() && game.players.iter().all(|p| !p.busy));
    }
}

#[test]
fn winning_1v1_portal_duel_grants_stacking_dragon_boon_and_party_shard() {
    let contestants = (0..8).map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 33);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    for player in &mut game.players {
        player.selected = true;
    }
    game.portal_games = &["bumper"];
    game.portal_intro = 0.0;

    let seat0 = game.players.iter().find(|p| p.team == 0).unwrap().seat;
    let seat1 = game.players.iter().find(|p| p.team == 1).unwrap().seat;
    let mate0_idx = game.players.iter().position(|p| p.team == 0 && p.seat != seat0).unwrap();
    let enemy_idx = game.players.iter().position(|p| p.team == 1).unwrap();
    game.players[mate0_idx].bonus.spell = 100.0;
    let before_mate0 = game.players[mate0_idx].stats();
    let before_enemy = game.players[enemy_idx].stats();

    game.start_side_bout([seat0, seat1], &mut Vec::new());
    let mut result = None;
    for _ in 0..((PORTAL_DUEL_CAP + 1.0) / TICK) as usize {
        let view = game.side_bout.as_ref().unwrap().game.snapshot();
        let ball = view["balls"].as_array().unwrap().iter()
            .find(|b| b["seat"] == seat0).unwrap();
        let (bx, bz) = (ball["x"].as_f64().unwrap() as f32, ball["z"].as_f64().unwrap() as f32);
        let d = bx.hypot(bz).max(0.01);
        let inward = Input::from_stick(Stick { x: -bx / d, z: -bz / d });
        let mut events = Vec::new();
        game.tick_side_bout(&[(seat0, inward)], TICK, &mut events);
        if let Some(ev) = events.into_iter().find(|e| e["kind"] == "crownfall_portal_result") {
            result = Some(ev);
            break;
        }
    }
    let result = result.expect("1v1 duel finished");
    assert_eq!(result["winners"], json!([seat0]));
    assert_eq!(result["portal_boons"], json!([1, 0]));
    assert_eq!(game.portal_boons, [1, 0]);
    assert_eq!(game.snapshot()["portal"]["boons"], json!([1, 0]));

    let after_mate0 = game.players[mate0_idx].stats();
    assert!((after_mate0.attack - before_mate0.attack * 1.03).abs() < 0.01);
    assert!((after_mate0.spell - before_mate0.spell * 1.03).abs() < 0.01);
    assert!((after_mate0.move_speed - before_mate0.move_speed * 1.015).abs() < 0.01);

    let after_enemy = game.players[enemy_idx].stats();
    assert_eq!(after_enemy.attack, before_enemy.attack);
    assert_eq!(after_enemy.move_speed, before_enemy.move_speed);
}

#[test]
fn portal_xp_scales_with_duration_and_camps_scale_in_long_games() {
    let mut game = duel_game("coins", 9);
    let roamer = game.players.iter().position(|p| p.team == 0 && p.position == Some(3)).unwrap();
    let laner = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();

    let short_win = game.portal_xp_for_duration(roamer, true, 5.0);
    let long_win = game.portal_xp_for_duration(roamer, true, 20.0);
    let short_loss = game.portal_xp_for_duration(roamer, false, 5.0);
    let long_loss = game.portal_xp_for_duration(roamer, false, 20.0);

    assert!(long_win > short_win, "longer portal win pays more XP ({long_win} vs {short_win})");
    assert!(long_loss > short_loss, "longer portal loss pays more XP ({long_loss} vs {short_loss})");
    assert!(long_loss >= 120, "20 s portal loss compensates roamers for missed lane waves ({long_loss})");
    assert_eq!(game.portal_xp_for_duration(laner, true, 20.0), long_win / 2,
        "a laner still gets half the duration-scaled portal payout");

    // Neutral camp XP holds flat in early game and scales up smoothly for long matches.
    assert!((camp_xp_scale(0.0) - 1.0).abs() < 1e-6);
    assert!((camp_xp_scale(6.0) - 1.0).abs() < 1e-6);
    assert!(camp_xp_scale(16.0) > 1.35);
    assert!((camp_xp_scale(25.0) - CAMP_XP_SCALE_MAX).abs() < 1e-6);

    let early_before = game.players[roamer].xp;
    game.time = DRAFT + 4.0 * 60.0;
    let camp_at = (game.camps[0].x, game.camps[0].z);
    game.players[roamer].runner.x = camp_at.0;
    game.players[roamer].runner.z = camp_at.1;
    game.camp_cleared(0, roamer, camp_at, &mut Vec::new());
    let early_gain = game.players[roamer].xp.saturating_sub(early_before);

    game.players[roamer].level = 1;
    game.players[roamer].xp = 0;
    game.time = DRAFT + 20.0 * 60.0;
    game.camp_cleared(0, roamer, camp_at, &mut Vec::new());
    let late_gain = game.players[roamer].xp + if game.players[roamer].level > 1 { xp_to_next_level(1) } else { 0 };
    assert!(late_gain > early_gain, "long-game camp clear pays more XP ({late_gain} vs {early_gain})");
}

#[test]
fn rift_surge_starts_after_party_trial_minigame() {
    let mut game = duel_game("bumper", 19);
    game.time = RIFT_UNLOCK + 5.0;
    game.rift.open = true;
    let mut events = Vec::new();
    game.capture_rift(0, &mut events);

    assert!(game.party_trial_call.is_some(), "party trial scheduled after rift capture");
    assert_eq!(game.rift.surge[0], 0.0, "rift surge must not start before the minigame");
    assert!((game.rift.pending_surge[0] - SURGE_SECONDS[0]).abs() < 1e-3,
        "full rift surge is held until after the minigame");

    // Step through the 10 s warning countdown: surge stays held at 0.0 until the trial finishes.
    for _ in 0..((PARTY_TRIAL_WARN + 0.5) / TICK) as usize {
        game.step(&[], TICK, &mut Vec::new());
        if game.side_bout.is_some() { break; }
    }
    assert!(game.side_bout.is_some(), "party trial started");
    assert_eq!(game.rift.surge[0], 0.0, "rift surge still held during minigame");

    // Finish the party trial minigame.
    for _ in 0..((PORTAL_INTRO + PARTY_TRIAL_CAP + 2.0) / TICK) as usize {
        let mut stepped = Vec::new();
        game.step(&[], TICK, &mut stepped);
        if stepped.iter().any(|e| e["kind"] == "crownfall_portal_result") {
            break;
        }
    }
    // Finish the in-minigame results countdown too.
    for _ in 0..((PARTY_TRIAL_RESUME + 0.5) / TICK) as usize {
        game.step(&[], TICK, &mut Vec::new());
        if game.side_bout.is_none() {
            break;
        }
    }
    assert!(game.side_bout.is_none());
    assert_eq!(game.rift.pending_surge, [0.0, 0.0], "pending surge released after minigame");
    assert!(game.rift.surge[0] >= SURGE_SECONDS[0] - 0.1 && game.surging(0),
        "team 0 gets its full rift surge after the minigame: {:?}", game.rift.surge);
}

#[test]
fn early_opening_duel_spawns_waiting_camps_after_it_ends() {
    let mut game = duel_game("bumper", 31);
    game.time = DRAFT + 5.0;
    game.camps = initial_camps_for_map(true, game.layout());
    game.minions.clear();
    assert!(!game.camps.is_empty());
    assert!(game.camps.iter().all(|c| c.returns_at.is_some()), "camps have not spawned yet at 0:05");

    let seat0 = game.players.iter().find(|p| p.team == 0).unwrap().seat;
    let seat1 = game.players.iter().find(|p| p.team == 1).unwrap().seat;
    game.start_side_bout([seat0, seat1], &mut Vec::new());
    for _ in 0..((PORTAL_INTRO + PORTAL_DUEL_CAP + 1.0) / TICK) as usize {
        let mut events = Vec::new();
        game.tick_side_bout(&[], TICK, &mut events);
        if events.iter().any(|e| e["kind"] == "crownfall_portal_result") {
            break;
        }
    }
    assert!(game.side_bout.is_none(), "duel finished");
    for index in 0..game.camps.len() {
        assert!(game.camps[index].returns_at.is_none(), "camp {index} spawned after duel");
        assert!(game.camp_creatures(index) > 0, "camp {index} has live creatures after duel");
    }
}

#[test]
fn house_gates_seal_flank_alleys_during_match_hold_and_portal_duels() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_yule(&contestants, 41);
    for p in &mut game.players { p.selected = true; }

    // Closed during opening MATCH_HOLD.
    game.time = DRAFT + 1.0;
    assert!(game.house_gates_closed());
    assert_eq!(game.snapshot()["portal"]["house_gates_closed"], true);

    // Open during normal live play.
    game.time = DRAFT + MATCH_HOLD + 10.0;
    assert!(!game.house_gates_closed());
    assert_eq!(game.snapshot()["portal"]["house_gates_closed"], false);

    // Closed again while champions are in a portal duel, physically blocking the alley.
    let (s0, s1) = (
        game.players.iter().find(|p| p.team == 0 && p.position == Some(3)).unwrap().seat,
        game.players.iter().find(|p| p.team == 1 && p.position == Some(3)).unwrap().seat,
    );
    game.start_side_bout([s0, s1], &mut Vec::new());
    assert!(game.house_gates_closed());
    assert_eq!(game.snapshot()["portal"]["house_gates_closed"], true);

    let bystander = game.players.iter().position(|p| !p.busy).unwrap();
    let (gx0, gx1, gz0, gz1) = YULE_HOUSE_GATES[0];
    let (mid_x, mid_z) = ((gx0 + gx1) * 0.5, (gz0 + gz1) * 0.5);
    game.players[bystander].runner = Runner::at(mid_x, mid_z);
    game.step(&[], TICK, &mut Vec::new());
    let after_x = game.players[bystander].runner.x;
    assert!(after_x <= gx0 - 0.44 || after_x >= gx1 + 0.44,
        "bystander pushed outside closed flank house gate: x={after_x} gate=[{gx0}, {gx1}]");
}
