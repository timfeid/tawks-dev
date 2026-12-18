use super::*;

fn clash() -> PetArena {
    let contestants = (0..8).map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.minion_wave = f32::MAX;
    game.rift = Rift::new(false);
    for p in &mut game.players {
        p.selected = true;
        p.shopped = true;
        p.ranks = [1; 4];
        p.points = 0;
        p.runner = Runner::at(if p.team == 0 { -30.0 } else { 30.0 }, 30.0);
    }
    game
}
fn run(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 60.0).round() as usize { game.step(&[], 1.0 / 60.0, &mut events); }
    events
}
fn raised(game: &mut PetArena, camp: usize) -> Vec<usize> {
    game.camps[camp].returns_at = Some(game.time);
    game.step_camps(0.0, &mut Vec::new());
    (0..game.minions.len()).filter(|&m| game.minions[m].camp
        .is_some_and(|(of, _)| usize::from(of) == camp)).collect()
}
fn creature(game: &PetArena, id: u32) -> usize {
    game.minions.iter().position(|m| m.id == id).unwrap()
}

#[test]
fn snowlings_appear_at_thirty_seconds_and_the_buff_camps_at_ninety() {
    let mut game = clash();
    game.time = DRAFT + SNOWLINGS_FIRST - 0.5;
    assert!(run(&mut game, 0.4).iter().all(|event| event["kind"] != "crownfall_camp_up"));
    let events = run(&mut game, 0.3);
    assert_eq!(events.iter().filter(|event| event["kind"] == "crownfall_camp_up").count(), 4);
    assert_eq!(game.minions.iter().filter(|m| m.kind == PetKind::Snowling).count(), 12);
    assert!(game.minions.iter().all(|m| m.team == NEUTRAL && m.hp == PetKind::Snowling.stats().health));
    game.time = DRAFT + BUFF_CAMP_FIRST - 0.1;
    let events = run(&mut game, 0.3);
    assert_eq!(events.iter().filter(|event| event["kind"] == "crownfall_camp_up").count(), 2);
    let view = game.snapshot();
    assert_eq!(view["camps"].as_array().unwrap().len(), 6);
    assert_eq!(view["camps"][4]["kind"], "emberhorn");
    assert_eq!(view["camps"][5]["alive"], 1);
    assert_eq!(game.minions.iter().find(|m| m.kind == PetKind::Tidecaller).unwrap().max_hp,
        PetKind::Tidecaller.stats().health + PetKind::Tidecaller.stats().health_per_minute);
}
#[test]
fn rush_has_no_camps_and_no_glide() {
    let mut rush = PetArena::new_short(&[Contestant::person(0).on_team(0)], 3);
    rush.time = DRAFT + 200.0;
    rush.players[0].selected = true;
    rush.players[0].runner = Runner::at(0.0, 12.0);
    run(&mut rush, 0.2);
    assert!(rush.camps.is_empty() && rush.minions.iter().all(|m| m.camp.is_none()));
    assert!(!rush.players[0].effects.has(EffectKind::Haste));
}
#[test]
fn the_map_is_a_mirror_in_both_directions() {
    let mirrored = |points: &[(f32, f32)]| points.iter().all(|&(x, z)|
        points.contains(&(-x, z)) && points.contains(&(x, -z)));
    assert!(mirrored(&BRUSH) && mirrored(&SNOWLING_CAMPS) && mirrored(&BUFF_CAMPS));
    assert_eq!(BRUSH.len(), 10);
    assert_eq!(HUT_POS[0], (-HUT_POS[1].0, HUT_POS[1].1));
    for (x, z) in BUFF_CAMPS {
        assert!((x.hypot(z) - RIFT_RADIUS - 8.5).abs() < 0.01, "8.5 outside the circle");
    }
    for (x, z) in BRUSH.into_iter().chain(SNOWLING_CAMPS).chain(BUFF_CAMPS) {
        assert!(!inside_jungle_wall(x, z, 0.45) && x.hypot(z) < ARENA_RADIUS);
    }
    for (x0, x1, z0, z1) in JUNGLE_WALLS {
        assert!(x0 < x1 && z0 < z1);
        assert!(JUNGLE_WALLS.contains(&(-x1, -x0, z0, z1)) && JUNGLE_WALLS.contains(&(x0, x1, -z1, -z0)));
    }
    for (x0, x1, z0, z1) in &JUNGLE_WALLS[..BOARD_WALLS] {
        assert!(x1 - x0 > z1 - z0, "the boards run along the lanes");
    }
    assert!(clash().pile_at(0.0, 29.5).is_some() && on_stream(0.0, 29.5),
        "a champion there is both hidden and gliding");
}
#[test]
fn a_camp_turns_on_whoever_hits_it_and_lets_go_past_its_leash() {
    let mut game = clash();
    let ids = raised(&mut game, 0).iter().map(|m| game.minions[*m].id).collect::<Vec<_>>();
    let (x, z) = SNOWLING_CAMPS[0];
    // Not Thornhide, whose Bramble Coat would hurt the biters.
    game.players[0].champ = 5;
    game.players[0].hp = game.players[0].stats().health;
    game.players[0].runner = Runner::at(x + 2.0, z);
    let health = game.players[0].hp;
    run(&mut game, 2.0);
    assert_eq!(game.players[0].hp, health, "a camp leaves a passer-by alone");
    let first = creature(&game, ids[0]);
    game.damage_pet(first, 40.0, Some(0), &mut Vec::new());
    assert_eq!(game.camps[0].target, Some(0));
    let events = run(&mut game, 3.0);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack"
        && event["victim"] == 0));
    assert!(game.players[0].hp < health - 9.0 * 3.0, "all three bite: {}", game.players[0].hp);
    assert_eq!(game.minions[creature(&game, ids[0])].hp, PetKind::Snowling.stats().health - 40.0);
    // Past the leash they stop, walk back and heal.
    game.players[0].runner = Runner::at(x + CAMP_LEASH + 6.0, z);
    // Brief step outside the leash does NOT immediately reset or heal the camp.
    run(&mut game, 1.0);
    assert_eq!(game.camps[0].target, Some(0), "patience holds aggro during a brief kite out");
    assert_eq!(game.minions[creature(&game, ids[0])].hp, PetKind::Snowling.stats().health - 40.0, "no instant heal while patient");
    // Staying outside past patience lets them reset, walk back, and heal.
    run(&mut game, 3.5);
    assert_eq!(game.camps[0].target, None);
    for id in &ids {
        let m = &game.minions[creature(&game, *id)];
        assert!((m.x - x).hypot(m.z - z) < 2.0 && m.hp == m.max_hp, "back and whole");
    }
}
#[test]
fn a_camp_follows_its_target_into_a_snow_pile_up_to_its_leash_and_gives_up_past_it() {
    let mut game = clash();
    let ids = raised(&mut game, 3).iter().map(|m| game.minions[*m].id).collect::<Vec<_>>();
    let (camp, pile) = (SNOWLING_CAMPS[3], BRUSH[0]);
    let span = (pile.0 - camp.0).hypot(pile.1 - camp.1);
    let toward = ((pile.0 - camp.0) / span, (pile.1 - camp.1) / span);
    let spot = |out: f32| Runner::at(camp.0 + toward.0 * out, camp.1 + toward.1 * out);
    game.players[0].champ = 5;
    game.players[0].hp = game.players[0].stats().health;
    let health = game.players[0].hp;

    game.players[0].runner = spot(5.5);
    let p = &game.players[0];
    assert!(game.pile_at(p.runner.x, p.runner.z).is_some());
    game.players[0].orders.current = Some(crate::bout::ArenaOrder::Hold);
    game.damage_pet(creature(&game, ids[0]), 1.0, Some(0), &mut Vec::new());
    let events = run(&mut game, 4.0);
    assert_eq!(game.camps[3].target, Some(0), "hiding does not shake a camp off");
    for id in &ids {
        assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack"
            && event["id"] == *id && event["victim"] == 0), "creature {id} bit it in the pile");
    }
    assert!(game.players[0].hp < health);

    game.players[0].runner = spot(CAMP_LEASH + 4.5);
    let p = &game.players[0];
    assert!(game.pile_at(p.runner.x, p.runner.z).is_some(), "the far side of the same pile");
    run(&mut game, 4.0 + CAMP_PATIENCE);
    assert_eq!(game.camps[3].target, None, "past the leash they give up");
    for id in &ids {
        let m = &game.minions[creature(&game, *id)];
        assert!((m.x - camp.0).hypot(m.z - camp.1) < 2.0 && m.hp == m.max_hp, "back and whole");
    }
}
#[test]
fn a_creature_never_goes_further_than_its_leash() {
    let mut game = clash();
    let ids = raised(&mut game, 1).iter().map(|m| game.minions[*m].id).collect::<Vec<_>>();
    let (x, z) = SNOWLING_CAMPS[1];
    game.players[0].runner = Runner::at(x + CAMP_LEASH + 1.5, z);
    game.damage_pet(creature(&game, ids[0]), 1.0, Some(0), &mut Vec::new());
    run(&mut game, 5.0);
    for id in &ids {
        let m = &game.minions[creature(&game, *id)];
        assert!((m.x - x).hypot(m.z - z) < CAMP_LEASH + 1.4, "{:?}", (m.x, m.z));
    }
}
#[test]
fn clearing_snowlings_pays_the_last_hit_and_shares_experience_then_they_return() {
    let mut game = clash();
    let ids = raised(&mut game, 0).iter().map(|m| game.minions[*m].id).collect::<Vec<_>>();
    let (x, z) = SNOWLING_CAMPS[0];
    game.players[0].runner = Runner::at(x + 2.0, z);
    game.players[2].runner = Runner::at(x + 4.0, z);
    game.players[1].runner = Runner::at(x - 3.0, z);
    let (gold, enemy_xp) = (game.players[0].gold, game.players[1].xp);
    let mut events = Vec::new();
    for id in &ids {
        game.damage_pet(creature(&game, *id), 500.0, Some(0), &mut events);
    }
    assert_eq!(game.players[0].gold, gold + SNOWLING_GOLD);
    let share = (f32::from(SNOWLING_XP) * pet_xp_share(2)).round() as u16;
    assert_eq!((game.players[0].xp, game.players[2].xp), (share, share));
    assert_eq!(game.players[1].xp, enemy_xp, "the other team gets nothing for standing by");
    assert_eq!(events.iter().filter(|event| event["kind"] == "crownfall_camp_taken").count(), 1);
    assert!(game.players[0].effects.rows().is_empty(), "Snowlings carry no buff");
    let back = game.camps[0].returns_at.unwrap();
    assert!((back - game.time - SNOWLINGS_RETURN).abs() < 0.01);
    game.time = back - 0.2;
    run(&mut game, 0.1);
    assert_eq!(game.camp_creatures(0), 0);
    run(&mut game, 0.3);
    assert_eq!(game.camp_creatures(0), 3);
}
#[test]
fn emberhorn_gives_kindle_and_tidecaller_gives_flow_to_the_last_hit() {
    let mut game = clash();
    for (camp, buff) in [(4, EffectKind::Kindle), (5, EffectKind::Flow)] {
        let minion = raised(&mut game, camp)[0];
        let id = game.minions[minion].id;
        game.damage_pet(creature(&game, id), 1200.0, Some(2), &mut Vec::new());
        let gold = game.players[0].gold;
        game.damage_pet(creature(&game, id), 1200.0, Some(0), &mut Vec::new());
        assert_eq!(game.players[0].gold, gold + BUFF_CAMP_GOLD);
        assert!((game.players[0].effects.left(buff) - BUFF_SECONDS).abs() < 0.01);
        assert!(!game.players[2].effects.has(buff), "only the last hit carries it");
        assert!((game.camps[camp].returns_at.unwrap() - game.time - BUFF_CAMP_RETURN).abs() < 0.01);
    }
    let plain = base_stats(game.players[0].champ, game.players[0].level);
    let flowing = game.players[0].stats();
    assert_eq!(flowing.haste, plain.haste + FLOW_HASTE);
    assert_eq!(flowing.mana_regen, plain.mana_regen * 2.0);
    // Kindle: a hit burns its victim for three seconds.
    game.players[0].level = 4;
    game.players[1].runner = Runner::at(0.0, 0.0);
    game.players[0].runner = Runner::at(-2.0, 0.0);
    let mut events = Vec::new();
    game.strike(0, 1, 10.0, DamageType::True, CAST_BASIC, None, &mut events);
    let burn = game.players[1].effects.find(EffectKind::Burn, Some(0), TAG_KINDLE).unwrap();
    assert_eq!((burn.strength, burn.left), (6.0 + 2.0 * 4.0, KINDLE_SECONDS));
    let before = game.players[1].hp;
    for _ in 0..(KINDLE_SECONDS * 20.0) as usize + 2 { game.step_effects(0.05, &mut events); }
    let resist = mitigation(game.players[1].stats().resist, 0.0);
    assert!((before - game.players[1].hp - 14.0 * KINDLE_SECONDS * resist).abs() < 2.5,
        "{}", before - game.players[1].hp);
    assert!(!game.players[1].effects.has(EffectKind::Burn), "a burn does not renew itself");
}
#[test]
fn kindle_burns_camp_creatures_too() {
    let mut game = clash();
    let minion = raised(&mut game, 5)[0];
    let id = game.minions[minion].id;
    game.players[0].champ = 5;
    game.players[0].effects.apply(Effect::timed(EffectKind::Kindle, 60.0));
    game.players[0].runner = Runner::at(BUFF_CAMPS[1].0 + 2.0, BUFF_CAMPS[1].1);
    game.damage_pet(creature(&game, id), 10.0, Some(0), &mut Vec::new());
    let before = game.minions[creature(&game, id)].hp;
    for _ in 0..80 { game.step_camps(0.05, &mut Vec::new()); }
    let burned = before - game.minions[creature(&game, id)].hp;
    assert!((burned - kindle_burn(1) * KINDLE_SECONDS).abs() < 0.5, "{burned}");
}
#[test]
fn a_buff_passes_to_the_champion_who_knocks_its_holder_out() {
    let mut game = clash();
    game.players[1].effects.apply(Effect::timed(EffectKind::Kindle, 41.0));
    game.players[1].effects.apply(Effect::timed(EffectKind::Flow, 12.0));
    let mut events = Vec::new();
    game.knock_out(1, Some(0), "champion", &mut events);
    assert_eq!(game.players[0].effects.left(EffectKind::Kindle), 41.0);
    assert_eq!(game.players[0].effects.left(EffectKind::Flow), 12.0);
    assert!(game.players[1].effects.rows().is_empty());
    assert_eq!(events.iter().filter(|event| event["kind"] == "crownfall_buff_passed").count(), 2);
    // A tower or the pets take it away for good.
    game.players[3].effects.apply(Effect::timed(EffectKind::Flow, 30.0));
    game.knock_out(3, None, "tower", &mut events);
    assert!(game.players.iter().filter(|p| p.team == 0).all(|p| p.effects.left(EffectKind::Flow)
        <= 12.0));
}
#[test]
fn the_trail_knife_hits_camps_harder_and_mends_its_holder_while_they_fight() {
    let mut game = clash();
    let minion = raised(&mut game, 0)[0];
    let id = game.minions[minion].id;
    let (x, z) = SNOWLING_CAMPS[0];
    game.players[0].runner = Runner::at(x + 1.0, z);
    game.players[0].grant(&[TRAIL_KNIFE]);
    game.damage_pet(creature(&game, id), 40.0, Some(0), &mut Vec::new());
    assert_eq!(game.minions[creature(&game, id)].hp, PetKind::Snowling.stats().health - 40.0 * (1.0 + KNIFE_CAMP_DAMAGE));
    game.players[0].hp = 100.0;
    let regen = game.players[0].stats().health_regen;
    for m in &mut game.minions { m.attack = 100.0; }
    for _ in 0..20 { game.step_camps(0.05, &mut Vec::new()); }
    assert!((game.players[0].hp - 100.0 - KNIFE_CAMP_REGEN).abs() < 0.01 + regen);
    // A lane pet takes the plain hit.
    game.minions.push(Minion { kind: PetKind::Guard, id: 900, team: 1, lane: 1, x, z, hp: 400.0,
        max_hp: 420.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false,
        camp: None });
    let pet = creature(&game, 900);
    game.damage_pet(pet, 40.0, Some(0), &mut Vec::new());
    assert_eq!(game.minions[pet].hp, 360.0);
}
#[test]
fn camp_creatures_are_nobodys_pets() {
    let mut game = clash();
    raised(&mut game, 0);
    let (x, z) = SNOWLING_CAMPS[0];
    let tower = game.towers.iter().position(|tower| tower.team == 0 && tower.tier == 2).unwrap();
    for m in &mut game.minions {
        m.x = game.towers[tower].x + 2.0;
        m.z = 0.0;
    }
    assert!(game.tower_backdoor(tower), "a creature does not lift the backdoor rule");
    game.step_towers(0.1, &mut Vec::new());
    assert!(game.towers[tower].target.is_none(), "towers do not shoot them");
    for m in &mut game.minions {
        m.x = x;
        m.z = z;
    }
    // Hidden from a team with nobody near; shown to one that has.
    game.players[0].runner = Runner::at(x + 3.0, z);
    let blue = game.snapshot_for(Some(0)).unwrap();
    let red = game.snapshot_for(Some(1)).unwrap();
    assert!(blue["minions"][0]["x"].is_number() && blue["minions"][0]["camp"] == 0);
    assert_eq!(red["minions"][0]["hidden"], true);
    assert!(game.snapshot_for(None).unwrap()["minions"][0]["hidden"] == true);
}
#[test]
fn an_enemy_hut_burns_a_quarter_of_health_every_half_second() {
    let mut game = clash();
    let hut = HUT_POS[1];
    game.players[0].runner = Runner::at(hut.0, -FOUNTAIN_RADIUS - 0.5);
    let health = game.players[0].stats().health;
    run(&mut game, 1.0);
    assert!(game.players[0].hp >= health - 0.01, "outside the hut nothing burns");
    game.players[0].runner = Runner::at(hut.0, -FOUNTAIN_RADIUS + 0.5);
    run(&mut game, 0.1);
    assert!((game.players[0].hp - health * 0.75).abs() < 2.0, "the first burn is at once");
    run(&mut game, 0.5);
    assert!((game.players[0].hp - health * 0.5).abs() < 3.0);
    run(&mut game, 1.7);
    assert!(game.players[0].respawn > 0.0, "five burns at most and it is down");
    // Its own team heals there and can shop.
    game.players[1].runner = Runner::at(hut.0, 2.0);
    game.players[1].hp = 100.0;
    run(&mut game, 1.0);
    assert!(game.players[1].hp > 100.0 + game.players[1].stats().health * FOUNTAIN_SHARE * 0.9);
    assert_eq!(game.snapshot()["players"][1]["shop_open"], true);
    assert_eq!(game.snapshot()["players"][1]["at_base"], true);
}
#[test]
fn a_champion_comes_back_and_recalls_to_its_hut() {
    let mut game = clash();
    game.players[0].runner = Runner::at(-10.0, 30.0);
    let recall = Input { pitch: 0.6, ..Default::default() };
    for _ in 0..(RECALL_SECONDS * 60.0) as usize + 30 {
        game.step(&[(0, recall)], 1.0 / 60.0, &mut Vec::new());
    }
    assert_eq!((game.players[0].runner.x, game.players[0].runner.z), HUT_POS[0]);
    game.knock_out(1, Some(0), "champion", &mut Vec::new());
    game.players[1].respawn = 0.05;
    run(&mut game, 0.2);
    assert!(at_hut(1, game.players[1].runner.x, game.players[1].runner.z));
}
#[test]
fn the_frozen_stream_is_fifteen_percent_haste_that_never_stacks() {
    let mut game = clash();
    game.players[0].runner = Runner::at(1.0, -20.0);
    let plain = game.players[0].stats().move_speed;
    run(&mut game, 0.1);
    assert!((game.players[0].speed() - plain * (1.0 + GLIDE_HASTE)).abs() < 0.001);
    game.players[0].effects.apply(Effect::new(EffectKind::Haste, None, TAG_ITEM, 5.0, 0.3));
    run(&mut game, 0.1);
    assert!((game.players[0].speed() - plain * 1.3).abs() < 0.001, "only the largest counts");
    game.players[0].effects.remove(EffectKind::Haste);
    game.players[0].runner = Runner::at(STREAM_HALF_WIDTH + 0.3, -20.0);
    run(&mut game, 0.2);
    assert_eq!(game.players[0].speed(), plain, "it ends on leaving the strip");
    for (x, z, on) in [(0.0, 8.5, false), (0.0, 9.5, true), (0.0, -34.5, true),
        (0.0, 35.5, false), (0.0, 0.0, false), (2.4, 15.0, true), (-2.6, 15.0, false)] {
        assert_eq!(on_stream(x, z), on, "{x}, {z}");
    }
}
#[test]
fn a_broken_crown_holds_everything_still_for_three_seconds_before_the_result() {
    let mut game = clash();
    game.crown_hp[1] = 0.0;
    let events = run(&mut game, 0.05);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_crown_fallen"
        && event["team"] == 1));
    assert!(game.placements().is_none());
    let (clock, at) = (game.time, game.players[0].runner.x);
    let walk = Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() };
    for _ in 0..60 { game.step(&[(0, walk)], 1.0 / 60.0, &mut Vec::new()); }
    assert_eq!((game.time, game.players[0].runner.x), (clock, at), "nothing moves");
    let left = game.snapshot()["ending"]["left"].as_f64().unwrap() as f32;
    assert!((left - (CROWN_FALL_SECONDS - 1.05)).abs() < 0.05);
    run(&mut game, CROWN_FALL_SECONDS);
    assert_eq!(game.placements().unwrap()[0], vec![0, 2, 4, 6]);
}
#[test]
fn a_roamer_bot_opens_on_the_trail_knife_and_clears_its_own_camps() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = DRAFT;
    let mut events = Vec::new();
    let mut taken = [0, 0];
    for _ in 0..(150.0 * 60.0) as usize {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut events);
        for event in events.drain(..).filter(|event| event["kind"] == "crownfall_camp_taken") {
            taken[event["team"].as_u64().unwrap() as usize] += 1;
        }
    }
    for p in game.players.iter().filter(|p| p.position == Some(3)) {
        assert!(holds(&p.items, TRAIL_KNIFE), "{:?}", p.items);
    }
    assert!(taken[0] >= 2 && taken[1] >= 2, "camps taken in 2:30: {taken:?}");
}

#[test]
fn buff_bosses_apply_burn_and_slow_and_camp_damage_scales_over_time() {
    assert!(camp_damage_scale(0.0) == 1.0);
    assert!(camp_damage_scale(10.0) > 1.95);
    assert!((camp_damage_scale(25.0) - 2.60).abs() < 0.001);

    // Emberhorn applies Burn on snowball hits.
    let mut game = clash();
    let em = raised(&mut game, 4)[0];
    let eid = game.minions[em].id;
    let (ex, ez) = BUFF_CAMPS[0];
    game.players[0].champ = 5;
    game.players[0].hp = game.players[0].stats().health;
    game.players[0].runner = Runner::at(ex + 3.0, ez);
    game.damage_pet(creature(&game, eid), 10.0, Some(0), &mut Vec::new());
    run(&mut game, 0.2);
    assert!(game.players[0].effects.has(EffectKind::Burn), "Emberhorn hit burns target");

    // Tidecaller applies Frost Slow on snowball hits.
    let tm = raised(&mut game, 5)[0];
    let tid = game.minions[tm].id;
    let (tx, tz) = BUFF_CAMPS[1];
    game.players[1].champ = 5;
    game.players[1].hp = game.players[1].stats().health;
    game.players[1].runner = Runner::at(tx + 3.0, tz);
    game.damage_pet(creature(&game, tid), 10.0, Some(1), &mut Vec::new());
    run(&mut game, 0.2);
    assert!(game.players[1].effects.slow() >= 0.20, "Tidecaller hit slows target");
}

#[test]
fn the_snapshot_counts_down_to_the_first_lane_wave_and_reaches_zero_as_it_spawns() {
    let mut game = clash();
    game.time = DRAFT + 0.5;
    game.minion_wave = 2.0;
    let view = game.snapshot();
    assert_eq!((view["wave_in"].as_f64(), view["waves"].as_u64()), (Some(2.0), Some(0)));
    let mut last = f64::MAX;
    for _ in 0..600 {
        if game.wave_count > 0 { break; }
        last = game.snapshot()["wave_in"].as_f64().unwrap();
        game.step(&[], 1.0 / 60.0, &mut Vec::new());
    }
    assert_eq!(game.wave_count, 1, "the first wave is out");
    assert!(last < 1.0 / 60.0 + 1e-3, "wave_in reached zero as it spawned: {last}");
    let view = game.snapshot();
    assert_eq!(view["waves"].as_u64(), Some(1));
    assert!((view["wave_in"].as_f64().unwrap() - f64::from(game.wave_seconds())).abs() < 0.1);
    let mut draft = clash();
    draft.time = DRAFT - 5.0;
    assert!(draft.snapshot()["wave_in"].is_null(), "nothing counts down in the draft");
}
/// Walks a walls-only route with the helper the bots use and returns its
/// length, or none when it does not arrive.
fn wall_walk(from: (f32, f32), to: (f32, f32)) -> Option<f32> {
    let (mut at, mut walked) = (from, 0.0);
    for _ in 0..40 {
        let next = crownfall_path_waypoint(at, to);
        if !crownfall_line_clear(at, next) { return None; }
        walked += (next.0 - at.0).hypot(next.1 - at.1);
        at = next;
        if at == to { return Some(walked); }
    }
    None
}
#[test]
fn every_camp_sits_in_a_walled_clearing_with_one_or_two_ways_in() {
    // Rays from the camp's middle: the share that reach open ground eight
    // away without meeting a wall is how open the clearing is.
    for (x, z) in SNOWLING_CAMPS.into_iter().chain(BUFF_CAMPS) {
        let open = (0..72).map(|step| step as f32 * std::f32::consts::TAU / 72.0)
            .map(|angle| crownfall_line_clear((x, z), (x + angle.sin() * 8.0, z + angle.cos() * 8.0)))
            .collect::<Vec<_>>();
        let share = open.iter().filter(|clear| **clear).count() as f32 / 72.0;
        assert!((0.15..=0.5).contains(&share), "({x}, {z}) is open on {share} of its sides");
        let ways = (0..72).filter(|&step| open[step] && !open[(step + 71) % 72]).count();
        assert!((1..=2).contains(&ways), "({x}, {z}) has {ways} ways in");
    }
    // Nobody walks straight across the pond through a Snowling camp any more.
    let (west, east) = (SNOWLING_CAMPS[1], SNOWLING_CAMPS[3]);
    assert!(!crownfall_line_clear((west.0 - 8.0, west.1), (west.0 + 8.0, west.1)));
    assert!(!crownfall_line_clear((west.0, west.1 - 8.0), (west.0, west.1 + 8.0)));
    assert!(!crownfall_line_clear(west, east) && wall_walk(west, east).is_some());
}
#[test]
fn both_teams_walk_the_same_distance_to_everything_on_the_pond() {
    let mirror = |(x, z): (f32, f32)| (-x, z);
    let flip = |(x, z): (f32, f32)| (x, -z);
    let spots = SNOWLING_CAMPS.into_iter().chain(BUFF_CAMPS).chain(BRUSH).chain(PORTALS)
        .chain([(0.0, 0.0), (0.0, LANE_Z[0]), (0.0, LANE_Z[1]), (GATE_X, 26.5), (-GATE_X, -26.5)])
        .collect::<Vec<_>>();
    for from in [HUT_POS[0], (-36.0, 0.0), (-33.0, lane_path_z(0, -33.0)), PORTALS[0]] {
        for &to in &spots {
            let blue = wall_walk(from, to).unwrap_or_else(|| panic!("no way from {from:?} to {to:?}"));
            let red = wall_walk(mirror(from), mirror(to)).unwrap();
            let low = wall_walk(flip(from), flip(to)).unwrap();
            assert!((blue - red).abs() < 0.01 && (blue - low).abs() < 0.01,
                "{from:?} to {to:?}: {blue} for blue, {red} for red, {low} on the other lane");
        }
    }
}
#[test]
fn a_champion_cannot_walk_through_a_camp_creature() {
    let mut game = clash();
    let ids = raised(&mut game, 5).iter().map(|m| game.minions[*m].id).collect::<Vec<_>>();
    let (x, z) = BUFF_CAMPS[1];
    // Straight down the frozen stream at Tidecaller, from each team.
    for seat in [0, 1] {
        game.players[seat].runner = Runner::at(x, z + 5.0);
        let walk = Input { stick: Stick { x: 0.0, z: -1.0 }, ..Default::default() };
        let mut nearest = f32::MAX;
        for _ in 0..150 {
            game.step(&[(seat as u8, walk)], 1.0 / 60.0, &mut Vec::new());
            let p = &game.players[seat];
            nearest = nearest.min((p.runner.x - x).hypot(p.runner.z - z));
        }
        assert!(nearest >= BUFF_CREATURE_BODY + CHAMPION_RADIUS - 0.01, "seat {seat} came to {nearest}");
        let p = &game.players[seat];
        assert!(p.runner.z < z - 2.0, "seat {seat} walked round it to {}", p.runner.z);
        let own_side = if p.team == 0 { -1.0 } else { 1.0 };
        assert!(p.runner.x * own_side > 0.5, "seat {seat} passed on its own side: {}", p.runner.x);
        game.players[seat].runner = Runner::at(-30.0 * own_side, 30.0);
    }
    let m = &game.minions[creature(&game, ids[0])];
    assert_eq!((m.x, m.z), (x, z), "the creature held its ground");
    // A dash ends outside the creature, not on it.
    game.players[0].runner = Runner::at(x, z + 0.2);
    run(&mut game, 0.05);
    let p = &game.players[0];
    assert!((p.runner.x - x).hypot(p.runner.z - z) >= BUFF_CREATURE_BODY + CHAMPION_RADIUS - 0.01);
}
#[test]
fn a_chasing_creature_stays_inside_its_clearing_walls() {
    let mut game = clash();
    let ids = raised(&mut game, 3).iter().map(|m| game.minions[*m].id).collect::<Vec<_>>();
    let (x, z) = SNOWLING_CAMPS[3];
    game.players[0].champ = 5;
    game.players[0].hp = game.players[0].stats().health;
    // Hit from the mouth of the clearing, then stand behind its east wall.
    game.players[0].runner = Runner::at(x - 2.5, z);
    game.damage_pet(creature(&game, ids[0]), 10.0, Some(0), &mut Vec::new());
    game.players[0].runner = Runner::at(x + 6.2, z);
    assert!(!crownfall_line_clear((x, z), (x + 6.2, z)));
    run(&mut game, 0.5);
    assert_eq!(game.camps[3].target, Some(0), "brief corner break does not instantly reset");
    run(&mut game, CAMP_PATIENCE);
    assert_eq!(game.camps[3].target, None, "a camp lets go of a champion behind its wall once patience expires");
    // Hit again from the mouth and walk off along the wall: they follow to it and stop.
    game.players[0].runner = Runner::at(x - 2.5, z);
    game.damage_pet(creature(&game, ids[0]), 10.0, Some(0), &mut Vec::new());
    game.players[0].runner = Runner::at(x - 5.5, z - 3.0);
    for _ in 0..180 {
        game.step(&[], 1.0 / 60.0, &mut Vec::new());
        for id in &ids {
            let m = &game.minions[creature(&game, *id)];
            assert!(!inside_jungle_wall(m.x, m.z, 0.44), "a Snowling at ({}, {})", m.x, m.z);
        }
    }
}
#[test]
fn walls_hide_what_is_behind_them_and_rush_has_none_of_them() {
    let (camp, outside) = (SNOWLING_CAMPS[3], (SNOWLING_CAMPS[3].0 + 6.2, SNOWLING_CAMPS[3].1));
    assert!(!crownfall_sight_clear(camp, outside), "the clearing's east wall hides the camp");
    assert!(crownfall_sight_clear(camp, (camp.0 - 6.0, camp.1 - 2.0)), "its mouth does not");
    // Sight uses the wall itself; a shot also needs room for its own width.
    let graze = ((20.0, 4.3), (24.0, 4.3));
    assert!(crownfall_sight_clear(graze.0, graze.1) && !crownfall_line_clear(graze.0, graze.1));
    let mut rush = PetArena::new_short(&[Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)], 3);
    rush.time = DRAFT + 20.0;
    for p in &mut rush.players { p.selected = true; }
    // Across where a Clash clearing's wall stands.
    rush.players[0].runner = Runner::at(23.0, 3.0);
    let walk = Input { stick: Stick { x: 0.0, z: 1.0 }, ..Default::default() };
    for _ in 0..90 { rush.step(&[(0, walk)], 1.0 / 60.0, &mut Vec::new()); }
    assert!(rush.players[0].runner.z > 8.0, "walked to {}", rush.players[0].runner.z);
    assert!(in_wall(false, 23.0, 5.2, 0.45) && !in_wall(true, 23.0, 5.2, 0.45));
    assert!(line_clear(true, (23.0, 3.0), (23.0, 9.0)) && !line_clear(false, (23.0, 3.0), (23.0, 9.0)));
}
#[test]
fn a_bot_walking_at_a_wall_takes_the_way_round_it() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = DRAFT + 60.0;
    // Inside a clearing against its middle side, chasing somebody beyond it.
    let (x, z) = (22.5, 6.5);
    game.players[0].runner = Runner::at(x, z);
    game.players[1].runner = Runner::at(x, 0.0);
    let straight = Input { stick: Stick { x: 0.0, z: -1.0 },
        arena_target: Some(ArenaTarget::Champion { seat: 1 }), ..Default::default() };
    let round = game.bot_round_walls(0, straight);
    let to = (x + round.stick.x * 1.5, z + round.stick.z * 1.5);
    assert!(round.stick.z > -0.5 && crownfall_line_clear((x, z), to), "{:?}", round.stick);
    assert!(round.stick.x > 0.0, "the gap toward the middle is the short way: {:?}", round.stick);
    // Fleeing with nobody to walk at, it keeps to open ground the same way on.
    let flee = game.bot_round_walls(0, Input { stick: Stick { x: 0.0, z: -1.0 }, ..Default::default() });
    assert!(crownfall_line_clear((x, z), (x + flee.stick.x * 1.5, z + flee.stick.z * 1.5)));
    // In the open nothing changes, and Rush has no walls to mind.
    game.players[0].runner = Runner::at(0.0, 0.0);
    assert_eq!(game.bot_round_walls(0, straight).stick, straight.stick);
}
/// Open ground for a staged fight: nothing that changes a fight (a pile, the
/// stream, a tower's reach, a wall, the arena's edge) within 6, and clear of
/// the lanes, the Rift, the camps and the huts.
const STAGED_FIGHT_SPOTS: [(f32, f32); 5] =
    [(-40.0, -16.5), (-39.5, -22.0), (-42.5, -15.5), (-13.5, 0.0), (-16.0, 0.0)];
#[test]
fn staged_fight_spots_have_six_of_open_ground() {
    let rect = |(x, z): (f32, f32), (x0, x1, z0, z1): (f32, f32, f32, f32)|
        (x0 - x).max(x - x1).max(0.0).hypot((z0 - z).max(z - z1).max(0.0));
    let stream = [(-STREAM_HALF_WIDTH, STREAM_HALF_WIDTH, STREAM_Z.0, STREAM_Z.1),
        (-STREAM_HALF_WIDTH, STREAM_HALF_WIDTH, -STREAM_Z.1, -STREAM_Z.0)];
    let towers = clash_tower_sites();
    let spots = STAGED_FIGHT_SPOTS.into_iter()
        .flat_map(|(x, z)| [(x, z), (-x, z), (x, -z), (-x, -z)]);
    for at in spots {
        let near = |(x, z): (f32, f32)| (at.0 - x).hypot(at.1 - z);
        assert!(ARENA_RADIUS - near((0.0, 0.0)) >= 6.0, "{at:?} edge");
        assert!(JUNGLE_WALLS.iter().chain(&stream).all(|&wall| rect(at, wall) >= 6.0), "{at:?} wall");
        assert!(BRUSH.iter().all(|&pile| near(pile) - PILE_RADIUS >= 6.0), "{at:?} pile");
        assert!(towers.iter().all(|&tower| near(tower) - TOWER_RANGE >= 6.0), "{at:?} tower");
        assert!(near((0.0, 0.0)) >= RIFT_RADIUS + 3.0, "{at:?} Rift");
        assert!(SNOWLING_CAMPS.iter().chain(&BUFF_CAMPS).all(|&camp| near(camp) >= 8.0), "{at:?} camp");
        assert!(HUT_POS.iter().all(|&hut| near(hut) >= FOUNTAIN_RADIUS + 4.0), "{at:?} hut");
        assert!((0..2).all(|lane| (at.1 - lane_path_z(lane, at.0)).abs() >= 6.0), "{at:?} lane");
    }
}

/// Duskquill at the first Snowling camp with a red Guard beside it.
fn quill_camp() -> (PetArena, usize, usize) {
    let mut game = clash();
    let snowling = raised(&mut game, 0)[0];
    let (x, z) = (game.minions[snowling].x, game.minions[snowling].z);
    game.players[0].champ = DUSKQUILL;
    game.players[0].runner = Runner::at(x + 2.5, z);
    game.players[0].mana = game.players[0].stats().mana;
    game.minions.push(Minion { kind: PetKind::Guard, id: 900, team: 1, lane: 1, x: x + 4.0,
        z: z + 1.0, hp: 400.0, max_hp: 420.0, attack: 0.0, held: 0.0, aggro: None, chase: None,
        surged: false, camp: None });
    let guard = creature(&game, 900);
    (game, snowling, guard)
}
#[test]
fn duskquill_leaves_quills_in_camp_creatures_and_pets_from_attacks_and_abilities() {
    let (mut game, snowling, guard) = quill_camp();
    let id = game.minions[snowling].id;
    game.minions[snowling].hp = 2000.0;
    let mut events = Vec::new();
    game.basic_hit_pet(0, snowling, &mut events);
    assert_eq!(game.pet_quill_count(id), 1.0);
    game.players[0].kit.empower = 1.0;
    game.basic_hit_pet(0, snowling, &mut events);
    assert_eq!(game.pet_quill_count(id), 3.0, "an attack after Glide leaves two");
    let at = &game.minions[snowling];
    let yaw = (at.x - game.players[0].runner.x).atan2(at.z - game.players[0].runner.z);
    assert!(game.begin_cast(0, 3, yaw, &mut events));
    game.step_casting(0, 1.0, &mut events);
    assert_eq!(game.pet_quill_count(id), f32::from(QUILL_MAX), "the Storm fills it to six");
    let view = game.snapshot();
    let shown = view["minions"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(shown["quills"], 6.0, "both teams see the count");

    game.basic_hit_pet(0, guard, &mut events);
    assert_eq!(game.pet_quill_count(900), 1.0, "a lane pet holds them too");
    game.step_pet_quills(QUILL_SECONDS + 0.1);
    assert_eq!(game.pet_quill_count(id) + game.pet_quill_count(900), 0.0, "they fade");
}
#[test]
fn pluck_cashes_quills_in_full_on_a_camp_and_at_half_on_a_lane_pet() {
    let (mut game, snowling, guard) = quill_camp();
    let id = game.minions[snowling].id;
    let mut events = Vec::new();
    assert!(!game.cast(0, 1, 0.0, &mut events), "no quills anywhere");
    game.quill_pet(0, snowling, 4);
    game.quill_pet(0, guard, 4);
    let (camp_before, pet_before) = (game.minions[snowling].hp, game.minions[guard].hp);
    assert!(game.cast(0, 1, 0.0, &mut events), "quills in creatures alone are enough");
    let per = quill_damage(1, &game.players[0].stats());
    assert!((camp_before - game.minions[snowling].hp - per * 4.0).abs() < 0.01);
    assert!((pet_before - game.minions[guard].hp - per * 4.0 * QUILL_LANE_PET_SHARE).abs() < 0.01);
    assert_eq!(game.pet_quill_count(id) + game.pet_quill_count(900), 0.0, "pulled out");
    assert_eq!(game.camps[0].target, Some(game.players[0].seat), "the camp turns on her");
    game.players[0].cooldown[1] = 0.0;
    assert!(!game.cast(0, 1, 0.0, &mut events), "nothing left to pull");

    game.quill_pet(0, snowling, 3);
    game.players[0].runner.x += ability_spec(DUSKQUILL, 1).range + 1.0;
    assert!(!game.cast(0, 1, 0.0, &mut events), "out of reach");
}
#[test]
fn a_duskquill_bot_plucks_a_camp_once_its_quills_are_worth_it() {
    let (mut game, snowling, _) = quill_camp();
    let id = game.minions[snowling].id;
    let farming = Input { fire: true, arena_target: Some(ArenaTarget::Minion { id }),
        ..Default::default() };
    game.quill_pet(0, snowling, 2);
    assert!(!game.bot_kit(0, farming).jump, "two quills are not worth the cooldown");
    game.quill_pet(0, snowling, 2);
    assert!(game.bot_kit(0, farming).jump, "four are");
    game.players[0].champ = 5;
    assert!(!game.bot_kit(0, farming).jump, "only Duskquill plucks");
}

#[test]
fn buff_snowmen_throw_snowballs_from_range_and_scale_buffs_each_clear() {
    let mut game = clash();
    // 1. Emberhorn & Tidecaller hurl snowballs from ranged distance (~4.5m > melee 2.2m).
    let ember_idx = raised(&mut game, 4)[0];
    let ember_id = game.minions[ember_idx].id;
    let (cx, cz) = BUFF_CAMPS[0];
    game.players[0].champ = 5;
    game.players[0].hp = game.players[0].stats().health;
    game.players[0].runner = Runner::at(cx + 4.4, cz);
    let hp_before = game.players[0].hp;
    game.damage_pet(creature(&game, ember_id), 20.0, Some(0), &mut Vec::new());
    let events = run(&mut game, 1.8);
    assert!(
        events.iter().any(|e| e["kind"] == "pet_minion_attack"
            && e["id"] == ember_id
            && e["snowball"] == true
            && e["buff_kind"] == "emberhorn"),
        "Emberhorn Snowman should hurl snowballs at ranged distance"
    );
    assert!(game.players[0].hp < hp_before, "thrown snowball should damage champion");

    // 2. Repeated buff clears permanently upgrade that team's buff tier (Tier 1 -> Tier 2 -> Tier 3).
    let mut game = clash();
    game.players[0].champ = 5;
    let mut clear_events = Vec::new();
    let plain = base_stats(game.players[0].champ, game.players[0].level);
    for expected_tier in 1..=3u8 {
        let m = raised(&mut game, 4)[0];
        let id = game.minions[m].id;
        game.damage_pet(creature(&game, id), 5000.0, Some(0), &mut clear_events);
        assert_eq!(game.team_buff_clears[0][0], expected_tier);
        let tier = buff_tier_from_strength(game.players[0].effects.strongest(EffectKind::Kindle));
        assert_eq!(tier, expected_tier);
        let boosted = game.players[0].stats();
        let expected_atk = plain.attack * (1.0 + kindle_damage_bonus(expected_tier));
        assert!((boosted.attack - expected_atk).abs() < 0.05, "tier {expected_tier} attack");

        let fm = raised(&mut game, 5)[0];
        let fid = game.minions[fm].id;
        game.damage_pet(creature(&game, fid), 5000.0, Some(0), &mut clear_events);
        assert_eq!(game.team_buff_clears[0][1], expected_tier);
        let f_boosted = game.players[0].stats();
        assert!((f_boosted.haste - (plain.haste + flow_haste_for_tier(expected_tier))).abs() < 0.05);
        assert!((f_boosted.mana_regen - plain.mana_regen * flow_mana_regen_for_tier(expected_tier)).abs() < 0.05);
        assert!((f_boosted.move_speed - plain.move_speed * (1.0 + flow_speed_bonus(expected_tier))).abs() < 0.05);
    }

    // 3. Stealing a Tier 3 buff via knockout preserves its upgraded tier.
    let mut ko_events = Vec::new();
    game.knock_out(0, Some(1), "champion", &mut ko_events);
    assert_eq!(buff_tier_from_strength(game.players[1].effects.strongest(EffectKind::Kindle)), 3);
    assert_eq!(buff_tier_from_strength(game.players[1].effects.strongest(EffectKind::Flow)), 3);
}

#[test]
fn every_roamer_clears_three_summit_camps_to_level_3_healthy_without_backing() {
    let roamer_champs: Vec<usize> = (0..CHAMPIONS.len())
        .filter(|&c| champion_allowed(3, c))
        .collect();
    assert!(roamer_champs.contains(&1), "Nyx (Shadepaw) must be tested as a Roamer");
    assert!(roamer_champs.len() >= 18, "expected full roamer pool, got {}", roamer_champs.len());

    // 3 Blue-side Snowling camps on Snowdrift Summit (`0, 1, 5`).
    let route = [0usize, 5, 1];
    let mut weakest_hp_pct = 1.0f32;
    let mut weakest_name = "";

    for champ in roamer_champs {
        let contestants = (0..10u8)
            .map(|seat| Contestant::person(seat).on_team(seat / 5))
            .collect::<Vec<_>>();
        let mut game = PetArena::new_summit(&contestants, 17);
        game.time = DRAFT + SNOWLINGS_FIRST + 0.5;
        game.minion_wave = f32::MAX;
        game.rift = Rift::new(false);
        for p in &mut game.players {
            p.selected = true;
            p.shopped = true;
            p.runner = Runner::at(if p.team == 0 { -105.0 } else { 105.0 }, 0.0);
        }
        // Seat 3 is Blue Roamer: Level 1, Q unlocked, Trail Knife + 3 flasks (standard 400g opening).
        let idx = 3usize;
        PetArena::set_champion(&mut game.players[idx], champ);
        game.players[idx].position = Some(3);
        game.players[idx].level = 1;
        game.players[idx].xp = 0;
        game.players[idx].ranks = [1, 0, 0, 0];
        game.players[idx].points = 0;
        game.players[idx].grant(&[TRAIL_KNIFE, FLASK]);
        game.players[idx].flasks = 3;
        game.players[idx].hp = game.players[idx].stats().health;
        game.players[idx].mana = game.players[idx].stats().mana;

        let mut events = Vec::new();
        for &camp_idx in &route {
            if game.camp_creatures(camp_idx) == 0 {
                raised(&mut game, camp_idx);
            }
            let (cx, cz) = (game.camps[camp_idx].x, game.camps[camp_idx].z);
            // Walk up to the open SE side of the camp and clear using basic attacks + Q/W/E + flasks (no fountain!).
            game.players[idx].runner = Runner::at(cx + 1.8, cz + 1.8);
            let mut ticks = 0u32;
            while game.camp_creatures(camp_idx) > 0 && ticks < 2400 {
                ticks += 1;
                // Auto-level W at 2, E at 3.
                if game.players[idx].points > 0 {
                    if game.players[idx].ranks[1] == 0 {
                        game.players[idx].ranks[1] = 1;
                        game.players[idx].points -= 1;
                    } else if game.players[idx].ranks[2] == 0 {
                        game.players[idx].ranks[2] = 1;
                        game.players[idx].points -= 1;
                    }
                }
                // Drink a flask below 65% HP just like a real player.
                let max_hp = game.players[idx].stats().health;
                if game.players[idx].hp < max_hp * 0.65 && game.players[idx].flasks > 0 {
                    game.use_flask(idx, &mut events);
                }
                let target_m = game.minions.iter()
                    .filter(|m| m.hp > 0.0 && m.camp.is_some_and(|(of, _)| usize::from(of) == camp_idx))
                    .min_by(|a, b| a.hp.total_cmp(&b.hp))
                    .map(|m| (m.id, m.x, m.z));
                let mut inp = Input::default();
                if let Some((mid, tx, tz)) = target_m {
                    let at = (game.players[idx].runner.x, game.players[idx].runner.z);
                    let d = (tx - at.0).hypot(tz - at.1).max(0.001);
                    let reach = (game.players[idx].stats().range * 0.85).max(1.9);
                    let layout = game.layout();
                    let clear = layout.line_clear(at, (tx, tz));
                    if d > reach || !clear {
                        let step_goal = layout.bot_path(&game.players[idx], (tx, tz));
                        let sx = step_goal.0 - at.0;
                        let sz = step_goal.1 - at.1;
                        let sd = sx.hypot(sz).max(0.001);
                        inp.stick = Stick { x: sx / sd, z: sz / sd };
                    }
                    inp.yaw = (tx - at.0).atan2(tz - at.1);
                    inp.arena_target = Some(ArenaTarget::Minion { id: mid });
                    // Cast Q (`fire`) and W (`jump`) when clear & ready, matching real Roamer clearing!
                    if clear && game.players[idx].cooldown[0] <= 0.0 {
                        inp.fire = true;
                    } else if clear && game.players[idx].ranks[1] > 0 && game.players[idx].cooldown[1] <= 0.0 {
                        inp.jump = true;
                    }
                }
                game.step(&[(idx as u8, inp)], 1.0 / 60.0, &mut events);
                assert!(
                    game.players[idx].respawn <= 0.0 && game.players[idx].hp > 0.0,
                    "Roamer {} (#{champ}) died clearing camp {camp_idx} at tick {ticks} (lvl={}, xp={}, flasks={}, pos=({:.1},{:.1}), alive_creatures={})!",
                    CHAMPIONS[champ], game.players[idx].level, game.players[idx].xp,
                    game.players[idx].flasks, game.players[idx].runner.x, game.players[idx].runner.z,
                    game.camp_creatures(camp_idx)
                );
            }
            assert_eq!(
                game.camp_creatures(camp_idx), 0,
                "Roamer {} (#{champ}) failed to clear camp {camp_idx} in 40s",
                CHAMPIONS[champ]
            );
        }

        let p = &game.players[idx];
        let hp_pct = p.hp / p.stats().health;
        if hp_pct < weakest_hp_pct {
            weakest_hp_pct = hp_pct;
            weakest_name = CHAMPIONS[champ];
        }
        assert!(
            p.level >= 3,
            "Roamer {} (#{champ}) only reached level {} (xp={}) after 3 Summit camps",
            CHAMPIONS[champ], p.level, p.xp
        );
        assert!(
            hp_pct >= 0.25,
            "Roamer {} (#{champ}) finished 3 camps too low: {:.0}% HP ({:.0}/{:.0}, flasks left={})",
            CHAMPIONS[champ], hp_pct * 100.0, p.hp, p.stats().health, p.flasks
        );
    }
    assert!(
        weakest_hp_pct >= 0.25,
        "weakest roamer {weakest_name} finished at {:.0}% HP",
        weakest_hp_pct * 100.0
    );
    println!("Weakest roamer after 3 camps: {weakest_name} at {:.0}% HP", weakest_hp_pct * 100.0);
}
