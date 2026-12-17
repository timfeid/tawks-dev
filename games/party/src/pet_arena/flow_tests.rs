use super::*;
use crate::bout::{ArenaAction, ArenaCommand};

const TICK: f32 = 1.0 / 60.0;

/// A full Clash with people in the given seats (even seats blue, odd red).
fn clash(people: &[u8], seed: u64) -> PetArena {
    let contestants = (0..8u8).map(|seat| if people.contains(&seat) {
        Contestant::person(seat).on_team(seat % 2)
    } else {
        Contestant::bot(seat, 0.7).on_team(seat % 2)
    }).collect::<Vec<_>>();
    PetArena::new(1, &contestants, seed)
}
fn live(people: &[u8], seed: u64) -> PetArena {
    let mut game = clash(people, seed);
    for p in &mut game.players { p.selected = true; }
    game.time = DRAFT + MATCH_HOLD + 30.0;
    game
}
fn command(game: &mut PetArena, seat: u8, command: ArenaCommand) {
    game.arena_action(seat, ArenaAction::Command(command));
}
fn tick(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds / TICK).round() as usize { game.step(&[], TICK, &mut events); }
    events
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
fn count(events: &[Value], kind: &str) -> usize {
    events.iter().filter(|event| event["kind"] == kind).count()
}

#[test]
fn two_people_on_a_team_cannot_confirm_the_same_champion() {
    let mut game = clash(&[0, 2], 7);
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 5 });
    tick(&mut game, 0.1);
    command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 5 });
    let events = tick(&mut game, 0.1);
    assert!(seat(&game, 0).selected && !seat(&game, 2).selected);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_draft_taken" && e["seat"] == 2
        && e["champ"] == 5));
    command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 0 });
    tick(&mut game, 0.1);
    assert!(seat(&game, 2).selected && seat(&game, 2).champ == 0);

    // The other team may field it too.
    let mut game = clash(&[0, 1], 7);
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 5 });
    command(&mut game, 1, ArenaCommand::DraftConfirm { champion: 5 });
    tick(&mut game, 0.1);
    assert!(seat(&game, 0).selected && seat(&game, 1).selected);

    // On the same tick the lower seat keeps it.
    let mut game = clash(&[0, 2], 7);
    command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 3 });
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    let events = tick(&mut game, TICK);
    assert!(seat(&game, 0).selected && !seat(&game, 2).selected);
    assert_eq!(count(&events, "crownfall_draft_taken"), 1);
}

#[test]
fn bots_settle_late_give_up_a_persons_champion_and_fill_what_the_team_lacks() {
    for seed in 0..40 {
        let mut game = clash(&[0, 2], seed);
        // Two Casters: the team lacks a Frontline, a Carry and a Support.
        command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 0 });
        command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 2 });
        tick(&mut game, 0.2);
        let team = game.players.iter().filter(|p| p.team == 0).collect::<Vec<_>>();
        let classes = team.iter().map(|p| class_of(p.champ)).collect::<Vec<_>>();
        assert!(classes.contains(&Class::Frontline) && classes.contains(&Class::Carry),
            "seed {seed}: {classes:?}");
        let mut champions = team.iter().map(|p| p.champ).collect::<Vec<_>>();
        champions.sort_unstable();
        champions.dedup();
        assert_eq!(champions.len(), 4, "seed {seed}: nobody doubles up");
        // The all-bot team keeps its own draw.
        let fresh = clash(&[0, 2], seed);
        for (now, then) in game.players.iter().zip(&fresh.players).filter(|(p, _)| p.team == 1) {
            assert_eq!(now.champ, then.champ);
        }
    }
    // A bot holding the champion a person confirms gives it up.
    let mut game = clash(&[0], 3);
    let held = game.players.iter().find(|p| p.team == 0 && p.is_bot).unwrap().champ;
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: held as u8 });
    let events = tick(&mut game, 0.2);
    assert_eq!(game.players.iter().filter(|p| p.team == 0 && p.champ == held).count(), 1);
    assert!(count(&events, "crownfall_bot_pick") >= 1);
}

#[test]
fn the_draft_ends_three_seconds_after_the_last_person_confirms() {
    let mut game = clash(&[0], 5);
    tick(&mut game, 12.0);
    assert!(game.time < DRAFT);
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    tick(&mut game, DRAFT_SETTLE - 0.5);
    assert!(game.time < DRAFT, "still settling");
    assert!(game.snapshot()["draft_flow"]["ends_in"].as_f64().unwrap() < 1.0);
    tick(&mut game, 1.0);
    assert!(game.time >= DRAFT);

    // Taking the confirm back stops the clock.
    let mut game = clash(&[0], 5);
    tick(&mut game, 12.0);
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    tick(&mut game, 1.0);
    command(&mut game, 0, ArenaCommand::DraftUnconfirm);
    tick(&mut game, 5.0);
    assert!(game.time < DRAFT);

    // A match of bots still starts at eight seconds.
    let mut game = clash(&[], 5);
    tick(&mut game, DRAFT_MINIMUM + 0.2);
    assert!(game.time >= DRAFT);
}

#[test]
fn a_confirmed_person_shops_in_the_draft_and_an_unconfirm_refunds() {
    let mut game = clash(&[0], 5);
    command(&mut game, 0, ArenaCommand::Buy { item: FLASK as u8 + 1 });
    tick(&mut game, 0.1);
    assert_eq!(seat(&game, 0).gold, START_GOLD, "nothing is sold before a champion is confirmed");
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 3 });
    command(&mut game, 0, ArenaCommand::Buy { item: FLASK as u8 + 1 });
    tick(&mut game, 0.1);
    assert!(seat(&game, 0).gold < START_GOLD && seat(&game, 0).flasks == 1);
    assert_eq!(game.snapshot_for(Some(0)).unwrap()["players"][0]["shop_open"], true);
    command(&mut game, 0, ArenaCommand::DraftUnconfirm);
    tick(&mut game, 0.1);
    let p = seat(&game, 0);
    assert!(p.gold == START_GOLD && p.flasks == 0 && p.items == [0; INVENTORY_SLOTS]);
}

#[test]
fn the_draft_names_what_a_team_lacks() {
    let mut game = clash(&[0, 2, 4, 6], 5);
    for (person, champion) in [(0, 0), (2, 2), (4, 4), (6, 9)] {
        command(&mut game, person, ArenaCommand::DraftPreview { champion });
    }
    tick(&mut game, 0.1);
    let lacks = &game.snapshot()["draft_flow"]["lacks"][0];
    assert_eq!(lacks, &json!(["Frontline", "Carry"]));
}

#[test]
fn conceding_opens_at_six_minutes_and_takes_three_of_four() {
    let mut game = live(&[0, 2, 4, 6], 5);
    game.time = DRAFT + CONCEDE_OPENS_CLASH - 20.0;
    command(&mut game, 0, ArenaCommand::Concede);
    let events = tick(&mut game, 0.1);
    assert_eq!(count(&events, "crownfall_concede_vote"), 0, "closed before 6:00");
    game.time = DRAFT + CONCEDE_OPENS_CLASH + 1.0;
    command(&mut game, 0, ArenaCommand::Concede);
    command(&mut game, 2, ArenaCommand::Concede);
    let events = tick(&mut game, 0.1);
    assert!(game.ending.is_none());
    assert!(events.iter().any(|e| e["kind"] == "crownfall_concede_vote" && e["votes"] == 2
        && e["needed"] == 3));
    command(&mut game, 4, ArenaCommand::Concede);
    let events = tick(&mut game, 0.1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_conceded" && e["team"] == 0));
    assert_eq!(game.snapshot()["summary"]["how"], "conceded");
    assert_eq!(game.snapshot()["summary"]["winner"], 1);
}

#[test]
fn a_dropped_person_does_not_count_toward_conceding() {
    let mut game = live(&[0, 2], 5);
    game.time = DRAFT + CONCEDE_OPENS_CLASH + 1.0;
    command(&mut game, 0, ArenaCommand::Concede);
    let events = tick(&mut game, 0.1);
    assert!(game.ending.is_none() && count(&events, "crownfall_conceded") == 0);
    let events = tick_without(&mut game, &[2], 0.2);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_conceded" && e["team"] == 0),
        "the one person still here has voted");
}

#[test]
fn a_ping_reaches_the_senders_team_only_and_three_in_five_seconds() {
    let mut game = live(&[0, 1, 2], 5);
    command(&mut game, 0, ArenaCommand::Ping { ping: 3, x: -120, z: 55 });
    let events = tick(&mut game, TICK);
    let ping = events.iter().find(|e| e["kind"] == "crownfall_ping").unwrap();
    assert!(ping["ping"] == "fall_back" && ping["seat"] == 0 && ping["x"] == -12.0);
    assert_eq!(count(&game.events_for(Some(2), &events), "crownfall_ping"), 1);
    assert_eq!(count(&game.events_for(Some(1), &events), "crownfall_ping"), 0);
    assert_eq!(count(&game.events_for(None, &events), "crownfall_ping"), 0);
    assert_eq!(game.snapshot_for(Some(2)).unwrap()["pings"].as_array().unwrap().len(), 1);
    assert_eq!(game.snapshot_for(Some(1)).unwrap()["pings"].as_array().unwrap().len(), 0);
    for _ in 0..4 {
        command(&mut game, 0, ArenaCommand::Ping { ping: 0, x: 0, z: 0 });
    }
    let events = tick(&mut game, 0.2);
    assert_eq!(count(&events, "crownfall_ping"), PING_LIMIT - 1, "three in five seconds");
    tick(&mut game, PING_SECONDS);
    assert!(game.snapshot_for(Some(0)).unwrap()["pings"].as_array().unwrap().is_empty());
    tick(&mut game, 1.0);
    command(&mut game, 0, ArenaCommand::Ping { ping: 0, x: 0, z: 0 });
    assert_eq!(count(&tick(&mut game, PING_WINDOW), "crownfall_ping"), 1);
    command(&mut game, 0, ArenaCommand::Ping { ping: 9, x: 0, z: 0 });
    assert_eq!(count(&tick(&mut game, 0.1), "crownfall_ping"), 0, "an unknown kind is dropped");
}

#[test]
fn a_pause_stops_the_match_and_anyone_resumes_after_ten_seconds() {
    let mut game = live(&[0, 1], 5);
    command(&mut game, 0, ArenaCommand::Pause);
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_paused" && e["by"] == 0
        && e["left"] == json!([1, 2])));
    let (at, wave) = (game.time, game.minion_wave);
    command(&mut game, 1, ArenaCommand::Pause);
    let events = tick(&mut game, 2.0);
    assert!(game.time == at && game.minion_wave == wave, "nothing simulates");
    assert_eq!(count(&events, "crownfall_resuming"), 0, "the other team waits ten seconds");
    assert_eq!(game.snapshot()["pause"]["on"], true);
    tick(&mut game, PAUSE_HOLD);
    command(&mut game, 1, ArenaCommand::Pause);
    let events = tick(&mut game, 1.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_resuming" && e["by"] == 1));
    assert_eq!(game.time, at, "three seconds of countdown first");
    let events = tick(&mut game, RESUME_COUNTDOWN);
    assert_eq!(count(&events, "crownfall_resumed"), 1);
    assert!(game.time > at);

    // The person who paused may resume at once; a pause ends by itself
    // after a minute; a team has two.
    command(&mut game, 0, ArenaCommand::Pause);
    tick(&mut game, 0.5);
    command(&mut game, 0, ArenaCommand::Pause);
    let events = tick(&mut game, 0.5);
    assert_eq!(count(&events, "crownfall_resuming"), 1);
    tick(&mut game, RESUME_COUNTDOWN);
    command(&mut game, 0, ArenaCommand::Pause);
    assert_eq!(count(&tick(&mut game, 1.0), "crownfall_paused"), 0, "both pauses are spent");
    command(&mut game, 1, ArenaCommand::Pause);
    let events = tick(&mut game, PAUSE_SECONDS + RESUME_COUNTDOWN + 1.0);
    assert!(count(&events, "crownfall_paused") == 1 && count(&events, "crownfall_resumed") == 1);
}

#[test]
fn a_pause_is_refused_in_the_draft_and_while_the_crown_shatters() {
    let mut game = clash(&[0], 5);
    command(&mut game, 0, ArenaCommand::Pause);
    assert_eq!(count(&tick(&mut game, 0.2), "crownfall_paused"), 0);
    let mut game = live(&[0], 5);
    game.crown_hp[1] = 0.0;
    tick(&mut game, TICK);
    command(&mut game, 0, ArenaCommand::Pause);
    assert_eq!(count(&tick(&mut game, 0.2), "crownfall_paused"), 0);
}

#[test]
fn a_person_who_drops_is_announced_and_told_when_the_seat_is_theirs_again() {
    let mut game = live(&[0, 1], 5);
    let events = tick_without(&mut game, &[0], 1.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_player_left" && e["seat"] == 0));
    assert_eq!(game.snapshot()["players"][0]["absent"], true);
    assert_eq!(count(&game.events_for(Some(1), &events), "crownfall_player_left"), 1);
    let events = tick(&mut game, 0.5);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_player_back" && e["seat"] == 0));
    let view = game.snapshot_for(Some(0)).unwrap();
    assert!(view["back_in_control"].as_f64().unwrap() > 2.0);
    assert_eq!(view["players"][0]["absent"], false);
    tick(&mut game, BACK_IN_CONTROL_SECONDS);
    assert_eq!(game.snapshot_for(Some(0)).unwrap()["back_in_control"], 0.0);
}

#[test]
fn a_recall_the_bot_began_finishes_for_the_returning_person() {
    let mut game = live(&[0, 1], 5);
    game.minion_wave = 10_000.0;
    let me = game.players.iter().position(|p| p.seat == 0).unwrap();
    game.players[me].runner = Runner::at(-20.0, -30.0);
    game.players[me].recall = 1.0;
    game.players[me].recall_hold = 1.0;
    game.players[me].away = true;
    let events = tick(&mut game, RECALL_SECONDS);
    assert_eq!(count(&events, "crownfall_recall"), 1);
}

#[test]
fn a_team_with_nobody_at_the_keys_plays_on_for_a_minute_then_concedes() {
    let mut game = live(&[0, 1], 5);
    game.minion_wave = 10_000.0;
    let events = tick_without(&mut game, &[0], TEAM_EMPTY_SECONDS - 5.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_team_empty" && e["team"] == 0));
    assert!(game.ending.is_none());
    // Coming back in time saves it.
    tick(&mut game, 1.0);
    let events = tick_without(&mut game, &[0], TEAM_EMPTY_SECONDS - 5.0);
    assert!(game.ending.is_none() && count(&events, "crownfall_conceded") == 0);
    let events = tick_without(&mut game, &[0], 6.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_conceded" && e["team"] == 0
        && e["why"] == "left"));
    assert_eq!(game.snapshot()["summary"]["how"], "left");
}

#[test]
fn the_summary_has_a_row_a_seat_gold_over_time_and_one_award_a_person() {
    let mut game = live(&[0, 1, 2], 5);
    game.minion_wave = 10_000.0;
    assert!(game.snapshot()["summary"].is_null(), "only once the match is decided");
    let mut events = Vec::new();
    let (a, b) = (0, 1);
    game.players[b].runner = Runner::at(game.players[a].runner.x + 1.0, game.players[a].runner.z);
    game.deal_damage(b, Hit::new(120.0, DamageType::Magic, Origin::Champion(a), CAST_BASIC),
        &mut events);
    game.deal_damage(b, Hit::new(80.0, DamageType::Physical, Origin::Champion(a), CAST_BASIC),
        &mut events);
    game.support_heal(2, 2, 0.0);
    game.players[2].hp -= 100.0;
    let healed = game.support_heal(2, 2, 60.0);
    game.players[a].tally.crown = 900.0;
    game.players[2].tally.rift_seconds = 12.0;
    tick(&mut game, GOLD_SAMPLE_SECONDS * 2.0 + 0.5);
    game.crown_hp[1] = 0.0;
    tick(&mut game, 0.1);
    let summary = game.snapshot()["summary"].clone();
    assert!(summary["winner"] == 0 && summary["how"] == "crown");
    let rows = summary["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 8);
    assert!(rows[a]["dealt_magic"].as_f64().unwrap() > 0.0
        && rows[a]["dealt_physical"].as_f64().unwrap() > 0.0);
    assert!(rows[b]["taken"].as_f64().unwrap() >= rows[a]["dealt_magic"].as_f64().unwrap());
    assert_eq!(rows[2]["mended"].as_f64().unwrap(), f64::from(healed.round()));
    assert!(summary["gold"]["samples"].as_array().unwrap().len() >= 3);
    let awards = summary["awards"].as_array().unwrap();
    let mut seats = awards.iter().map(|award| award["seat"].as_u64().unwrap()).collect::<Vec<_>>();
    assert!(awards.iter().any(|award| award["award"] == "crownbreaker" && award["seat"] == 0));
    assert!(awards.iter().any(|award| award["seat"] == 2));
    seats.sort_unstable();
    seats.dedup();
    assert_eq!(seats.len(), awards.len(), "one award a person at most");
    assert!(seats.iter().all(|seat| [0, 1, 2].contains(seat)), "bots get none");
    // The summary stays in the snapshot once the result is in.
    tick(&mut game, CROWN_FALL_SECONDS + 0.5);
    assert!(game.placements().is_some());
    assert_eq!(game.snapshot_for(Some(1)).unwrap()["summary"]["winner"], 0);
}

#[test]
fn the_summary_samples_each_champions_gold_beside_the_team_totals() {
    let mut game = live(&[0, 1, 2], 5);
    game.minion_wave = 10_000.0;
    tick(&mut game, 0.1);
    game.players[3].earn(500);
    tick(&mut game, GOLD_SAMPLE_SECONDS * 3.0 + 0.5);
    game.crown_hp[1] = 0.0;
    tick(&mut game, 0.1);
    let summary = game.snapshot()["summary"].clone();
    let gold = &summary["gold"];
    let (teams, seats) = (gold["samples"].as_array().unwrap(), gold["seats"].as_array().unwrap());
    assert!(teams.len() >= 4);
    assert_eq!(teams.len(), seats.len(), "one champion sample a team sample");
    let rows = summary["rows"].as_array().unwrap();
    let at = |sample: &Value, row: usize| sample[row].as_u64().unwrap();
    for (team_sample, seat_sample) in teams.iter().zip(seats) {
        assert_eq!(seat_sample.as_array().unwrap().len(), rows.len(), "in the rows' order");
        for team in 0..2u64 {
            let sum = (0..rows.len()).filter(|row| rows[*row]["team"] == team)
                .map(|row| at(seat_sample, row)).sum::<u64>();
            assert_eq!(sum, team_sample[team as usize].as_u64().unwrap(), "earned, as the team's");
        }
    }
    for row in 0..rows.len() {
        let line = seats.iter().map(|sample| at(sample, row)).collect::<Vec<_>>();
        assert!(line.windows(2).all(|pair| pair[0] <= pair[1]), "earned never falls");
        assert!(line[line.len() - 1] <= rows[row]["gold"].as_u64().unwrap());
    }
    assert!(at(seats.last().unwrap(), 3) >= at(&seats[0], 3) + 500,
        "the bonus shows on that champion's line");
}

#[test]
fn the_crownbreaker_dealt_the_most_to_the_crown_or_broke_it_with_a_real_share() {
    let ended = |people: &[u8], crown: &[(u8, f32, bool)]| {
        let mut game = live(people, 5);
        game.minion_wave = 10_000.0;
        for &(seat, dealt, broke) in crown {
            let p = game.players.iter_mut().find(|p| p.seat == seat).unwrap();
            p.tally.crown = dealt;
            p.tally.structures = dealt + 4000.0;
            p.tally.broke_crown = broke;
        }
        game.crown_hp[1] = 0.0;
        tick(&mut game, 0.1);
        game.snapshot()["summary"]["awards"].as_array().unwrap().iter()
            .find(|award| award["award"] == "crownbreaker").cloned()
    };
    let max = live(&[0], 5).crown_max_hp();
    // A person's small last blow after a bot did the work earns nothing.
    assert!(ended(&[0], &[(2, max * 0.6, false), (0, 57.0, true)]).is_none());
    // Breaking it with a real share earns it, shown as that Crown damage.
    let share = max * CROWNBREAKER_SHARE + 10.0;
    let award = ended(&[0], &[(2, max * 0.6, false), (0, share, true)]).unwrap();
    assert!(award["seat"] == 0 && award["value"].as_f64().unwrap() as f32 == share);
    // Otherwise whoever dealt the most to the Crown, not the last tick or
    // the most to towers.
    let award = ended(&[0, 2], &[(2, max * 0.4, false), (0, 30.0, true)]).unwrap();
    assert!(award["seat"] == 2 && award["value"].as_f64().unwrap() as f32 == max * 0.4);
    assert!(ended(&[0], &[]).is_none(), "nobody hit the Crown");
}

#[test]
fn crown_damage_is_tallied_with_who_broke_it() {
    let mut game = live(&[0], 5);
    for t in game.towers.iter_mut().filter(|t| t.team == 1) { t.hp = 0.0; }
    let mut events = Vec::new();
    game.damage_crown(1, 300.0, Some(0), &mut events);
    let dealt = game.players[0].tally.crown;
    assert!(dealt > 0.0 && dealt == game.players[0].tally.structures);
    assert!(!game.players[0].tally.broke_crown);
    game.damage_crown(1, game.crown_max_hp() * 100.0, Some(0), &mut events);
    assert!(game.crown_hp[1] <= 0.0 && game.players[0].tally.broke_crown);
}

#[test]
fn a_beacon_counts_each_enemy_it_spots_once_a_visit() {
    let mut game = live(&[0, 1], 5);
    game.minion_wave = 10_000.0;
    let mut events = Vec::new();
    game.players[0].runner = Runner::at(-10.0, 0.0);
    assert!(game.place_beacon(0, -8.0, 0.0, &mut events));
    game.players[1].runner = Runner::at(-6.0, 0.0);
    tick(&mut game, 1.0);
    assert_eq!(game.players[0].tally.spotted, 1);
    game.players[1].runner = Runner::at(30.0, 0.0);
    tick(&mut game, 0.2);
    game.players[1].runner = Runner::at(-6.0, 0.0);
    tick(&mut game, 0.2);
    assert_eq!(game.players[0].tally.spotted, 2);
}

#[test]
fn the_lesson_waits_for_each_step_and_cannot_be_lost() {
    let mut game = PetArena::new_short(&[Contestant::person(0).on_team(0)], 9);
    game.configure(&json!({"lesson":true}));
    tick(&mut game, MATCH_HOLD + 0.5);
    assert!(game.time >= DRAFT + MATCH_HOLD);
    let me = game.players.iter().position(|p| p.seat == 0).unwrap();
    assert!(game.players[me].champ == LESSON_CHAMPION && game.players[me].level == LESSON_LEVEL);
    assert!(game.players.iter().filter(|p| p.is_bot).all(|p| p.skill < 0.5));
    let step = |game: &PetArena| game.snapshot()["lesson"]["step"].as_u64().unwrap();
    assert_eq!(step(&game), 1);
    assert_eq!(game.snapshot()["limit"].as_f64().unwrap() as f32, f32::MAX);
    game.minion_wave = 10_000.0;
    game.minions.clear();
    for p in game.players.iter_mut().filter(|p| p.is_bot) { p.respawn = 10_000.0; }
    // 1: walk.
    for _ in 0..12 {
        game.players[me].runner.x += 1.0;
        tick(&mut game, TICK);
    }
    assert_eq!(step(&game), 2);
    // 2: three last hits.
    game.players[me].last_hits += 2;
    tick(&mut game, TICK);
    assert_eq!(game.snapshot()["lesson"]["count"], 2);
    game.players[me].last_hits += 1;
    tick(&mut game, TICK);
    assert_eq!(step(&game), 3);
    // 3: unlock Q and cast it.
    command(&mut game, 0, ArenaCommand::RankUp { slot: 0 });
    tick(&mut game, TICK * 2.0);
    assert_eq!(step(&game), 3);
    let mut events = Vec::new();
    assert!(game.begin_cast(me, 0, 0.0, &mut events));
    tick(&mut game, 0.5);
    assert_eq!(step(&game), 4);
    // 4: under the tower with pets, then without and locked on.
    let tower = game.towers.iter().position(|t| t.team == 1 && t.hp > 0.0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[me].runner = Runner::at(x - TOWER_RANGE + 1.0, z);
    game.minions.push(Minion { kind: PetKind::Guard, max_hp: 5000.0, id: 900, team: 0, lane: 2,
        x: x - 3.0, z, hp: 5000.0, attack: 1.0, held: 0.0, aggro: None, chase: None, surged: false,
        camp: None });
    tick(&mut game, TICK * 2.0);
    assert_eq!(game.snapshot()["lesson"]["count"], 1);
    game.minions.clear();
    tick(&mut game, 1.0);
    assert_eq!(step(&game), 5);
    // 5: recall and buy.
    let hut = game.layout().huts[0];
    game.players[me].runner = Runner::at(hut.0, hut.1);
    game.players[me].hp = game.players[me].stats().health;
    tick(&mut game, TICK * 2.0);
    game.players[me].gold = 2000;
    command(&mut game, 0, ArenaCommand::Buy { item: FLASK as u8 + 1 });
    tick(&mut game, TICK * 3.0);
    assert_eq!(step(&game), 6);
    // 6: a Beacon in a snow pile.
    let pile = game.layout().brush[0];
    game.players[me].runner = Runner::at(pile.0 + 1.0, pile.1);
    assert!(game.place_beacon(me, pile.0, pile.1, &mut events));
    tick(&mut game, TICK);
    assert_eq!(step(&game), 7);
    // 7: level six and the ultimate.
    game.players[me].level = 6;
    game.players[me].points = 1;
    command(&mut game, 0, ArenaCommand::RankUp { slot: 3 });
    tick(&mut game, TICK * 2.0);
    game.players[me].mana = game.players[me].stats().mana;
    assert!(game.begin_cast(me, 3, 0.0, &mut events));
    tick(&mut game, 1.5);
    assert_eq!(step(&game), 8);
    assert!(game.snapshot()["limit"].as_f64().unwrap() < 1.0e6, "the clock runs on the last step");
    // However long the steps before took, the last one gets a full Rush clock,
    // and the enemy towers are left low for the player to finish. Nothing
    // wears them down after that.
    let left = game.snapshot()["limit"].as_f64().unwrap() as f32 - game.time;
    assert!(left > SHORT_LIMIT - DRAFT - 3.0, "{left}");
    assert!(game.snapshot()["overtime_in"].is_null());
    let low = game.towers.iter().filter(|t| t.team == 1).map(|t| t.hp).collect::<Vec<_>>();
    assert!(game.towers.iter().filter(|t| t.team == 1)
        .all(|t| t.hp <= t.max_hp * LESSON_LAST_TOWERS + 0.01));
    assert!(game.towers.iter().filter(|t| t.team == 0).all(|t| t.hp == t.max_hp));
    tick(&mut game, 90.0);
    assert_eq!(game.towers.iter().filter(|t| t.team == 1).map(|t| t.hp).collect::<Vec<_>>(), low);
    // The player's Crown cannot fall; breaking the enemy's ends it.
    game.crown_hp[0] = 0.0;
    tick(&mut game, TICK);
    assert!(game.ending.is_none());
    // Broken after this tick's lesson check: the shattering ticks still end it.
    game.crown_hp[1] = 0.0;
    game.ending = Some((1, 2.0));
    let events = tick(&mut game, TICK);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_lesson_step" && e["done"] == true));
    assert_eq!(game.snapshot()["lesson"]["done"], true);
}

#[test]
fn the_lesson_ends_when_its_clock_runs_out_on_the_last_step() {
    let mut game = PetArena::new_short(&[Contestant::person(0).on_team(0)], 9);
    game.configure(&json!({"lesson":true}));
    tick(&mut game, MATCH_HOLD + 0.5);
    game.minion_wave = 10_000.0;
    game.minions.clear();
    for p in game.players.iter_mut().filter(|p| p.is_bot) { p.respawn = 10_000.0; }
    game.skip_lesson_to(LESSON_STEPS - 1);
    let me = game.players.iter().position(|p| p.seat == 0).unwrap();
    game.players[me].level = 6;
    game.players[me].points = 1;
    command(&mut game, 0, ArenaCommand::RankUp { slot: 3 });
    tick(&mut game, TICK * 2.0);
    game.players[me].mana = game.players[me].stats().mana;
    let mut events = Vec::new();
    assert!(game.begin_cast(me, 3, 0.0, &mut events));
    tick(&mut game, 1.5);
    assert_eq!(game.snapshot()["lesson"]["step"], u64::from(LESSON_STEPS));
    let mut done = false;
    while game.result.is_none() && game.time < 2.0 * SHORT_LIMIT + 600.0 {
        for p in game.players.iter_mut().filter(|p| p.is_bot) { p.respawn = 10_000.0; }
        done |= tick(&mut game, 1.0).iter()
            .any(|e| e["kind"] == "crownfall_lesson_step" && e["done"] == true);
    }
    assert!(game.towers.iter().all(|t| t.hp > 0.0), "nothing broke the towers");
    assert!(done, "the lesson finished");
    assert_eq!(game.snapshot()["lesson"]["done"], true);
}

#[test]
fn a_seat_left_for_good_is_played_by_a_bot_as_it_stands_and_a_late_joiner_can_take_it() {
    for short in [false, true] {
        let mut game = if short {
            let mut game = PetArena::new_short(&[Contestant::person(0).on_team(0),
                Contestant::person(1).on_team(0)], 11);
            for p in &mut game.players { p.selected = true; }
            game.time = DRAFT + MATCH_HOLD + 30.0;
            game
        } else { live(&[0, 2], 11) };
        {
            let p = game.players.iter_mut().find(|p| p.seat == 0).unwrap();
            p.level = 7;
            p.gold = 815;
            p.items[0] = 3;
            p.items[1] = 9;
            p.flasks = 2;
            p.refit();
            p.hp = p.stats().health;
        }
        let before = seat(&game, 0).clone();
        let bot_seat = game.leave_seat(0).expect("a person's seat can be left");
        assert!(bot_seat >= 16);
        assert!(game.leave_seat(0).is_none(), "nobody holds seat 0 now");
        assert!(game.leave_seat(bot_seat).is_none(), "a bot has nothing to leave");
        assert!(!game.players.iter().any(|p| p.seat == 0));
        let bot = seat(&game, bot_seat);
        assert!(bot.is_bot && bot.phantom && !bot.absent());
        assert_eq!((bot.champ, bot.level, bot.gold, bot.items, bot.flasks, bot.team, bot.slot,
            bot.position, bot.hp), (before.champ, before.level, before.gold, before.items,
            before.flasks, before.team, before.slot, before.position, before.hp), "short {short}");
        let events = tick(&mut game, TICK);
        let left = events.iter().find(|e| e["kind"] == "crownfall_player_left").unwrap();
        assert!(left["why"] == "left" && left["seat"] == 0 && left["bot_seat"] == bot_seat
            && left["champ"] == before.champ);
        let bot = seat(&game, bot_seat);
        // The arena plays it with no input from the room, from the next tick.
        let from = (bot.runner.x, bot.runner.z);
        tick(&mut game, 4.0);
        let bot = seat(&game, bot_seat);
        assert!((bot.runner.x - from.0).hypot(bot.runner.z - from.1) > 1.0,
            "short {short}: the bot did not move the champion");
        assert!(game.snapshot()["players"].as_array().unwrap().iter()
            .any(|player| player["seat"] == bot_seat && player["bot"] == true));

        // Anyone, the leaver included, takes it back by joining late.
        let level = bot.level;
        assert_eq!(game.seat_person(Some(0)), Some(0));
        let back = seat(&game, 0);
        assert!(!back.is_bot && !back.phantom);
        assert_eq!((back.champ, back.level, back.items, back.team, back.slot),
            (before.champ, level, before.items, before.team, before.slot));
        assert!(!game.players.iter().any(|p| p.seat == bot_seat));
    }
}
#[test]
fn leaving_before_the_start_gives_the_seat_back_to_a_bot() {
    let mut game = clash(&[0, 2], 4);
    command(&mut game, 0, ArenaCommand::DraftConfirm { champion: 5 });
    tick(&mut game, 0.2);
    let bot_seat = game.leave_seat(0).unwrap();
    let events = tick(&mut game, 0.2);
    assert_eq!(count(&events, "crownfall_player_left"), 1);
    let bot = seat(&game, bot_seat);
    assert!(bot.is_bot && bot.selected && game.time < DRAFT);
    assert_eq!(game.players.iter().filter(|p| !p.is_bot).count(), 1);
    command(&mut game, 2, ArenaCommand::DraftConfirm { champion: 3 });
    tick(&mut game, DRAFT_MINIMUM + DRAFT_SETTLE + 0.5);
    assert!(game.time >= DRAFT, "the draft does not wait for the seat that was left");
}

#[test]
fn early_mercy_concede_opens_at_four_minutes_for_away_or_heavy_deficit() {
    // 1) Normal match without away seats or heavy deficit stays closed at 4:00 and opens at 6:00.
    let mut normal = live(&[0, 2, 4, 6], 5);
    normal.time = DRAFT + CONCEDE_OPENS_MERCY + 5.0;
    command(&mut normal, 0, ArenaCommand::Concede);
    let events = tick(&mut normal, 0.1);
    assert_eq!(count(&events, "crownfall_concede_vote"), 0, "no mercy without away or heavy deficit");

    // 2) Team with an away human seat can concede at 4:00.
    let mut away_game = live(&[0, 2, 4, 6], 5);
    away_game.time = DRAFT + CONCEDE_OPENS_MERCY + 5.0;
    away_game.players.iter_mut().find(|p| p.seat == 6).unwrap().away = true;
    away_game.players.iter_mut().find(|p| p.seat == 6).unwrap().minded = true;
    command(&mut away_game, 0, ArenaCommand::Concede);
    command(&mut away_game, 2, ArenaCommand::Concede);
    command(&mut away_game, 4, ArenaCommand::Concede);
    let events = tick_without(&mut away_game, &[6], 0.1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_conceded" && e["team"] == 0));

    // 3) Team trailing by >= 3500 gold AND >= 3 towers can concede at 4:00.
    let mut deficit_game = live(&[0, 1, 2, 3, 4, 5, 6, 7], 5);
    deficit_game.time = DRAFT + CONCEDE_OPENS_MERCY + 5.0;
    deficit_game.players.iter_mut().find(|p| p.team == 1).unwrap().earn(3500);
    // Only 2 towers down is not enough yet.
    let mut down = 0;
    for tower in &mut deficit_game.towers {
        if tower.team == 0 && down < 2 {
            tower.hp = 0.0;
            down += 1;
        }
    }
    command(&mut deficit_game, 0, ArenaCommand::Concede);
    assert_eq!(count(&tick(&mut deficit_game, 0.1), "crownfall_concede_vote"), 0);

    // 3rd tower down unlocks mercy concede at 4:00.
    deficit_game.towers.iter_mut().find(|t| t.team == 0 && t.hp > 0.0).unwrap().hp = 0.0;
    command(&mut deficit_game, 0, ArenaCommand::Concede);
    command(&mut deficit_game, 2, ArenaCommand::Concede);
    command(&mut deficit_game, 4, ArenaCommand::Concede);
    let events = tick(&mut deficit_game, 0.1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_conceded" && e["team"] == 0));
}

#[test]
fn summary_view_emits_mvp_and_ace_fairly_for_supports_and_tanks() {
    let mut game = live(&[0, 1, 2, 3, 4, 5, 6, 7], 7);
    // Seat 0 (team 0 carry): good damage, more deaths, fewer assists
    game.players[0].score = 6;
    game.players[0].deaths = 4;
    game.players[0].assists = 2;
    game.players[0].tally.dealt_physical = 4000.0;
    game.players[0].tally.structures = 1000.0;
    // Seat 2 (team 0 support): 1 kill, 14 assists, 1 death, top healing/mending + rift presence
    game.players[2].score = 1;
    game.players[2].deaths = 1;
    game.players[2].assists = 14;
    game.players[2].tally.dealt_magic = 1200.0;
    game.players[2].tally.mended = 5200.0;
    game.players[2].tally.structures = 900.0;
    game.players[2].tally.rift_seconds = 30.0;

    // Losing team 1: seat 3 (tank) has top taken, high assists, 1 death; seat 1 has 0 impact
    game.players[3].score = 2;
    game.players[3].deaths = 1;
    game.players[3].assists = 9;
    game.players[3].tally.taken = 6000.0;
    game.players[3].tally.dealt_physical = 1800.0;
    game.players[3].tally.structures = 800.0;

    game.crown_hp[1] = 0.0;
    let summary = game.summary_view();
    assert_eq!(summary["winner"], 0);
    assert_eq!(summary["mvp_seat"], game.players[2].seat);
    assert_eq!(summary["ace_seat"], game.players[3].seat);
    assert!(summary["awards"].is_array());
    for row in summary["rows"].as_array().unwrap() {
        assert!(row["impact_score"].as_f64().is_some());
    }
}
