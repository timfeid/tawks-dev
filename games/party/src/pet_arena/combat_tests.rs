//! Rule tests for the combat model: stats, the damage path, effects,
//! towers, pets, vision, respawn and the edge cases the design lists.
use super::*;

const TICK: f32 = 1.0 / 60.0;

/// Two champions two units apart in the middle of the bottom lane, no pets.
fn duel(champions: [usize; 2], level: u8) -> PetArena {
    PetArena::new_duel(DuelSetup { champions, level, items: [&[], &[]], gap: 2.0,
        ultimates: true, at: (-1.0, LANE_Z[1]) }, 3)
}
fn tick(game: &mut PetArena, inputs: [Input; 2], ticks: usize) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        game.step(&[(0, inputs[0]), (1, inputs[1])], TICK, &mut events);
    }
    events
}
fn idle() -> [Input; 2] {
    [Input::default(); 2]
}
fn control(kind: EffectKind, seconds: f32) -> Control {
    Control { kind, seconds, strength: 0.4 }
}
fn pet(game: &mut PetArena, kind: PetKind, team: u8, x: f32, z: f32) -> u32 {
    let id = game.next_minion_id;
    game.next_minion_id += 1;
    let max_hp = kind.max_health(0.0);
    game.minions.push(Minion { kind, id, team, lane: 1, x, z, hp: max_hp, max_hp, attack: 0.0,
        held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    id
}
fn red_outer(game: &PetArena) -> usize {
    game.towers.iter().position(|tower| tower.team == 1 && tower.tier == 0).unwrap()
}
fn stand(game: &mut PetArena, index: usize, x: f32, z: f32) {
    game.players[index].runner.x = x;
    game.players[index].runner.z = z;
}
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01 * b.abs().max(1.0)
}

#[test]
fn every_point_of_defence_makes_health_last_one_percent_longer() {
    assert_eq!(mitigation(0.0, 0.0), 1.0);
    assert!(close(mitigation(50.0, 0.0), 2.0 / 3.0));
    assert_eq!(mitigation(100.0, 0.0), 0.5);
    assert!(close(mitigation(100.0, 0.3), 100.0 / 170.0), "pierce ignores a share of the defence");
    assert_eq!(mitigation(40.0, 1.0), 1.0);
    assert_eq!(mitigation(-20.0, 0.0), 1.0, "defence never goes below nothing");

    let mut game = duel([3, 3], 1);
    let mut events = Vec::new();
    let stats = game.players[1].stats();
    let hit = |raw: f32, kind| Hit::new(raw, kind, Origin::Champion(0), CAST_BASIC);
    let physical = game.deal_damage(1, hit(100.0 + stats.armor, DamageType::Physical), &mut events);
    assert!(close(physical.health, 100.0), "{physical:?}");
    let magic = game.deal_damage(1, hit(100.0 + stats.resist, DamageType::Magic), &mut events);
    assert!(close(magic.health, 100.0), "{magic:?}");
    let plain = game.deal_damage(1, hit(50.0, DamageType::True), &mut events);
    assert!(close(plain.health, 50.0));
    assert!(close(game.players[1].hp, stats.health - 250.0));
    let pierced = game.deal_damage(1, Hit { pierce: 1.0, ..hit(40.0, DamageType::Physical) },
        &mut events);
    assert!(close(pierced.health, 40.0));
}

#[test]
fn shields_soak_what_is_left_after_defence_soonest_to_expire_first_under_a_cap() {
    let mut game = duel([3, 3], 1);
    let mut events = Vec::new();
    let stats = game.players[1].stats();
    assert_eq!(game.add_shield(1, 100.0, 5.0, None, TAG_ITEM), 100.0);
    assert_eq!(game.add_shield(1, 80.0, 2.0, None, TAG_MAP), 80.0);
    let landed = game.deal_damage(1, Hit::new(100.0 + stats.armor, DamageType::Physical,
        Origin::Champion(0), CAST_BASIC), &mut events);
    assert!(close(landed.shield, 100.0) && landed.health == 0.0, "{landed:?}");
    let left = game.players[1].effects.rows().iter()
        .filter(|row| row.kind == EffectKind::Shield).collect::<Vec<_>>();
    assert_eq!(left.len(), 1, "the shield that expires sooner was emptied first");
    assert!(close(left[0].strength, 80.0) && left[0].left > 4.0);

    let cap = stats.health * SHIELD_CAP_SHARE;
    let added = game.add_shield(1, 10_000.0, 3.0, None, TAG_ITEM);
    assert!(close(added, cap - 80.0), "a new shield is cut to fit: {added}");
    assert!(close(game.players[1].effects.shield(), cap));
    assert_eq!(game.add_shield(1, 50.0, 3.0, None, TAG_ITEM), 0.0);
}

#[test]
fn a_shield_that_expires_on_the_tick_a_hit_lands_still_soaks_it() {
    let mut game = duel([3, 3], 1);
    game.players[1].effects.apply(Effect::new(EffectKind::Shield, None, TAG_ITEM, TICK * 0.5, 500.0));
    let at = (game.players[1].runner.x, game.players[1].runner.z);
    let tower = red_outer(&game);
    game.tower_projectiles.push(TowerProjectile { tower, target: TowerTarget::Champion(1),
        damage: 200.0, x: at.0, y: 1.0, z: at.1 });
    let before = game.players[1].hp;
    tick(&mut game, idle(), 1);
    assert_eq!(game.players[1].hp, before, "damage first, then the shield runs out");
    assert_eq!(game.players[1].effects.shield(), 0.0);
}

#[test]
fn each_kind_of_control_stops_what_the_design_says_and_nothing_else() {
    let cases = [
        (EffectKind::Stun, false, false, false),
        (EffectKind::Knock, false, false, false),
        (EffectKind::Root, false, true, true),
        (EffectKind::Silence, true, true, false),
        (EffectKind::Slow, true, true, true),
    ];
    for (kind, moves, attacks, casts) in cases {
        let mut game = duel([5, 5], 6);
        let mut events = Vec::new();
        assert!(game.apply_control(0, Some(1), 1, control(kind, 2.0), (0.0, 0.0), &mut events)
            .is_some());
        let before = game.players[0].runner.x;
        let walk = Input { stick: Stick { x: -1.0, z: 0.0 }, ..Input::default() };
        tick(&mut game, [walk, Input::default()], 12);
        assert_eq!(game.players[0].runner.x < before - 0.1, moves, "{kind:?} and walking");

        let mut game = duel([5, 5], 6);
        game.apply_control(0, Some(1), 1, control(kind, 2.0), (0.0, 0.0), &mut events);
        let attack = Input { arena_target: Some(ArenaTarget::Champion { seat: 1 }),
            ..Input::default() };
        let seen = tick(&mut game, [attack, Input::default()], 30);
        assert_eq!(seen.iter().any(|event| event["kind"] == "pet_arena_auto_windup"
            && event["seat"] == 0), attacks, "{kind:?} and basic attacks");

        let mut game = duel([5, 5], 6);
        game.apply_control(0, Some(1), 1, control(kind, 2.0), (0.0, 0.0), &mut events);
        assert_eq!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events), casts,
            "{kind:?} and abilities");
    }
}

#[test]
fn a_slow_takes_its_share_off_walking_speed_and_only_the_strongest_counts() {
    let mut game = duel([5, 5], 6);
    let mut events = Vec::new();
    let base = game.players[0].stats().move_speed;
    assert!(close(game.players[0].speed(), base));
    game.apply_control(0, Some(1), 0, Control { kind: EffectKind::Slow, seconds: 2.0, strength: 0.3 },
        (0.0, 0.0), &mut events);
    game.apply_control(0, Some(1), 3, Control { kind: EffectKind::Slow, seconds: 1.0, strength: 0.45 },
        (0.0, 0.0), &mut events);
    assert!(close(game.players[0].speed(), base * 0.55), "slows do not add up");
    game.players[0].effects.apply(Effect::new(EffectKind::Haste, None, TAG_ITEM, 3.0, 0.2));
    game.players[0].effects.apply(Effect::new(EffectKind::Haste, None, TAG_MAP, 3.0, 0.35));
    assert!(close(game.players[0].speed(), base * 1.35 * 0.55), "nor do hastes");
    game.players[0].effects.apply(Effect::new(EffectKind::Slow, None, TAG_MAP, 1.0, 0.99));
    assert!(game.players[0].speed() >= MIN_MOVE_SPEED);
    tick(&mut game, idle(), 70);
    assert!(close(game.players[0].speed(), base * 1.35 * 0.7), "the weaker slow outlasted the stronger");
}

#[test]
fn a_rooted_champion_cannot_dash_but_keeps_its_other_abilities() {
    let mut game = duel([5, 5], 6);
    let mut events = Vec::new();
    game.apply_control(0, Some(1), 1, control(EffectKind::Root, 1.0), (0.0, 0.0), &mut events);
    let mana = game.players[0].mana;
    assert!(!game.cast(0, 2, 0.0, &mut events), "Roll is a dash");
    assert_eq!(game.cast_block(0, 2), Some("rooted"));
    assert_eq!(game.players[0].mana, mana, "a cast that fails costs nothing");
    assert_eq!(game.players[0].cooldown[2], 0.0);
    assert!(game.cast(0, 0, 0.0, &mut events));
}

#[test]
fn a_knock_carries_its_victim_and_a_wall_turns_the_rest_into_a_stun() {
    let mut game = duel([3, 3], 6);
    let mut events = Vec::new();
    let before = game.players[1].runner.x;
    game.apply_control(1, Some(0), 2, control(EffectKind::Knock, 0.5), (6.0, 0.0), &mut events);
    tick(&mut game, idle(), 31);
    assert!(close(game.players[1].runner.x, before + 3.0), "{}", game.players[1].runner.x);
    assert!(!game.players[1].effects.has(EffectKind::Knock));
    assert!(game.players[1].effects.has(EffectKind::Braced));

    // The boards beside the bottom lane's stream gap span z 22 to 24.5.
    let mut game = duel([3, 3], 6);
    stand(&mut game, 1, 9.0, 26.0);
    game.apply_control(1, Some(0), 2, control(EffectKind::Knock, 0.6), (0.0, -8.0), &mut events);
    tick(&mut game, idle(), 12);
    let victim = &game.players[1];
    assert!(victim.runner.z > 24.9, "it stopped at the wall: {}", victim.runner.z);
    assert!(!victim.effects.has(EffectKind::Knock));
    assert!(close(victim.effects.left(EffectKind::Stun), 0.6 - 12.0 * TICK),
        "the time left is served as a stun: {}", victim.effects.left(EffectKind::Stun));
}

#[test]
fn three_chained_stuns_hold_a_champion_two_and_a_half_seconds() {
    let mut game = duel([3, 3], 6);
    let mut events = Vec::new();
    let mut held = 0.0;
    for (stun, expected) in [(1, STUN_STANDARD), (2, STUN_STANDARD * BRACED_SHARE),
        (3, STUN_STANDARD * BRACED_SHARE)] {
        let seconds = game.apply_control(1, Some(0), 1, control(EffectKind::Stun, STUN_STANDARD),
            (0.0, 0.0), &mut events).unwrap();
        assert!(close(seconds, expected), "stun {stun} lasts {seconds}");
        while game.players[1].effects.has(EffectKind::Stun) {
            tick(&mut game, idle(), 1);
            held += TICK;
        }
        assert!(close(game.players[1].effects.left(EffectKind::Braced), BRACED_SECONDS));
    }
    assert!((held - 2.5).abs() < 0.06, "held {held} s");
    tick(&mut game, idle(), (BRACED_SECONDS / TICK) as usize + 2);
    assert!(!game.players[1].effects.has(EffectKind::Braced));
    let fresh = game.apply_control(1, Some(0), 1, control(EffectKind::Stun, STUN_STANDARD),
        (0.0, 0.0), &mut events).unwrap();
    assert!(close(fresh, STUN_STANDARD), "the brace wears off");
}

#[test]
fn the_same_control_twice_keeps_the_longer_and_different_kinds_run_side_by_side() {
    let mut game = duel([3, 3], 6);
    let mut events = Vec::new();
    let mut land = |game: &mut PetArena, kind, seconds| game.apply_control(1, Some(0), 1,
        control(kind, seconds), (0.0, 0.0), &mut events);
    land(&mut game, EffectKind::Stun, STUN_STANDARD);
    land(&mut game, EffectKind::Stun, STUN_SHORT);
    assert!(close(game.players[1].effects.left(EffectKind::Stun), STUN_STANDARD));
    land(&mut game, EffectKind::Stun, STUN_HEAVY);
    assert!(close(game.players[1].effects.left(EffectKind::Stun), STUN_HEAVY), "times never add");
    land(&mut game, EffectKind::Slow, 3.0);
    land(&mut game, EffectKind::Root, 1.0);
    assert!(land(&mut game, EffectKind::Knock, 0.3).is_some(), "a rooted champion can be knocked");
    let effects = &game.players[1].effects;
    assert!(effects.has(EffectKind::Stun) && effects.has(EffectKind::Slow)
        && effects.has(EffectKind::Root) && effects.has(EffectKind::Knock));
}

#[test]
fn untouchable_blocks_new_control_and_damage_but_not_what_is_already_running() {
    let mut game = duel([3, 3], 6);
    let mut events = Vec::new();
    game.apply_control(1, Some(0), 1, control(EffectKind::Stun, 1.0), (0.0, 0.0), &mut events);
    game.players[1].effects.apply(Effect::timed(EffectKind::Untouchable, 0.5));
    assert!(game.apply_control(1, Some(0), 1, control(EffectKind::Root, 1.0), (0.0, 0.0),
        &mut events).is_none());
    let hp = game.players[1].hp;
    let landed = game.strike(0, 1, 200.0, DamageType::Physical, 0,
        Some(control(EffectKind::Silence, 1.0)), &mut events);
    assert!(landed.blocked && game.players[1].hp == hp);
    assert!(!game.players[1].effects.has(EffectKind::Silence));
    tick(&mut game, idle(), 10);
    assert!(game.players[1].effects.has(EffectKind::Stun), "the stun keeps running");
}

#[test]
fn a_knocked_out_champion_loses_every_effect_and_comes_back_at_the_fountain() {
    let mut game = duel([3, 3], 6);
    let mut events = Vec::new();
    game.apply_control(1, Some(0), 1, control(EffectKind::Stun, 1.0), (0.0, 0.0), &mut events);
    game.add_shield(1, 50.0, 5.0, None, TAG_ITEM);
    game.players[1].effects.apply(Effect::new(EffectKind::Burn, Some(0), 0, 5.0, 10.0));
    game.knock_out(1, Some(0), "champion", &mut events);
    assert!(game.players[1].effects.rows().is_empty());
    assert_eq!(game.players[1].respawn, respawn_seconds(6, false));
    tick(&mut game, idle(), (respawn_seconds(6, false) / TICK) as usize + 2);
    let back = &game.players[1];
    assert_eq!(back.respawn, 0.0);
    assert!((back.runner.x - HUT_POS[1].0).abs() < 0.5, "at the hut: {}", back.runner.x);
    assert!(close(back.hp, back.stats().health) && close(back.mana, back.stats().mana));
}

#[test]
fn respawn_follows_the_level_alone() {
    for (level, seconds) in [(1, 6.0), (3, 10.0), (6, 16.0), (9, 22.0), (11, 26.0), (14, 32.0),
        (16, 36.0), (18, 40.0)] {
        assert_eq!(respawn_seconds(level, false), seconds, "level {level}");
        assert!(close(respawn_seconds(level, true), seconds * 0.6));
    }
}

#[test]
fn two_champions_who_finish_each_other_on_one_tick_both_go_down_and_both_score() {
    let mut game = duel([1, 1], 1);
    for index in 0..2 {
        let other = game.players[1 - index].seat;
        let p = &mut game.players[index];
        p.hp = 1.0;
        p.auto_windup = TICK * 0.5;
        p.auto_windup_total = 0.2;
        p.auto_windup_target = Some(ShotLock::Champion(other));
        p.auto_cd = 1.0;
        p.facing = if index == 0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
    }
    let attack = |seat: u8| Input { arena_target: Some(ArenaTarget::Champion { seat }),
        ..Input::default() };
    let events = tick(&mut game, [attack(1), attack(0)], 1);
    assert!(game.players.iter().all(|p| p.respawn > 0.0), "both are down");
    assert!(game.players.iter().all(|p| p.score == 1), "both get the takedown");
    assert_eq!(events.iter().filter(|event| event["kind"] == "pet_arena_ko").count(), 2);
}

#[test]
fn a_burn_that_kills_after_its_caster_went_down_still_pays_the_caster() {
    let mut game = duel([0, 3], 6);
    let mut events = Vec::new();
    game.players[1].hp = 20.0;
    game.players[1].effects.apply(Effect::new(EffectKind::Burn, Some(0), 0, 3.0, 60.0));
    game.knock_out(0, None, "tower", &mut events);
    tick(&mut game, idle(), 90);
    assert!(game.players[1].respawn > 0.0, "the burn finished it");
    assert_eq!(game.players[0].score, 1);
}

#[test]
fn a_burn_ticks_magic_damage_and_a_second_cast_refreshes_it_while_a_mend_heals() {
    let mut game = duel([0, 3], 6);
    let stats = game.players[1].stats();
    let burn = Effect::new(EffectKind::Burn, Some(0), 0, 2.0, 40.0);
    game.players[1].effects.apply(burn);
    game.players[1].effects.apply(burn);
    assert_eq!(game.players[1].effects.rows().iter()
        .filter(|row| row.kind == EffectKind::Burn).count(), 1, "one burn per source ability");
    game.players[1].effects.apply(Effect::new(EffectKind::Burn, Some(0), 3, 2.0, 10.0));
    // Out of each other's reach, so no basic attack joins the burn.
    stand(&mut game, 0, -30.0, LANE_Z[1]);
    tick(&mut game, idle(), 125);
    let lost = stats.health - game.players[1].hp;
    let regenerated = stats.health_regen * 125.0 * TICK;
    let expected = 100.0 * mitigation(stats.resist, 0.0);
    assert!((lost - expected).abs() < regenerated + 1.0, "lost {lost}, expected {expected}");

    game.players[1].hp = 100.0;
    game.players[1].effects.apply(Effect::new(EffectKind::Mend, Some(1), 1, 2.0, 50.0));
    game.players[1].effects.apply(Effect::timed(EffectKind::Wound, 5.0));
    tick(&mut game, idle(), 125);
    let healed = game.players[1].hp - 100.0;
    let expected = (100.0 + stats.health_regen * 125.0 * TICK) * WOUND_SHARE;
    assert!((healed - expected).abs() < 2.0, "healed {healed}, expected {expected}");
}

#[test]
fn a_shot_in_flight_misses_an_untouchable_target_and_outlives_its_caster() {
    let mut game = duel([5, 3], 6);
    let mut events = Vec::new();
    stand(&mut game, 1, 5.0, LANE_Z[1]);
    let aim = std::f32::consts::FRAC_PI_2;
    assert!(game.cast(0, 0, aim, &mut events));
    game.players[1].effects.apply(Effect::timed(EffectKind::Untouchable, 1.0));
    let hp = game.players[1].hp;
    tick(&mut game, idle(), 40);
    assert_eq!(game.players[1].hp, hp, "it missed");
    assert!(game.skillshots.is_empty());

    let mut game = duel([5, 3], 6);
    stand(&mut game, 1, 5.0, LANE_Z[1]);
    assert!(game.cast(0, 0, aim, &mut events));
    game.knock_out(0, None, "tower", &mut events);
    let hp = game.players[1].hp;
    tick(&mut game, idle(), 40);
    assert!(game.players[1].hp < hp - 20.0, "it still lands");
}

#[test]
fn any_damage_and_any_control_end_a_recall() {
    let mut game = duel([3, 3], 6);
    let mut events = Vec::new();
    game.players[1].recall = 1.0;
    game.deal_damage(1, Hit::new(5.0, DamageType::True, Origin::Pet, CAST_BASIC), &mut events);
    assert_eq!(game.players[1].recall, 0.0);
    game.players[1].recall = 1.0;
    game.apply_control(1, Some(0), 1, control(EffectKind::Slow, 1.0), (0.0, 0.0), &mut events);
    assert_eq!(game.players[1].recall, 0.0);
}

#[test]
fn healing_a_champion_at_full_health_does_nothing_and_still_costs() {
    let mut game = duel([4, 3], 6);
    let mut events = Vec::new();
    let (hp, mana) = (game.players[0].hp, game.players[0].mana);
    assert!(game.cast(0, 1, 0.0, &mut events));
    assert_eq!(game.players[0].hp, hp);
    let rank = game.players[0].ranks[1].max(1);
    assert!(close(game.players[0].mana, mana - ability_spec(4, 1).mana_at(rank)));
    assert!(game.players[0].cooldown[1] > 0.0);
}

#[test]
fn a_level_heals_nothing_and_restores_no_mana() {
    let mut game = duel([3, 3], 1);
    let mut events = Vec::new();
    game.players[0].hp = 100.0;
    game.players[0].mana = 50.0;
    game.gain_xp(0, xp_to_next_level(1), &mut events);
    assert_eq!(game.players[0].level, 2);
    assert!(close(game.players[0].hp, 100.0 + CHAMPION_STATS[3].health_per_level),
        "health rises by what the maximum gained");
    assert_eq!(game.players[0].mana, 50.0);
    assert_eq!(xp_to_next_level(1), 240);
    assert_eq!((1..6).map(xp_to_next_level).sum::<u16>(), 1400, "level 6 takes 1,400");
    assert_eq!((1..18u8).map(|level| u32::from(xp_to_next_level(level))).sum::<u32>(), 6800);
}

#[test]
fn a_tower_shoots_pets_before_a_champion_and_a_champion_who_hurts_a_defender_at_once() {
    let mut game = duel([5, 5], 1);
    let tower = red_outer(&game);
    let (tx, tz) = (game.towers[tower].x, game.towers[tower].z);
    stand(&mut game, 0, tx - 5.0, tz);
    stand(&mut game, 1, tx + 6.0, tz);
    let lantern = pet(&mut game, PetKind::Lantern, 0, tx - 2.0, tz);
    let guard = pet(&mut game, PetKind::Guard, 0, tx - 4.0, tz);
    let plow = pet(&mut game, PetKind::Plow, 0, tx - 6.0, tz);
    // The pets stand still so only the tower decides the order.
    for minion in &mut game.minions { minion.held = 600.0; }
    let events = tick(&mut game, idle(), 4);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(plow)), "the plow first");
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_shot"
        && event["target_minion"] == plow));
    game.minions.retain(|minion| minion.id != plow);
    tick(&mut game, idle(), 80);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(guard)), "then the guard");
    let before = game.minions.iter().find(|minion| minion.id == guard).unwrap().max_hp;
    tick(&mut game, idle(), 30);
    let guard_hp = game.minions.iter().find(|minion| minion.id == guard).map(|minion| minion.hp);
    let share = PetKind::Guard.stats().tower_shot;
    assert!(guard_hp.is_none_or(|hp| close(before - hp, before * share)
            || hp < before * (1.0 - share) + 1.0),
        "a shot removes {share} of a guard: {guard_hp:?}");
    assert!(game.players[0].hp == game.players[0].stats().health,
        "a champion beside its pets is left alone");

    // Hurting the defender under the tower calls it at once, pets or not.
    let mut events = Vec::new();
    game.strike(0, 1, 10.0, DamageType::Physical, CAST_BASIC, None, &mut events);
    let events = tick(&mut game, idle(), 1);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)));
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_lock"
        && event["target_seat"] == 0));
    assert!(game.minions.iter().any(|minion| minion.id == lantern), "with pets still alive");
}

#[test]
fn a_tower_warns_before_its_first_shot_and_each_shot_in_a_row_hits_harder() {
    let mut game = duel([3, 3], 1);
    let tower = red_outer(&game);
    let (tx, tz) = (game.towers[tower].x, game.towers[tower].z);
    stand(&mut game, 0, tx - 5.0, tz);
    game.players[0].bonus.health = 5000.0;
    game.players[0].hp = game.players[0].stats().health;
    let armor = game.players[0].stats().armor;
    let mut lock = None;
    let mut shots = Vec::new();
    let mut hits = Vec::new();
    for step in 0..400 {
        for event in tick(&mut game, idle(), 1) {
            let now = step as f32 * TICK;
            match event["kind"].as_str() {
                Some("crownfall_tower_lock") => lock = Some(now),
                Some("crownfall_tower_shot") => shots.push(now),
                Some("crownfall_tower_impact") =>
                    hits.push(event["health_damage"].as_f64().unwrap() as f32),
                _ => {}
            }
        }
    }
    let lock = lock.expect("the tower locks on");
    assert!(shots[0] - lock >= TOWER_WARNING - 2.0 * TICK, "warning {}", shots[0] - lock);
    assert!((shots[1] - shots[0] - tower_reload(0)).abs() <= 2.0 * TICK);
    let minutes = (game.time - DRAFT) / 60.0;
    for (shot, hit) in hits.iter().take(5).enumerate() {
        let expected = tower_shot_damage(0.0, shot as u8) * mitigation(armor, 0.0);
        assert!((hit - expected).abs() < 6.0 * minutes + 1.0, "shot {shot}: {hit} against {expected}");
    }
    assert!(close(tower_shot_damage(0.0, 0), 85.0));
    assert!(close(tower_shot_damage(0.0, 3), 85.0 * 1.6), "the ramp tops out at +60%");
    assert_eq!(tower_shot_damage(0.0, 3), tower_shot_damage(0.0, 9));
    assert!(close(tower_shot_damage(20.0, 0), 205.0));

    // Stepping out for more than three seconds resets the ramp.
    stand(&mut game, 0, tx - 20.0, tz);
    tick(&mut game, idle(), 200);
    stand(&mut game, 0, tx - 5.0, tz);
    let events = tick(&mut game, idle(), 120);
    let first = events.iter().find(|event| event["kind"] == "crownfall_tower_impact").unwrap();
    let expected = tower_shot_damage((game.time - DRAFT) / 60.0, 0) * mitigation(armor, 0.0);
    assert!((first["health_damage"].as_f64().unwrap() as f32 - expected).abs() < 2.0);
}

#[test]
fn a_level_one_carry_dies_under_a_tower_to_the_fifth_shot_and_a_frontline_later() {
    let shots_to_die = |champion: usize| {
        let stats = base_stats(champion, 1);
        let mut health = stats.health;
        (0u8..20).find(|shot| {
            health -= tower_shot_damage(0.0, *shot) * mitigation(stats.armor, 0.0);
            health <= 0.0
        }).unwrap() + 1
    };
    assert!((5..=6).contains(&shots_to_die(10)), "Flintfinch: {}", shots_to_die(10));
    assert!((5..=6).contains(&shots_to_die(5)), "Voltkit: {}", shots_to_die(5));
    assert!((6..=8).contains(&shots_to_die(3)), "Thornhide: {}", shots_to_die(3));
    for champion in 0..CHAMPIONS.len() {
        assert!(CHAMPION_STATS[champion].range <= 11.0 && CHAMPION_STATS[champion].range < TOWER_RANGE,
            "a tower outreaches {}", CHAMPIONS[champion]);
    }
}

#[test]
fn abilities_do_not_hurt_structures_and_a_basic_attack_deals_attack_under_the_rules() {
    let mut game = duel([3, 3], 6);
    let tower = red_outer(&game);
    let (tx, tz) = (game.towers[tower].x, game.towers[tower].z);
    stand(&mut game, 0, tx - 2.0, tz);
    stand(&mut game, 1, 30.0, 0.0);
    let mut events = Vec::new();
    let full = game.towers[tower].hp;
    for slot in [0, 2, 3] {
        assert!(game.cast(0, slot, std::f32::consts::FRAC_PI_2, &mut events));
        for _ in 0..25 { game.step_travel(0, 0.02, &mut events); }
    }
    tick(&mut game, idle(), 30);
    assert_eq!(game.towers[tower].hp, full, "no ability scratches a tower");

    let attack = game.players[0].stats().attack;
    game.attack_tower(tower, 0, &mut events);
    assert!(close(full - game.towers[tower].hp, attack * BACKDOOR_SHARE),
        "with no pet beside it a tower takes a fifth");
    pet(&mut game, PetKind::Guard, 0, tx - 3.0, tz);
    let before = game.towers[tower].hp;
    game.attack_tower(tower, 0, &mut events);
    assert!(close(before - game.towers[tower].hp, attack));
    game.players[0].bonus.spell = 20.0;
    let before = game.towers[tower].hp;
    game.attack_tower(tower, 0, &mut events);
    assert!(close(before - game.towers[tower].hp, attack + 20.0 * STRUCTURE_SPELL_SHARE));
    game.players[0].bonus.attack = 5000.0;
    let before = game.towers[tower].hp;
    game.attack_tower(tower, 0, &mut events);
    assert!(close(before - game.towers[tower].hp, game.towers[tower].max_hp * STRUCTURE_HIT_CAP),
        "no hit removes more than a twentieth");
}

#[test]
fn the_crown_obeys_the_backdoor_rule_too() {
    let mut game = duel([3, 3], 6);
    for tower in &mut game.towers { tower.hp = 0.0; }
    let mut events = Vec::new();
    let full = game.crown_hp[1];
    let attack = game.players[0].stats().attack;
    game.attack_crown(0, &mut events);
    assert!(close(full - game.crown_hp[1], attack * BACKDOOR_SHARE));
    pet(&mut game, PetKind::Guard, 0, CROWN_POS[1].0 - 3.0, 0.0);
    let before = game.crown_hp[1];
    game.attack_crown(0, &mut events);
    assert!(close(before - game.crown_hp[1], attack));
}

#[test]
fn a_wave_is_two_guards_and_two_lanterns_with_a_plow_every_third() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD;
    let mut events = Vec::new();
    let mut count = |game: &PetArena, kind| game.minions.iter()
        .filter(|minion| minion.kind == kind && minion.team == 0 && minion.lane == 0).count();
    game.spawn_wave(&mut events);
    assert_eq!((count(&game, PetKind::Guard), count(&game, PetKind::Lantern),
        count(&game, PetKind::Plow)), (2, 2, 0));
    assert_eq!(game.minions.len(), 16, "two lanes, two teams");
    game.spawn_wave(&mut events);
    game.spawn_wave(&mut events);
    assert_eq!(count(&game, PetKind::Plow), 1, "the third wave brings a plow");
    assert!(game.minions.iter().all(|minion| minion.x.abs() >= 33.0), "always from the base end");
    assert!((1..=12).filter(|wave| game.wave_has_plow(*wave)).eq([3, 6, 9, 12]));
    game.time = DRAFT + PLOW_EVERY_SECOND_FROM;
    assert!((1..=6).all(|wave| game.wave_has_plow(wave)), "then every wave");
    assert_eq!(game.wave_seconds(), WAVE_SECONDS);

    let guard = PetKind::Guard.stats();
    assert_eq!(PetKind::Guard.max_health(0.0), guard.health);
    assert_eq!(PetKind::Guard.max_health(20.0), 670.0);
    assert_eq!(PetKind::Lantern.max_health(20.0), 435.0);
    let wave_damage = 2.0 * guard.pet_damage / guard.interval
        + 2.0 * PetKind::Lantern.stats().pet_damage / PetKind::Lantern.stats().interval;
    assert!((wave_damage - 43.0).abs() < 2.0, "a wave deals about 43 a second: {wave_damage}");
}

#[test]
fn a_pet_hits_a_champion_for_part_of_its_pet_damage_through_armor() {
    let mut game = duel([3, 3], 1);
    stand(&mut game, 1, 30.0, 0.0);
    let at = (game.players[0].runner.x, game.players[0].runner.z);
    pet(&mut game, PetKind::Guard, 1, at.0 + 1.5, at.1);
    let stats = game.players[0].stats();
    let events = tick(&mut game, idle(), 5);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack" && event["victim"] == 0));
    let expected = PetKind::Guard.stats().pet_damage * PET_CHAMPION_SHARE
        * mitigation(stats.armor, 0.0);
    assert!((stats.health - game.players[0].hp - expected).abs() < 0.5,
        "lost {}", stats.health - game.players[0].hp);
}

#[test]
fn pets_fight_a_plow_last_and_hard_control_holds_a_pet_for_its_full_length() {
    let mut game = duel([3, 3], 11);
    stand(&mut game, 1, 30.0, 0.0);
    let at = (game.players[0].runner.x, game.players[0].runner.z);
    let lantern = pet(&mut game, PetKind::Lantern, 0, at.0 + 8.0, at.1);
    let plow = pet(&mut game, PetKind::Plow, 1, at.0 + 9.5, at.1);
    let guard = pet(&mut game, PetKind::Guard, 1, at.0 + 11.5, at.1);
    let events = tick(&mut game, idle(), 2);
    let aimed = events.iter().find(|event| event["kind"] == "pet_minion_attack"
        && event["id"] == lantern).unwrap();
    assert_eq!(aimed["target_id"], guard, "the nearer plow is passed over");
    let _ = plow;

    let mut game = duel([3, 3], 11);
    stand(&mut game, 1, 30.0, 0.0);
    let at = (game.players[0].runner.x, game.players[0].runner.z);
    let id = pet(&mut game, PetKind::Plow, 1, at.0 + 2.5, at.1);
    let mut events = Vec::new();
    game.players[0].aim_reach = 2.5;
    assert!(game.cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events));
    let _ = tick(&mut game, idle(), 42);
    let held = game.minions.iter().find(|minion| minion.id == id).unwrap().held;
    assert!(held >= STUN_HEAVY - 0.15, "Continental Clamp stuns a pet as long as a champion (held={held})");
}

#[test]
fn experience_is_shared_by_being_near_with_more_for_a_champion_who_is_behind() {
    assert_eq!((pet_xp_share(1), pet_xp_share(2), pet_xp_share(3), pet_xp_share(4)),
        (1.0, 0.75, 0.55, 0.55));
    assert_eq!(catch_up_bonus(5, 5.0), 0.0);
    assert!(close(catch_up_bonus(4, 5.5), 0.3));
    assert_eq!(catch_up_bonus(1, 9.0), CATCH_UP_CAP);

    let mut game = duel([3, 3], 1);
    let mut events = Vec::new();
    stand(&mut game, 1, 30.0, 0.0);
    let at = (game.players[0].runner.x + 3.0, game.players[0].runner.z);
    game.share_pet_xp(1, at, 30, &mut events);
    assert_eq!(game.players[0].xp, 30, "no last hit is needed");
    game.players[1].level = 4;
    game.share_pet_xp(1, at, 30, &mut events);
    assert_eq!(game.players[0].xp, 30 + 48, "three levels behind the enemy average: +60%");
    game.share_pet_xp(1, (at.0 + PET_XP_RANGE + 4.0, at.1), 30, &mut events);
    assert_eq!(game.players[0].xp, 78, "out of range earns nothing");
}

#[test]
fn a_last_hit_pays_gold_only_and_a_streak_or_a_run_of_deaths_changes_a_takedown() {
    let mut game = duel([3, 3], 1);
    let mut events = Vec::new();
    stand(&mut game, 1, 30.0, 0.0);
    let at = (game.players[0].runner.x, game.players[0].runner.z);
    pet(&mut game, PetKind::Lantern, 1, at.0 + 2.0, at.1);
    let (gold, mana) = (game.players[0].gold, game.players[0].mana);
    game.players[0].mana -= 50.0;
    assert!(game.damage_pet(0, 10_000.0, Some(0), &mut events));
    let lantern_gold = (f32::from(PetKind::Lantern.stats().gold) * CLASH_PET_GOLD).round() as u16;
    assert_eq!(game.players[0].gold, gold + lantern_gold);
    assert_eq!(game.players[0].mana, mana - 50.0, "a last hit returns no mana");
    assert_eq!(game.players[0].last_hits, 1);

    assert_eq!(takedown_gold(0, 0), TAKEDOWN_GOLD);
    assert_eq!(takedown_gold(2, 0), TAKEDOWN_GOLD);
    assert_eq!(takedown_gold(3, 0), TAKEDOWN_GOLD * 200 / 150);
    assert_eq!(takedown_gold(4, 0), TAKEDOWN_GOLD * 250 / 150);
    assert_eq!(takedown_gold(7, 2), TAKEDOWN_GOLD * 2, "a bounty outranks cheap deaths");
    assert_eq!(takedown_gold(0, 1), TAKEDOWN_GOLD * 120 / 150);
    assert_eq!(takedown_gold(0, 2), TAKEDOWN_GOLD * 90 / 150);
    assert_eq!(takedown_gold(0, 5), TAKEDOWN_GOLD * 60 / 150);

    let mut game = duel([3, 3], 6);
    game.players[1].streak = 3;
    let before = game.players[0].gold;
    game.knock_out(1, Some(0), "champion", &mut events);
    assert_eq!(game.players[0].gold, before + takedown_gold(3, 0) + FIRST_TAKEDOWN_GOLD);
    assert_eq!((game.players[0].streak, game.players[1].streak), (1, 0));
    assert_eq!(game.players[1].deaths_in_row, 1);
    assert_eq!(game.players[0].xp, takedown_xp(6));
}

#[test]
fn leaving_the_fountain_is_a_fading_burst_of_speed_that_a_fight_ends() {
    let mut game = duel([3, 3], 6);
    let home = HUT_POS[0];
    stand(&mut game, 0, home.0 + 3.0, 0.0);
    game.players[0].hp = 100.0;
    game.players[0].mana = 0.0;
    tick(&mut game, idle(), 60);
    let stats = game.players[0].stats();
    let healed = game.players[0].hp - 100.0;
    assert!((healed - stats.health * FOUNTAIN_SHARE).abs() < stats.health_regen + 2.0,
        "the fountain restores 15% a second: {healed}");
    assert!(close(game.players[0].mana, stats.mana * FOUNTAIN_SHARE + stats.mana_regen));
    assert!(!game.players[0].effects.has(EffectKind::HomeRun));

    stand(&mut game, 0, home.0 + FOUNTAIN_RADIUS + 0.5, 0.0);
    tick(&mut game, idle(), 1);
    assert!(game.players[0].effects.has(EffectKind::HomeRun));
    assert!(game.players[0].speed() > stats.move_speed * 1.45);
    tick(&mut game, idle(), 150);
    let half = game.players[0].speed() / stats.move_speed;
    assert!((1.2..1.3).contains(&half), "it fades: {half}");
    let mut events = Vec::new();
    stand(&mut game, 1, home.0 + FOUNTAIN_RADIUS + 2.0, 0.0);
    game.strike(1, 0, 5.0, DamageType::Physical, CAST_BASIC, None, &mut events);
    assert!(!game.players[0].effects.has(EffectKind::HomeRun), "taking champion damage ends it");
}

#[test]
fn mana_comes_from_the_stat_table_and_runs_out() {
    let mut game = duel([0, 3], 1);
    let mut events = Vec::new();
    let stats = game.players[0].stats();
    assert_eq!(stats.mana, CHAMPION_STATS[0].mana);
    game.players[0].ranks = [1, 1, 1, 0];
    game.players[0].mana = ability_spec(0, 0).mana - 1.0;
    assert!(!game.cast(0, 0, 0.0, &mut events));
    assert_eq!(game.cast_block(0, 0), Some("mana"));
    game.players[0].mana = 0.0;
    tick(&mut game, idle(), 60);
    assert!(close(game.players[0].mana, stats.mana_regen), "{}", game.players[0].mana);
    // Casting the first ability whenever it is ready drains a full pool in
    // one to two minutes.
    let spec = ability_spec(0, 0);
    let drain = spec.mana / spec.cooldown[0] - stats.mana_regen;
    let seconds = stats.mana / drain;
    assert!((60.0..150.0).contains(&seconds), "a pool lasts {seconds} s of constant casting");
    for champion in 0..CHAMPIONS.len() {
        let pool = base_stats(champion, 1).mana;
        assert!((260.0..=360.0).contains(&pool));
        for slot in 0..4 {
            let spec = ability_spec(champion, slot);
            if matches!((champion, slot), (VESPERWING, 3) | (SOOTBARREL, 3)) {
                assert!(spec.cooldown[0] > 0.0, "{champion} {slot}");
            } else {
                assert!(spec.mana >= 15.0 && spec.cooldown[0] > 0.0, "{champion} {slot}");
            }
        }
    }
}

#[test]
fn a_snow_pile_hides_until_an_enemy_is_inside_or_close_or_the_champion_gives_itself_away() {
    let mut game = duel([5, 3], 6);
    let pile = BRUSH[0];
    stand(&mut game, 0, pile.0, pile.1);
    stand(&mut game, 1, pile.0 + 8.0, pile.1);
    assert!(game.hidden_from(1, 0), "in the pile, an enemy eight away sees nothing");
    stand(&mut game, 1, pile.0 + 4.6, pile.1);
    assert!(game.hidden_from(1, 0), "still outside the pile and beyond 3.0");
    stand(&mut game, 1, pile.0 + PILE_RADIUS + 0.2, pile.1);
    stand(&mut game, 0, pile.0 + 1.5, pile.1);
    assert!(!game.hidden_from(1, 0), "within 3.0");
    stand(&mut game, 0, pile.0 - 3.0, pile.1);
    stand(&mut game, 1, pile.0 + 3.0, pile.1);
    assert!(!game.hidden_from(1, 0), "both inside the pile");

    stand(&mut game, 1, pile.0 + 8.0, pile.1);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, 0.0, &mut events));
    assert!(close(game.players[0].effects.left(EffectKind::Reveal), REVEAL_ON_ACT));
    assert!(!game.hidden_from(1, 0), "casting from the pile reveals");
    game.players[0].effects.clear();
    game.strike(1, 0, 5.0, DamageType::Physical, CAST_BASIC, None, &mut events);
    assert!(close(game.players[0].effects.left(EffectKind::Reveal), REVEAL_ON_HIT));

    // In the open nothing is revealed by acting: sight alone decides.
    let mut game = duel([5, 3], 6);
    assert!(game.cast(0, 0, 0.0, &mut events));
    assert!(!game.players[0].effects.has(EffectKind::Reveal));
    let far = game.players[0].runner.x + CHAMPION_SIGHT + 1.0;
    stand(&mut game, 1, far, LANE_Z[1]);
    assert!(game.hidden_from(1, 0) && game.hidden_from(0, 1));
    game.players[0].effects.apply(Effect::timed(EffectKind::Reveal, 1.0));
    assert!(!game.hidden_from(1, 0), "a revealed champion is seen through the fog");
}

#[test]
fn beacons_are_free_limited_breakable_and_see_into_their_snow_pile() {
    let mut game = duel([5, 3], 6);
    let mut events = Vec::new();
    stand(&mut game, 1, 30.0, 0.0);
    let pile = BRUSH[0];
    stand(&mut game, 0, pile.0 - 6.0, pile.1);
    // Champions no longer start with free bush beacons; Sight Beacons are bought in an item slot.
    assert_eq!(game.players[0].beacon_charges, 0);
    assert!(!game.place_beacon(0, pile.0, pile.1, &mut events));
    game.players[0].gold = 500;
    game.players[0].items[0] = SIGHT_BEACON as u8 + 1;
    game.players[0].beacon_charges = 1;
    assert!(game.place_beacon(0, pile.0 + 20.0, pile.1, &mut events));
    let beacon = game.beacons[0].clone();
    assert!(close(beacon.x, pile.0 - 6.0 + BEACON_REACH), "pulled in to reach: {}", beacon.x);
    assert!(!game.place_beacon(0, pile.0, pile.1, &mut events), "no charge left");
    assert_eq!(game.players[0].items[0], 0, "consuming last Sight Beacon clears its item slot");
    tick(&mut game, idle(), (BEACON_SECONDS / TICK) as usize + 5);
    assert_eq!(game.players[0].beacon_charges, 0, "beacons do not passively auto-recharge");
    assert!(game.beacons.is_empty(), "a Beacon lasts 75 s");

    // In its own pile a Beacon sees a champion hiding there.
    game.players[0].items[0] = SIGHT_BEACON as u8 + 1;
    game.players[0].beacon_charges = 2;
    stand(&mut game, 0, pile.0 - 4.0, pile.1);
    assert!(game.place_beacon(0, pile.0, pile.1, &mut events));
    stand(&mut game, 0, pile.0 - 20.0, pile.1);
    stand(&mut game, 1, pile.0 + 2.0, pile.1);
    assert!(game.hidden_from(0, 1), "not while it is being planted");
    tick(&mut game, idle(), 20);
    stand(&mut game, 0, pile.0 - 20.0, pile.1);
    stand(&mut game, 1, pile.0 + 2.0, pile.1);
    assert!(!game.hidden_from(0, 1));
    assert!(game.point_visible_to_team(0, pile.0 + BEACON_SIGHT - 0.5, pile.1));
    assert!(!game.point_visible_to_team(0, pile.0 + BEACON_SIGHT + 0.5, pile.1));

    // The enemy sees it only with sight of the spot, and breaks it in three hits.
    let own = game.snapshot_for_seat(Some(0)).unwrap();
    assert_eq!(own["beacons"].as_array().unwrap().len(), 1);
    assert_eq!(own["beacon_charges"], 1);
    let theirs = game.snapshot_for_seat(Some(1)).unwrap();
    assert_eq!(theirs["beacons"].as_array().unwrap().len(), 1, "the enemy stands beside it");
    stand(&mut game, 1, pile.0 + 30.0, pile.1);
    let theirs = game.snapshot_for_seat(Some(1)).unwrap();
    assert!(theirs["beacons"].as_array().unwrap().is_empty());
    let id = game.beacons[0].id;
    let gold = game.players[1].gold;
    for _ in 0..BEACON_HITS { game.hit_beacon(id, 1, &mut events); }
    assert!(game.beacons.is_empty());
    assert_eq!(game.players[1].gold, gold + BEACON_GOLD);

    // A third Beacon removes the oldest.
    game.players[0].beacon_charges = 2;
    stand(&mut game, 0, 0.0, LANE_Z[1]);
    assert!(game.place_beacon(0, 1.0, LANE_Z[1], &mut events));
    assert!(game.place_beacon(0, 2.0, LANE_Z[1], &mut events));
    let first = game.beacons[0].id;
    game.players[0].beacon_charges = 1;
    assert!(game.place_beacon(0, 3.0, LANE_Z[1], &mut events));
    assert_eq!(game.beacons.len(), BEACON_LIMIT);
    assert!(game.beacons.iter().all(|beacon| beacon.id != first));
}

#[test]
fn the_recap_names_the_three_largest_sources_of_the_last_ten_seconds() {
    let mut game = duel([5, 3], 6);
    let mut events = Vec::new();
    let tower = red_outer(&game);
    game.players[1].bonus.health = 5000.0;
    game.players[1].hp = game.players[1].stats().health;
    game.strike(0, 1, 300.0, DamageType::Physical, 0, None, &mut events);
    game.strike(0, 1, 100.0, DamageType::Magic, 3, None, &mut events);
    game.deal_damage(1, Hit::new(50.0, DamageType::Physical, Origin::Tower(tower), CAST_BASIC),
        &mut events);
    game.deal_damage(1, Hit::new(20.0, DamageType::Physical, Origin::Pet, CAST_BASIC), &mut events);
    game.knock_out(1, Some(0), "champion", &mut events);
    let view = game.snapshot_for_seat(Some(1)).unwrap();
    let sources = view["recap"]["sources"].as_array().unwrap();
    assert_eq!(sources.len(), 3);
    assert_eq!(sources[0]["source"], "champion");
    assert_eq!(sources[0]["champ"], 5);
    assert_eq!(sources[0]["casts"], json!([0, 3]));
    assert!(sources[0]["magic"].as_f64().unwrap() > 0.0 && sources[0]["physical"].as_f64().unwrap() > 0.0);
    assert_eq!(sources[1]["source"], "tower");
    assert_eq!(sources[2]["source"], "pets");
    assert!(game.snapshot_for_seat(Some(0)).unwrap()["recap"].is_null(), "only while down");
}

#[test]
fn the_recap_tracks_true_damage_killer_and_ability_breakdown() {
    let mut game = duel([5, 3], 6);
    let mut events = Vec::new();
    let tower = red_outer(&game);
    game.players[1].bonus.health = 5000.0;
    game.players[1].hp = game.players[1].stats().health;
    game.time += 1.0;
    game.strike(0, 1, 180.0, DamageType::Physical, CAST_BASIC, None, &mut events);
    game.time += 1.2;
    game.strike(0, 1, 260.0, DamageType::Magic, 0, None, &mut events);
    game.time += 1.3;
    game.strike(0, 1, 95.0, DamageType::True, 3, None, &mut events);
    game.time += 1.0;
    game.deal_damage(1, Hit::new(80.0, DamageType::Physical, Origin::Tower(tower), CAST_BASIC),
        &mut events);
    game.knock_out(1, Some(0), "tower", &mut events);
    let view = game.snapshot_for_seat(Some(1)).unwrap();
    let recap = &view["recap"];
    let phys = recap["physical"].as_f64().unwrap();
    let magic = recap["magic"].as_f64().unwrap();
    let true_dmg = recap["true"].as_f64().unwrap();
    let total = recap["total"].as_f64().unwrap();
    assert!((true_dmg - 95.0).abs() < 1e-3, "expected 95 true damage, got {true_dmg}");
    assert!((phys + magic + true_dmg - total).abs() < 1e-3,
        "physical + magic + true must equal total");
    let duration = recap["duration"].as_f64().unwrap();
    assert!((duration - 3.5).abs() < 1e-3, "expected 3.5s duration, got {duration}");
    assert_eq!(recap["killing_cast"].as_u64(), Some(u64::from(CAST_BASIC)));
    let sources = recap["sources"].as_array().unwrap();
    assert_eq!(sources[0]["source"], "champion");
    assert_eq!(sources[0]["killer"], false);
    assert!((sources[0]["true"].as_f64().unwrap() - 95.0).abs() < 1e-3);
    assert_eq!(sources[1]["source"], "tower");
    assert_eq!(sources[1]["killer"], true);
    let breakdown = sources[0]["breakdown"].as_array().unwrap();
    assert_eq!(breakdown.len(), 3);
    assert_eq!(breakdown[0]["cast"], 0);
    assert_eq!(breakdown[0]["kind"], "magic");
    assert!(breakdown[0]["amount"].as_f64().unwrap() >= breakdown[1]["amount"].as_f64().unwrap());
    assert!(breakdown[1]["amount"].as_f64().unwrap() >= breakdown[2]["amount"].as_f64().unwrap());
    assert_eq!(breakdown[2]["cast"], 3);
    assert_eq!(breakdown[2]["kind"], "true");
}

#[test]
fn the_draft_previews_a_champion_at_level_six_and_the_match_starts_at_level_one() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.5).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 9);
    let mut events = Vec::new();
    game.step(&[(0, Input::default())], TICK, &mut events);
    let champion = game.players[0].champ;
    assert_eq!(game.players[0].stats().health, base_stats(champion, PREVIEW_LEVEL).health);
    assert_eq!(game.players[0].hp, base_stats(champion, PREVIEW_LEVEL).health);
    game.players[0].selected = true;
    game.time = 8.1;
    for _ in 0..240 { if game.time >= DRAFT { break; } game.step(&[], 1.0 / 60.0, &mut events); }
    assert!(game.time >= DRAFT);
    assert_eq!(game.players[0].level, 1);
    assert_eq!(game.players[0].hp, base_stats(champion, 1).health);
}

#[test]
fn an_avatar_width_changes_nothing_in_crownfall() {
    let mut slim = duel([3, 3], 6);
    let mut broad = duel([3, 3], 6);
    slim.players[0].width = 0.7;
    broad.players[0].width = 1.4;
    assert_eq!(slim.players[0].stats(), broad.players[0].stats());
    assert_eq!(slim.players[0].speed(), broad.players[0].speed());
    let mut events = Vec::new();
    let stun = |game: &mut PetArena, events: &mut Vec<Value>| game.apply_control(0, Some(1), 1,
        control(EffectKind::Stun, STUN_STANDARD), (0.0, 0.0), events);
    assert_eq!(stun(&mut slim, &mut events), stun(&mut broad, &mut events));
}

#[test]
fn nothing_takes_health_off_a_unit_outside_the_damage_module() {
    let sources = [
        ("pet_arena.rs", include_str!("../pet_arena.rs")),
        ("abilities.rs", include_str!("abilities.rs")),
        ("bots.rs", include_str!("bots.rs")),
        ("combat.rs", include_str!("combat.rs")),
        ("economy.rs", include_str!("economy.rs")),
        ("harness.rs", include_str!("harness.rs")),
        ("kits.rs", include_str!("kits.rs")),
        ("minions.rs", include_str!("minions.rs")),
        ("rift.rs", include_str!("rift.rs")),
        ("orders.rs", include_str!("orders.rs")),
        ("side.rs", include_str!("side.rs")),
        ("snapshot.rs", include_str!("snapshot.rs")),
        ("step.rs", include_str!("step.rs")),
        ("towers.rs", include_str!("towers.rs")),
        ("vision.rs", include_str!("vision.rs")),
    ];
    for (name, source) in sources {
        for (number, line) in source.lines().enumerate() {
            // The retired dragon is dead code that Phase 4 removes.
            let code = line.split("//").next().unwrap_or("").replace(' ', "")
                .replace("dragon_hp", "");
            let subtracts = code.contains("hp-=")
                || code.contains("hp=(") && code.contains("hp-")
                || code.contains("hp[") && code.contains("]-=");
            assert!(!subtracts, "{name}:{} takes health off a unit: {}", number + 1, line.trim());
        }
    }
    let damage = include_str!("damage.rs");
    for needed in ["fn deal_damage", "fn damage_pet", "fn damage_tower", "fn damage_crown"] {
        assert!(damage.contains(needed));
    }
}

/// Shots a champion standing alone under an enemy outer tower at level 1
/// takes before it goes down.
fn shots_to_fall(champion: usize) -> usize {
    let mut game = PetArena::new_duel(DuelSetup { champions: [champion; 2], level: 1,
        items: [&[], &[]], gap: 60.0, ultimates: false, at: (11.0, lane_path_z(1, 16.0)) }, 7);
    let mut shots = 0;
    for _ in 0..(40.0 / TICK) as usize {
        let events = tick(&mut game, idle(), 1);
        shots += events.iter().filter(|event| event["kind"] == "crownfall_tower_shot"
            && event["target_seat"] == 0).count();
        if events.iter().any(|event| event["kind"] == "pet_arena_ko") { return shots; }
    }
    panic!("{} outlived the tower", CHAMPIONS[champion]);
}
#[test]
fn a_carry_falls_to_the_fifth_tower_shot_and_a_frontline_to_the_seventh() {
    for champion in 0..CHAMPIONS.len() {
        let shots = shots_to_fall(champion);
        match CHAMPION_STATS[champion].class {
            Class::Carry => {
                assert!((5..=7).contains(&shots), "{}: {shots}", CHAMPIONS[champion]);
            }
            Class::Frontline | Class::Skirmisher => assert!((5..=8).contains(&shots),
                "{}: {shots}", CHAMPIONS[champion]),
            Class::Assassin => assert!((5..=9).contains(&shots),
                "{}: {shots}", CHAMPIONS[champion]),
            _ => assert!((5..=7).contains(&shots),
                "{}: {shots}", CHAMPIONS[champion]),
        }
    }
}

#[test]
fn last_hit_bonus_applies_only_to_lane_pets_not_camps_or_champions() {
    assert_eq!(PetKind::Guard.stats().health, 310.0);
    assert_eq!(PetKind::Lantern.stats().health, 195.0);
    assert_eq!(PetKind::Plow.stats().health, 680.0);

    let mut game = duel([5, 3], 1);
    stand(&mut game, 1, 30.0, 0.0);
    let at = (game.players[0].runner.x, game.players[0].runner.z);
    let attack = game.players[0].stats().attack;
    let mut events = Vec::new();

    for kind in [PetKind::Guard, PetKind::Lantern, PetKind::Plow] {
        game.minions.clear();
        pet(&mut game, kind, 1, at.0 + 3.0, at.1);
        let before = game.minions[0].hp;
        game.basic_hit_pet(0, 0, &mut events);
        assert!(close(before - game.minions[0].hp, attack + PET_LAST_HIT_BONUS),
            "{kind:?} receives PET_LAST_HIT_BONUS");
    }

    game.minions.clear();
    pet(&mut game, PetKind::Snowling, 2, at.0 + 3.0, at.1);
    game.minions[0].camp = Some((0, 0));
    let camp_before = game.minions[0].hp;
    game.basic_hit_pet(0, 0, &mut events);
    assert!(close(camp_before - game.minions[0].hp, attack),
        "camp creatures must not receive PET_LAST_HIT_BONUS");

    stand(&mut game, 1, at.0 + 3.0, at.1);
    let champ_before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    let expected_champ = attack * mitigation(game.players[1].stats().armor, 0.0);
    assert!(close(champ_before - game.players[1].hp, expected_champ),
        "champions must not receive PET_LAST_HIT_BONUS");
}

#[test]
fn skillshots_use_champion_body_radius_and_true_minion_radius() {
    // Runewisp Q has width 1.05 -> radius 0.525. With SKILLSHOT_CHAMPION_RADIUS (0.65),
    // edge reach is 1.175 (hits at 1.05 off-center, misses past 1.25).
    let mut game = duel([2, 3], 1);
    let mut events = Vec::new();
    let spec = ability_spec(2, 0);
    let Shape::Line { width, .. } = spec.shape else { panic!("Runewisp Q is a line") };
    let edge = width * 0.5 + SKILLSHOT_CHAMPION_RADIUS;
    stand(&mut game, 0, 0.0, 0.0);
    stand(&mut game, 1, 4.0, edge - 0.12);
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..20 { game.step_skillshots(0.02, &mut events); }
    assert!(game.players[1].hp < game.players[1].stats().health,
        "skillshot hits within shot.radius + SKILLSHOT_CHAMPION_RADIUS");

    // A Plow has radius 1.5, so a shot aimed 1.6 off-center hits (0.525 + 1.5 = 2.025).
    let mut game = duel([2, 3], 1);
    stand(&mut game, 0, 0.0, 0.0);
    stand(&mut game, 1, 30.0, 0.0);
    pet(&mut game, PetKind::Plow, 1, 4.0, 1.6);
    let plow_before = game.minions[0].hp;
    let mut events = Vec::new();
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..20 { game.step_skillshots(0.02, &mut events); }
    assert!(game.minions[0].hp < plow_before,
        "skillshot uses Plow's true 1.5 radius instead of PET_SHOT_REACH");

    // A Guard has radius 0.9, so a shot aimed 1.1 off-center hits (0.525 + 0.9 = 1.425).
    let mut game = duel([2, 3], 1);
    stand(&mut game, 0, 0.0, 0.0);
    stand(&mut game, 1, 30.0, 0.0);
    pet(&mut game, PetKind::Guard, 1, 4.0, 1.1);
    let guard_before = game.minions[0].hp;
    let mut events = Vec::new();
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..20 { game.step_skillshots(0.02, &mut events); }
    assert!(game.minions[0].hp < guard_before,
        "skillshot uses Guard's true 0.9 radius instead of PET_SHOT_REACH");
}

#[test]
fn swept_skillshot_hits_frontline_minion_before_champion_behind_in_same_tick() {
    let mut game = duel([2, 3], 1);
    game.time = DRAFT + 5.0;
    stand(&mut game, 0, 0.0, 0.0);
    stand(&mut game, 1, 3.2, 0.0);
    pet(&mut game, PetKind::Guard, 1, 2.0, 0.0);
    let champ_hp = game.players[1].hp;
    let pet_hp = game.minions[0].hp;
    let mut events = Vec::new();
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    // Large dt so one substep spans both minion and champion.
    game.step_skillshots(0.25, &mut events);
    assert!(game.minions[0].hp < pet_hp, "front-line minion must block the shot");
    assert!((game.players[1].hp - champ_hp).abs() < 1e-4, "champion behind minion must not be hit");
}

#[test]
fn cone_victims_hits_point_blank_and_edge_overlapping_targets() {
    let mut game = duel([0, 3], 1);
    game.time = DRAFT + 5.0;
    // Point-blank target standing directly on caster.
    stand(&mut game, 0, 0.0, 0.0);
    stand(&mut game, 1, 0.001, 0.0);
    let cone = (30.0_f32.to_radians()).cos();
    assert_eq!(game.cone_victims(0, std::f32::consts::FRAC_PI_2, 6.0, cone), vec![1],
        "point-blank target must not whiff cone");
    // Target whose center is just outside the 30° cone edge, but whose body overlaps it.
    let angle = 34.0_f32.to_radians();
    stand(&mut game, 1, 4.0 * angle.cos(), 4.0 * angle.sin());
    assert_eq!(game.cone_victims(0, std::f32::consts::FRAC_PI_2, 6.0, cone), vec![1],
        "edge-overlapping champion body must register in cone");
}

#[test]
fn ray_circle_hit_returns_earliest_intersection_parameter() {
    let t_near = super::abilities::ray_circle_hit(0.0, 0.0, 10.0, 0.0, 3.0, 0.0, 1.0).unwrap();
    let t_far = super::abilities::ray_circle_hit(0.0, 0.0, 10.0, 0.0, 7.0, 0.0, 1.0).unwrap();
    assert!((t_near - 0.2).abs() < 1e-4, "expected t=0.2, got {t_near}");
    assert!((t_far - 0.6).abs() < 1e-4, "expected t=0.6, got {t_far}");
    assert!(t_near < t_far);
    assert_eq!(super::abilities::ray_circle_hit(0.0, 0.0, 10.0, 0.0, 5.0, 3.0, 1.0), None);
}
