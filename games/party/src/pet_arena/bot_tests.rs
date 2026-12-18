use super::*;

const TICK: f32 = 1.0 / 60.0;

/// One bot alone in a lane with both waves, nobody to fight: the share of
/// the enemy pets falling near it that it lands the last hit on.
fn lane_share(champion: usize, skill: f32, seconds: f32, seed: u64) -> (u16, u32) {
    let contestants = [Contestant::bot(0, skill).on_team(0), Contestant::bot(1, skill).on_team(1)];
    let mut game = PetArena::new(1, &contestants, seed);
    game.bot_shop_on = false;
    game.time = DRAFT - 0.01;
    Self_set(&mut game, champion);
    let mut events = Vec::new();
    while game.time < DRAFT + seconds {
        // The other champion idles at home, so nobody is "pressing".
        game.players[1].runner = Runner::at(HUT_POS[1].0, HUT_POS[1].1);
        game.players[0].mana = game.players[0].stats().mana;
        let input = game.bot_input(0, TICK);
        game.step(&[(0, input)], TICK, &mut events);
        events.clear();
    }
    (game.players[0].last_hits, game.players[0].tally.pets_near)
}
#[allow(non_snake_case)]
fn Self_set(game: &mut PetArena, champion: usize) {
    PetArena::set_champion(&mut game.players[0], champion);
}

#[test]
#[ignore]
fn last_hit_report() {
    for (name, skill) in [("easy", 0.35), ("steady", 0.7), ("sharp", 0.95)] {
        let mut tier = (0u32, 0u32);
        for champion in [3, 5, 0, 7, 10, 1] {
            let runs = (11..19).map(|seed| lane_share(champion, skill, 240.0, seed))
                .collect::<Vec<_>>();
            let (hits, near) = runs.iter()
                .fold((0u32, 0u32), |sum, (hits, near)| (sum.0 + u32::from(*hits), sum.1 + near));
            let mut distinct = runs.clone();
            distinct.sort_unstable();
            distinct.dedup();
            println!("{name} {}: {hits} of {near} ({}%), {} distinct of {} runs", CHAMPIONS[champion],
                hits * 100 / near.max(1), distinct.len(), runs.len());
            tier = (tier.0 + hits, tier.1 + near);
        }
        println!("{name}: {} of {} ({}%)", tier.0, tier.1, tier.0 * 100 / tier.1.max(1));
    }
}

#[test]
#[ignore]
fn last_hit_trace() {
    let contestants = [Contestant::bot(0, 0.95).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 11);
    game.bot_shop_on = false;
    game.time = DRAFT - 0.01;
    let champion = std::env::var("CROWNFALL_TRACE_CHAMPION").ok()
        .and_then(|text| text.parse().ok()).unwrap_or(5);
    Self_set(&mut game, champion);
    let mut events = Vec::new();
    while game.time < DRAFT + 150.0 {
        // The other champion idles at home, so nobody is "pressing".
        game.players[1].runner = Runner::at(HUT_POS[1].0, HUT_POS[1].1);
        let input = game.bot_input(0, TICK);
        let before = game.minions.iter().filter(|m| m.team == 1)
            .map(|m| (m.id, m.hp, m.x, m.z)).collect::<Vec<_>>();
        let hits = game.players[0].last_hits;
        let p = &game.players[0];
        let state = (p.runner.x, p.runner.z, p.auto_cd, p.auto_windup, p.auto_backswing,
            p.stats().range, p.stats().attack, p.mana);
        game.step(&[(0, input)], TICK, &mut events);
        events.clear();
        if game.turn % 120 == 0 {
            let p = &game.players[0];
            let front = |team: u8| game.minions.iter().filter(|m| m.team == team && m.lane == 1)
                .map(|m| m.x).fold(f32::NAN, if team == 0 { f32::max } else { f32::min });
            println!("{:6.1} at ({:.1},{:.1}) hp {:.0}/{:.0} recall {:.1} busy {} respawn {:.1} | pets mine {} front {:.1} theirs {} front {:.1} | pitch {:.1} target {:?} flee {:.1}",
                game.time - DRAFT, p.runner.x, p.runner.z, p.hp, p.stats().health, p.recall, p.busy,
                p.respawn, game.minions.iter().filter(|m| m.team == 0).count(), front(0),
                game.minions.iter().filter(|m| m.team == 1).count(), front(1), input.pitch,
                input.arena_target, p.tower_flee_until - game.time);
        }
        for (id, hp, x, z) in before {
            if game.minions.iter().any(|m| m.id == id) { continue; }
            let gap = (x - state.0).hypot(z - state.1);
            if game.players[0].last_hits > hits { continue; }
            println!("{:6.1} pet {id} fell at hp {hp:.0} gap {gap:.1} mine {} | cd {:.2} windup {:.2} back {:.2} range {:.1} atk {:.0} | target {:?} stick ({:.1},{:.1}) fire {} hp {:.0} deaths {}",
                game.time - DRAFT, game.players[0].last_hits > hits, state.2, state.3, state.4,
                state.5, state.6, input.arena_target, input.stick.x, input.stick.z, input.fire, game.players[0].hp, game.players[0].deaths);
        }
    }
}

#[test]
fn the_two_pets_of_a_pair_do_not_strike_together() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 11);
    game.bot_shop_on = false;
    game.time = DRAFT - 0.01;
    let mut events = Vec::new();
    let (mut strikes, mut together) = (0, 0);
    while game.time < DRAFT + 60.0 {
        for seat in 0..2 { game.players[seat].runner = Runner::at(HUT_POS[seat].0, HUT_POS[seat].1); }
        game.step(&[], TICK, &mut events);
        let swung = events.iter()
            .filter(|event| event["kind"] == "pet_minion_attack" && event["target_id"].is_number())
            .filter_map(|event| game.minions.iter().find(|m| event["id"] == m.id))
            .map(|m| (m.team, m.lane, m.kind)).collect::<Vec<_>>();
        strikes += swung.len();
        together += swung.iter().enumerate()
            .filter(|(index, pet)| swung[index + 1..].contains(pet)).count();
        events.clear();
    }
    assert!(strikes > 100, "{strikes} strikes");
    assert!(together * 20 <= strikes, "{together} of {strikes} strikes came as a pair");
}

#[test]
fn a_better_bot_lands_more_of_the_last_hits_in_its_lane() {
    let share = |skill: f32| {
        let (hits, near) = [3, 5, 0, 7, 10, 1].into_iter()
            .map(|champion| lane_share(champion, skill, 240.0, 11))
            .fold((0.0, 0.0), |sum, (hits, near)| (sum.0 + f32::from(hits), sum.1 + near as f32));
        hits / near
    };
    let (easy, steady, sharp) = (share(0.35), share(0.7), share(0.95));
    assert!(easy < steady && steady < sharp, "{easy:.2} {steady:.2} {sharp:.2}");
    assert!(sharp >= 0.65, "sharp {sharp:.2}");
    assert!(steady >= 0.4, "steady {steady:.2}");
}

fn full(skill: f32, seed: u64) -> PetArena {
    let contestants = (0..8u8).map(|seat| Contestant::bot(seat, skill).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, seed);
    game.time = DRAFT + 400.0;
    game.rift.opens_at = game.time + 150.0;
    game.minion_wave = 10_000.0;
    game
}

#[test]
fn the_lobby_levels_are_three_tiers() {
    assert_eq!(bot_tier(lobby_skill(0.15)), BotTier::Easy);
    assert_eq!(bot_tier(lobby_skill(0.4)), BotTier::Steady);
    assert_eq!(bot_tier(lobby_skill(0.7)), BotTier::Sharp);
    assert_eq!(bot_tier(lobby_skill(1.0)), BotTier::Sharp);
}

#[test]
fn a_team_is_called_to_the_most_worn_tower_while_two_enemies_are_down() {
    let mut game = full(0.7, 3);
    assert_eq!(game.bot_siege_call(0), None, "nobody is down");
    let reds = (0..8).filter(|&index| game.players[index].team == 1).collect::<Vec<_>>();
    game.players[reds[0]].respawn = 20.0;
    assert_eq!(game.bot_siege_call(0), None, "one down is not enough without a Surge");
    game.rift.surge[0] = 30.0;
    assert!(game.bot_siege_call(0).is_some(), "one down while the pets are Surged");
    game.rift.surge[0] = 0.0;
    game.players[reds[1]].respawn = 20.0;
    let worn = game.towers.iter().position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(0))
        .unwrap();
    game.towers[worn].hp *= 0.4;
    assert_eq!(game.bot_siege_call(0), Some(worn));
    assert_eq!(game.bot_siege_call(1), None, "the side that is down is not called");
    game.players[reds[1]].respawn = 3.0;
    assert_eq!(game.bot_siege_call(0), None, "about to be back");

    // A healthy bot far away sets off for it along the lane; a hurt one does not.
    game.players[reds[1]].respawn = 20.0;
    let blue = (0..8).find(|&index| game.players[index].team == 0
        && game.players[index].position == Some(1)).unwrap();
    let seat = game.players[blue].seat;
    game.players[blue].runner = Runner::at(-20.0, 30.0);
    let before = (game.towers[worn].x + 20.0).hypot(game.towers[worn].z - 30.0);
    for _ in 0..120 {
        let input = game.bot_input(seat, TICK);
        game.step(&[(seat, input)], TICK, &mut Vec::new());
    }
    let p = &game.players[blue];
    let after = (game.towers[worn].x - p.runner.x).hypot(game.towers[worn].z - p.runner.z);
    assert!(after < before - 4.0, "walked {before:.1} to {after:.1}");
    game.players[blue].hp = 10.0;
    assert!(game.bot_siege(blue).is_none());
}

#[test]
fn a_steady_bot_trades_when_ahead_on_health_and_an_easy_one_does_not() {
    for (skill, trades) in [(0.35, false), (0.7, true), (0.95, true)] {
        let mut game = full(skill, 3);
        let blue = (0..8).find(|&index| game.players[index].team == 0
            && game.players[index].position == Some(0)).unwrap();
        let red = (0..8).find(|&index| game.players[index].team == 1
            && game.players[index].position == Some(0)).unwrap();
        game.players[blue].runner = Runner::at(-2.0, LANE_Z[0]);
        game.players[red].runner = Runner::at(1.0, LANE_Z[0]);
        game.players[red].hp = game.players[red].stats().health * 0.6;
        assert_eq!(game.bot_trade(blue).is_some(), trades, "skill {skill}");
        assert_eq!(game.bot_trade(red), None, "the one behind does not start it");
        // Not under the other's tower.
        let tower = game.towers.iter().find(|t| t.team == 1 && t.tier == 0 && t.lane == Some(0))
            .map(|t| (t.x, t.z)).unwrap();
        game.players[red].runner = Runner::at(tower.0 - 1.0, tower.1);
        game.players[blue].runner = Runner::at(tower.0 - 3.5, tower.1);
        assert_eq!(game.bot_trade(blue), None);
    }
}

#[test]
fn a_steady_bot_turns_on_the_weakest_champion_its_attack_reaches() {
    for (skill, switches) in [(0.35, false), (0.7, true)] {
        let mut game = full(skill, 3);
        let blue = (0..8).find(|&index| game.players[index].team == 0).unwrap();
        let reds = (0..8).filter(|&index| game.players[index].team == 1).collect::<Vec<_>>();
        let (front, back) = (reds[0], reds[1]);
        let range = game.attack_range(blue);
        game.players[blue].runner = Runner::at(0.0, LANE_Z[0]);
        game.players[front].runner = Runner::at(range * 0.4, LANE_Z[0]);
        game.players[back].runner = Runner::at(range * 0.8, LANE_Z[0]);
        for &other in &reds[2..] { game.players[other].runner = Runner::at(30.0, -30.0); }
        game.players[back].hp = game.players[front].hp * 0.5;
        let (seat, first, weak) = (game.players[blue].seat, game.players[front].seat,
            game.players[back].seat);
        let order = Input { arena_target: Some(ArenaTarget::Champion { seat: first }),
            ..Default::default() };
        let chosen = |game: &PetArena| game.bot_focus(seat, order).arena_target;
        assert_eq!(chosen(&game), Some(ArenaTarget::Champion {
            seat: if switches { weak } else { first } }), "skill {skill}");
        game.players[back].runner = Runner::at(range * 1.5, LANE_Z[0]);
        assert_eq!(chosen(&game), Some(ArenaTarget::Champion { seat: first }),
            "out of reach is not worth leaving the fight for");
    }
}

#[test]
fn an_easy_bot_spaces_its_abilities() {
    // The shortest time between two casts of one bot over a long fight.
    let shortest = |skill: f32| {
        let mut game = PetArena::new_duel(DuelSetup { champions: [0, 3], level: 11,
            items: [&[], &[]], gap: 4.0, ultimates: true, at: (0.0, 0.0) }, 7);
        for p in &mut game.players { p.skill = skill; }
        let mut times = Vec::new();
        for _ in 0..(30.0 / TICK) as usize {
            for p in &mut game.players {
                p.hp = p.stats().health;
                p.mana = p.stats().mana;
            }
            let mut events = Vec::new();
            let inputs = [0u8, 1].map(|seat| (seat, game.duel_input(seat, true)));
            game.step(&inputs, TICK, &mut events);
            if events.iter().any(|e| e["kind"] == "pet_arena_cast" && e["seat"] == 0) {
                times.push(game.time);
            }
        }
        assert!(times.len() >= 4, "skill {skill} cast {} times", times.len());
        times.windows(2).map(|pair| pair[1] - pair[0]).fold(f32::MAX, f32::min)
    };
    assert!(shortest(0.35) >= EASY_CAST_GAP - 0.05, "easy {}", shortest(0.35));
    assert!(shortest(0.7) < EASY_CAST_GAP, "steady {}", shortest(0.7));
}

/// How well `forecast_wave` reads a fight nobody else touches: the error in
/// each enemy pet's health one second and two seconds ahead.
#[test]
#[ignore]
fn wave_forecast_report() {
    let contestants = [Contestant::bot(0, 0.95).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 11);
    game.bot_shop_on = false;
    game.time = DRAFT - 0.01;
    let mut events = Vec::new();
    let mut pending: Vec<(u64, u32, f32)> = Vec::new();
    let (mut count, mut close, mut total) = ([0u32; 2], [0u32; 2], [0.0f32; 2]);
    let mut tick = 0u64;
    while game.time < DRAFT + 120.0 {
        for seat in 0..2 { game.players[seat].runner = Runner::at(HUT_POS[seat].0, HUT_POS[seat].1); }
        game.step(&[], TICK, &mut events);
        events.clear();
        tick += 1;
        pending.retain(|&(due, id, expected)| {
            if due > tick { return true; }
            let actual = game.minions.iter().find(|m| m.id == id).map_or(0.0, |m| m.hp);
            let slot = usize::from(due % 2 == 1);
            let error = (actual - expected.max(0.0)).abs();
            count[slot] += 1;
            total[slot] += error;
            if error <= 15.0 { close[slot] += 1; }
            false
        });
        if tick % 10 == 0 {
            game.forecast_wave();
            for m in game.minions.iter().filter(|m| m.hp < m.max_hp) {
                pending.push((tick + 60, m.id, m.hp - game.pet_wear(m.id, 1.0)));
                pending.push((tick + 121, m.id, m.hp - game.pet_wear(m.id, 2.0 + TICK)));
            }
        }
    }
    for (slot, ahead) in [(0, 1), (1, 2)] {
        println!("{ahead} s ahead: {} readings, {}% within 15 health, mean error {:.1}",
            count[slot], close[slot] * 100 / count[slot].max(1), total[slot] / count[slot].max(1) as f32);
    }
}

/// Each basic attack a Sharp bot starts on a pet: what the pet had, what
/// the forecast said it would have at several delays, and what happened.
#[test]
#[ignore]
fn last_hit_swings() {
    let contestants = [Contestant::bot(0, 0.95).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 11);
    game.bot_shop_on = false;
    game.time = DRAFT - 0.01;
    let champion = std::env::var("CROWNFALL_TRACE_CHAMPION").ok()
        .and_then(|text| text.parse().ok()).unwrap_or(5);
    Self_set(&mut game, champion);
    let mut events = Vec::new();
    let mut open: Option<(f32, u32, f32, [f32; 4])> = None;
    let mut locked = None;
    while game.time < DRAFT + 120.0 {
        game.players[1].runner = Runner::at(HUT_POS[1].0, HUT_POS[1].1);
        game.players[0].mana = game.players[0].stats().mana;
        let input = game.bot_input(0, TICK);
        game.step(&[(0, input)], TICK, &mut events);
        let now = game.players[0].auto_windup_target;
        if now != locked {
            if let Some(ShotLock::Minion(id)) = now {
                game.forecast_wave();
                if let Some(m) = game.minions.iter().find(|m| m.id == id) {
                    let at = [0.3, 0.5, 0.7, 0.9].map(|lead| m.hp - game.pet_wear(id, lead));
                    open = Some((game.time, id, m.hp, at));
                }
            }
            locked = now;
        }
        for event in &events {
            if event["kind"] == "pet_minion_hit" && event["seat"] == 0 {
                if let Some((began, id, hp, at)) = open.take() {
                    if event["id"] == id {
                        let left = game.minions.iter().find(|m| m.id == id).map(|m| m.hp);
                        println!("{:6.1} pet {id} had {hp:.0}, forecast {:.0} {:.0} {:.0} {:.0}; landed after {:.2} for {:.0}, left {left:?}, atk {:.0}",
                            began - DRAFT, at[0], at[1], at[2], at[3], game.time - began,
                            event["damage"].as_f64().unwrap_or(0.0), game.players[0].stats().attack);
                    } else { open = Some((began, id, hp, at)); }
                }
            }
        }
        events.clear();
    }
}

/// Where a laner stands against the fight in its lane, and what it is
/// doing when it is far from it: a line per case with a count.
#[test]
#[ignore]
fn lane_presence_report() {
    use std::collections::BTreeMap;
    let seat_wanted: usize = std::env::var("CROWNFALL_TRACE_SEAT").ok()
        .and_then(|text| text.parse().ok()).unwrap_or(1);
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut cases: BTreeMap<String, u32> = BTreeMap::new();
    let mut samples = 0u32;
    for sample in 0..12u64 {
        let mut game = PetArena::new(1, &contestants, 100 + sample * 7919);
        let mut events = Vec::new();
        while game.time < DRAFT + 600.0 && game.placements().is_none() {
            let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
                .collect::<Vec<_>>();
            if game.turn % 60 == 0 && game.time > DRAFT + 40.0 {
                for (index, p) in game.players.iter().enumerate() {
                    if p.position != Some(seat_wanted) || !p.in_play() { continue; }
                    let lane = usize::from(seat_wanted != 0);
                    let forward = if p.team == 0 { 1.0 } else { -1.0 };
                    // The fight: the enemy pet furthest down the lane toward this bot's base.
                    let Some(front) = game.minions.iter().filter(|m| m.team != p.team && m.hp > 0.0
                        && m.lane == lane && m.camp.is_none())
                        .map(|m| m.x * forward).min_by(f32::total_cmp) else { continue };
                    samples += 1;
                    let ahead = p.runner.x * forward - front;
                    let off = (p.runner.z - lane_path_z(lane, p.runner.x)).abs();
                    let place = if off > 9.0 { "off the lane" }
                        else if ahead < -12.0 { "far behind" }
                        else if ahead < -8.0 { "behind" }
                        else if ahead > 6.0 { "past it" }
                        else { "at it" };
                    let input = inputs.iter().find(|(seat, _)| *seat == p.seat).unwrap().1;
                    let toward = input.stick.x * forward;
                    let doing = if input.pitch != 0.0 { "recall".to_string() } else {
                        format!("{} {}", match input.arena_target {
                            Some(ArenaTarget::Champion { .. }) => "champion",
                            Some(ArenaTarget::Minion { .. }) => "pet",
                            Some(ArenaTarget::Tower { .. }) => "tower",
                            Some(_) => "other",
                            None => "nothing",
                        }, if input.stick.x.hypot(input.stick.z) < 0.1 { "standing" }
                            else if toward > 0.3 { "walking up" }
                            else if toward < -0.3 { "walking back" } else { "walking across" })
                    };
                    let health = if p.hp < p.stats().health * 0.4 { "hurt" }
                        else if p.hp < p.stats().health * 0.6 { "worn" } else { "fit" };
                    let near = |team_mine: bool| game.players.iter().filter(|other|
                        (other.team == p.team) == team_mine && other.in_play()
                        && distance(other, p) < 9.0).count();
                    let rift = if game.rift.open || game.rift_calls(30.0) { " rift" } else { "" };
                    let _ = index;
                    *cases.entry(format!("{place:<12} | {doing:<22} | {health:<4} | allies {} enemies {}{rift}",
                        near(true), near(false))).or_default() += 1;
                }
            }
            game.step(&inputs, TICK, &mut events);
            events.clear();
        }
    }
    let mut rows = cases.into_iter().collect::<Vec<_>>();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    println!("seat {seat_wanted}: {samples} samples in the first ten minutes");
    for (case, count) in rows.iter().take(45) {
        println!("{:5.1}%  {case}", 100.0 * *count as f32 / samples.max(1) as f32);
    }
}

fn pet(id: u32, team: u8, lane: usize, x: f32, z: f32) -> Minion {
    Minion { kind: PetKind::Guard, max_hp: 300.0, id, team, lane, x, z, hp: 300.0, attack: 0.0,
        held: 0.0, aggro: None, chase: None, surged: false, camp: None }
}

#[test]
fn a_bot_kept_out_of_a_tower_farms_the_pets_in_its_reach() {
    for (off, farms) in [(0, true), (BOT_FARMS_AT_TOWER, false)] {
        let mut game = full(0.7, 3);
        game.tuning.bots_off = off;
        let blue = (0..8).find(|&index| game.players[index].team == 0
            && game.players[index].position == Some(0)).unwrap();
        for index in 0..8 {
            if index != blue { game.players[index].runner = Runner::at(40.0, -30.0); }
        }
        let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(0))
            .unwrap();
        let (tx, tz) = (game.towers[tower].x, game.towers[tower].z);
        // The wave fights just outside TOWER_RANGE so the bot cannot enter the
        // tower yet still farms the minions in its reach.
        let wave_x = tx - (TOWER_RANGE + 1.3);
        game.minions = vec![pet(1, 0, 0, wave_x, tz), pet(2, 1, 0, wave_x, tz)];
        game.players[blue].runner = Runner::at(wave_x - 1.3, tz);
        assert!(!game.bot_may_enter(blue, tower));
        let seat = game.players[blue].seat;
        let input = game.bot_input(seat, TICK);
        assert_eq!(matches!(input.arena_target, Some(ArenaTarget::Minion { .. })), farms,
            "bots_off {off}: {:?}", input.arena_target);
    }
}

#[test]
fn a_bot_steps_out_of_a_circle_it_has_had_time_to_see() {
    // Reaction times against a circle that lands 0.9 s after the cast.
    for (skill, age, moves) in [(0.95, 0.25, true), (0.95, 0.1, false), (0.7, 0.25, false),
        (0.7, 0.4, true), (0.35, 0.5, false)] {
        let mut game = full(skill, 3);
        let blue = (0..8).find(|&index| game.players[index].team == 0).unwrap();
        let red = (0..8).find(|&index| game.players[index].team == 1).unwrap();
        for index in 0..8 {
            if index != blue { game.players[index].runner = Runner::at(40.0, -30.0); }
        }
        // Clear of the walls: a bot only steps out of what its team can see.
        assert!(crownfall_line_clear((0.0, 10.0), (1.5, 10.0)));
        game.players[blue].runner = Runner::at(0.0, 10.0);
        game.add_zone(red, ZoneKind::Cinderfall, (1.5, 10.0), 3.0, 0.9, 0.0, 100.0);
        game.time += age;
        game.zones[0].delay -= age;
        let seat = game.players[blue].seat;
        let input = game.bot_dodge(seat, Input::default());
        assert_eq!(input.stick.x < -0.5, moves, "skill {skill} after {age} s: {:?}", input.stick);
        // One it cannot clear in time is not worth giving up an attack for.
        game.zones[0].delay = 0.05;
        assert_eq!(game.bot_dodge(seat, Input::default()).stick, Stick::default());
    }
}

#[test]
fn a_bot_sidesteps_a_shot_and_leaves_a_locked_one_alone() {
    let mut game = full(0.95, 3);
    let blue = (0..8).find(|&index| game.players[index].team == 0).unwrap();
    let red = (0..8).find(|&index| game.players[index].team == 1).unwrap();
    for index in 0..8 {
        if index != blue { game.players[index].runner = Runner::at(40.0, -30.0); }
    }
    assert!(crownfall_line_clear((0.0, 10.2), (8.0, 10.0)));
    game.players[blue].runner = Runner::at(0.0, 10.2);
    game.skillshots.push(Skillshot { id: 1, seen: (0.0, 0.0), owner: red, slot: 0, rank: 1,
        x: 8.0, z: 10.0, vx: -9.0, vz: 0.0, remaining: 12.0, damage: 50.0, control: None,
        radius: 0.5, first_champion: true, lock: None, born: game.time - 0.3, bobber: None,
        pierce: false, empowered: false, travelled: 0.0, chain_acid: false, chain_smoke: false,
        spell_ice_line: false, bounces: 0, ricocheted: false, deflected: false,
        portal_warped: false, caught_by: None,
        hit_champs: Vec::new(), hit_pets: Vec::new(), hit_spar: false });
    let seat = game.players[blue].seat;
    let stick = game.bot_dodge(seat, Input::default()).stick;
    assert!(stick.z > 0.9 && stick.x.abs() < 0.1, "steps to the side it already leans to: {stick:?}");
    game.skillshots[0].lock = Some(ShotLock::Champion(seat));
    assert_eq!(game.bot_dodge(seat, Input::default()).stick, Stick::default());
    game.skillshots[0].lock = None;
    game.skillshots[0].owner = blue;
    assert_eq!(game.bot_dodge(seat, Input::default()).stick, Stick::default(), "its own team's");
}

#[test]
fn an_easy_bot_leaves_for_the_rift_only_once_it_is_open() {
    for (skill, early) in [(0.35, false), (0.7, true), (0.95, true)] {
        let mut game = full(skill, 3);
        game.rift.opens_at = game.time + 10.0;
        let blue = (0..8).find(|&index| game.players[index].team == 0
            && game.players[index].position == Some(0)).unwrap();
        assert_eq!(game.rift_calls(game.bot_rift_lead(blue)), early, "skill {skill}");
        game.rift.open = true;
        assert!(game.rift_calls(game.bot_rift_lead(blue)));
    }
}

/// One Rush match of bots, a line every five seconds: where each champion
/// stands along the lane with its health and what it is on, each wave's
/// front, and the towers.
#[test]
#[ignore]
fn rush_trace() {
    let seed: u64 = std::env::var("CROWNFALL_TRACE_SEED").ok()
        .and_then(|text| text.parse().ok()).unwrap_or(7);
    let skill: f32 = std::env::var("CROWNFALL_TRACE_SKILL").ok()
        .and_then(|text| text.parse().ok()).unwrap_or(0.7);
    let contestants = (0..6u8).map(|seat| Contestant::bot(seat, skill).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_short(&contestants, seed);
    if let Some(overtime) = std::env::var("CROWNFALL_TRACE_OVERTIME").ok()
        .and_then(|text| text.parse().ok()) {
        let mut tuning = Tuning::default();
        tuning.short_overtime = overtime;
        game.retune(tuning);
    }
    let mut events = Vec::new();
    while game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        if game.time > DRAFT && game.turn % 300 == 0 {
            let side = |team: u8| game.players.iter().enumerate().filter(|(_, p)| p.team == team)
                .map(|(index, p)| {
                    let input = inputs.iter().find(|(seat, _)| *seat == p.seat).unwrap().1;
                    let on = if !p.in_play() { "down" } else if input.pitch != 0.0 { "home" }
                        else { match input.arena_target {
                            Some(ArenaTarget::Champion { .. }) => "champ",
                            Some(ArenaTarget::Minion { id }) if id == u32::MAX => "wait",
                            Some(ArenaTarget::Minion { .. }) => "pet",
                            Some(ArenaTarget::Tower { .. }) => "tower",
                            Some(_) => "crown",
                            None => "none",
                        } };
                    let _ = index;
                    format!("{:>5.1} {:>3.0}% {on:<5}", p.runner.x,
                        100.0 * p.hp / p.stats().health)
                }).collect::<Vec<_>>().join(" | ");
            let front = |team: u8| game.minions.iter().filter(|m| m.team == team && m.hp > 0.0)
                .map(|m| m.x).fold(f32::NAN, if team == 0 { f32::max } else { f32::min });
            let pets = |team: u8| game.minions.iter().filter(|m| m.team == team && m.hp > 0.0).count();
            let towers = game.towers.iter().map(|t| format!("{:.0}", t.hp.max(0.0)))
                .collect::<Vec<_>>().join(" ");
            println!("{:>5.0} blue {} || red {} || pets {} at {:.0}, {} at {:.0} || towers {towers}",
                game.time - DRAFT, side(0), side(1), pets(0), front(0), pets(1), front(1));
        }
        game.step(&inputs, TICK, &mut events);
        for event in events.drain(..) {
            if event["kind"] == "crownfall_tower_down" || event["kind"] == "pet_arena_ko"
                || event["kind"] == "crownfall_ko" {
                println!("{:>5.0} {event}", game.time - DRAFT);
            }
        }
    }
    println!("ended {:.0} {:?}", game.time - DRAFT, game.report().winner);
}

#[test]
fn a_rush_bot_walks_round_its_own_crown() {
    let contestants = (0..6u8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_short(&contestants, 3);
    game.time = DRAFT + 100.0;
    game.minion_wave = 10_000.0;
    for p in &mut game.players { p.selected = true; }
    let blue = (0..6).find(|&index| game.players[index].team == 0).unwrap();
    let seat = game.players[blue].seat;
    // Dead behind the Crown on the road, where a walk out of the hut ends up.
    game.players[blue].runner = Runner::at(CROWN_POS[0].0 - CROWN_FOOTPRINT, CROWN_POS[0].1);
    let mut events = Vec::new();
    for _ in 0..240 {
        let input = game.bot_input(seat, TICK);
        game.step(&[(seat, input)], TICK, &mut events);
    }
    assert!(game.players[blue].runner.x > CROWN_POS[0].0 + CROWN_FOOTPRINT,
        "still behind it at {:.1}", game.players[blue].runner.x);
}

#[test]
fn three_late_game_bots_do_not_enter_backdoor_guarded_tower_without_minions() {
    let mut game = full(0.95, 7);
    game.time = DRAFT + 420.0;
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(0))
        .unwrap();
    let (tx, tz) = (game.towers[tower].x, game.towers[tower].z);
    let blues: Vec<usize> = (0..8).filter(|&i| game.players[i].team == 0).collect();
    for &i in &blues[..3] {
        game.players[i].runner = Runner::at(tx - TOWER_RANGE - 0.5, tz);
        game.players[i].hp = game.players[i].stats().health;
    }
    game.players[blues[3]].runner = Runner::at(-30.0, -30.0);
    for i in 0..8 {
        if game.players[i].team == 1 {
            game.players[i].runner = Runner::at(40.0, 0.0);
        }
    }
    game.minions.clear();
    assert!(game.tower_backdoor(tower));
    for &i in &blues[..3] {
        assert!(!game.bot_may_enter(i, tower),
            "healthy bot should not pack-dive full-HP backdoor-guarded tower without minions");
    }

    // Once minions arrive inside BACKDOOR_RANGE, the pack may enter.
    game.minions.push(pet(99, 0, 0, tx - 7.5, tz));
    assert!(!game.tower_backdoor(tower));
    assert!(game.bot_may_enter(blues[0], tower));

    // Without minions, they only enter once tower HP <= 8%.
    game.minions.clear();
    game.towers[tower].hp = game.towers[tower].max_hp * 0.08;
    assert!(game.tower_backdoor(tower));
    assert!(game.bot_may_enter(blues[0], tower));
}

#[test]
fn bots_answer_human_help_and_fall_back_pings() {
    let contestants = vec![
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
        Contestant::bot(2, 0.7).on_team(0),
        Contestant::bot(3, 0.7).on_team(1),
        Contestant::bot(4, 0.7).on_team(0),
        Contestant::bot(5, 0.7).on_team(1),
        Contestant::bot(6, 0.7).on_team(0),
        Contestant::bot(7, 0.7).on_team(1),
    ];
    let mut game = PetArena::new(1, &contestants, 19);
    game.time = DRAFT + 120.0;
    game.minion_wave = 10_000.0;
    for p in &mut game.players {
        p.selected = true;
    }
    let human = game.players.iter().position(|p| p.seat == 0).unwrap();
    let bot_near_1 = game.players.iter().position(|p| p.seat == 2).unwrap();
    let bot_near_2 = game.players.iter().position(|p| p.seat == 4).unwrap();
    let bot_far = game.players.iter().position(|p| p.seat == 6).unwrap();

    // Place human at center (0, 0), two ally bots nearby, one far away, and red far in base.
    game.players[human].runner = Runner::at(0.0, 0.0);
    game.players[bot_near_1].runner = Runner::at(-10.0, 0.0);
    game.players[bot_near_2].runner = Runner::at(-14.0, 4.0);
    game.players[bot_far].runner = Runner::at(-30.0, -10.0);
    for p in &mut game.players {
        if p.team == 1 {
            p.runner = Runner::at(80.0, 80.0);
        }
    }

    // Human pings `help` (kind = 2) at (6.0, 0.0): the 2 nearest ally bots respond, 3rd does not.
    let mut events = Vec::new();
    game.ping(human, 2, 6.0, 0.0, &mut events);
    let r1 = game.bot_answer_human_ping(bot_near_1);
    let r2 = game.bot_answer_human_ping(bot_near_2);
    let r3 = game.bot_answer_human_ping(bot_far);
    assert!(r1.is_some(), "nearest ally bot should respond to human help ping");
    assert!(r2.is_some(), "second nearest ally bot should respond to human help ping");
    assert!(r3.is_none(), "only up to 2 nearest ally bots should rotate to a help ping");
    assert!(r1.unwrap().stick.x > 0.2, "nearest bot should move toward the help ping");

    // Human pings `fall_back` (kind = 3) near bot_near_1 -> bot disengages toward home.
    game.time += 1.0;
    game.ping(human, 3, -6.0, 0.0, &mut events);
    let retreat = game.bot_answer_human_ping(bot_near_1)
        .expect("nearby ally bot should answer human fall_back ping");
    let home = game.layout().huts[0];
    let to_home_x = home.0 - game.players[bot_near_1].runner.x;
    let to_home_z = home.1 - game.players[bot_near_1].runner.z;
    let dot = retreat.stick.x * to_home_x + retreat.stick.z * to_home_z;
    assert!(dot > 0.0, "fall_back ping should push ally bot back toward home, got {:?}", retreat.stick);
}

#[test]
fn steady_bot_follows_up_on_stunned_foe_and_focuses_carry_over_tank() {
    let mut game = full(0.7, 23);
    game.time = DRAFT + 120.0;
    game.minion_wave = 10_000.0;
    let blue = (0..8).find(|&i| game.players[i].team == 0).unwrap();
    let reds: Vec<usize> = (0..8).filter(|&i| game.players[i].team == 1).collect();
    let (tank, carry) = (reds[0], reds[1]);

    // Move all other champions out of the way.
    for (i, p) in game.players.iter_mut().enumerate() {
        if i != blue && i != tank && i != carry {
            p.runner = Runner::at(if p.team == 0 { -80.0 } else { 80.0 }, 0.0);
        }
    }

    // Set champions explicitly: ranged carry Blue (#5 Voltkit), Frontline tank (#3 Thornhide), and Carry (#5 Voltkit).
    PetArena::set_champion(&mut game.players[blue], 5);
    PetArena::set_champion(&mut game.players[tank], 3);
    PetArena::set_champion(&mut game.players[carry], 5);

    let range = game.attack_range(blue);
    // Open center of map (0, 0) where vision is clear; keep both enemies comfortably inside `range`.
    game.players[blue].runner = Runner::at(-2.0, 0.0);
    game.players[tank].runner = Runner::at(-2.0 + range * 0.35, 0.0);
    game.players[carry].runner = Runner::at(-2.0 + range * 0.75, 0.0);
    // Equal HP: Carry has lower class weight (0.82 vs Frontline 1.10 -> 0.82/1.10 = 0.745 < 0.75)
    // so Steady bot_focus switches off the full-HP tank onto the squishy carry in reach!
    let shared_hp = game.players[carry].stats().health;
    game.players[tank].hp = shared_hp;
    game.players[carry].hp = shared_hp;
    let blue_seat = game.players[blue].seat;
    let tank_seat = game.players[tank].seat;
    let carry_seat = game.players[carry].seat;
    let focused = game.bot_focus(
        blue_seat,
        Input {
            arena_target: Some(ArenaTarget::Champion { seat: tank_seat }),
            ..Default::default()
        },
    );
    assert_eq!(
        focused.arena_target,
        Some(ArenaTarget::Champion { seat: carry_seat }),
        "Steady bot should focus squishy Carry over equal-HP Frontline tank"
    );

    // Move tank far away and test Steady CC follow-up in bot_engage:
    // Unstunned full-HP carry -> Steady does NOT initiate; stunned carry at 40% HP -> Steady engages!
    game.players[tank].runner = Runner::at(80.0, 0.0);
    game.players[carry].runner = Runner::at(2.0, 0.0);
    game.players[carry].hp = game.players[carry].stats().health * 0.40;
    assert_eq!(
        game.bot_engage(blue),
        None,
        "Steady bot should not solo-engage an unstunned enemy without ally commitment"
    );
    game.players[carry].effects.apply(Effect::timed(EffectKind::Stun, 2.0));
    assert_eq!(
        game.bot_engage(blue),
        Some(carry),
        "Steady bot should follow up on a stunned enemy"
    );
}
