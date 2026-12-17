use super::*;
use crate::bout::{ArenaCast, ArenaOrder};

/// Most rule tests are about one mechanic, so they start with every
/// ability already unlocked at rank one and no points waiting.
fn unlocked(mut game: PetArena) -> PetArena {
    for player in &mut game.players {
        player.ranks = [1; 4];
        player.points = 0;
    }
    game
}
fn arena(kind: usize, contestants: &[Contestant], seed: u64) -> PetArena {
    unlocked(PetArena::new(kind, contestants, seed))
}
fn short_arena(contestants: &[Contestant], seed: u64) -> PetArena {
    unlocked(PetArena::new_short(contestants, seed))
}
fn full_hp(game: &PetArena, index: usize) -> f32 {
    game.players[index].stats().health
}
fn full_mana(game: &PetArena, index: usize) -> f32 {
    game.players[index].stats().mana
}
const LANTERN_HP: f32 = PetKind::Lantern.stats().health;
const GUARD_HP: f32 = PetKind::Guard.stats().health;
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}
fn num(value: &Value) -> f32 {
    value.as_f64().unwrap() as f32
}
/// A hit of exactly `amount` from one champion on another: true damage, so
/// no defence stands between the number and the health lost.
fn hit(game: &mut PetArena, from: usize, to: usize, amount: f32, events: &mut Vec<Value>) -> Landed {
    game.strike(from, to, amount, DamageType::True, CAST_BASIC, None, events)
}
fn stun_for(seconds: f32) -> Option<Control> {
    Some(Control { kind: EffectKind::Stun, seconds, strength: 0.0 })
}
fn give(game: &mut PetArena, index: usize, kind: EffectKind, seconds: f32) {
    game.players[index].effects.apply(Effect::timed(kind, seconds));
}
fn give_shield(game: &mut PetArena, index: usize, amount: f32) {
    game.players[index].effects.apply(Effect::new(EffectKind::Shield, None, TAG_MAP, 30.0, amount));
}
/// What a tower shot takes off a champion after `shots` earlier ones in a row.
fn tower_hit(game: &PetArena, index: usize, shots: u8) -> f32 {
    tower_shot_damage((game.time - DRAFT) / 60.0, shots)
        * mitigation(game.players[index].stats().armor, 0.0)
}

fn land_tower_projectiles(game: &mut PetArena, events: &mut Vec<Value>) {
    for _ in 0..10 { game.step_tower_projectiles(0.1, events); }
}
/// Steps the towers through the warning before a first shot at a champion
/// and lands whatever was fired. Shorter than a reload, so one shot at most.
fn tower_fires(game: &mut PetArena, events: &mut Vec<Value>) {
    for _ in 0..(TOWER_WARNING / 0.01) as usize + 3 { game.step_towers(0.01, events); }
    land_tower_projectiles(game, events);
}

#[test]
fn balanced_step_order_gives_each_pair_equal_first_actions() {
    for count in [2, 6, 8] {
        for seed in [0, 3, 101] {
            for first in 0..count {
                for second in (first + 1)..count {
                    let mut first_before_second = 0;
                    for turn in 0..(2 * count as u64) {
                        let order = balanced_step_order(count, turn, seed);
                        let a = order.iter().position(|&index| index == first).unwrap();
                        let b = order.iter().position(|&index| index == second).unwrap();
                        first_before_second += usize::from(a < b);
                    }
                    assert_eq!(first_before_second, count);
                }
            }
        }
    }
}

#[test]
fn charged_hit_launches_a_pet_out_and_credits_the_attacker() {
    let mut game = arena(0, &[Contestant::person(0), Contestant::person(1)], 2);
    game.players[0].runner.x = 7.4;
    game.players[0].runner.z = 0.0;
    game.players[1].runner.x = 9.4;
    game.players[1].runner.z = 0.0;
    game.players[1].damage = 65.0;
    game.players[0].charging = true;
    game.players[0].charge = 1.4;
    let mut events = Vec::new();
    game.brawl_action(
        0,
        Input {
            yaw: std::f32::consts::FRAC_PI_2,
            ..Default::default()
        },
        1.0 / 60.0,
        &mut events,
    );
    assert!(game.players[1].damage > 100.0);
    for _ in 0..90 {
        game.step(&[], 1.0 / 60.0, &mut events);
    }
    assert_eq!(game.players[1].stocks, 2);
    assert_eq!(game.players[0].score, 1);
    assert!(events.iter().any(|event| event["kind"] == "pet_ring_ko"));
}
#[test]
fn remaining_stocks_beat_knockout_score_in_ringout() {
    let mut game = arena(0, &[Contestant::person(0), Contestant::person(1)], 4);
    game.players[0].score = 9;
    game.players[0].stocks = 0;
    game.players[1].score = 1;
    game.players[1].stocks = 1;
    game.finish();
    assert_eq!(game.placements().unwrap()[0], vec![1]);
}

#[test]
fn heavier_pets_resist_the_same_launch() {
    let mut light = arena(0, &[Contestant::person(0), Contestant::person(1)], 2);
    let mut heavy = arena(0, &[Contestant::person(0), Contestant::person(1)], 2);
    light.players[1].width = 0.7;
    heavy.players[1].width = 1.4;
    light.hit_brawl(0, 1, 20.0, std::f32::consts::FRAC_PI_2, &mut Vec::new());
    heavy.hit_brawl(0, 1, 20.0, std::f32::consts::FRAC_PI_2, &mut Vec::new());
    assert!(light.players[1].knock_x > heavy.players[1].knock_x);
    assert!(light.players[1].lock > heavy.players[1].lock);
}

#[test]
fn broad_pets_trade_speed_for_strike_force_and_reach() {
    let contestants = [Contestant::person(0), Contestant::person(1)];
    let mut small = arena(0, &contestants, 2);
    let mut broad = arena(0, &contestants, 2);
    small.players[0].width = 0.7;
    broad.players[0].width = 1.4;
    for game in [&mut small, &mut broad] {
        game.players[0].runner.x = 0.0;
        game.players[0].runner.z = 0.0;
        game.players[1].runner.x = 2.22;
        game.players[1].runner.z = 0.0;
    }
    let strike = Input {
        fire: true,
        yaw: std::f32::consts::FRAC_PI_2,
        ..Default::default()
    };
    small.brawl_action(0, strike, 1.0 / 60.0, &mut Vec::new());
    broad.brawl_action(0, strike, 1.0 / 60.0, &mut Vec::new());
    assert_eq!(small.players[1].damage, 0.0);
    assert!(broad.players[1].damage > 0.0);
    small.players[1].runner.x = 1.5;
    small.players[0].cooldown[0] = 0.0;
    small.brawl_action(0, strike, 1.0 / 60.0, &mut Vec::new());
    assert!(broad.players[1].knock_x > small.players[1].knock_x);
    assert!(
        BodyProfile::new(small.players[0].width).speed
            > BodyProfile::new(broad.players[0].width).speed
    );
}

#[test]
fn champion_is_chosen_before_full_power_teamfight() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
    ];
    let mut game = arena(1, &contestants, 2);
    assert!(!game.players[0].selected);
    let mut events = Vec::new();
    game.players[1].selected = true;
    for _ in 0..((DRAFT * 60.0) as usize + 1) {
        game.step(
            &[(
                0,
                Input {
                    yaw: 7.0,
                    pitch: 1.0,
                    ..Default::default()
                },
            )],
            1.0 / 60.0,
            &mut events,
        );
    }
    assert_eq!(game.players[0].champ, 7);
    assert!(game.players[0].selected);
    assert!(!game.snapshot()["draft"].as_bool().unwrap());
    game.players[0].runner.x = -1.0;
    game.players[0].runner.z = 0.0;
    game.players[1].runner.x = 1.0;
    game.players[1].runner.z = 0.0;
    game.players[1].selected = true;
    game.time = RIFT_UNLOCK;
    game.rift = Rift::new(false);
    // Sunhound's ultimate is Solar Frenzy, a buff on himself.
    assert!(game.cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events));
    assert!(game.players[0].kit.frenzy > 0.0);
    game.players[1].hp = 30.0;
    for tick in 0..20 {
        game.step(
            &[(
                0,
                Input {
                    yaw: std::f32::consts::FRAC_PI_2,
                    jump: tick == 0,
                    ..Default::default()
                },
            )],
            1.0 / 60.0,
            &mut events,
        );
    }
    assert_eq!(game.team_score[0], 1);
    assert!(game.players[1].respawn > 3.4);
    assert_eq!(game.players[0].score, 1);
}
#[test]
fn smaller_teams_can_pick_any_champion_but_full_teams_fill_positions() {
    let duel = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
    ];
    let mut small = arena(1, &duel, 2);
    small.step(
        &[(
            0,
            Input {
                yaw: 0.0, pitch: 1.0,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut Vec::new(),
    );
    assert!(small.players[0].selected);
    assert_eq!(small.players[0].champ, 0);
    assert_eq!(small.players[0].role, CHAMPION_ROLE[0]);

    let full = (0..8)
        .map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut large = arena(1, &full, 2);
    large.step(
        &[(
            0,
            Input {
                yaw: 4.0, pitch: 1.0,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut Vec::new(),
    );
    assert!(large.players[0].selected, "a person may take any champion in any position");
    assert_eq!((large.players[0].position, large.players[0].champ), (Some(0), 4));
    assert!(!champion_allowed(0, 4));
    assert_eq!(large.players[0].role, CHAMPION_ROLE[4]);
}
#[test]
fn an_unpicked_champion_cannot_fight_and_can_choose_after_the_clock() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.8).on_team(1),
    ];
    let mut game = arena(1, &contestants, 2);
    let mut events = Vec::new();
    for _ in 0..1201 {
        game.step(
            &[(
                0,
                Input {
                    yaw: -1.0,
                    ..Default::default()
                },
            )],
            1.0 / 60.0,
            &mut events,
        );
    }
    assert!(!game.players[0].selected);
    assert_eq!(game.players[0].action_n, 0);
    game.step(
        &[(
            0,
            Input {
                yaw: 7.0, pitch: 1.0,
                fire: true,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut events,
    );
    assert!(game.players[0].selected);
    assert_eq!(game.players[0].champ, 7);
}
#[test]
fn each_full_team_has_top_carry_support_and_roamer() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let game = arena(1, &contestants, 3);
    for team in 0..2 {
        assert!(
            game.players
                .iter()
                .filter(|p| p.team == team)
                .all(|p| CHAMPION_ROLE[p.champ] == p.role
                    && p.position.is_some_and(|pos| champion_allowed(pos, p.champ)))
        );
        let carry = game.players.iter().find(|p| p.team == team && p.position == Some(1)).unwrap();
        let support = game.players.iter().find(|p| p.team == team && p.position == Some(2)).unwrap();
        let roamer = game.players.iter().find(|p| p.team == team && p.position == Some(3)).unwrap();
        assert_eq!(carry.role, 1);
        assert!(champion_allowed(2, support.champ), "{}", CHAMPIONS[support.champ]);
        assert!(champion_allowed(3, roamer.champ), "{}", CHAMPIONS[roamer.champ]);
        let mut positions = game
            .players
            .iter()
            .filter(|p| p.team == team)
            .map(|p| p.position)
            .collect::<Vec<_>>();
        positions.sort_unstable();
        assert_eq!(positions, vec![Some(0), Some(1), Some(2), Some(3)]);
    }
}
#[test]
fn draft_players_can_practice_near_the_bot_then_start_in_their_lanes() {
    let contestants = (0..8)
        .map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 7);
    for player in &game.players {
        let spar = &game.spar[player.team as usize];
        assert!((player.runner.x-spar.x).hypot(player.runner.z-spar.z) < 4.0);
    }
    let lanes = game.players.iter().enumerate().map(|(index, player)|
        lane_spawn(index, game.players.len(), player, 1, game.seed))
        .collect::<Vec<_>>();
    for player in &mut game.players { player.selected = true; }
    game.time = 8.0;
    for _ in 0..240 { if game.time >= DRAFT { break; } game.step(&[], 1.0 / 60.0, &mut Vec::new()); }
    assert!(game.time >= DRAFT);
    for (player, (x, z)) in game.players.iter().zip(lanes) {
        assert!((player.runner.x-x).hypot(player.runner.z-z) < 0.01);
    }
}
#[test]
fn full_team_starts_in_lanes_and_every_seat_gains_the_same_xp() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 3);
    game.time = DRAFT - 0.01;
    game.step(&[], 0.02, &mut Vec::new());
    let team = game
        .players
        .iter()
        .filter(|p| p.team == 0)
        .collect::<Vec<_>>();
    assert!(team[0].runner.z < -15.0);
    assert!(team[1].runner.z > 15.0);
    assert!(team[2].runner.z > 15.0);
    assert!(team[3].runner.z.abs() < 1.0);
    for index in [0, 2, 4, 6] {
        game.gain_xp(index, 10, &mut Vec::new());
    }
    assert_eq!(game.players[0].xp, 10);
    assert_eq!(game.players[6].xp, 10, "the Roamer has camps, not a bonus");
    let snapshot = game.snapshot();
    assert_eq!(snapshot["players"][6]["position"], 3);
}
#[test]
fn brush_hides_from_enemies_until_they_approach_or_the_pet_fights() {
    let mut game = arena(
        1,
        &[
            Contestant::person(0).on_team(0),
            Contestant::person(1).on_team(1),
        ],
        3,
    );
    game.players[0].runner.x = BRUSH[0].0;
    game.players[0].runner.z = BRUSH[0].1;
    game.players[1].runner.x = 0.0;
    game.players[1].runner.z = 0.0;
    let hidden = game.snapshot_for(Some(1)).unwrap();
    assert_eq!(hidden["players"][0]["hidden"], true);
    assert!(hidden["players"][0]["pet_x"].is_null());
    assert!(hidden["players"][0]["tower_incoming_damage"].is_null());
    for field in ["items", "flasks", "active"] {
        assert!(hidden["players"][0][field].is_null(), "{field} shows through the fog");
    }
    assert!(game.snapshot_for(Some(0)).unwrap()["players"][0]["items"].is_array());
    assert!(game.snapshot_for(Some(0)).unwrap()["players"][0]["pet_x"].is_number());
    game.players[1].runner.x = BRUSH[0].0 - 0.2;
    game.players[1].runner.z = BRUSH[0].1 - 0.2;
    assert_ne!(
        game.snapshot_for(Some(1)).unwrap()["players"][0]["hidden"],
        true
    );
    game.players[1].runner.x = 0.0;
    game.players[1].runner.z = 0.0;
    give(&mut game, 0, EffectKind::Reveal, 2.0);
    assert_ne!(game.snapshot_for(Some(1)).unwrap()["players"][0]["hidden"], true,
        "a revealed champion is seen wherever it stands");
    game.players[0].effects.remove(EffectKind::Reveal);
    assert_eq!(game.snapshot_for(Some(1)).unwrap()["players"][0]["hidden"], true);
    game.players[0].selected = true;
    game.players[0].champ = 2;
    game.players[1].selected = true;
    game.time = DRAFT + 20.0;
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 81, team: 1, lane: 0,
        x: BRUSH[0].0 + 4.0, z: BRUSH[0].1,
        hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.auto_attack(0, false, &mut Vec::new());
    assert_eq!(game.players[0].effects.left(EffectKind::Reveal), REVEAL_ON_ACT);
    assert_ne!(game.snapshot_for(Some(1)).unwrap()["players"][0]["hidden"], true,
        "attacking from a snow pile gives the champion away");
}
#[test]
fn fog_hides_distant_enemy_minions_shots_and_traps_but_preserves_nearby_fights() {
    let mut game = arena(1,
        &[Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)], 31);
    game.players[0].runner = Runner::at(-34.0, 0.0);
    game.players[1].runner = Runner::at(34.0, 0.0);
    game.minions.extend([
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 1, lane: 0, x: 28.0, z: 0.0,
            hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 2, team: 1, lane: 0, x: -31.0, z: 0.0,
            hp: 56.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 3, team: 0, lane: 0, x: -20.0, z: 0.0,
            hp: 70.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
    ]);
    game.minion_projectiles.extend([(1, 10.0, 0.25), (2, 10.0, 0.25),
        (2, 10.0, 0.18)]);
    game.seed_traps.extend([
        Trap { owner: 0, champ: 9, damage: 0.0, x: 0.0, z: 0.0, arm: 0.0, remaining: 5.0, scale: 1.0 },
        Trap { owner: 1, champ: 9, damage: 0.0, x: -31.0, z: 0.0, arm: 0.0, remaining: 5.0, scale: 1.0 },
    ]);
    for x in [28.0, -31.0] {
        game.skillshots.push(Skillshot { id: 0, seen: (0.0, 0.0), owner: 1, slot: 0, rank: 1, x, z: 0.0,
            vx: -1.0, vz: 0.0, remaining: 1.0, damage: 12.0,
            control: None, radius: 0.5, first_champion: false, lock: None, born: 0.0,
            bobber: None, pierce: false, empowered: false, travelled: 0.0,
            chain_acid: false, chain_smoke: false, spell_ice_line: false,
            bounces: 0, ricocheted: false, deflected: false,
            portal_warped: false, caught_by: None,
            hit_champs: Vec::new(), hit_pets: Vec::new(),
            hit_spar: false });
    }
    let view = game.snapshot_for(Some(0)).unwrap();
    assert_eq!(view["minions"][0]["hidden"], true);
    assert!(view["minions"][0]["x"].is_null());
    assert!(view["minions"][0]["incoming_damage"].is_null());
    assert_eq!(view["minions"][1]["hp"], 56.0);
    assert_eq!(view["minions"][1]["incoming_damage"], 20.0);
    assert_eq!(view["minions"][2]["hp"], 70.0);
    assert_eq!(view["skillshots"].as_array().unwrap().len(), 1);
    assert_eq!(view["seed_traps"].as_array().unwrap().len(), 1);
}
#[test]
fn crownfall_does_not_end_on_time_limit_only_crown_fall() {
    let contestants = (0..2)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 8);
    game.time = game.limit() - 0.01;
    game.crown_hp = [50.0, 20.0];
    game.step(&[], 0.02, &mut Vec::new());
    assert_eq!(game.placements(), None, "Crownfall/Snowdrift matches never run out of time");
    game.crown_hp[1] = 0.0;
    for _ in 0..((CROWN_FALL_SECONDS * 60.0) as usize + 5) {
        game.step(&[], 1.0 / 60.0, &mut Vec::new());
    }
    assert_eq!(game.placements(), Some(vec![vec![0], vec![1]]));
}
#[test]
fn crownfall_lanes_curve_around_the_jungle_and_towers_follow_the_road() {
    assert_eq!(lane_path_z(SHORT_LANE, 18.0), 0.0);
    for lane in 0..2 {
        assert!((lane_path_z(lane, -36.0) - LANE_Z[lane]).abs() < 0.01);
        assert!((lane_path_z(lane, 36.0) - LANE_Z[lane]).abs() < 0.01);
        assert!((lane_path_z(lane, 18.0) - LANE_Z[lane]).abs() > 5.0);
        assert!((lane_path_z(lane, -18.0) - LANE_Z[lane]).abs() > 5.0);
        for x in [7.0, 16.0, 29.0, 33.0] {
            assert!((lane_path_z(lane, x) - lane_path_z(lane, -x)).abs() < 0.01);
        }
    }
    for tower in initial_towers(8, &Tuning::default()) {
        if let Some(lane) = tower.lane {
            assert!((tower.z - lane_path_z(lane, tower.x)).abs() < 0.01);
        }
    }
}
#[test]
fn laner_bot_uses_base_road_then_follows_the_curved_lane() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 41);
    for team in 0..2 {
        for lane in 0..2 {
            let side = if team == 0 { -1.0 } else { 1.0 };
            let target = (-side * 16.0, lane_path_z(lane, -side * 16.0));
            let p = &mut game.players[team];
            p.runner = Runner::at(side * 36.0, 0.0);
            let base_road = bot_lane_path(false, p, lane, target);
            assert_eq!(base_road, (side * 35.0, LANE_Z[lane].signum() * 27.0));
            p.runner = Runner::at(base_road.0, base_road.1);
            let lane_entry = bot_lane_path(false, p, lane, target);
            assert_eq!(lane_entry, (side * 33.0, lane_path_z(lane, side * 33.0)));
            p.runner = Runner::at(lane_entry.0, lane_entry.1);
            let next = bot_lane_path(false, p, lane, target);
            assert!((next.1 - lane_path_z(lane, next.0)).abs() < 0.01);
            assert!(crownfall_line_clear(lane_entry, next));
        }
    }
}
#[test]
fn one_fully_pushed_lane_opens_the_last_tower_and_then_the_crown() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0), Contestant::bot(1, 0.7).on_team(1),
        Contestant::bot(2, 0.7).on_team(0), Contestant::bot(3, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 9);
    game.time = DRAFT;
    game.players[0].runner.x = 13.0;
    game.players[0].runner.z = LANE_Z[0];
    let mut events = Vec::new();
    let outer_north = game.towers.iter().position(|t| t.team == 1 && t.lane == Some(0) && t.tier == 0).unwrap();
    let inner_north = game.towers.iter().position(|t| t.team == 1 && t.lane == Some(0) && t.tier == 1).unwrap();
    let final_tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 2).unwrap();
    game.damage_tower(inner_north, 99999.0, &mut events);
    assert!(game.towers[inner_north].hp > 0.0);
    game.damage_tower(outer_north, 99999.0, &mut events);
    game.damage_tower(inner_north, 99999.0, &mut events);
    assert_eq!(game.towers[inner_north].hp, 0.0);
    // The other lane's towers still stand: one lane is enough.
    assert!(game.towers.iter().any(|t| t.team == 1 && t.lane == Some(1) && t.hp > 0.0));
    assert!(!game.crown_open(0), "the last tower still guards the Crown");
    game.damage_tower(final_tower, 99999.0, &mut events);
    assert_eq!(game.towers[final_tower].hp, 0.0);
    assert!(game.crown_open(0));
    game.players[0].runner.x = CROWN_POS[1].0 - 4.5;
    game.players[0].runner.z = 0.0;
    game.attack_crown(0, &mut events);
    assert!(game.crown_hp[1] < game.crown_max_hp());
}
#[test]
fn tower_defends_champion_from_enemy_attack_even_with_minions_present() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 10.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    // Not Thornhide: Bramble Coat would answer the scripted basic attack.
    game.players[0].champ = 4;
    game.players[0].hp = full_hp(&game, 0);
    game.players[0].runner = Runner::at(-17.0, lane_path_z(0, -17.0));
    game.players[1].runner = Runner::at(-15.0, lane_path_z(0, -15.0));
    game.minions.push(Minion { kind: PetKind::Guard, max_hp: GUARD_HP, id: 1, team: 1, lane: 0,
        x: -16.0, z: lane_path_z(0, -16.0), hp: GUARD_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let pet_shot = GUARD_HP * PetKind::Guard.stats().tower_shot;
    let tower = game.towers.iter().position(|t| t.team == 0
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let mut events = Vec::new();

    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(1)),
        "a tower takes the pets before a champion who has hurt nobody");
    assert_eq!(game.minions[0].hp, GUARD_HP);
    game.minion_projectiles.push((1, 10.0, 0.25));
    assert!(close(num(&game.snapshot()["minions"][0]["incoming_damage"]), pet_shot + 10.0));
    land_tower_projectiles(&mut game, &mut events);
    assert!(close(game.minions[0].hp, GUARD_HP - pet_shot));
    assert_eq!(game.snapshot()["minions"][0]["incoming_damage"], 10.0);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));

    game.towers[tower].shot = 0.0;
    hit(&mut game, 1, 0, 12.0, &mut events);
    assert_eq!(game.players[0].cast, 5);
    give_shield(&mut game, 1, 20.0);
    game.players[1].recall = 1.5;
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(1)),
        "hurting a defender inside the tower's range calls the tower at once");
    assert_eq!(game.towers[tower].warning, TOWER_WARNING);
    assert!(game.tower_projectiles.is_empty(), "the first shot waits out the warning");
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_lock"
        && event["target_seat"] == game.players[1].seat));
    let first = tower_hit(&game, 1, 0);
    tower_fires(&mut game, &mut events);
    assert!(close(game.players[1].hp, full_hp(&game, 1) - (first - 20.0)));
    assert_eq!(game.players[1].effects.shield(), 0.0);
    assert_eq!(game.players[1].recall, 0.0);
    assert!(close(game.minions[0].hp, GUARD_HP - pet_shot));
    let shot = events.iter().rev().find(|event| event["kind"] == "crownfall_tower_impact")
        .unwrap();
    assert_eq!(shot["target_seat"], game.players[1].seat);
    assert!(close(num(&shot["health_damage"]), first - 20.0));
    assert_eq!(shot["shield_damage"], 20.0);
    let state = game.snapshot();
    assert_eq!(state["players"][1]["tower_target"], tower);
    assert!(close(num(&state["players"][1]["tower_next_damage"]), tower_hit(&game, 1, 1)));

    game.time += TOWER_RAMP_RESET + 0.1;
    game.towers[tower].shot = 0.0;
    let after_first = game.players[1].hp;
    let restarted = tower_hit(&game, 1, 0);
    game.step_towers(0.01, &mut events);
    land_tower_projectiles(&mut game, &mut events);
    assert!(close(game.minions[0].hp, GUARD_HP - pet_shot));
    assert!(close(game.players[1].hp, after_first - restarted),
        "the tower stays on a champion in range, and the ramp starts over after a pause");
    assert_eq!(game.snapshot()["players"][1]["tower_aggro"], 1.0);

    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(2.0, 0.0);
    hit(&mut game, 1, 0, 12.0, &mut events);
    assert!(game.players[1].tower_aggro_until < game.time);
    game.players[1].runner = Runner::at(2.0, 0.0);
    let hp = game.players[1].hp;
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    land_tower_projectiles(&mut game, &mut events);
    assert_eq!(game.players[1].hp, hp);
    assert!(close(game.minions[0].hp, GUARD_HP - 2.0 * pet_shot));
}
#[test]
fn tower_holds_minion_aggro_while_champion_attacks_it() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 10.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 3.0, z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 0,
        x: x - 2.0, z, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    game.attack_tower(tower, 0, &mut events);
    assert!(game.players[0].tower_aggro_until <= game.time);
    let hp = game.players[0].hp;
    game.step_towers(0.01, &mut events);
    assert_eq!(game.players[0].hp, hp);
    land_tower_projectiles(&mut game, &mut events);
    assert_eq!(game.players[0].hp, hp);
    assert!(close(game.minions[0].hp,
        LANTERN_HP * (1.0 - PetKind::Lantern.stats().tower_shot)));
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_shot"
        && event["tier"] == 0 && event["target_minion"] == 1));
}
#[test]
fn tower_punishes_an_attacker_inside_range_when_defender_is_just_outside() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 27);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    // Not Thornhide: Bramble Coat would answer the scripted basic attack.
    game.players[1].champ = 4;
    game.players[1].hp = full_hp(&game, 1);
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 3.0, z);
    game.players[1].runner = Runner::at(x - 8.0, z);
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 10.0, &mut events);
    assert_eq!(game.towers[tower].called, None,
        "only a defender hurt inside the tower's range calls it");
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)),
        "with no pet to shoot the tower takes the champion in its range");
    tower_fires(&mut game, &mut events);
    assert!(close(game.players[0].hp, full_hp(&game, 0) - tower_hit(&game, 0, 0)));
}
#[test]
fn tower_keeps_first_diver_aggro_when_an_ally_joins_the_fight() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0)];
    let mut game = arena(1, &contestants, 77);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    // Not Thornhide: Bramble Coat would answer the scripted basic attack.
    game.players[1].champ = 4;
    game.players[1].hp = full_hp(&game, 1);
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    for player in &mut game.players { player.runner = Runner::at(x - 3.0, z); }
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 10.0, &mut events);
    tower_fires(&mut game, &mut events);
    let first = tower_hit(&game, 0, 0);
    assert!(close(game.players[0].hp, full_hp(&game, 0) - first));
    hit(&mut game, 2, 1, 10.0, &mut events);
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    land_tower_projectiles(&mut game, &mut events);
    assert!(close(game.players[0].hp, full_hp(&game, 0) - first - tower_hit(&game, 0, 1)));
    assert_eq!(game.players[2].hp, full_hp(&game, 2));
    game.players[0].runner = Runner::at(x - 10.0, z);
    game.towers[tower].shot = 0.0;
    tower_fires(&mut game, &mut events);
    assert!(game.players[2].hp < full_hp(&game, 2));
}
#[test]
fn combat_events_report_real_health_and_shield_damage() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(0),
        Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 21);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 7;
    give_shield(&mut game, 1, 20.0);
    let mut events = Vec::new();
    game.strike(0, 1, 30.0, DamageType::Physical, 2, None, &mut events);
    let landed = 30.0 * mitigation(game.players[1].stats().armor, 0.0);
    let hit = events.iter().find(|event| event["kind"] == "pet_arena_hit").unwrap();
    assert!(close(num(&hit["health_damage"]), landed - 20.0));
    assert_eq!(hit["shield_damage"], 20.0);
    assert_eq!(hit["type"], "physical");
    assert_eq!(hit["champ"], 7);
    assert_eq!(hit["cast"], 2);

    let tower = game.towers.iter().position(|tower| tower.team == 1
        && tower.lane == Some(0) && tower.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 92, team: 0, lane: 0,
        x, z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.damage_tower(tower, 30.0, &mut events);
    let hit = events.iter().find(|event| event["kind"] == "crownfall_tower_hit").unwrap();
    assert_eq!(hit["damage"], 30.0);
}
#[test]
fn a_high_level_champion_stays_out_longer_whatever_the_clock_says() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let knocked_out = |time: f32, level: u8| {
        let mut game = arena(1, &contestants, 79);
        game.time = time;
        for player in &mut game.players { player.selected = true; }
        game.players[1].level = level;
        game.players[1].hp = 1.0;
        hit(&mut game, 0, 1, 20.0, &mut Vec::new());
        game.players[1].respawn
    };
    let early = knocked_out(DRAFT + MATCH_HOLD + 1.0, 1);
    assert_eq!(early, respawn_seconds(1, false));
    assert_eq!(knocked_out(DRAFT + 480.0, 1), early, "the clock does not lengthen a respawn");
    let late = knocked_out(DRAFT + 480.0, 9);
    assert_eq!(late, respawn_seconds(9, false));
    assert!(late > early + 4.0);
    assert_eq!(respawn_seconds(9, false), 4.0 + 2.0 * 9.0);
    assert_eq!(respawn_seconds(18, false), RESPAWN_CAP);
    assert_eq!(respawn_seconds(9, true), respawn_seconds(9, false) * SHORT_RESPAWN_SHARE);
}
#[test]
fn defeated_champion_does_not_receive_lane_wave_experience() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 81);
    game.time = DRAFT + 30.0;
    game.minion_wave = 100.0;
    game.players[0].selected = true;
    game.players[0].respawn = 5.0;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 700, team: 1, lane: 0,
        x: 0.0, z: 0.0, hp: 0.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.step_minions(0.01, &mut Vec::new());
    assert_eq!(game.players[0].xp, 0);
    assert_eq!(game.players[0].gold, START_GOLD);
}
#[test]
fn even_the_hardest_basic_attack_needs_twenty_hits_to_take_a_full_tower() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1),
        Contestant::person(4).on_team(0), Contestant::person(5).on_team(1),
        Contestant::person(6).on_team(0), Contestant::person(7).on_team(1)];
    let mut game = arena(1, &contestants, 75);
    game.time = DRAFT + 540.0;
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x, z, max_hp) = { let t = &game.towers[tower]; (t.x, t.z, t.max_hp) };
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 500, team: 0, lane: 0, x, z,
        hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.players[0].bonus.attack = 99_999.0;
    let mut events = Vec::new();
    game.attack_tower(tower, 0, &mut events);
    assert!(close(max_hp - game.towers[tower].hp, max_hp * STRUCTURE_HIT_CAP));
    for _ in 1..19 { game.attack_tower(tower, 0, &mut events); }
    assert!(game.towers[tower].hp > 0.0);
}
#[test]
fn tower_health_follows_the_table_at_every_team_size() {
    let mut previous_outer = 0.0;
    for count in [2, 4, 6, 8] {
        let towers = initial_towers(count, &Tuning::default());
        let share = structure_share(count, &Tuning::default());
        for tier in 0..3u8 {
            let tower = towers.iter().find(|tower| tower.team == 0 && tower.tier == tier).unwrap();
            assert_eq!(tower.max_hp, TOWER_HP[usize::from(tier)] * share, "team size {count}");
            assert_eq!(tower.hp, tower.max_hp);
        }
        let outer = towers.iter().find(|tower| tower.team == 0 && tower.tier == 0).unwrap();
        assert!(outer.max_hp >= previous_outer, "team size {count}");
        previous_outer = outer.max_hp;
    }
}
#[test]
fn minion_wave_turns_toward_exposed_final_tower() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 78);
    game.time = DRAFT + 300.0;
    game.minion_wave = 100.0;
    for tower in &mut game.towers {
        if tower.team == 1 && tower.tier < 2 { tower.hp = 0.0; }
    }
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 600, team: 0, lane: 0,
        x: 28.0, z: 25.0, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let before = (game.minions[0].x - 34.0).hypot(game.minions[0].z);
    game.step_minions(1.0, &mut Vec::new());
    let after = (game.minions[0].x - 34.0).hypot(game.minions[0].z);
    assert!(after < before);
    assert!(game.minions[0].z < 25.0);
    let final_tower = game.towers.iter().position(|tower|
        tower.team == 1 && tower.tier == 2).unwrap();
    assert_eq!(game.snapshot()["towers"][final_tower]["shielded"], true);
    game.minions[0].x = game.towers[final_tower].x - 2.0;
    game.minions[0].z = game.towers[final_tower].z;
    assert_eq!(game.snapshot()["towers"][final_tower]["shielded"], false);
}
#[test]
fn minion_wave_finishes_an_exposed_crown_instead_of_disappearing_at_the_edge() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 82);
    game.time = DRAFT + 300.0;
    game.minion_wave = 100.0;
    for tower in &mut game.towers {
        if tower.team == 1 { tower.hp = 0.0; }
    }
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 701, team: 0, lane: 1,
        x: 28.0, z: -25.0, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let before = (game.minions[0].x-CROWN_POS[1].0).hypot(game.minions[0].z);
    game.step_minions(1.0, &mut Vec::new());
    assert!((game.minions[0].x-CROWN_POS[1].0).hypot(game.minions[0].z) < before);
    game.minions[0].x = CROWN_POS[1].0 - 2.0;
    game.minions[0].z = CROWN_POS[1].1;
    game.minions[0].attack = 0.0;
    let mut events = Vec::new();
    game.step_minions(0.01, &mut events);
    let pet_hit = PetKind::Lantern.stats().structure_damage * (1.0 + PET_STRUCTURE_GROWTH * 5.0)
        * PET_STRUCTURE;
    assert!(close(game.crown_hp[1], game.crown_max_hp() - pet_hit));
    assert!(events.iter().any(|event| event["kind"] == "crownfall_minion_crown_hit"));
    game.minions.clear();
    game.time = 550.0;
    game.step(&[], 1.0 / 60.0, &mut Vec::new());
    assert!(close(game.crown_hp[1], game.crown_max_hp() - pet_hit));
}
#[test]
fn crownfall_move_command_stops_without_sliding() {
    let mut game = arena(1, &[Contestant::person(0).on_team(0)], 76);
    game.time = DRAFT + 10.0;
    game.minion_wave = 100.0;
    game.players[0].selected = true;
    game.players[0].runner = Runner::at(-30.0, 0.0);
    let mut events = Vec::new();
    game.step(&[(0, Input { stick: Stick { x: 1.0, z: 0.0 },
        ..Default::default() })], 1.0 / 60.0, &mut events);
    let at = game.players[0].runner.x;
    assert!(at > -30.0);
    game.step(&[(0, Input::default())], 1.0 / 60.0, &mut events);
    assert_eq!(game.players[0].runner.x, at);
    assert_eq!(game.players[0].runner.speed(), 0.0);
}
#[test]
fn tower_targets_nearest_enemy_instead_of_first_roster_entry() {
    let contestants = [
        Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1),
    ];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 6.0, z);
    game.players[2].runner = Runner::at(x - 2.0, z);
    let mut events = Vec::new();
    tower_fires(&mut game, &mut events);
    let first = tower_hit(&game, 2, 0);
    assert_eq!(game.players[0].hp, full_hp(&game, 0));
    assert!(close(game.players[2].hp, full_hp(&game, 2) - first));

    game.towers[tower].shot = 0.0;
    game.players[0].tower_aggro_until = game.time + 3.0;
    game.step_towers(0.01, &mut events);
    land_tower_projectiles(&mut game, &mut events);
    assert_eq!(game.players[0].hp, full_hp(&game, 0));
    assert!(close(game.players[2].hp, full_hp(&game, 2) - first - tower_hit(&game, 2, 1)));
}
#[test]
fn tower_keeps_the_minion_it_is_on_even_if_another_moves_closer() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 10.0;
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 1,
        x: x - 6.0, z, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(1)));
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 2, team: 0, lane: 1,
        x: x - 2.0, z, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(1)));
    game.minions[0].hp = 0.0;
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(2)));
}
#[test]
fn idle_tower_targets_first_champion_then_prioritizes_a_minion_after_aggro_drops() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 10.0;
    game.players[0].selected = true;
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 4.0, z);
    assert!(game.pile_at(x - 4.0, z).is_none(), "a tower does not find a champion in a snow pile");
    let mut events = Vec::new();
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)));
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 1,
        x: x - 2.0, z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)));
    game.players[0].runner = Runner::at(x - 10.0, z);
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Minion(1)));
}
#[test]
fn tower_projectile_tracks_a_retreating_champion_and_stasis_blocks_impact() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 8);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 4.0, z);
    let mut events = Vec::new();
    game.step_towers(0.01, &mut events);
    assert!(game.tower_projectiles.is_empty(), "the first shot waits out the warning");
    for _ in 0..(TOWER_WARNING / 0.01) as usize + 3 {
        if !game.tower_projectiles.is_empty() { break; }
        game.step_towers(0.01, &mut events);
    }
    let raw = tower_shot_damage((game.time - DRAFT) / 60.0, 0);
    assert_eq!(game.players[0].hp, full_hp(&game, 0));
    assert_eq!(game.tower_projectiles.len(), 1);
    assert_eq!(num(&game.snapshot()["tower_projectiles"][0]["damage"]), raw);
    assert_eq!(game.snapshot()["tower_projectiles"][0]["target_champion"], true);
    assert_eq!(num(&game.snapshot_for(Some(0)).unwrap()["players"][0]
        ["tower_incoming_damage"]), raw);
    game.players[0].runner = Runner::at(x - 10.0, z);
    assert_eq!(num(&game.snapshot_for(Some(0)).unwrap()["players"][0]
        ["tower_incoming_damage"]), raw);
    land_tower_projectiles(&mut game, &mut events);
    let first = tower_hit(&game, 0, 0);
    assert!(close(game.players[0].hp, full_hp(&game, 0) - first));
    assert!(game.tower_projectiles.is_empty());
    assert_eq!(game.snapshot_for(Some(0)).unwrap()["players"][0]
        ["tower_incoming_damage"], 0.0);

    game.players[0].runner = Runner::at(x - 4.0, z);
    game.towers[tower].shot = 0.0;
    game.step_towers(0.01, &mut events);
    assert_eq!(num(&game.snapshot()["tower_projectiles"][0]["damage"]),
        tower_shot_damage((game.time - DRAFT) / 60.0, 1));
    give(&mut game, 0, EffectKind::Stasis, 1.8);
    land_tower_projectiles(&mut game, &mut events);
    assert!(close(game.players[0].hp, full_hp(&game, 0) - first));
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_impact"
        && event["blocked"] == true));
}
#[test]
fn jungle_walls_have_passages_and_dash_landings() {
    assert!(inside_jungle_wall(9.0, 23.5, 0.45));
    assert!(!inside_jungle_wall(14.0, 23.5, 0.45));
    assert!(!inside_jungle_wall(0.0, 23.5, 0.45), "the frozen stream runs through a gap");
    let contestants = [Contestant::bot(0, 0.7).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 9);
    game.time = DRAFT;
    game.players[0].runner.x = 9.0;
    game.players[0].runner.z = 21.0;
    game.step(&[(0, Input { stick: Stick { x: 0.0, z: 1.0 }, ..Default::default() })], 0.1, &mut Vec::new());
    assert!(game.players[0].runner.z < 21.6);
    // A blink crosses the wall; a plain dash stops at it.
    game.players[0].champ = 1;
    game.players[0].cooldown[2] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    let dash_start_z = game.players[0].runner.z;
    let mut dash_events = Vec::new();
    game.cast(0, 2, 0.0, &mut dash_events);
    assert!(game.players[0].runner.z > 24.5);
    assert!(dash_events.iter().any(|event| event["kind"] == "pet_arena_dash"
        && event["x"] == 9.0
        && event["z"].as_f64().is_some_and(|z| (z as f32 - dash_start_z).abs() < 0.01)
        && event["target_z"].as_f64().is_some_and(|z| z > 24.5)));
    game.players[0].runner = Runner::at(9.0, 19.5);
    game.players[0].champ = 5;
    game.players[0].cooldown[2] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    dash_events.clear();
    game.cast(0, 2, 0.0, &mut dash_events);
    for _ in 0..25 { game.step_travel(0, 0.02, &mut dash_events); }
    assert!(game.players[0].runner.z > 21.0);
    assert!(game.players[0].runner.z < 21.6);
    assert!(dash_events.iter().any(|event| event["kind"] == "pet_arena_dash"
        && event["target_z"].as_f64().is_some_and(|z| z > 21.0 && z < 21.6)));
    let edge = dash_landing(false, (ARENA_RADIUS - 1.0, 0.0), std::f32::consts::FRAC_PI_2, 4.0).unwrap();
    assert!(edge.0 <= ARENA_RADIUS && edge.0 > ARENA_RADIUS - 0.5);
    for (from, to) in [((16.0, 35.0), (34.0, 0.0)), ((14.0, 26.5), (34.0, 0.0)),
        ((-9.0, -21.0), (16.0, -35.0)), ((0.0, 17.5), (-24.75, 11.5))] {
        game.players[0].runner = Runner::at(from.0, from.1);
        let turn = bot_path(false, &game.players[0], to);
        assert!(!crownfall_line_clear(from, to) && turn != to, "{from:?} to {to:?}");
        assert!(crownfall_line_clear(from, turn), "{from:?} first walks to {turn:?}");
    }
    game.players[0].runner = Runner::at(-11.0, -24.5);
    game.step(&[(0, Input { stick: Stick { x: -1.0, z: 0.0 }, ..Default::default() })],
        0.1, &mut Vec::new());
    assert!(game.players[0].runner.x < -11.0,
        "a fighter touching a wall margin must be able to move out");
}
#[test]
fn click_path_routes_around_jungle_walls_and_autos_need_sight() {
    let target = (9.0, 26.5);
    assert!(!crownfall_line_clear((9.0, 20.5), target));
    assert!(crownfall_line_clear((-14.0, 20.5), (-14.0, 26.5)));
    let beside = crownfall_walk_target((9.0, 23.5));
    assert!((beside.0 - 9.0).abs() < 0.001 && (beside.1 - 25.4).abs() < 0.001, "{beside:?}");
    for (start, target) in [
        ((9.0, 20.5), target),
        ((9.0, -20.5), (9.0, -26.5)),
        ((-35.0, 0.0), (-20.0, 35.0)),
        ((-24.75, 11.5), (24.75, -11.5)),
        ((0.0, 17.5), (-24.75, 11.5)),
        ((35.0, 0.0), (20.0, -35.0)),
        ((-31.0, 35.0), (31.0, -35.0)),
        ((0.0, 35.0), (0.0, -35.0)),
    ] {
        let mut at = start;
        for _ in 0..400 {
            let waypoint = crownfall_path_waypoint(at, target);
            assert!(crownfall_line_clear(at, waypoint));
            let dx = waypoint.0 - at.0;
            let dz = waypoint.1 - at.1;
            let distance = dx.hypot(dz);
            if distance < 0.4 { at = waypoint; } else {
                at.0 += dx / distance * 0.4;
                at.1 += dz / distance * 0.4;
            }
            assert!(!inside_jungle_wall(at.0, at.1, 0.45));
            if (at.0-target.0).hypot(at.1-target.1) < 0.3 { break; }
        }
        assert!((at.0-target.0).hypot(at.1-target.1) < 0.3,
            "no route from {start:?} to {target:?}; ended at {at:?}");
    }

    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 3);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(9.0, 20.5);
    game.players[1].runner = Runner::at(9.0, 26.5);
    assert_eq!(game.auto_target(0), None);
    game.players[1].runner = Runner::at(10.0, 19.5);
    assert_eq!(game.auto_target(0), Some(AutoTarget::Champion(1)));
}
#[test]
fn crownfall_direct_cones_and_aimed_heals_respect_jungle_walls() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(0)];
    let mut game = arena(1, &contestants, 41);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].runner = Runner::at(9.0, 21.4);
    game.players[1].runner = Runner::at(9.0, 25.5);
    game.players[0].champ = 7;
    game.players[0].mana = full_mana(&game, 0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id:77, team:1, lane:0,
        x:9.0, z:25.5, hp:80.0, attack:0.0, held: 0.0, aggro:None, chase:None, surged: false,
        camp: None });
    assert!(!crownfall_line_clear((9.0,21.4), (9.0,25.5)));
    let enemy_hp = game.players[1].hp;
    assert!(game.cast(0, 1, 0.0, &mut Vec::new()));
    assert_eq!(game.players[1].hp, enemy_hp);
    assert_eq!(game.minions[0].hp, 80.0);
    game.players[1].runner = Runner::at(9.0, 20.5);
    game.minions[0].z = 20.5;
    game.players[0].cooldown[1] = 0.0;
    assert!(game.cast(0, 1, std::f32::consts::PI, &mut Vec::new()));
    assert!(game.players[1].hp < enemy_hp);
    assert!(game.minions[0].hp < 80.0);

    game.players[0].champ = 4;
    game.players[0].mana = full_mana(&game, 0);
    game.players[0].cooldown[1] = 0.0;
    game.players[2].runner = Runner::at(9.0, 26.5);
    game.players[2].hp = 100.0;
    assert!(game.cast(0, 1, 0.0, &mut Vec::new()));
    assert_eq!(game.players[2].hp, 100.0);
    game.players[2].runner = Runner::at(9.0, 19.5);
    game.players[0].cooldown[1] = 0.0;
    assert!(game.cast(0, 1, std::f32::consts::PI, &mut Vec::new()));
    assert!(game.players[2].hp > 100.0);
}
/// A bot's input asks for one of its four abilities.
fn uses_an_ability(input: &Input) -> bool {
    input.fire || input.jump || input.crouch || input.press.is_some()
}
#[test]
fn roamer_ganks_a_vulnerable_lane_through_brush_and_retreats_when_low() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 17);
    game.time = DRAFT + 60.0;
    let roamer = game.players.iter().position(|p| p.team == 0 && p.position == Some(3)).unwrap();
    let ally = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    let enemy = game.players.iter().position(|p| p.team == 1 && p.position == Some(0)).unwrap();
    for (i,p) in game.players.iter_mut().enumerate() {
        p.runner = Runner::at(if p.team == 0 { -34.0 } else { 34.0 },
            if i % 2 == 0 { 35.0 } else { -35.0 });
    }
    game.players[roamer].runner = Runner::at(-13.0, 0.0);
    game.players[ally].runner = Runner::at(-9.0, -35.0);
    game.players[enemy].runner = Runner::at(-8.0, -35.0);
    game.players[enemy].hp = 60.0;
    let seat = game.players[roamer].seat;
    assert_eq!(game.best_gank(roamer), Some(enemy));
    let approach = game.bot_input(seat, 1.0/60.0);
    assert!(approach.stick.x < 0.0 && approach.stick.z < 0.0);
    assert_eq!(game.players[roamer].gank_target, Some(game.players[enemy].seat));
    game.players[roamer].runner = Runner::at(-8.0, -30.5);
    let engage = game.bot_input(seat, 1.0/60.0);
    assert!(uses_an_ability(&engage), "the gank opens with the kit");
    assert_eq!(engage.arena_target, Some(ArenaTarget::Champion { seat: game.players[enemy].seat }));
    game.players[roamer].champ = 9;
    game.players[roamer].runner = Runner::at(-8.0, -28.0);
    let outside_spore_range = game.bot_input(seat, 1.0/60.0);
    assert!(!outside_spore_range.fire && !outside_spore_range.jump,
        "Sporeling should approach before casting its shorter Q and W");
    game.players[roamer].hp = 20.0;
    let retreat = game.bot_input(seat, 1.0/60.0);
    assert!(retreat.stick.x < 0.0 && !retreat.fire);
    game.players[roamer].hp = full_hp(&game, roamer);
    game.players[roamer].gank_target = None;
    game.players[ally].runner = Runner::at(15.0, lane_path_z(0, 15.0));
    game.players[enemy].runner = Runner::at(16.0, lane_path_z(0, 16.0));
    assert_eq!(game.best_gank(roamer), None, "do not dive an active enemy tower");
}
#[test]
fn roamer_routes_a_gank_without_casting_through_a_jungle_wall() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 17);
    game.time = DRAFT + 60.0;
    let roamer = game.players.iter().position(|p|
        p.team == 0 && p.position == Some(3)).unwrap();
    let ally = game.players.iter().position(|p|
        p.team == 0 && p.position == Some(0)).unwrap();
    let enemy = game.players.iter().position(|p|
        p.team == 1 && p.position == Some(0)).unwrap();
    for p in &mut game.players {
        p.runner = Runner::at(if p.team == 0 { -34.0 } else { 34.0 }, -35.0);
    }
    // A champion whose spells are all aimed, whatever the seed drafted.
    game.players[roamer].champ = 2;
    game.players[roamer].runner = Runner::at(9.0, -21.0);
    game.players[ally].runner = Runner::at(9.0, -37.0);
    game.players[enemy].runner = Runner::at(9.0, -34.0);
    game.players[enemy].hp = 60.0;
    assert!(!crownfall_line_clear((9.0, -21.0), (9.0, -34.0)));
    let input = game.bot_input(game.players[roamer].seat, 1.0/60.0);
    assert_eq!(input.arena_target, Some(ArenaTarget::Champion {
        seat: game.players[enemy].seat }));
    assert!(!input.fire && !input.jump && input.press.is_none(),
        "a bot must path around the wall before spending its aimed spells");
}
#[test]
fn roamer_routes_around_the_center_wall_after_a_gank() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 101);
    game.time = DRAFT + 220.0;
    let roamer = game.players.iter().position(|p|
        p.team == 0 && p.position == Some(3)).unwrap();
    game.players[roamer].runner = Runner::at(11.45, -23.3);
    game.players[roamer].hp = 60.0;
    // An enemy in sight, so the roamer walks out instead of recalling.
    let chaser = game.players.iter().position(|p| p.team == 1).unwrap();
    game.players[chaser].runner = Runner::at(17.0, -15.0);
    let home = CROWN_POS[0];
    let waypoint = bot_path(false, &game.players[roamer], home);
    assert!(waypoint.0 > 11.45 && waypoint.1 > -23.3,
        "retreat must clear the wall corner: {waypoint:?}");
    let start = (game.players[roamer].runner.x, game.players[roamer].runner.z);
    let mut events = Vec::new();
    for _ in 0..180 {
        let input = game.bot_input(game.players[roamer].seat, 1.0 / 60.0);
        game.step(&[(game.players[roamer].seat, input)], 1.0 / 60.0, &mut events);
    }
    let end = (game.players[roamer].runner.x, game.players[roamer].runner.z);
    assert!((end.0-start.0).hypot(end.1-start.1) > 2.0,
        "roamer stalled against a jungle wall: {end:?}");
}
#[test]
fn roamer_rechecks_a_gank_and_can_gank_after_the_rift() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 17);
    game.time = RIFT_UNLOCK + 15.0;
    game.rift = Rift::new(false);
    let roamer = game.players.iter().position(|p| p.team == 0 && p.position == Some(3)).unwrap();
    let ally = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    let enemy = game.players.iter().position(|p| p.team == 1 && p.position == Some(0)).unwrap();
    for p in &mut game.players {
        p.runner = Runner::at(if p.team == 0 { -34.0 } else { 34.0 }, -35.0);
    }
    game.players[roamer].runner = Runner::at(-13.0, 0.0);
    game.players[ally].runner = Runner::at(-9.0, -35.0);
    game.players[enemy].runner = Runner::at(-8.0, -35.0);
    game.players[enemy].hp = 60.0;
    let roamer_seat = game.players[roamer].seat;
    let enemy_seat = game.players[enemy].seat;
    assert_eq!(game.best_gank(roamer), Some(enemy));
    assert_eq!(game.bot_input(roamer_seat, 1.0/60.0).arena_target,
        Some(ArenaTarget::Champion { seat: enemy_seat }));
    game.players[enemy].runner = Runner::at(16.0, lane_path_z(0, 16.0));
    assert_ne!(game.bot_input(roamer_seat, 1.0/60.0).arena_target,
        Some(ArenaTarget::Champion { seat: enemy_seat }),
        "a target reaching tower cover must end a locked gank");
}
#[test]
fn low_health_roamers_leave_the_jungle_gate_and_reach_base() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 17);
    game.time = RIFT_UNLOCK + 15.0;
    game.rift = Rift::new(false);
    for team in 0..2 {
        let roamer = game.players.iter().position(|p|
            p.team == team && p.position == Some(3)).unwrap();
        let gate_x = if team == 0 { -13.0 } else { 13.0 };
        game.players[roamer].runner = Runner::at(gate_x, -23.0);
        game.players[roamer].hp = 5.0;
        let input = game.bot_input(game.players[roamer].seat, 1.0/60.0);
        assert!(input.stick.z > 0.5 || (input.pitch - 0.6).abs() < 0.01,
            "roamer on team {team} stayed at the gate");
    }
}
#[test]
fn laner_defends_against_recent_attacker_then_resumes_last_hits() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 23);
    game.time = DRAFT + 40.0;
    game.players[0].runner = Runner::at(-10.0, 31.0);
    game.players[1].runner = Runner::at(-8.0, 31.0);
    game.players[0].last_hit = Some(1);
    give(&mut game, 0, EffectKind::Reveal, 1.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 77, team: 1, lane: 0,
        x: -9.0, z: 31.0, hp: 30.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let defend = game.bot_input(0, 1.0/60.0);
    assert_eq!(defend.arena_target, Some(ArenaTarget::Champion { seat: 1 }));
    assert!(uses_an_ability(&defend));
    game.players[0].effects.remove(EffectKind::Reveal);
    // It stays on the champion it picked for a few seconds first, and
    // would take the fight again if that champion stayed in reach.
    game.time += 4.0;
    game.players[1].runner = Runner::at(12.0, 31.0);
    let farm = game.bot_input(0, 1.0/60.0);
    assert_eq!(farm.arena_target, Some(ArenaTarget::Minion { id: 77 }),
        "the bot should resume farming after the threat passes");
}
#[test]
fn melee_laner_steps_into_the_wave_while_farming() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 23);
    game.time = DRAFT + 40.0;
    game.players[0].champ = 3;
    game.players[0].runner = Runner::at(-10.0, LANE_Z[1]);
    game.players[1].runner = Runner::at(34.0, LANE_Z[1]);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 88, team: 1, lane: 1,
        x: -7.5, z: LANE_Z[1], hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let farm = game.bot_input(0, 1.0 / 60.0);
    assert_eq!(farm.arena_target, Some(ArenaTarget::Minion { id: 88 }));
    assert!(farm.stick.x > 0.0, "melee bot should not park at maximum attack range");
}
#[test]
fn voltkit_bot_last_hits_from_range_and_kites_a_threat() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 25);
    game.time = DRAFT + 40.0;
    game.players[0].champ = 5;
    game.players[0].position = Some(1);
    assert_eq!(num(&game.snapshot_for(Some(0)).unwrap()["auto_damage"]),
        base_stats(5, 1).attack + PET_LAST_HIT_BONUS);
    game.players[0].runner = Runner::at(-10.0, -31.0);
    game.players[1].runner = Runner::at(15.0, -31.0);
    game.minions.extend([
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 50, team: 1, lane: 1, x: -4.0, z: -31.0, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 51, team: 1, lane: 1, x: -5.0, z: -31.0, hp: 12.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
    ]);
    let mut farm = game.bot_input(0, 1.0/60.0);
    assert_eq!(farm.arena_target, Some(ArenaTarget::Minion { id: 51 }));
    farm.fire = false;
    game.step(&[(0, farm)], 1.0/60.0, &mut Vec::new());
    assert!(game.players[0].auto_windup > 0.0);
    let wind_up = attack_wind_up(5, game.players[0].stats().attack_interval());
    for _ in 0..(wind_up * 60.0).ceil() as usize { game.step(&[(0, farm)], 1.0/60.0, &mut Vec::new()); }
    assert!(game.skillshots.iter().any(|shot| matches!(shot.lock, Some(ShotLock::Minion(51)))));
    game.players[1].runner = Runner::at(-7.0, -31.0);
    game.players[0].last_hit = Some(1);
    give(&mut game, 0, EffectKind::Reveal, 1.0);
    let defend = game.bot_input(0, 1.0/60.0);
    assert_eq!(defend.arena_target, Some(ArenaTarget::Champion { seat: 1 }));
    assert!(defend.stick.x < 0.0, "carry should back away from a nearby threat");
}
#[test]
fn bot_finishes_open_objectives_even_with_minions_nearby() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 29);
    game.time = DRAFT + 300.0;
    for tower in &mut game.towers {
        if tower.team == 1 && tower.tier < 2 { tower.hp = 0.0; }
    }
    game.players[0].runner = Runner::at(32.0, 0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 77, team: 1, lane: 0,
        x: 31.0, z: 0.0, hp: 20.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 78, team: 0, lane: 0,
        x: 35.0, z: 0.0, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let final_tower = game.bot_input(0, 1.0/60.0);
    let final_tower_index = game.towers.iter().position(|tower|
        tower.team == 1 && tower.tier == 2).unwrap();
    assert_eq!(final_tower.arena_target,
        Some(ArenaTarget::Tower { index: final_tower_index as u8 }));
    assert!(!final_tower.fire, "abilities do nothing to structures, so it attacks instead");
    game.towers.iter_mut().filter(|tower| tower.team == 1)
        .for_each(|tower| tower.hp = 0.0);
    let crown = game.bot_input(0, 1.0/60.0);
    assert_eq!(crown.arena_target, Some(ArenaTarget::Crown));
    assert!(!crown.fire, "the open Crown should outrank nearby farm, with basic attacks");
}
#[test]
fn bot_waits_for_wave_before_entering_enemy_tower_range() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 31);
    game.time = DRAFT + 40.0;
    // The Sunhound this test was written on, whatever the seed drafts now.
    PetArena::set_champion(&mut game.players[0], 7);
    let tower_index = game.towers.iter().position(|tower| tower.team == 1
        && tower.lane == Some(0) && tower.tier == 0).unwrap();
    let (tower_x, tower_z) = (game.towers[tower_index].x, game.towers[tower_index].z);
    game.players[0].runner = Runner::at(tower_x - 3.0, tower_z);
    let no_wave = game.bot_input(0, 1.0 / 60.0);
    assert!(!no_wave.fire);
    assert!(no_wave.stick.x < 0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 79, team: 0, lane: 0,
        x: tower_x - 2.0, z: tower_z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.time += 0.5;
    let covered = game.bot_input(0, 1.0 / 60.0);
    assert!(covered.stick.x > 0.0 || covered.fire);
}
#[test]
fn bot_clears_stalled_wave_before_resuming_siege() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 31);
    game.time = DRAFT + 250.0;
    let tower_index = game.towers.iter().position(|tower| tower.team == 1
        && tower.lane == Some(0) && tower.tier == 0).unwrap();
    let (tower_x,tower_z) = (game.towers[tower_index].x,game.towers[tower_index].z);
    game.players[0].runner = Runner::at(tower_x-12.0,tower_z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 79, team: 1, lane: 0,
        x: tower_x-24.0, z: tower_z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let clear = game.bot_input(0,1.0/60.0);
    assert!(clear.stick.x < 0.0, "with no wave of its own the bot falls back toward the pet");
    game.players[0].runner = Runner::at(tower_x-22.0,tower_z);
    assert_eq!(game.bot_input(0,1.0/60.0).arena_target,Some(ArenaTarget::Minion { id:79 }));
    game.players[0].runner = Runner::at(tower_x-12.0,tower_z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 80, team: 0, lane: 0,
        x: tower_x-2.0, z: tower_z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let siege = game.bot_input(0,1.0/60.0);
    assert_eq!(siege.arena_target,Some(ArenaTarget::Tower { index:tower_index as u8 }));
}
#[test]
fn three_player_teams_split_between_both_lanes() {
    for count in [4, 6] {
        let contestants = (0..count)
            .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
            .collect::<Vec<_>>();
        let mut game = arena(1, &contestants, 31);
        game.time = DRAFT + 10.0;
        let lanes = (0..count).step_by(2).map(|seat| {
            let input = game.bot_input(seat, 1.0 / 60.0);
            let Some(ArenaTarget::Tower { index }) = input.arena_target else {
                panic!("bot {seat} did not push a tower");
            };
            game.towers[index as usize].lane
        }).collect::<Vec<_>>();
        assert_eq!(lanes[0], Some(0));
        assert!(lanes[1..].iter().all(|lane| *lane == Some(1)));
    }
}
#[test]
fn late_bot_finishes_a_one_hit_tower_even_without_wave_cover() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(0),
        Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 83);
    game.time = DRAFT + 300.0;
    game.players[0].selected = true;
    let tower = game.towers.iter().position(|tower|
        tower.team == 1 && tower.lane == Some(0) && tower.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.towers[tower].hp = 1.0;
    game.players[0].runner = Runner::at(x - 9.0, z);
    let input = game.bot_input(0, 1.0 / 60.0);
    assert_eq!(input.arena_target, Some(ArenaTarget::Tower { index: tower as u8 }));
    assert!(input.stick.x > 0.0);
}
#[test]
fn melee_bot_walks_into_auto_range_before_attacking_the_crown() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 84);
    game.time = DRAFT + 400.0;
    game.players[0].selected = true;
    game.players[0].champ = 7;
    for tower in &mut game.towers {
        if tower.team == 1 { tower.hp = 0.0; }
    }
    game.players[0].runner = Runner::at(CROWN_POS[1].0 - 4.0, 0.0);
    let approach = game.bot_input(0, 1.0 / 60.0);
    assert_eq!(approach.arena_target, Some(ArenaTarget::Crown));
    assert!(approach.stick.x > 0.0);
    game.players[0].runner = Runner::at(CROWN_POS[1].0 - 2.0, 0.0);
    let attack = game.bot_input(0, 1.0 / 60.0);
    assert_eq!(attack.stick.x, 0.0);
}
#[test]
fn explicit_tower_and_crown_focus_keep_ranged_autos_on_objective() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 120.0;
    game.players[0].selected = true;
    game.players[0].champ = 5;
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 5.0, z);
    game.players[0].arena_target = Some(ArenaTarget::Tower { index: tower as u8 });
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 1, lane: 0,
        x: x - 2.0, z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 2, team: 0, lane: 0,
        x: x - 1.0, z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    assert_eq!(game.auto_target(0), Some(AutoTarget::Tower(tower)));
    let tower_hp = game.towers[tower].hp;
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    assert!(matches!(game.skillshots.last().unwrap().lock, Some(ShotLock::Tower(i)) if i == tower));
    for _ in 0..45 { game.step_skillshots(1.0/60.0, &mut events); }
    assert!(game.towers[tower].hp < tower_hp);
    assert_eq!(game.minions[0].hp, 80.0);

    game.players[0].auto_cd = 0.0;
    game.players[0].lock = 0.0;
    game.towers.iter_mut().filter(|t| t.team == 1).for_each(|t| t.hp = 0.0);
    let crown = CROWN_POS[1];
    game.players[0].runner = Runner::at(crown.0 - 5.0, crown.1);
    game.players[0].arena_target = Some(ArenaTarget::Crown);
    assert_eq!(game.auto_target(0), Some(AutoTarget::Crown));
    game.auto_attack(0, false, &mut events);
    assert!(matches!(game.skillshots.last().unwrap().lock, Some(ShotLock::Crown)));
    for _ in 0..45 { game.step_skillshots(1.0/60.0, &mut events); }
    assert!(game.crown_hp[1] < game.crown_max_hp());
    assert_eq!(game.minions[0].hp, 80.0);

    game.players[0].arena_target = Some(ArenaTarget::Tower { index: 200 });
    assert_eq!(game.auto_target(0), None);
}
#[test]
fn idle_champion_attacks_the_crown_once_the_tower_chain_falls() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 85);
    game.time = DRAFT + 120.0;
    game.players[0].selected = true;
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(CROWN_POS[1].0 - 2.0, 0.0);
    assert_eq!(game.auto_target(0), None);
    game.towers.iter_mut().filter(|tower| tower.team == 1)
        .for_each(|tower| tower.hp = 0.0);
    assert_eq!(game.auto_target(0), Some(AutoTarget::Crown));
    let mut events = Vec::new();
    for _ in 0..50 {
        game.step_auto(0, false, 1.0 / 60.0, &mut events);
        game.step_skillshots(1.0 / 60.0, &mut events);
    }
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_auto_windup"));
    assert!(events.iter().any(|event| event["kind"] == "pet_crown_hit"));
    assert!(game.crown_hp[1] < game.crown_max_hp());
}
#[test]
fn late_bot_farms_until_its_wave_reaches_the_tower_and_then_pushes() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 10);
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.rift = Rift::new(false);
    game.players[0].runner = Runner::at(x - 18.0, z);
    game.minions = vec![
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 0, x: x - 12.0, z,
            hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 2, team: 1, lane: 0, x: x - 17.0, z,
            hp: 200.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
    ];
    game.time = DRAFT + 100.0;
    assert_eq!(game.bot_input(0, 1.0/60.0).arena_target,
        Some(ArenaTarget::Minion { id: 2 }));
    // Late on a wave this near calls the bot to the tower, but the guard
    // keeps it out until pets take the shots: it farms meanwhile.
    game.time = DRAFT + 300.0;
    assert_eq!(game.bot_input(0, 1.0/60.0).arena_target,
        Some(ArenaTarget::Minion { id: 2 }));
    game.minions[0].x = x - 5.0;
    assert_eq!(game.bot_input(0, 1.0/60.0).arena_target,
        Some(ArenaTarget::Tower { index: tower as u8 }));
    // With nothing in reach it walks up with the wave as before.
    game.minions[0].x = x - 12.0;
    game.minions[1].x = x + 30.0;
    assert_eq!(game.bot_input(0, 1.0/60.0).arena_target,
        Some(ArenaTarget::Tower { index: tower as u8 }));
}
#[test]
fn tower_backdoor_protection_lifts_when_an_allied_wave_arrives() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0), Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 100.0;
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x,z) = (game.towers[tower].x, game.towers[tower].z);
    let before = game.towers[tower].hp;
    game.damage_tower(tower, 40.0, &mut Vec::new());
    assert!(close(before - game.towers[tower].hp, 40.0 * BACKDOOR_SHARE));
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 0,
        x: x - 2.0, z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let before = game.towers[tower].hp;
    game.damage_tower(tower, 40.0, &mut Vec::new());
    assert!((before-game.towers[tower].hp-40.0).abs() < 0.01);
}
#[test]
fn champion_health_follows_the_pick_and_level_after_respawn() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 34);
    game.time = 8.0;
    let mut events = Vec::new();
    game.step(&[
        (0, Input { yaw: 3.0, pitch: 1.0, ..Default::default() }),
        (1, Input { yaw: 5.0, pitch: 1.0, ..Default::default() }),
    ], 1.0 / 60.0, &mut events);
    for _ in 0..240 { if game.time >= DRAFT { break; } game.step(&[], 1.0 / 60.0, &mut events); }
    assert_eq!(game.time, DRAFT);
    assert_eq!(num(&game.snapshot()["players"][0]["max_hp"]), PetArena::max_hp(3, 1));
    assert_eq!(num(&game.snapshot()["players"][1]["max_hp"]), PetArena::max_hp(5, 1));
    assert_eq!(game.players[0].hp, PetArena::max_hp(3, 1));
    assert_eq!(game.players[1].hp, PetArena::max_hp(5, 1));
    assert!(PetArena::max_hp(3, 1) > PetArena::max_hp(5, 1));

    game.players[0].level = 4;
    game.players[0].hp = 1.0;
    game.players[0].respawn = 0.01;
    game.step(&[], 0.02, &mut events);
    assert_eq!(game.players[0].hp, PetArena::max_hp(3, 4));
    assert_eq!(num(&game.snapshot()["players"][0]["max_hp"]), PetArena::max_hp(3, 4));
    assert_eq!(PetArena::max_hp(3, 4),
        CHAMPION_STATS[3].health + 3.0 * CHAMPION_STATS[3].health_per_level);
}
#[test]
fn a_minion_siege_emits_an_attack_cue_from_the_pet_to_the_tower() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    game.time = DRAFT + 20.0;
    game.minion_wave = WAVE_SECONDS;
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z, hp) = { let t = &game.towers[tower]; (t.x, t.z, t.hp) };
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 42, team: 0, lane: 1,
        x: x - 2.0, z, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    game.step_minions(0.01, &mut events);
    assert!(game.towers[tower].hp < hp);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack"
        && event["id"] == 42 && event["target_tower"] == tower
        && event["target_x"] == x && event["target_z"] == z));
}
#[test]
fn mana_starved_bot_can_finish_an_exposed_crown_with_basic_attacks() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 101);
    game.time = DRAFT + 300.0;
    game.minion_wave = game.limit() + 1.0;
    game.towers.iter_mut().filter(|tower| tower.team == 1)
        .for_each(|tower| tower.hp = 0.0);
    game.players[0].runner = Runner::at(CROWN_POS[1].0 + 1.0, CROWN_POS[1].1);
    game.players[0].mana = 0.0;
    let mut events = Vec::new();
    for _ in 0..180 {
        let input = game.bot_input(0, 1.0 / 60.0);
        game.step(&[(0, input)], 1.0 / 60.0, &mut events);
    }
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_auto_windup"
        && event["seat"] == 0));
    assert!(game.crown_hp[1] < game.crown_max_hp());
}
#[test]
fn a_basic_attack_hits_a_tower_for_attack_and_a_share_of_spell_whatever_the_champion() {
    let contestants = (0..8).map(|seat|
        Contestant::person(seat).on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 11);
    game.time = DRAFT + 100.0;
    let tower = game.towers.iter().position(|t| t.team == 1
        && t.lane == Some(0) && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 0,
        x: x - 2.0, z, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    for champion in [3, 5] {
        game.players[0].champ = champion;
        game.players[0].bonus.spell = 0.0;
        let before = game.towers[tower].hp;
        game.attack_tower(tower, 0, &mut Vec::new());
        assert!(close(before - game.towers[tower].hp, base_stats(champion, 1).attack),
            "champion {champion}");
        game.players[0].bonus.spell = 50.0;
        let before = game.towers[tower].hp;
        game.attack_tower(tower, 0, &mut Vec::new());
        assert!(close(before - game.towers[tower].hp,
            base_stats(champion, 1).attack + STRUCTURE_SPELL_SHARE * 50.0), "champion {champion}");
    }
}
#[test]
fn every_clash_size_plays_to_the_same_limit() {
    for count in [2, 4, 6, 8] {
        let contestants = (0..count).map(|seat| Contestant::bot(seat, 0.7)
            .on_team(seat % 2)).collect::<Vec<_>>();
        assert_eq!(arena(1, &contestants, 12).limit(), DRAFT + CLASH_SECONDS, "{count} players");
    }
}
#[test]
fn late_full_team_tower_still_needs_sustained_champion_attacks() {
    let contestants = (0..8).map(|seat| Contestant::person(seat)
        .on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 12);
    game.time = DRAFT + 600.0;
    let tower = game.towers.iter().position(|tower| tower.team == 1
        && tower.tier == 0).unwrap();
    let (x, z, max_hp) = { let t = &game.towers[tower]; (t.x, t.z, t.max_hp) };
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 99, team: 0, lane: 0,
        x, z, hp: 100.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    game.attack_tower(tower, 0, &mut events);
    let hit = max_hp - game.towers[tower].hp;
    assert!(close(hit, game.players[0].stats().attack),
        "the clock adds nothing to a basic attack on a tower");
    assert!(max_hp / hit > 25.0);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_hit"
        && event["damage"].as_f64().unwrap() > 0.0));
}
#[test]
fn outer_tower_plates_reward_nearby_attackers_and_track_partial_pushes() {
    let contestants = (0..4).map(|seat| Contestant::person(seat)
        .on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 12);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z, hp) = {
        let t = &game.towers[tower]; (t.x, t.z, t.max_hp)
    };
    game.players[0].runner = Runner::at(x-3.0, z);
    game.players[2].runner = Runner::at(x-4.0, z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 0,
        x: x-2.0, z, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let initial_gold = game.players[0].gold;
    let mut events = Vec::new();
    game.damage_tower(tower, hp * 0.21, &mut events);
    assert_eq!(tower_plates(&game.towers[tower]), 4);
    assert_eq!(game.snapshot()["towers"][tower]["plates"], 4);
    assert_eq!(game.players[0].gold, initial_gold + PLATE_GOLD / 2);
    assert_eq!(game.players[2].gold, initial_gold + PLATE_GOLD / 2);
    assert_eq!(game.players[1].gold, initial_gold);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_plate"
        && event["plates_left"] == 4 && event["gold_each"] == PLATE_GOLD / 2));
    events.clear();
    game.damage_tower(tower, 1.0, &mut events);
    assert!(!events.iter().any(|event| event["kind"] == "crownfall_tower_plate"));
}
#[test]
fn crownfall_events_respect_each_teams_fog_before_network_delivery() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 41);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].runner = Runner::at(-39.0, 0.0);
    game.players[1].runner = Runner::at(39.0, 0.0);
    let events = vec![
        json!({"kind":"pet_arena_cast","seat":0,"x":-39.0,"z":0.0}),
        json!({"kind":"pet_arena_cast","seat":1,"x":39.0,"z":0.0}),
        json!({"kind":"crownfall_buy","seat":1,"gold":25}),
        json!({"kind":"crownfall_tower_down","team":1,"x":34.0,"z":0.0}),
        json!({"kind":"crownfall_rift_open"}),
    ];
    let blue = game.events_for(Some(0), &events);
    let red = game.events_for(Some(1), &events);
    assert_eq!(blue.len(), 3);
    assert_eq!(red.len(), 4);
    assert!(blue.iter().any(|event| event["seat"] == 0));
    assert!(!blue.iter().any(|event| event["seat"] == 1));
    assert!(red.iter().any(|event| event["seat"] == 1));
    assert!(!red.iter().any(|event| event["seat"] == 0));
    let spectator_events = game.events_for(None, &events);
    assert_eq!(spectator_events.len(), 2);
    assert!(spectator_events.iter().all(|event| event["seat"].is_null()));
    let spectator = game.snapshot_for(None).unwrap();
    assert_eq!(spectator["players"][0]["hidden"], true);
    assert_eq!(spectator["players"][1]["hidden"], true);
    assert!(spectator["players"][0]["pet_x"].is_null());
    assert!(spectator["players"][1]["vx"].is_null());
    assert!(spectator["players"][1]["cooldowns"].is_null());
    assert!(game.snapshot_for(Some(0)).unwrap()["players"][1]["gold"].is_null());
    let plate = [json!({"kind":"crownfall_tower_plate","team":1,
        "x":34.0,"z":0.0,"recipients":[0],"gold_each":60})];
    assert_eq!(game.events_for(Some(0), &plate)[0]["recipients"], json!([0]));
    assert!(game.events_for(Some(1), &plate)[0]["recipients"].is_null());
    assert!(game.events_for(None, &plate)[0]["gold_each"].is_null());
    game.start_side_bout([0, 1], &mut Vec::new());
    let side_events = [json!({"kind":"pet_ring_hit","x":0.0,"z":0.0,
        "crownfall_side_bout":true,"crownfall_side_seats":[0,1]})];
    assert_eq!(game.events_for(Some(0), &side_events).len(), 1);
    assert_eq!(game.events_for(Some(1), &side_events).len(), 1);
    assert!(game.events_for(None, &side_events).is_empty());
}
#[test]
fn ko_notice_is_public_but_does_not_reveal_a_hidden_fight_location() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 41);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].runner = Runner::at(-39.0, 0.0);
    game.players[1].runner = Runner::at(39.0, 0.0);
    let events = vec![
        json!({"kind":"pet_arena_ko","seat":1,"victim":0,
            "x":39.0,"z":0.0}),
        json!({"kind":"crownfall_ko_notice","seat":1,"victim":0,
            "team":1,"cause":"champion"}),
    ];
    let blue = game.events_for(Some(0), &events);
    assert_eq!(blue.len(), 1);
    assert_eq!(blue[0]["kind"], "crownfall_ko_notice");
    assert!(blue[0]["x"].is_null());
    assert!(blue[0]["z"].is_null());
    assert_eq!(game.events_for(Some(1), &events).len(), 2);
    assert_eq!(game.events_for(None, &events).len(), 1);
}
#[test]
fn champion_ko_emits_one_public_notice_with_no_location() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 44);
    game.time = DRAFT + 10.0;
    for player in &mut game.players { player.selected = true; }
    game.players[1].hp = 1.0;
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 40.0, &mut events);
    let notices = events.iter().filter(|event|
        event["kind"] == "crownfall_ko_notice").collect::<Vec<_>>();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["seat"], 0);
    assert_eq!(notices[0]["victim"], 1);
    assert_eq!(notices[0]["cause"], "champion");
    assert!(notices[0]["x"].is_null());
    assert!(notices[0]["z"].is_null());
    assert_eq!(game.team_score[0], 1);
}
#[test]
fn side_contest_players_stop_granting_vision_on_the_main_map() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 42);
    game.time = DRAFT + 10.0;
    game.players[0].selected = true;
    game.players[0].runner = Runner::at(-10.0, 0.0);
    assert!(game.point_visible_to_team(0, -10.0, 0.0));
    game.players[0].busy = true;
    assert!(!game.point_visible_to_team(0, -10.0, 0.0));
}
#[test]
fn duel_outer_tower_survives_more_than_eighteen_early_ranged_autos() {
    let outer = initial_towers(2, &Tuning::default()).into_iter()
        .find(|tower| tower.team == 1 && tower.tier == 0).unwrap();
    assert!(outer.max_hp / base_stats(5, 1).attack > 18.0);
    assert_eq!(arena(1, &[
        Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
    ], 12).limit(), DRAFT + CLASH_SECONDS);
}
#[test]
fn duo_bots_split_lanes() {
    let contestants = (0..4).map(|seat|
        Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 100);
    game.time = DRAFT + 5.0;
    game.players[0].runner = Runner::at(-13.0, 0.0);
    game.players[2].runner = Runner::at(-13.0, 0.0);
    assert!(game.bot_input(0, 1.0 / 60.0).stick.z < -0.5);
    assert!(game.bot_input(2, 1.0 / 60.0).stick.z > 0.5);
    game.time = DRAFT + 95.0;
    let top = game.bot_input(0, 1.0 / 60.0).arena_target;
    let bottom = game.bot_input(2, 1.0 / 60.0).arena_target;
    assert!(matches!(top, Some(ArenaTarget::Tower { index })
        if game.towers[index as usize].lane == Some(0)));
    assert!(matches!(bottom, Some(ArenaTarget::Tower { index })
        if game.towers[index as usize].lane == Some(1)));
}
#[test]
fn bot_path_leaves_jungle_gate_when_lane_route_is_clear() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 18);
    let target = (0.0, LANE_Z[1]);
    for x in [-16.0, 14.0] {
        game.players[0].runner = Runner::at(x, 26.5);
        assert!(crownfall_line_clear((x, 26.5), target));
        assert_eq!(bot_path(false, &game.players[0], target), target);
    }
}
#[test]
fn wounded_roamer_reaches_base_through_the_gate() {
    let contestants = (0..8).map(|seat|
        Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 105);
    game.time = RIFT_UNLOCK + 100.0;
    game.rift = Rift::new(false);
    game.players[7].runner = Runner::at(13.0, -21.75);
    game.players[7].hp = 30.0;
    for _ in 0..300 {
        let input = game.bot_input(7, 1.0 / 60.0);
        game.step(&[(7, input)], 1.0 / 60.0, &mut Vec::new());
    }
    let roamer = &game.players[7];
    assert!(roamer.runner.z > -16.0, "roamer stalled at {:?}", roamer.runner);
    assert!((roamer.runner.x-CROWN_POS[1].0).hypot(roamer.runner.z) < 25.0);
}
#[test]
fn duel_uses_one_lane_and_a_reachable_crown_chain() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 10);
    assert_eq!(game.towers.len(), 6);
    assert!(game.towers.iter().all(|tower| tower.lane.is_none_or(|lane| lane == 1)));
    game.time = DRAFT;
    game.minion_wave = 0.0;
    game.step_minions(1.0/60.0, &mut Vec::new());
    assert!(!game.minions.is_empty());
    assert!(game.minions.iter().all(|minion| minion.lane == 1));
    for tower in game.towers.iter_mut().filter(|tower| tower.team == 1) {
        tower.hp = 0.0;
    }
    assert!(game.crown_open(0));
}
#[test]
fn an_ultimate_waits_for_its_level_and_not_for_the_crown_rift() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 11);
    game.players[0].selected = true;
    game.time = DRAFT + MATCH_HOLD + 1.0;
    assert!(game.time < RIFT_UNLOCK);
    let rank_up = Input { pitch: -0.4, ..Input::default() };
    let mut events = Vec::new();
    game.players[0].level = ULTIMATE_LEVELS[0] - 1;
    game.players[0].points = 1;
    game.step(&[(0, rank_up)], 1.0 / 60.0, &mut events);
    assert_eq!((game.players[0].ranks[3], game.players[0].points), (0, 1));
    let mana = game.players[0].mana;
    assert!(!game.cast(0, 3, 0.0, &mut events));
    assert_eq!(game.cast_block(0, 3), Some("locked"));
    assert_eq!((game.players[0].cooldown[3], game.players[0].mana), (0.0, mana));
    game.step(&[(0, Input::default())], 1.0 / 60.0, &mut events);
    game.players[0].level = ULTIMATE_LEVELS[0];
    game.step(&[(0, rank_up)], 1.0 / 60.0, &mut events);
    assert_eq!((game.players[0].ranks[3], game.players[0].points), (1, 0));
    game.players[0].mana = full_mana(&game, 0);
    assert!(game.cast(0, 3, 0.0, &mut events),
        "the Rift has not opened and the ultimate still casts");
    let spec = ability_spec(game.players[0].champ, 3);
    assert_eq!(game.players[0].cooldown[3], spec.cooldown_at(3, 1, 0.0));
    assert_eq!(game.players[0].mana, full_mana(&game, 0) - spec.mana);
}
#[test]
fn rune_bolt_is_a_dodgeable_travelling_skillshot() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 19);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 2;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    let mut events = Vec::new();
    game.cast(0, 0, 0.0, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "casting alone must not apply damage");
    game.step_skillshots(0.4, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "a sideways shot must miss");
    game.players[0].cooldown[0] = 0.0;
    game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events);
    game.step_skillshots(0.04, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "the bolt has flight time");
    game.step_skillshots(0.3, &mut events);
    assert!(game.players[1].hp < full_hp(&game, 1));
    let impact = events.iter()
        .find(|event| event["kind"] == "pet_arena_shot_impact")
        .expect("expected pet_arena_shot_impact event");
    let ix = impact["x"].as_f64().unwrap() as f32;
    let iz = impact["z"].as_f64().unwrap() as f32;
    assert!((ix - 4.0).abs() < 0.01 && iz.abs() < 0.01,
        "impact should center on struck champion (4.0, 0.0), got ({ix}, {iz})");
}
#[test]
fn stationary_champion_faces_attack_target_then_returns_to_movement_facing() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 43);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 2;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    let yaw = game.snapshot()["players"][0]["yaw"].as_f64().unwrap() as f32;
    assert!((yaw-std::f32::consts::FRAC_PI_2).abs() < 0.001);
    game.time += 0.56;
    assert!(game.snapshot()["players"][0]["yaw"].is_null());
    game.players[0].lock = 0.0;
    game.cast(0, 0, -std::f32::consts::FRAC_PI_2, &mut events);
    let cast_yaw = game.snapshot()["players"][0]["yaw"].as_f64().unwrap() as f32;
    assert!((cast_yaw+std::f32::consts::FRAC_PI_2).abs() < 0.001);
}
#[test]
fn seed_bomb_arms_before_burst_and_only_hits_enemies() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(0)];
    let mut game = arena(1, &contestants, 40);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 9;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(6.0, 0.0);
    game.players[2].runner = Runner::at(6.0, 0.0);
    let mut events = Vec::new();
    game.cast(0, 1, std::f32::consts::FRAC_PI_2, &mut events);
    assert_eq!(game.skillshots.len(), 0);
    assert_eq!(game.seed_traps.len(), 1);
    assert!(game.snapshot()["seed_traps"][0]["arm"].as_f64().unwrap() > 0.0);
    game.step_traps(0.2, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    game.step_traps(POD_ARM - 0.2 + 0.05, &mut events);
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert_eq!(game.players[2].hp, full_hp(&game, 2));
    assert!(game.seed_traps.is_empty());
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_blast"
        && event["champ"] == 9 && event["slot"] == 1));
}
#[test]
fn sunhound_roar_hits_a_cone_and_shields_only_on_contact() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(1),
        Contestant::person(3).on_team(1), Contestant::person(4).on_team(0)];
    let mut game = arena(1, &contestants, 45);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 7;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(3.0, 0.0);
    game.players[2].runner = Runner::at(3.0, 1.0);
    game.players[3].runner = Runner::at(-2.0, 0.0);
    game.players[4].runner = Runner::at(2.0, 0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 82, team: 1, lane: 0,
        x: 3.0, z: -1.0, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    game.cast(0, 1, std::f32::consts::FRAC_PI_2, &mut events);
    assert!(game.players[1].hp < full_hp(&game, 1) && game.players[2].hp < full_hp(&game, 2));
    assert_eq!(game.players[3].hp, full_hp(&game, 3));
    assert_eq!(game.players[4].hp, full_hp(&game, 4));
    let roar = ability_spec(7, 1);
    let stats = game.players[0].stats();
    assert_eq!(game.players[1].effects.left(EffectKind::Stun), roar.stun_seconds());
    assert_eq!(game.players[0].effects.shield(),
        roar.shield_at(1, 1, &stats, stats.health) * 2.0, "one shield for each champion hit");
    assert!(close(game.minions[0].hp, 80.0 - roar.damage_at(1, 1, &stats)));
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_roar"));

    game.players[0].effects.remove(EffectKind::Shield);
    game.players[0].cooldown[1] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    game.cast(0, 1, 0.0, &mut events);
    assert_eq!(game.players[0].effects.shield(), 0.0);
    game.players[0].champ = 3;
    game.players[0].cooldown[1] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    game.cast(0, 1, 0.0, &mut events);
    let stats = game.players[0].stats();
    assert_eq!(game.players[0].effects.shield(),
        ability_spec(3, 1).shield_at(1, 1, &stats, stats.health));
}
#[test]
fn seed_bomb_respects_jungle_walls_and_sparring_bot() {
    let mut game = arena(1, &[Contestant::person(0).on_team(0)], 41);
    game.players[0].selected = true;
    game.players[0].champ = 9;
    game.players[0].runner = Runner::at(-31.0, 0.0);
    let mut events = Vec::new();
    game.cast(0, 1, 0.0, &mut events);
    game.step_traps(POD_ARM + 0.05, &mut events);
    assert_eq!(game.spar[0].hp,
        SPAR_HP - ability_spec(9, 1).damage_at(1, 1, &game.players[0].stats()));
    assert!(game.seed_traps.is_empty());

    game.time = DRAFT - 0.01;
    game.players[0].cooldown[1] = 0.0;
    game.cast(0, 1, 0.0, &mut events);
    assert_eq!(game.seed_traps.len(), 1);
    game.step(&[], 0.02, &mut events);
    assert!(game.seed_traps.is_empty(), "draft traps must not enter the match");

    game.time = DRAFT + 20.0;
    game.players[0].runner = Runner::at(0.0, 14.0);
    game.players[0].cooldown[1] = 0.0;
    game.cast(0, 1, 0.0, &mut events);
    let trap = &game.seed_traps[0];
    assert!(crownfall_line_clear((0.0, 14.0), (trap.x, trap.z)));
    assert!(!inside_jungle_wall(trap.x, trap.z, 0.0));
    game.step_traps(POD_SECONDS + 0.1, &mut events);
    assert!(game.seed_traps.is_empty());
}
#[test]
fn voltkit_auto_shots_follow_the_ordered_target() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 21);
    game.time = DRAFT + 35.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    assert_eq!(game.skillshots.len(), 1);
    game.players[1].runner = Runner::at(4.0, 1.0);
    game.step_skillshots(0.3, &mut events);
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert_eq!(game.players[0].auto_cd, 1.0 / CHAMPION_STATS[5].attack_speed);
    assert!(game.players[0].auto_cd < base_stats(0, 1).attack_interval(),
        "the carry attacks more often than a caster");
}
#[test]
fn moving_cancels_autos_and_stopping_in_range_fires() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 72);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.auto_attack(0, true, &mut events);
    assert!(game.skillshots.is_empty());
    game.players[0].runner.vx = 2.0;
    game.auto_attack(0, false, &mut events);
    assert_eq!(game.skillshots.len(), 1);
    assert_eq!(game.players[0].runner.speed(), 0.0);
    assert!(game.players[0].auto_cd > 0.0);
}
#[test]
fn auto_windup_is_visible_and_movement_cancels_before_release() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 73);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.step_auto(0, false, 0.02, &mut events);
    assert!(game.players[0].auto_windup > 0.0);
    assert!(game.skillshots.is_empty());
    assert_eq!(game.players[0].cast, 6);
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_auto_windup"
        && event["x"] == 0.0 && event["z"] == 0.0
        && event["target_x"] == 4.0 && event["target_z"] == 0.0));
    game.step_auto(0, true, 0.02, &mut events);
    assert_eq!(game.players[0].auto_windup, 0.0);
    assert!(game.skillshots.is_empty());
    game.step_auto(0, false, 0.02, &mut events);
    let wind_up = attack_wind_up(5, game.players[0].stats().attack_interval());
    game.step_auto(0, false, wind_up, &mut events);
    assert_eq!(game.skillshots.len(), 1);
}
#[test]
fn a_committed_melee_auto_releases_when_the_target_walks_a_short_distance() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 74);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 3;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(2.4, 0.0);
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.step_auto(0, false, 0.02, &mut events);
    assert!(game.players[0].auto_windup > 0.0);
    game.players[1].runner = Runner::at(3.7, 0.0);
    game.step_auto(0, false, 0.5, &mut events);
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_auto"
        && event["target"] == "champion"));
}
#[test]
fn a_committed_auto_does_not_reach_a_target_that_escapes_far_away() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 75);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 3;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(2.4, 0.0);
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.step_auto(0, false, 0.02, &mut events);
    game.players[1].runner = Runner::at(5.0, 0.0);
    game.step_auto(0, false, 0.5, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    assert!(!events.iter().any(|event| event["kind"] == "pet_arena_auto"
        && event["target"] == "champion"));
}
#[test]
fn unavailable_ability_does_not_cancel_an_auto_windup() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 76);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[0].cooldown[0] = 5.0;
    let target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.step_auto(0, false, 0.02, &mut events);
    assert!(game.players[0].auto_windup > 0.0);
    game.step(&[(0, Input { fire: true, arena_target: target,
        ..Default::default() })], 0.02, &mut events);
    assert!(game.players[0].auto_windup > 0.0);
    assert!(!events.iter().any(|event| event["kind"] == "pet_arena_cast"));
    for _ in 0..2 {
        game.step(&[(0, Input { arena_target: target,
            ..Default::default() })], 0.1, &mut events);
    }
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_auto_launch"
        && event["seat"] == 0));

    game.players[0].cooldown[0] = 0.0;
    game.players[0].auto_cd = 0.0;
    game.step_auto(0, false, 0.02, &mut events);
    let windup_before = game.players[0].auto_windup;
    assert!(windup_before > 0.0);
    game.step(&[(0, Input { fire: true, arena_target: target,
        ..Default::default() })], 0.02, &mut events);
    assert!(game.players[0].auto_windup > 0.0 && game.players[0].auto_windup < windup_before,
        "casting an ability keeps the in-progress auto-attack windup advancing without resetting it");
    assert!(events.iter().any(|event| event["kind"] == "crownfall_cast_start"
        && event["seat"] == 0), "the press starts Volt Shot's cast time");
}
#[test]
fn auto_windup_does_not_switch_to_a_tower_when_its_minion_target_dies() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 74);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[0].champ = 3;
    let tower = game.towers.iter().position(|t|
        t.team == 1 && t.lane == Some(1) && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    game.players[0].runner = Runner::at(x - 2.0, z);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 10, team: 1, lane: 1,
        x: x - 1.0, z, hp: 12.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let tower_hp = game.towers[tower].hp;
    let mut events = Vec::new();
    game.step_auto(0, false, 0.02, &mut events);
    assert!(game.players[0].auto_windup > 0.0);
    game.minions[0].hp = 0.0;
    game.step_auto(0, false, 0.5, &mut events);
    assert_eq!(game.towers[tower].hp, tower_hp);
    assert!(!events.iter().any(|event| event["kind"] == "crownfall_tower_hit"));
}
#[test]
fn auto_windup_keeps_its_original_minion_when_another_moves_closer() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 75);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[0].champ = 3;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 10, team: 1, lane: 1,
        x: 1.0, z: 0.0, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 11, team: 1, lane: 1,
        x: 5.0, z: 0.0, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    game.step_auto(0, false, 0.02, &mut events);
    assert!(game.players[0].auto_windup_target.is_some());
    game.minions[1].x = 0.4;
    assert_eq!(game.snapshot_for(Some(0)).unwrap()["auto_target"],
        json!({"kind":"minion","index":0}));
    game.step_auto(0, false, 0.5, &mut events);
    assert!(game.minions[0].hp < 80.0);
    assert_eq!(game.minions[1].hp, 80.0);
}
#[test]
fn champion_spell_cadence_and_q_upgrades_change_the_cast() {
    let mut game = arena(1, &[Contestant::person(0).on_team(0)], 74);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[0].champ = 2;
    let mut events = Vec::new();
    game.cast(0, 0, 0.0, &mut events);
    let mage_cd = game.players[0].cooldown[0];
    let base_damage = game.skillshots.last().unwrap().damage;
    assert!(mage_cd > 2.0);
    game.players[0].champ = 5;
    game.players[0].cooldown[0] = 0.0;
    game.cast(0, 0, 0.0, &mut events);
    assert!(game.players[0].cooldown[0] > mage_cd);
    game.players[0].champ = 2;
    game.players[0].cooldown[0] = 0.0;
    game.players[0].ranks[0] = 2;
    game.cast(0, 0, 0.0, &mut events);
    assert!(game.skillshots.last().unwrap().damage > base_damage);
    assert!(game.players[0].cooldown[0] < mage_cd);
}
#[test]
fn projectile_damage_keeps_its_cast_scaling_after_the_caster_starts_an_auto() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut damage = Vec::new();
    for later_cast in [0, 4] {
        let mut game = arena(1, &contestants, 44);
        game.time = DRAFT + 20.0;
        for player in &mut game.players { player.selected = true; }
        game.players[0].champ = 2;
        game.players[0].ranks[0] = 2;
        game.players[0].runner = Runner::at(0.0, 0.0);
        game.players[1].runner = Runner::at(4.0, 0.0);
        let mut events = Vec::new();
        assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
        game.players[0].cast = later_cast;
        game.step_skillshots(0.25, &mut events);
        let hit = events.iter().find(|event| event["kind"] == "pet_arena_hit").unwrap();
        assert_eq!(hit["champ"], 2);
        assert_eq!(hit["cast"], 0);
        damage.push(full_hp(&game, 1) - game.players[1].hp);
    }
    let bolt = ability_spec(2, 0).damage_at(0, 2, &base_stats(2, 1));
    assert!(bolt > ability_spec(2, 0).damage_at(0, 1, &base_stats(2, 1)));
    assert!(close(damage[0], bolt * mitigation(base_stats(3, 1).resist, 0.0)));
    assert!((damage[0] - damage[1]).abs() < 0.01);
}
#[test]
fn runewisp_binding_sigils_set_up_rune_bolts_without_leaking_through_fog() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 48);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 2;
    game.players[0].mana = 80.0;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    let mut events = Vec::new();
    assert!(game.cast(0, 1, std::f32::consts::FRAC_PI_2, &mut events));
    game.step_skillshots(0.25, &mut events);
    let mark = game.players[1].effects.find(EffectKind::Mark, Some(0), 1).copied().unwrap();
    assert_eq!(mark.left, RUNE_MARK_SECONDS);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_rune_mark"));
    let before_q = game.players[1].hp;
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    game.step_skillshots(0.25, &mut events);
    let bolt = ability_spec(2, 0).damage_at(0, 1, &game.players[0].stats());
    assert!(close(before_q - game.players[1].hp,
        (bolt + ability_spec(2, 0).power_at(0, 1) + 0.2 * game.players[0].stats().spell)
            * mitigation(game.players[1].stats().resist, 0.0)));
    assert!(close(game.players[0].mana,
        80.0 - ability_spec(2, 1).mana - ability_spec(2, 0).mana + RUNE_FLOW_MANA));
    assert!(!game.players[1].effects.has(EffectKind::Mark));
    assert!(events.iter().any(|event| event["kind"] == "crownfall_rune_burst"));

    game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), 1, RUNE_MARK_SECONDS, 0.0));
    game.players[1].runner = Runner::at(30.0, 0.0);
    game.players[1].effects.remove(EffectKind::Reveal);
    let hidden = game.snapshot_for(Some(0)).unwrap();
    assert_eq!(hidden["players"][1]["hidden"], true);
    assert!(hidden["players"][1]["rune_mark"].is_null());
}
#[test]
fn runewisp_bot_waits_for_its_sigil_before_firing_a_bolt() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 50);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 2;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[1].hp = 65.0;
    // Warp and Arc Storm are spent, so only the sigil and the bolt are left to choose from.
    game.players[0].cooldown[2] = 30.0;
    game.players[0].cooldown[3] = 60.0;
    let first = game.bot_input(0, 1.0 / 60.0);
    assert!(first.jump);
    assert!(!first.fire);
    let mut events = Vec::new();
    assert!(game.cast(0, 1, first.yaw, &mut events));
    let flying = game.bot_input(0, 1.0 / 60.0);
    assert!(!flying.fire);
    game.step_skillshots(0.25, &mut events);
    assert!(game.players[1].effects.find(EffectKind::Mark, Some(0), 1).is_some());
    let marked = game.bot_input(0, 1.0 / 60.0);
    assert!(marked.fire);
}
#[test]
fn expired_or_blocked_rune_marks_do_not_empower_a_bolt() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    for blocked in [false, true] {
        let mut game = arena(1, &contestants, 49);
        game.time = DRAFT + 20.0;
        for player in &mut game.players { player.selected = true; }
        game.players[0].champ = 2;
        game.players[0].runner = Runner::at(0.0, 0.0);
        game.players[1].runner = Runner::at(4.0, 0.0);
        let mut events = Vec::new();
        if blocked {
            give(&mut game, 1, EffectKind::Untouchable, 1.0);
            assert!(game.cast(0, 1, std::f32::consts::FRAC_PI_2, &mut events));
            game.step_skillshots(0.25, &mut events);
            assert!(!game.players[1].effects.has(EffectKind::Mark));
            game.players[1].effects.remove(EffectKind::Untouchable);
        } else {
            game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), 1, 0.01, 0.0));
            game.step_effects(0.02, &mut events);
            assert!(!game.players[1].effects.has(EffectKind::Mark));
        }
        let before = game.players[1].hp;
        let mana = game.players[0].mana;
        assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
        game.step_skillshots(0.25, &mut events);
        let bolt = ability_spec(2, 0).damage_at(0, 1, &game.players[0].stats());
        assert!(close(before - game.players[1].hp,
            bolt * mitigation(game.players[1].stats().resist, 0.0)));
        assert!(close(game.players[0].mana, mana - ability_spec(2, 0).mana));
        assert!(!events.iter().any(|event| event["kind"] == "crownfall_rune_burst"));
    }
}
#[test]
fn delayed_blasts_and_seed_traps_keep_their_spell_scaling() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    for (champion, slot) in [(0, 3), (9, 1)] {
        let mut damage = Vec::new();
        for (later_cast, later_rank) in [(slot, 2), (4, 3)] {
            let mut game = arena(1, &contestants, 46);
            game.time = RIFT_UNLOCK;
            for player in &mut game.players { player.selected = true; }
            game.players[0].champ = champion;
            game.players[0].ranks[slot as usize] = 2;
            game.players[0].runner = Runner::at(0.0, 0.0);
            game.players[1].runner = Runner::at(1.0, 0.0);
            game.players[0].cast = later_cast;
            game.players[0].ranks[slot as usize] = later_rank;
            let mut events = Vec::new();
            if slot == 3 {
                // Outside Cinderfall's core, so only the damage worked out at the cast lands.
                game.add_zone(0, ZoneKind::Cinderfall, (2.5, 0.0), 3.0, 0.0, 0.0, 100.0);
                game.step_zones(0.01, &mut events);
            } else {
                game.seed_traps.push(Trap { owner:0, champ:9, damage:100.0, x:1.0, z:0.0,
                    arm:0.0, remaining:7.0, scale:1.0 });
                game.step_traps(0.01, &mut events);
            }
            damage.push(full_hp(&game, 1) - game.players[1].hp);
        }
        assert!(close(damage[0], 100.0 * mitigation(base_stats(3, 1).resist, 0.0)),
            "the damage worked out at the cast is what lands");
        assert!((damage[0] - damage[1]).abs() < 0.01);
    }
}
#[test]
fn ranged_basic_attack_travels_before_damage_and_last_hit_rewards() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 44);
    game.time = DRAFT + 20.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 2;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    assert_eq!(game.skillshots.len(), 1);
    game.step_skillshots(0.06, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    game.step_skillshots(0.18, &mut events);
    assert!(close(game.players[1].hp, full_hp(&game, 1)
        - game.players[0].stats().attack * mitigation(game.players[1].stats().armor, 0.0)));
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_auto_launch"));

    game.players[0].auto_cd = 0.0;
    game.players[0].lock = 0.0;
    game.players[0].arena_target = None;
    game.players[1].runner = Runner::at(30.0, 0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 79, team: 1, lane: 0,
        x: 4.0, z: 0.0, hp: 20.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let gold_before = game.players[0].gold;
    let mana_before = game.players[0].mana;
    game.auto_attack(0, false, &mut events);
    assert_eq!(game.minions[0].hp, 20.0);
    assert_eq!(game.players[0].last_hits, 0);
    game.step_skillshots(0.25, &mut events);
    assert!(game.minions[0].hp <= 0.0);
    assert_eq!(game.players[0].last_hits, 1);
    let gold = (f32::from(PetKind::Lantern.stats().gold) * CLASH_PET_GOLD).round() as u16;
    assert_eq!(game.players[0].gold, gold_before + gold);
    assert_eq!(game.players[0].mana, mana_before, "a last hit returns no mana");
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_farm"
        && event["gold"] == gold && event["pet"] == "lantern"));
}
#[test]
fn ultimate_blast_goes_where_it_is_aimed() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 26);
    game.time = RIFT_UNLOCK;
    game.rift = Rift::new(false);
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].champ = 2;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(0.0, 5.0);
    let mut events = Vec::new();
    // Arc Storm is a standing zone that strikes once a second.
    game.cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events);
    for _ in 0..60 { game.step_zones(0.02, &mut events); }
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "a badly aimed ultimate must miss");
    assert!(!game.players[1].effects.has(EffectKind::Silence));
    game.players[0].mana = full_mana(&game, 0);
    game.players[0].cooldown[3] = 0.0;
    game.cast(0, 3, 0.0, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    for _ in 0..60 { game.step_zones(0.02, &mut events); }
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_blast"));
}
#[test]
fn whiteout_slows_victims_and_reduces_movement_while_inside() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 91);
    game.time = RIFT_UNLOCK;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 6;
    game.players[0].runner = Runner::at(-20.0, 25.0);
    game.players[1].runner = Runner::at(-19.0, 25.0);
    let mut events = Vec::new();
    game.add_zone(0, ZoneKind::Whiteout, (-19.0, 25.0), 4.2, 0.0, 4.0, 20.0);
    game.step_zones(0.02, &mut events);
    let whiteout = ability_spec(6, 3);
    let slow = whiteout.power_at(3, 1);
    assert_eq!(whiteout.control.map(|control| control.kind), Some(EffectKind::Stun));
    assert_eq!(game.players[1].effects.slow(), slow);
    assert!(slow > CHILL_SLOW, "the storm slows harder than a Chill");
    assert!(!game.players[1].effects.cannot_move(), "a slow holds nobody in place");
    assert!(num(&game.snapshot()["players"][1]["chill"]) > 0.0);
    assert!(close(game.players[1].speed(),
        game.players[1].stats().move_speed * (1.0 - slow)));
    let before = game.players[1].runner.x;
    game.step(&[(1, Input { stick: Stick { x:1.0, z:0.0 },
        ..Default::default() })], 0.1, &mut events);
    let slowed_step = game.players[1].runner.x - before;
    game.zones.clear();
    game.players[1].effects.remove(EffectKind::Slow);
    let before = game.players[1].runner.x;
    game.step(&[(1, Input { stick: Stick { x:1.0, z:0.0 },
        ..Default::default() })], 0.1, &mut events);
    let normal_step = game.players[1].runner.x - before;
    assert!(slowed_step > 0.0 && normal_step > slowed_step * 1.5);
}
#[test]
fn support_ultimates_divide_healing_and_protection() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(0), Contestant::person(2).on_team(1)];
    let effects = [4, 8].map(|champ| {
        let mut game = arena(1, &contestants, 92);
        game.time = RIFT_UNLOCK;
        for player in &mut game.players { player.selected = true; }
        game.players[0].champ = champ;
        game.players[0].runner = Runner::at(-20.0, 25.0);
        game.players[1].runner = Runner::at(-18.0, 25.0);
        game.players[2].runner = Runner::at(-14.0, 30.0);
        game.players[1].hp = 100.0;
        game.players[0].mana = full_mana(&game, 0);
        let mut events = Vec::new();
        game.players[0].aim_reach = 2.0;
        assert!(game.cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events));
        for _ in 0..50 { game.step_zones(0.02, &mut events); }
        assert!(events.iter().any(|event| event["kind"] == "pet_arena_support"
            && event["target"] == 1) || champ == 4);
        if champ == 4 {
            assert!(game.players[1].effects.has(EffectKind::Fortify)
                || game.players[1].hp > 100.0);
            assert_eq!(game.players[1].effects.shield(), 0.0, "Sanctuary does not shield");
        } else {
            assert_eq!(game.players[1].hp, 100.0, "High Tide does not heal");
        }
        (game.players[1].hp, game.players[1].effects.shield())
    });
    assert!(effects[0].0 > effects[1].0, "Sanctuary heals more");
    assert!(effects[1].1 > effects[0].1, "High Tide shields more");
}
#[test]
fn groundbreak_is_an_aimed_close_cone_instead_of_a_traveling_blast() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(1)];
    let mut game = arena(1, &contestants, 79);
    game.time = RIFT_UNLOCK;
    game.rift = Rift::new(false);
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 3;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(0.0, 3.0);
    game.players[2].runner = Runner::at(3.0, 0.0);
    let mut events = Vec::new();
    assert!(game.cast(0, 3, 0.0, &mut events));
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert_eq!(game.players[1].effects.left(EffectKind::Stun), STUN_HEAVY);
    assert_eq!(game.players[2].hp, full_hp(&game, 2));
    assert!(!game.players[2].effects.has(EffectKind::Stun));
    assert!(game.skillshots.is_empty());
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_groundbreak"));
}
#[test]
fn overload_rail_pierces_aligned_targets_but_stops_at_jungle_walls() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(1), Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 80);
    game.time = RIFT_UNLOCK;
    game.rift = Rift::new(false);
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 5;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(0.0, 4.0);
    game.players[2].runner = Runner::at(0.0, 7.0);
    game.players[3].runner = Runner::at(2.0, 6.0);
    let mut events = Vec::new();
    assert!(game.cast(0, 3, 0.0, &mut events));
    assert!(game.players[1].hp < full_hp(&game, 1) && game.players[2].hp < full_hp(&game, 2));
    assert_eq!(game.players[3].hp, full_hp(&game, 3));
    assert!(game.skillshots.is_empty());
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_rail"));
    game.players[0].runner = Runner::at(9.0, 20.5);
    game.players[1].runner = Runner::at(9.0, 26.5);
    game.players[1].hp = full_hp(&game, 1);
    game.players[0].cooldown[3] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    assert!(game.cast(0, 3, 0.0, &mut events));
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    let rail = events.iter().rev().find(|event| event["kind"] == "pet_arena_rail").unwrap();
    assert!(rail["target_z"].as_f64().unwrap() < 22.0);
}
#[test]
fn shadepaw_final_cut_executes_one_damaged_target_and_can_miss() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(1)];
    let mut game = arena(1, &contestants, 46);
    game.time = RIFT_UNLOCK;
    game.rift = Rift::new(false);
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = 1;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(2.0, 0.0);
    game.players[1].hp = 60.0;
    game.players[2].runner = Runner::at(2.4, 0.5);
    let mut events = Vec::new();
    // Final Cut is targeted: aimed away from everyone it is not cast at all.
    assert!(!game.cast(0, 3, std::f32::consts::PI, &mut events));
    for _ in 0..20 { game.step_travel(0, 0.02, &mut events); }
    assert_eq!(game.players[1].hp, 60.0);
    assert_eq!(game.players[2].hp, full_hp(&game, 2));
    assert_eq!(game.players[0].cooldown[3], 0.0);

    game.players[0].mana = full_mana(&game, 0);
    assert!(game.cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..20 { game.step_travel(0, 0.02, &mut events); }
    assert_eq!(game.players[1].hp, 0.0);
    assert_eq!(game.players[2].hp, full_hp(&game, 2));
    assert_eq!(game.players[0].score, 1);
    assert_eq!(events.iter().filter(|event| event["kind"] == "pet_arena_finisher").count(), 1);
}
#[test]
fn healer_aims_mend_at_one_ally() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(0), Contestant::person(2).on_team(0)];
    let mut game = arena(1, &contestants, 29);
    game.time = DRAFT + 25.0;
    for p in &mut game.players { p.selected = true; p.hp = 100.0; }
    game.players[0].champ = 4;
    game.players[0].runner = Runner::at(0.0,0.0);
    game.players[1].runner = Runner::at(4.0,0.0);
    game.players[2].runner = Runner::at(0.0,4.0);
    let mut events = Vec::new();
    game.cast(0,1,std::f32::consts::FRAC_PI_2,&mut events);
    assert_eq!(game.players[1].hp,
        100.0 + ability_spec(4, 1).heal_at(1, 1, &game.players[0].stats()));
    assert_eq!(game.players[2].hp,100.0);
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_support"
        && event["effect"] == "mend" && event["target"] == 1));

    game.players[0].champ = 8;
    game.players[0].cooldown[1] = 0.0;
    give_shield(&mut game, 1, 30.0);
    // Bubble picks its ally the way Mend does: the one the aim points at.
    game.cast(0, 1, 0.0, &mut events);
    let bubble = ability_spec(8, 1);
    let caster = game.players[0].stats();
    assert_eq!(game.players[2].hp, 100.0);
    assert_eq!(game.players[2].effects.shield(),
        bubble.shield_at(1, 1, &caster, full_hp(&game, 2)));
    assert_eq!(game.players[1].effects.shield(), 30.0);
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_support"
        && event["effect"] == "bubble" && event["target"] == 2));
    game.players[1].runner = Runner::at(25.0, 0.0);
    game.players[2].runner = Runner::at(0.0, 25.0);
    game.players[0].cooldown[1] = 0.0;
    game.cast(0, 1, 0.0, &mut events);
    assert_eq!(game.players[0].effects.shield(), bubble.shield_at(1, 1, &caster, caster.health));
}
#[test]
fn support_mobility_helps_allies_without_generic_dash_damage() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(0)];
    let mut game = arena(1, &contestants, 29);
    game.time = DRAFT + 25.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(6.0, 0.0);
    game.players[2].runner = Runner::at(5.5, 0.0);
    game.players[2].hp = 100.0;
    game.players[0].champ = 4;
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 1, lane: 0,
        x: 6.0, z: 0.0, hp: LANTERN_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let mut events = Vec::new();
    assert!(game.cast(0, 2, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..30 {
        game.step_zones(0.02, &mut events);
    }
    assert_eq!(game.players[2].hp,
        100.0 + ability_spec(4, 2).heal_at(2, 1, &game.players[0].stats()));
    assert!(game.players[2].effects.has(EffectKind::Haste));
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_support"
        && event["target"] == 2 && event["effect"] == "mend"));

    // Whirlpool pulls enemies inward and damages/soaks them without shielding allies.
    game.players[0].champ = 8;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[0].cooldown[2] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    game.players[0].aim_reach = 4.0;
    game.players[1].runner = Runner::at(5.5, 0.0);
    let hp_before = game.players[1].hp;
    events.clear();
    assert!(game.cast(0, 2, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..30 {
        game.step_zones(0.02, &mut events);
    }
    assert_eq!(game.players[2].effects.shield(), 0.0);
    assert!(game.players[1].hp < hp_before);
    assert!(game.players[1].runner.x < 5.4, "pulled toward whirlpool center: {}", game.players[1].runner.x);
    assert!(game.players[1].effects.mark(TAG_SOAK).is_some());

    game.players[0].champ = 4;
    game.players[0].cooldown[2] = 0.0;
    game.players[0].mana = full_mana(&game, 0);
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(30.0, 0.0);
    game.players[1].effects.clear();
    game.players[2].hp = 100.0;
    game.players[2].hurt_at = game.time;
    // With Mend spent, Slipstream is how she reaches the hurt ally.
    game.players[0].cooldown[1] = 5.0;
    let rescue = game.bot_input(0, 1.0 / 60.0);
    assert!(rescue.crouch);
    assert!((rescue.yaw - std::f32::consts::FRAC_PI_2).abs() < 0.01);
}
#[test]
fn explicit_attack_order_tracks_the_exact_enemy() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1,0.7).on_team(1)];
    let mut game = arena(1, &contestants, 8);
    game.time = DRAFT;
    game.players[0].selected = true;
    game.players[0].runner = Runner::at(0.0,0.0);
    game.players[1].runner = Runner::at(2.0,0.0);
    game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 42, team: 1, lane: 0,
        x: 1.0, z: 0.0, hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.players[0].arena_target = Some(ArenaTarget::Champion { seat: 1 });
    assert_eq!(game.auto_target(0), Some(AutoTarget::Champion(1)));
    game.auto_attack(0, false, &mut Vec::new());
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert_eq!(game.minions[0].hp,80.0);
    game.players[0].auto_cd = 0.0;
    game.players[0].lock = 0.0;
    game.players[0].arena_target = Some(ArenaTarget::Minion { id: 42 });
    assert_eq!(game.auto_target(0), Some(AutoTarget::Minion(0)));
    game.auto_attack(0, false, &mut Vec::new());
    assert!(game.minions[0].hp < 80.0);
    game.players[0].arena_target = Some(ArenaTarget::Minion { id: 99 });
    assert_eq!(game.auto_target(0), None);
}
#[test]
fn two_lanes_spawn_minions_and_farming_levels_champions() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
        Contestant::person(2).on_team(0),
        Contestant::bot(3, 0.7).on_team(1),
    ];
    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT;
    game.players[0].selected = true;
    game.minion_wave = 0.0;
    game.step(&[], 1.0 / 60.0, &mut Vec::new());
    for lane in 0..2 {
        for team in 0..2 {
            let wave = game.minions.iter().filter(|m| m.lane == lane && m.team == team)
                .map(|m| m.kind).collect::<Vec<_>>();
            assert_eq!(wave, [PetKind::Guard, PetKind::Guard, PetKind::Lantern, PetKind::Lantern],
                "a first wave is two guards and two lanterns");
        }
    }
    assert_eq!(game.minions.len(), 16);
    assert!(game.minions.iter().all(|m| m.hp == m.kind.stats().health && m.max_hp == m.hp));
    let target = game
        .minions
        .iter()
        .find(|m| m.team == 1 && m.lane == 0)
        .unwrap()
        .clone();
    game.players[0].runner.x = target.x - 3.0;
    game.players[0].runner.z = target.z;
    game.damage_minions(
        0,
        2000.0,
        None,
        8.0,
        std::f32::consts::FRAC_PI_2,
        0.6,
        &mut Vec::new(),
    );
    game.step_minions(0.01, &mut Vec::new());
    assert!(game.players[0].xp > 0);
    assert!(game.players[0].xp < xp_to_next_level(1));
    game.gain_xp(0, xp_to_next_level(1) + xp_to_next_level(2), &mut Vec::new());
    assert_eq!(game.players[0].level, 3);
    assert_eq!(game.players[0].points, game.players[0].level - 1);
    game.minions.clear();
    game.step(
        &[(
            0,
            Input {
                pitch: -0.2,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut Vec::new(),
    );
    assert_eq!(game.players[0].ranks[1], 2);
    assert_eq!(game.players[0].points, game.players[0].level - 2);
}
#[test]
fn a_wave_sets_out_from_the_base_end_even_past_a_destroyed_outer_tower() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT + 301.0;
    game.minion_wave = 0.0;
    let outer = game.towers.iter().position(|tower| tower.team == 1
        && tower.lane == Some(0) && tower.tier == 0).unwrap();
    game.towers[outer].hp = 0.0;
    game.step_minions(0.01, &mut Vec::new());
    assert!(!game.minions.is_empty());
    assert!(game.minions.iter().filter(|m| m.team == 0).all(|m| m.x < -30.0));
    assert!(game.minions.iter().filter(|m| m.team == 1).all(|m| m.x > 30.0));
}
#[test]
fn lane_minions_defend_a_champion_then_resume_the_wave() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 5);
    game.time = DRAFT + 20.0;
    game.minion_wave = 10.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    // Not Thornhide: Bramble Coat would answer the scripted basic attack.
    game.players[0].champ = 4;
    game.players[0].hp = full_hp(&game, 0);
    game.players[0].runner = Runner::at(-4.0, LANE_Z[0]);
    game.players[1].runner = Runner::at(-3.0, LANE_Z[0]);
    game.minions.extend([
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 1, team: 0, lane: 0, x: -4.0, z: LANE_Z[0],
            hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
        Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: 2, team: 1, lane: 0, x: -3.0, z: LANE_Z[0],
            hp: 80.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None },
    ]);
    let mut events = Vec::new();
    game.step_minions(0.1, &mut events);
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
    assert_eq!(game.minions[1].hp, 80.0);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack"
        && event["target_id"] == 2));
    game.step_minions(MINION_SHOT_FLIGHT, &mut events);
    assert!(game.minions[1].hp < 80.0);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_hit"
        && event["minion_shot"] == true && event["id"] == 2));

    game.minions[0].attack = 0.0;
    let enemy_minion_hp = game.minions[1].hp;
    hit(&mut game, 1, 0, 10.0, &mut events);
    give_shield(&mut game, 1, 2.0);
    game.step_minions(0.1, &mut events);
    let pet_hit = PetKind::Lantern.stats().pet_damage * PET_CHAMPION_SHARE
        * mitigation(game.players[1].stats().armor, 0.0);
    assert_eq!(game.players[1].effects.shield(), 0.0);
    assert!(close(game.players[1].hp, full_hp(&game, 1) - (pet_hit - 2.0)));
    assert_eq!(game.minions[1].hp, enemy_minion_hp);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack"));

    game.time += 1.1;
    game.minions[0].attack = 0.0;
    let hp = game.players[1].hp;
    game.step_minions(0.1, &mut events);
    assert_eq!(game.players[1].hp, hp);
    game.step_minions(MINION_SHOT_FLIGHT, &mut events);
    assert!(game.minions[1].hp < enemy_minion_hp);
}
#[test]
fn a_minion_breakthrough_cannot_skip_the_tower_chain() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
    ];
    let mut game = arena(1, &contestants, 4);
    game.time = CROWN_SHIELD_END;
    game.players[1].selected = true;
    game.players[1].runner.x = 38.0;
    game.players[1].runner.z = LANE_Z[0] - PET_LEASH - 1.0;
    game.minions.push(Minion {
        kind: PetKind::Lantern, max_hp: LANTERN_HP,
        id: 1,
        team: 0,
        lane: 0,
        x: 37.99,
        z: LANE_Z[0],
        hp: 80.0,
        attack: 0.0,
        held: 0.0, aggro: None, chase: None, surged: false, camp: None
    });
    let mut events = Vec::new();
    game.step_minions(0.1, &mut events);
    assert_eq!(game.crown_hp[1], game.crown_max_hp());
    assert_eq!(game.players[1].xp, 0);
    assert!(game.minions.is_empty());
    assert!(!events.iter().any(|event| event["kind"] == "pet_crown_hit"));
}
#[test]
fn crown_health_decides_a_timed_match() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
    ];
    let mut game = arena(1, &contestants, 4);
    game.crown_hp = [120.0, 80.0];
    game.finish();
    assert_eq!(game.placements(), Some(vec![vec![0], vec![1]]));
    game.result = None;
    game.crown_hp = [120.0, 120.0];
    game.finish();
    assert_eq!(game.placements(), Some(vec![vec![0, 1]]));
}
#[test]
fn every_champion_and_slot_has_a_tooltip_card_with_numbers() {
    for champion in 0..CHAMPIONS.len() {
        for slot in 0..4 {
            for rank in 1..=MAX_ABILITY_RANK[slot] {
                let stats = base_stats(champion, 1);
                let card = ability_card(champion, slot, rank, &stats);
                let label = format!("{} {} rank {rank}", CHAMPIONS[champion], card.name);
                assert_eq!(card.name, ABILITIES[champion][slot]);
                assert!(card.text.ends_with('.') && card.text.len() > 20, "{label}");
                assert!(card.text.is_ascii(), "{label} uses plain punctuation");
                assert!(!card.facts.is_empty(), "{label} lists what it does in numbers");
                assert!(card.facts.iter().all(|fact| fact.chars().any(|c| c.is_ascii_digit())),
                    "{label}: {:?}", card.facts);
                let spec = ability_spec(champion, slot);
                assert_eq!(card.mana, spec.mana_at(rank));
                assert!(card.mana > 0.0 || (champion, slot) == (VESPERWING, 3),
                    "{label} costs mana");
                assert_eq!(card.cooldown, spec.cooldown_at(slot, rank, stats.haste));
                assert!(card.cooldown > 0.0, "{label}");
                assert!(card.range > 0.0 || spec.shape == Shape::Own,
                    "{label}: only an ability cast on oneself has no range");
                if rank > 1 {
                    assert!(card.cooldown < ability_card(champion, slot, rank - 1, &stats).cooldown,
                        "{label} cools down faster than the rank before");
                }
            }
            let spec = ability_spec(champion, slot);
            let says_stun = ABILITY_TEXT[champion][slot].contains("stun");
            let has_stun = spec.stun_seconds() > 0.0
                || matches!((champion, slot), (BRAMBLEBACK, 2) | (MIRETOAD, 1)
                    | (SOOTWHISKER, 2) | (CRAGBEAVER, 1));
            assert_eq!(says_stun, has_stun,
                "{} {} text and control disagree", CHAMPIONS[champion], ABILITIES[champion][slot]);
            if spec.stun_seconds() > 0.0 {
                if champion < 14 {
                    assert!([STUN_SHORT, STUN_STANDARD, STUN_HEAVY].contains(&spec.stun_seconds()),
                        "{} {} uses one of the three stun lengths", CHAMPIONS[champion],
                        ABILITIES[champion][slot]);
                } else {
                    assert!((0.5..=2.0).contains(&spec.stun_seconds()),
                        "{} {} stun length in bounds", CHAMPIONS[champion],
                        ABILITIES[champion][slot]);
                }
            }
        }
    }
    for item in 0..ITEMS.len() {
        let spec = &ITEMS[item];
        if spec.effect.is_some() {
            assert!(item_text(item, 1, 0.0).chars().any(|c| c.is_ascii_digit()), "{}", spec.name);
        }
        assert!(!spec.class.is_empty());
        assert!(spec.builds_from.iter().all(|part| *part < item));
        assert_eq!(item_remaining_cost(item, &[0; INVENTORY_SLOTS]), spec.cost);
    }
}
#[test]
fn casts_use_the_numbers_the_tooltip_card_shows() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    for champion in 0..CHAMPIONS.len() {
        let mut game = arena(1, &contestants, 4);
        game.players[0].selected = true;
        game.players[0].champ = champion;
        game.players[0].ranks = [3, 2, 2, 2];
        game.players[0].runner.x = game.spar[0].x - 2.0;
        game.players[0].runner.z = game.spar[0].z;
        game.players[0].aim_reach = 2.0;
        let stats = game.players[0].stats();
        game.players[0].mana = stats.mana;
        assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut Vec::new()));
        let card = ability_card(champion, 0, 3, &stats);
        assert!((game.players[0].cooldown[0] - card.cooldown).abs() < 0.001);
        assert!((stats.mana - game.players[0].mana - card.mana).abs() < 0.001);
        for _ in 0..30 { game.step_skillshots(0.02, &mut Vec::new()); }
        game.step_zones(0.02, &mut Vec::new());
        let dealt = SPAR_HP - game.spar[0].hp;
        let shown = ability_spec(champion, 0).damage_at(0, 3, &stats);
        assert!((dealt - shown).abs() < 0.01, "{} Q dealt {dealt}", CHAMPIONS[champion]);
        if shown == 0.0 {
            // Sun Bite only readies the next basic attack; its card shows that bonus.
            let bonus = empowered_bonus(champion, 3, &stats);
            assert!(bonus > 0.0 && card.facts.iter().any(|fact|
                fact.contains(&format!("+{bonus:.0} "))), "{} Q card: {:?}",
                CHAMPIONS[champion], card.facts);
            continue;
        }
        assert!(card.facts.iter().any(|fact| fact.starts_with(&format!("{shown:.0} "))),
            "{} Q card: {:?}", CHAMPIONS[champion], card.facts);
    }
}
fn stunning_abilities() -> Vec<(usize, usize)> {
    (0..CHAMPIONS.len()).flat_map(|champion| (0..4).map(move |slot| (champion, slot)))
        .filter(|&(champion, slot)| ability_spec(champion, slot).stun_seconds() > 0.0)
        .collect()
}
/// Long enough for a shot to fly, a trap to arm, a circle to land and
/// Whiteout's stun to come after its two seconds inside.
fn settle(game: &mut PetArena, events: &mut Vec<Value>) {
    for _ in 0..115 {
        game.step_skillshots(0.02, events);
        game.step_traps(0.02, events);
        game.step_zones(0.02, events);
        for index in 0..game.players.len() {
            game.step_travel(index, 0.02, events);
        }
    }
}
#[test]
fn every_stunning_ability_stuns_a_champion_and_a_plain_attack_does_not() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
    ];
    let stuns = stunning_abilities();
    assert_eq!(stuns.len(), 14, "{stuns:?}");
    for (champion, slot) in stuns {
        let mut game = arena(1, &contestants, 4);
        game.time = DRAFT + MATCH_HOLD + 1.0;
        game.rift = Rift::new(false);
        for player in &mut game.players { player.selected = true; }
        game.players[0].champ = champion;
        game.players[0].runner.x = -20.0;
        game.players[0].runner.z = 34.0;
        let reach = if (champion, slot) == (9, 1) { aimed_range(champion, slot) } else { 2.0 };
        game.players[1].runner.x = -20.0 + reach;
        game.players[1].runner.z = 34.0;
        game.players[0].aim_reach = reach;
        let mut events = Vec::new();
        assert!(game.cast(0, slot, std::f32::consts::FRAC_PI_2, &mut events));
        settle(&mut game, &mut events);
        let label = format!("{} {}", CHAMPIONS[champion], ABILITIES[champion][slot]);
        let held = ability_spec(champion, slot).stun_seconds();
        let stunned = game.players[1].effects.left(EffectKind::Stun);
        assert!((stunned - held).abs() < 0.001, "{label}: {stunned}");
        let effects = &game.players[1].effects;
        assert!(effects.cannot_move() && effects.cannot_attack() && effects.cannot_cast(),
            "{label}");
        let notice = events.iter().find(|event| event["kind"] == "crownfall_stun")
            .unwrap_or_else(|| panic!("{label} sent no stun notice"));
        assert_eq!((notice["seat"].as_u64(), notice["victim"].as_u64()), (Some(0), Some(1)));
    }
    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].runner = Runner::at(-20.0, 34.0);
    game.players[1].runner = Runner::at(-18.0, 34.0);
    assert_eq!(ability_spec(game.players[0].champ, 0).control, None);
    let mut events = Vec::new();
    game.strike(0, 1, 17.0, DamageType::Physical, CAST_BASIC, None, &mut events);
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    settle(&mut game, &mut events);
    // Bramble Coat's answer to the basic attack lands on seat 0, not seat 1.
    assert_eq!(events.iter().filter(|event| event["kind"] == "pet_arena_hit"
        && event["victim"] == 1).count(), 2);
    assert!(game.players[1].hp < full_hp(&game, 1));
    assert!(game.players[1].effects.rows().iter().all(|row| !row.kind.control()),
        "a basic attack or an ability that names no control holds nobody, however briefly");
    assert_eq!(game.players[1].lock, 0.0);
    assert!(events.iter().all(|event| event["kind"] != "crownfall_stun"
        && event["kind"] != "crownfall_control"));
    assert_eq!(game.snapshot()["players"][1]["stun"], 0.0);
}
#[test]
fn every_stunning_ability_stuns_the_sparring_bot_in_the_draft() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    // Whiteout stuns a champion after two seconds inside; the sparring bot has no such clock.
    for (champion, slot) in stunning_abilities().into_iter().filter(|&shot| shot != (6, 3)) {
        let mut game = arena(1, &contestants, 4);
        game.players[0].selected = true;
        game.players[0].champ = champion;
        let reach = if (champion, slot) == (9, 1) { aimed_range(champion, slot) } else { 2.0 };
        game.players[0].runner.x = game.spar[0].x - reach;
        game.players[0].runner.z = game.spar[0].z;
        game.players[0].aim_reach = reach;
        let mut events = Vec::new();
        assert!(game.cast(0, slot, std::f32::consts::FRAC_PI_2, &mut events));
        settle(&mut game, &mut events);
        let label = format!("{} {}", CHAMPIONS[champion], ABILITIES[champion][slot]);
        let held = ability_spec(champion, slot).stun_seconds();
        assert!((game.spar[0].stun - held).abs() < 0.001,
            "{label}: {}", game.spar[0].stun);
        assert!(events.iter().any(|event| event["kind"] == "crownfall_stun"
            && event["spar"] == 0), "{label}");
        let held_at = game.spar[0].z;
        game.step_spar(0.1, &[], &mut events);
        assert_eq!(game.spar[0].z, held_at, "{label}: a stunned bot stays put");
        assert_eq!(game.snapshot()["spar"][0]["stun"], json!(game.spar[0].stun));
    }
    let mut game = arena(1, &contestants, 4);
    game.players[0].selected = true;
    game.players[0].champ = 3;
    game.players[0].runner.x = game.spar[0].x - 1.5;
    game.players[0].runner.z = game.spar[0].z;
    game.auto_attack(0, false, &mut Vec::new());
    assert_eq!(game.spar[0].hp, SPAR_HP - game.players[0].stats().attack);
    assert_eq!(game.spar[0].stun, 0.0, "a basic attack does not stun the bot");
}
#[test]
fn a_match_starts_with_every_ability_locked_and_one_point() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 4);
    assert_eq!(game.players[0].ranks, [0; 4]);
    assert_eq!((game.players[0].level, game.players[0].points), (1, 1));
    game.players[0].selected = true;
    game.players[0].runner.x = game.spar[0].x - 2.0;
    game.players[0].runner.z = game.spar[0].z;
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut Vec::new()),
        "the draft is a preview with everything usable");
    game.players[0].cooldown = [0.0; 4];
    let mana = full_mana(&game, 0);
    game.players[0].mana = mana;
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.rift = Rift::new(false);
    for slot in 0..4 {
        assert!(!game.cast(0, slot, 0.0, &mut Vec::new()), "slot {slot} is locked");
    }
    assert_eq!(game.players[0].mana, mana, "a locked ability costs nothing");
    assert_eq!(game.players[0].cooldown, [0.0; 4]);
    let rank_up = |slot: usize| Input { pitch: -(slot as f32 + 1.0) * 0.1, ..Input::default() };
    game.step(&[(0, rank_up(3))], 1.0 / 60.0, &mut Vec::new());
    assert_eq!(game.players[0].ranks[3], 0, "the ultimate waits for level six");
    game.step(&[(0, Input::default())], 1.0 / 60.0, &mut Vec::new());
    game.step(&[(0, rank_up(0))], 1.0 / 60.0, &mut Vec::new());
    assert_eq!((game.players[0].ranks, game.players[0].points), ([1, 0, 0, 0], 0));
    assert!(game.cast(0, 0, 0.0, &mut Vec::new()));
    assert!((game.players[0].cooldown[0] - ability_card(game.players[0].champ, 0, 1,
        &game.players[0].stats()).cooldown).abs() < 0.01,
        "unlocking gives the rank one numbers");
    let short = PetArena::new_short(&contestants, 4);
    assert_eq!((short.players[0].level, short.players[0].points), (SHORT_START_LEVEL, 3));
    assert_eq!(short.players[0].hp, PetArena::max_hp(short.players[0].champ, 3));
}
#[test]
fn rank_caps_follow_the_level_and_every_point_is_spendable() {
    assert_eq!(MAX_ABILITY_RANK.iter().map(|rank| u32::from(*rank)).sum::<u32>(),
        u32::from(MAX_LEVEL));
    assert_eq!((rank_cap(0, 1), rank_cap(0, 2), rank_cap(0, 3), rank_cap(0, 9), rank_cap(0, 18)),
        (1, 1, 2, 5, 5));
    assert_eq!([5, 6, 10, 11, 15, 16, 18].map(|level| rank_cap(3, level)), [0, 1, 1, 2, 2, 3, 3]);
    for level in 1..=MAX_LEVEL {
        let room = (0..4).map(|slot| u32::from(rank_cap(slot, level))).sum::<u32>();
        assert!(room >= u32::from(level), "level {level} strands a point");
    }
    let contestants = [Contestant::bot(0, 0.7).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    for champion in 0..CHAMPIONS.len() {
        let mut game = PetArena::new(1, &contestants, 86);
        game.time = DRAFT + MATCH_HOLD + 1.0;
        game.players[0].champ = champion;
        PetArena::spend_bot_point(&mut game.players[0]);
        assert_eq!(game.players[0].points, 0, "a bot unlocks at level one");
        assert_eq!(game.players[0].ranks[bot_skill_order(champion)[0]], 1);
        for level in 2..=MAX_LEVEL {
            game.players[0].level = level;
            game.players[0].points += 1;
            PetArena::spend_bot_point(&mut game.players[0]);
            assert_eq!(game.players[0].points, 0, "{} at level {level}", CHAMPIONS[champion]);
            if level == 3 {
                assert!(game.players[0].ranks[..3].iter().all(|rank| *rank == 1));
            }
            assert_eq!(game.players[0].ranks[3], rank_cap(3, level));
        }
        assert_eq!(game.players[0].ranks, MAX_ABILITY_RANK);
    }
}
fn lone_wave(game: &mut PetArena, at: (f32, f32)) {
    for offset in 0..3 {
        let kind = if offset == 0 { PetKind::Guard } else { PetKind::Lantern };
        let hp = kind.stats().health;
        game.minions.push(Minion { kind, max_hp: hp, id: 900 + offset, team: 1, lane: 0,
            x: at.0 + offset as f32 * 0.6, z: at.1, hp, attack: 0.0,
            held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    }
}
#[test]
fn pets_with_nothing_else_to_fight_turn_on_a_champion_in_reach() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    let lane = (-10.0, lane_path_z(0, -10.0));
    game.players[0].runner = Runner::at(lane.0 - 2.0, lane.1);
    game.players[1].runner = Runner::at(30.0, 0.0);
    lone_wave(&mut game, lane);
    let mut events = Vec::new();
    game.step_minions(0.1, &mut events);
    assert!(game.players[0].hp < full_hp(&game, 0), "a lone champion is attacked");
    assert_eq!(game.minions[0].chase, Some(0));
    assert_eq!(game.snapshot()["minions"][0]["target_seat"], 0);
    let held = game.minions[0].x;
    game.step_minions(0.1, &mut events);
    assert_eq!(game.minions[0].x, held, "it stands and fights instead of marching");
    game.players[0].runner = Runner::at(lane.0 - PET_LEASH - 0.5, lane.1);
    game.step_minions(0.1, &mut events);
    assert_eq!(game.minions[0].chase, None, "past the leash it lets go");
    assert!(game.minions[0].x < held, "and marches on");
    game.players[0].runner = Runner::at(game.minions[0].x - PET_AGGRO - 0.6, lane.1);
    let hp = game.players[0].hp;
    game.step_minions(1.0, &mut events);
    assert_eq!(game.players[0].hp, hp, "outside its reach it is not picked up again");
}
#[test]
fn pets_fight_pets_first_and_ignore_a_champion_hidden_in_brush() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    let lane = (-10.0, lane_path_z(0, -10.0));
    game.players[0].runner = Runner::at(lane.0 - 2.0, lane.1);
    game.players[1].runner = Runner::at(30.0, 0.0);
    lone_wave(&mut game, lane);
    game.minions.push(Minion { kind: PetKind::Guard, max_hp: GUARD_HP, id: 950, team: 0, lane: 0, x: lane.0 - 1.0,
        z: lane.1, hp: GUARD_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.step_minions(0.1, &mut Vec::new());
    assert_eq!(game.players[0].hp, full_hp(&game, 0), "allied pets draw the wave first");
    assert!(game.minions.iter().all(|minion| minion.chase.is_none()));

    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    let brush = BRUSH[0];
    game.players[0].runner = Runner::at(brush.0, brush.1);
    assert!(!game.players[0].effects.has(EffectKind::Reveal));
    game.players[1].runner = Runner::at(-30.0, 0.0);
    lone_wave(&mut game, (brush.0 + 1.5, brush.1));
    game.step_minions(0.1, &mut Vec::new());
    assert_eq!(game.players[0].hp, full_hp(&game, 0), "a hidden champion is left alone");

    let mut game = arena(1, &contestants, 4);
    game.time = DRAFT + 20.0;
    for player in &mut game.players { player.selected = true; }
    let lane = (-10.0, lane_path_z(0, -10.0));
    game.players[0].runner = Runner::at(lane.0 - 2.0, lane.1);
    game.players[1].runner = Runner::at(lane.0 + 1.0, lane.1 + 1.0);
    lone_wave(&mut game, lane);
    game.minions.push(Minion { kind: PetKind::Guard, max_hp: GUARD_HP, id: 951, team: 0, lane: 0, x: lane.0 - 1.0,
        z: lane.1, hp: GUARD_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    hit(&mut game, 0, 1, 10.0, &mut Vec::new());
    game.step_minions(0.1, &mut Vec::new());
    assert!(game.players[0].hp < full_hp(&game, 0),
        "pets still answer an attack on their champion before anything else");
}
fn tower_finishes(game: &mut PetArena, victim: usize, events: &mut Vec<Value>) {
    game.players[victim].hp = 1.0;
    let seat = game.players[victim].seat;
    let tower = game.towers.iter().position(|tower| tower.team != game.players[victim].team)
        .unwrap();
    let (x, z) = (game.players[victim].runner.x, game.players[victim].runner.z);
    game.tower_projectiles.push(TowerProjectile { tower, target: TowerTarget::Champion(seat),
        x, y: 1.0, z, damage: 60.0 });
    game.step_tower_projectiles(0.05, events);
}
#[test]
fn a_tower_finish_credits_the_champion_who_touched_last() {
    let contestants = (0..4).map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let fresh = || {
        let mut game = arena(1, &contestants, 4);
        game.time = DRAFT + 60.0;
        for (index, player) in game.players.iter_mut().enumerate() {
            player.selected = true;
            player.runner = Runner::at(-20.0 + index as f32 * 12.0, 31.0);
        }
        game
    };
    let mut game = fresh();
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 10.0, &mut events);
    game.time += 3.0;
    tower_finishes(&mut game, 1, &mut events);
    assert!(game.players[1].respawn > 0.0);
    assert_eq!((game.players[0].score, game.players[1].deaths, game.team_score[0]), (1, 1, 1));
    assert_eq!(game.players[0].gold, START_GOLD + takedown_gold(0, 0) + FIRST_TAKEDOWN_GOLD);
    assert_eq!(takedown_gold(0, 0), TAKEDOWN_GOLD);
    let notice = events.iter().rfind(|event| event["kind"] == "crownfall_ko_notice").unwrap();
    assert_eq!((notice["seat"].as_u64(), notice["cause"].as_str(), notice["finisher"].as_str()),
        (Some(0), Some("champion"), Some("tower")));

    let mut game = fresh();
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 10.0, &mut events);
    game.time += TAKEDOWN_WINDOW + 5.0;
    tower_finishes(&mut game, 1, &mut events);
    assert_eq!((game.players[0].score, game.players[1].deaths, game.team_score[0]), (0, 1, 0));
    assert_eq!(game.players[0].gold, START_GOLD, "an old touch earns nothing");
    let notice = events.iter().rfind(|event| event["kind"] == "crownfall_ko_notice").unwrap();
    assert_eq!((notice["seat"].as_u64(), notice["cause"].as_str()), (None, Some("tower")));

    let mut game = fresh();
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 10.0, &mut events);
    game.time += 2.0;
    game.apply_control(1, Some(2), 1, stun_for(0.8).unwrap(), (0.0, 0.0), &mut events);
    game.time += 2.0;
    tower_finishes(&mut game, 1, &mut events);
    assert_eq!((game.players[2].score, game.players[0].assists, game.players[0].score),
        (1, 1, 0), "the last touch, even a stun, takes it and the other assists");
    let notice = events.iter().rfind(|event| event["kind"] == "crownfall_ko_notice").unwrap();
    assert_eq!(notice["assists"], json!([0]));

    let mut game = fresh();
    let mut events = Vec::new();
    hit(&mut game, 0, 1, 10.0, &mut events);
    game.players[1].hp = 3.0;
    game.players[0].runner = Runner::at(30.0, -31.0);
    game.players[2].runner = Runner::at(30.0, -31.0);
    let beside = (game.players[1].runner.x + 1.0, game.players[1].runner.z);
    lone_wave(&mut game, beside);
    for minion in &mut game.minions { minion.team = 0; }
    game.step_minions(0.1, &mut events);
    assert!(game.players[1].respawn > 0.0);
    assert_eq!(game.players[0].score, 1, "pets finishing follow the same rule");

    let mut game = fresh();
    let mut events = Vec::new();
    game.players[1].hp = 3.0;
    let beside = (game.players[1].runner.x + 1.0, game.players[1].runner.z);
    lone_wave(&mut game, beside);
    for minion in &mut game.minions { minion.team = 0; }
    game.players[0].runner = Runner::at(30.0, -31.0);
    game.players[2].runner = Runner::at(30.0, -31.0);
    game.step_minions(0.1, &mut events);
    assert_eq!((game.players[1].deaths, game.team_score), (1, [0, 0]),
        "untouched, it is a death and nobody's takedown");
    assert_eq!(game.snapshot()["players"][1]["deaths"], 1);
}
#[test]
fn recall_starts_on_a_press_and_ends_on_a_second_press_a_move_or_damage() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let fresh = || {
        let mut game = arena(1, &contestants, 4);
        game.time = DRAFT + 30.0;
        for player in &mut game.players { player.selected = true; }
        game.players[0].runner = Runner::at(-10.0, 31.0);
        game.players[1].runner = Runner::at(30.0, -31.0);
        game
    };
    let key = Input { pitch: 0.6, ..Input::default() };
    let idle = Input::default();
    let tick = 1.0 / 60.0;
    let press = |game: &mut PetArena| {
        game.step(&[(0, key)], tick, &mut Vec::new());
        game.step(&[(0, idle)], tick, &mut Vec::new());
    };
    let mut game = fresh();
    press(&mut game);
    assert!(game.players[0].recall > 0.0, "one press starts the channel");
    let mut events = Vec::new();
    for _ in 0..(RECALL_SECONDS / tick) as usize + 2 {
        game.step(&[], tick, &mut events);
    }
    assert!(game.players[0].runner.x < -30.0, "it completes with no further input");
    assert!(events.iter().any(|event| event["kind"] == "crownfall_recall"));

    let mut game = fresh();
    press(&mut game);
    press(&mut game);
    assert_eq!(game.players[0].recall, 0.0, "a second press cancels");

    let mut game = fresh();
    press(&mut game);
    let look = Input { yaw: 2.0, ..Input::default() };
    game.step(&[(0, look)], tick, &mut Vec::new());
    assert!(game.players[0].recall > 0.0, "looking around does not cancel");
    game.players[0].points = 1;
    game.players[0].ranks[0] = 0;
    let rank_up = Input { pitch: -0.1, ..Input::default() };
    game.step(&[(0, rank_up)], tick, &mut Vec::new());
    assert!(game.players[0].recall > 0.0, "ranking up does not cancel");
    assert_eq!(game.players[0].ranks[0], 1, "ranking up succeeds while backing");
    assert_eq!(game.players[0].points, 0, "ability point spent while backing");
    let walk = Input { stick: Stick { x: 1.0, z: 0.0 }, ..Input::default() };
    game.step(&[(0, walk)], tick, &mut Vec::new());
    assert_eq!(game.players[0].recall, 0.0, "a move order cancels");

    let mut game = fresh();
    press(&mut game);
    hit(&mut game, 1, 0, 5.0, &mut Vec::new());
    assert_eq!(game.players[0].recall, 0.0, "damage cancels");
    let mut game = fresh();
    press(&mut game);
    let cast = Input { fire: true, ..Input::default() };
    game.step(&[(0, cast)], tick, &mut Vec::new());
    assert_eq!(game.players[0].recall, 0.0, "casting cancels");
}
#[test]
fn mana_blocks_cast_until_it_regenerates_and_sparring_resets() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut game = arena(1, &contestants, 4);
    game.players[0].selected = true;
    game.players[0].runner.x = -36.0;
    game.players[0].runner.z = 5.0;
    game.players[0].champ = 0;
    game.players[0].mana = 0.0;
    game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut Vec::new());
    assert_eq!(game.spar[0].hp, SPAR_HP);
    game.players[0].mana = ability_spec(0, 0).mana;
    game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut Vec::new());
    assert_eq!(game.players[0].mana, 0.0);
    assert_eq!(game.spar[0].hp, SPAR_HP, "the shot must travel before it hits");
    game.step_skillshots(0.3, &mut Vec::new());
    assert!(game.spar[0].hp < SPAR_HP);
    game.time = DRAFT - 0.01;
    game.step(&[], 0.02, &mut Vec::new());
    assert_eq!(game.players[0].mana, full_mana(&game, 0));
    assert_eq!(game.players[0].hp, full_hp(&game, 0));
    assert_eq!(game.players[0].cooldown, [0.0; 4]);
}
#[test]
fn draft_practice_refills_mana_every_tick() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut game = arena(1, &contestants, 4);
    game.players[0].selected = true;
    game.players[0].runner = Runner::at(-36.0, 5.0);
    game.players[0].champ = 0;
    game.step(&[], 0.02, &mut Vec::new());
    let full = full_mana(&game, 0);
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut Vec::new()));
    assert!(game.players[0].mana < full);
    game.step(&[], 0.02, &mut Vec::new());
    assert!(game.time < DRAFT);
    assert_eq!(game.players[0].mana, full);
}
#[test]
fn sparring_bot_fights_a_preview_before_champion_confirmation() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut game = arena(1, &contestants, 4);
    game.players[0].runner = Runner::at(-36.0, 5.0);
    game.spar[0].shot = 0.0;
    let mut events = Vec::new();
    game.step(&[(0, Input { yaw: 0.0, pitch: 1.3, ..Default::default() })],
        1.0 / 60.0, &mut events);
    assert_eq!(game.players[0].hp, full_hp(&game, 0));

    game.spar[0].shot = 0.0;
    let armor = game.players[0].stats().armor;
    game.step(&[(0, Input { yaw: 0.0, pitch: 1.2, ..Default::default() })],
        1.0 / 60.0, &mut events);
    assert!(!game.players[0].selected);
    let regen = game.players[0].stats().health_regen / 60.0;
    assert!(close(game.players[0].hp,
        full_hp(&game, 0) - SPAR_SHOT * mitigation(armor, 0.0) + regen));
    assert!(events.iter().any(|event| event["kind"] == "pet_arena_spar_shot"
        && event["seat"] == 0));
}
#[test]
fn base_shop_and_recall_restore_the_fighter() {
    let mut game = arena(1, &[Contestant::person(0).on_team(0)], 16);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.players[0].selected = true;
    game.players[0].shopped = true;
    game.players[0].gold = 1300;
    game.players[0].runner.x = HUT_POS[0].0;
    game.step(&[], 0.05, &mut Vec::new());
    give_command(&mut game, ArenaCommand::Buy { item: AMBER_SHELL as u8 + 1 });
    game.step(&[], 0.05, &mut Vec::new());
    assert!(holds(&game.players[0].items, AMBER_SHELL));
    assert_eq!(game.players[0].gold, 0);
    game.players[0].runner.x = 0.0;
    game.players[0].gold = 1300;
    game.step(&[], 0.05, &mut Vec::new());
    give_command(&mut game, ArenaCommand::Buy { item: STAR_CORE as u8 + 1 });
    game.step(&[], 0.05, &mut Vec::new());
    assert!(!holds(&game.players[0].items, STAR_CORE), "the shop sells only at the fountain");
    assert_eq!(game.players[0].gold, 1300);
    game.step(&[], 0.05, &mut Vec::new());
    game.step(&[(0, Input { pitch: 0.5, ..Default::default() })], 0.05, &mut Vec::new());
    assert!(game.players[0].effects.left(EffectKind::Stasis) > ITEM_STASIS - 0.1);
    assert!(game.players[0].effects.untouchable());
    game.players[0].hp = 50.0;
    game.players[0].mana = 10.0;
    for _ in 0..(ITEM_STASIS / 0.1) as usize {
        game.step(&[(0, Input { pitch: 0.6, ..Default::default() })], 0.1, &mut Vec::new());
        assert_eq!(game.players[0].recall, 0.0, "a champion in stasis cannot start a recall");
    }
    for _ in 0..(RECALL_SECONDS / 0.1) as usize + 2 {
        game.step(&[(0, Input { pitch: 0.6, ..Default::default() })], 0.1, &mut Vec::new());
    }
    assert!(game.players[0].runner.x < -35.0);
    for _ in 0..25 { game.step(&[], 0.1, &mut Vec::new()); }
    assert!(game.players[0].hp > 200.0);
    assert!(game.players[0].mana > 100.0);
}
#[test]
fn bot_recalls_buys_and_uses_a_role_item() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = arena(1, &contestants, 31);
    game.time = DRAFT + 60.0;
    game.players[0].selected = true;
    game.players[1].selected = true;
    game.players[0].shopped = true;
    game.players[0].gold = 1400;
    game.players[0].runner = Runner::at(-5.0, 31.0);
    game.players[1].runner = Runner::at(30.0, -31.0);
    let mut events = Vec::new();
    for _ in 0..(RECALL_SECONDS / 0.1) as usize + 2 {
        if (game.players[0].runner.x - CROWN_POS[0].0).abs() < 8.0 {
            break;
        }
        let input = game.bot_input(0, 0.1);
        assert!((input.pitch - 0.6).abs() < 0.01);
        game.step(&[(0, input)], 0.1, &mut events);
    }
    assert!((game.players[0].runner.x - CROWN_POS[0].0).abs() < 8.0);
    game.step(&[(0, Input::default())], 0.1, &mut events);
    let first = recommended_build(game.players[0].champ, None).core[0];
    assert!(holds(&game.players[0].items, first), "the bot buys the first item of its build");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_buy"));
    game.step(&[(0, Input::default())], 0.1, &mut events);
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[0].hp = 70.0;
    game.players[1].runner = Runner::at(3.0, 0.0);
    game.players[0].items = [0; INVENTORY_SLOTS];
    game.players[0].grant(&[AMBER_SHELL]);
    game.players[0].hp = 70.0;
    game.step(&[(0, Input::default())], 0.1, &mut events);
    assert!(game.players[0].effects.left(EffectKind::Stasis) > 1.5);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_item"));
}
#[test]
fn portal_result_returns_players_with_xp_and_gold() {
    let mut game = arena(1, &[
        Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ], 19);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    let mut events = Vec::new();
    game.start_side_bout([0, 1], &mut events);
    for _ in 0..(120 * 60) {
        let inputs = [0, 1].map(|seat| (seat, game.bot_input(seat, 1.0 / 60.0)));
        game.tick_side_bout(&inputs, 1.0 / 60.0, &mut events);
        if game.side_bout.is_none() { break; }
    }
    assert!(game.side_bout.is_none(), "portal minigame must end");
    assert!(game.players.iter().all(|p| !p.busy && p.gold > 50));
    assert!(game.players.iter().all(|p| p.xp > 0 || p.level > 1));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_portal_result"));
    let final_side_event = events.iter().rev().find(|event|
        event["crownfall_side_bout"] == true).unwrap();
    assert!(!game.events_for(Some(0), std::slice::from_ref(final_side_event)).is_empty(),
        "the final minigame event must survive the return to Crownfall");
    assert!(game.events_for(None, std::slice::from_ref(final_side_event)).is_empty());
    let result = events.iter().find(|event|
        event["kind"] == "crownfall_portal_result").unwrap();
    assert_eq!(result["seats"], json!([0, 1]));
    assert_eq!(result["rewards"].as_array().unwrap().len(), 2);
    assert_eq!(game.events_for(Some(0), std::slice::from_ref(result)).len(), 1);
    assert!(game.events_for(None, std::slice::from_ref(result)).is_empty());
}
#[test]
fn portal_minigame_catches_up_an_underleveled_roamer() {
    let contestants = (0..8)
        .map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 21);
    let roamer = game.players.iter().position(|p|
        p.team == 0 && p.position == Some(3)).unwrap();
    for p in &mut game.players {
        if p.team == 0 && p.position != Some(3) { p.level = 6; }
    }
    game.players[roamer].level = 2;
    assert_eq!(game.xp_award_for(roamer, 20), 20);
    let loss_xp = game.portal_xp_for(roamer, false);
    let win_xp = game.portal_xp_for(roamer, true);
    let (base_win, base_loss) = PORTAL_XP;
    assert_eq!((base_win, base_loss), (80, 20));
    let lane = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    assert_eq!((game.portal_xp_for(lane, false), game.portal_xp_for(lane, true)),
        (base_loss / 2, base_win / 2), "a lane seat is paid half");
    assert_eq!((game.portal_gold_for(lane, true), game.portal_gold_for(roamer, true)), (22, 45));
    assert!(win_xp > loss_xp && loss_xp > base_loss);
    game.gain_xp(roamer, loss_xp, &mut Vec::new());
    assert_eq!(game.players[roamer].level, 5);
    game.players[roamer].level = 2;
    game.players[roamer].xp = 0;
    game.gain_xp(roamer, win_xp, &mut Vec::new());
    assert_eq!(game.players[roamer].level, 6, "a win brings it level with its lanes, not past them");
    game.players[roamer].level = 6;
    game.players[roamer].xp = 0;
    assert_eq!(game.portal_xp_for(roamer, true), base_win, "nothing more once it is level");
    game.players[roamer].level = 8;
    assert_eq!(game.portal_xp_for(roamer, false), base_loss, "no catch-up once it has caught up");
    game.players[roamer].level = MAX_LEVEL;
    assert_eq!(game.xp_award_for(roamer, 20), 0);
}
#[test]
fn late_roamer_returns_to_portal_only_while_behind_and_crown_is_guarded() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 87);
    game.time = RIFT_UNLOCK + 60.0;
    game.rift = Rift::new(false);
    for player in &mut game.players { player.selected = true; }
    let roamer = game.players.iter().position(|player|
        player.team == 0 && player.position == Some(3)).unwrap();
    for ally in &mut game.players {
        if ally.team == 0 && ally.position != Some(3) { ally.level = 12; }
    }
    game.players[roamer].level = 8;
    game.players[roamer].runner = Runner::at(PORTALS[0].0, PORTALS[0].1);
    assert!(game.bot_needs_portal_catchup(roamer));
    assert!(game.bot_input(game.players[roamer].seat, 1.0 / 60.0).pitch >= 1.35);

    let ally = game.players.iter().position(|p|
        p.team == 0 && p.position == Some(0)).unwrap();
    let enemy = game.players.iter().position(|p|
        p.team == 1 && p.position == Some(0)).unwrap();
    game.players[roamer].runner = Runner::at(-13.0, 0.0);
    game.players[ally].runner = Runner::at(-9.0, -35.0);
    game.players[enemy].runner = Runner::at(-8.0, -35.0);
    game.players[enemy].hp = 60.0;
    assert_eq!(game.best_gank(roamer), Some(enemy));
    let catchup = game.bot_input(game.players[roamer].seat, 1.0 / 60.0);
    assert_eq!(catchup.arena_target, None,
        "a trailing roamer should finish the portal before chasing a gank");
    assert!(catchup.pitch >= 1.35,
        "the roamer should enter the portal underfoot: {catchup:?}");

    game.players[roamer].level = 10;
    assert!(!game.bot_needs_portal_catchup(roamer));
    assert!(game.bot_input(game.players[roamer].seat, 1.0 / 60.0).pitch < 1.35);

    game.players[roamer].level = 8;
    game.towers.iter_mut().filter(|tower| tower.team == 1)
        .for_each(|tower| tower.hp = 0.0);
    assert!(!game.bot_needs_portal_catchup(roamer));
    assert!(game.bot_input(game.players[roamer].seat, 1.0 / 60.0).pitch < 1.35);
}
#[test]
fn healthy_roamer_reaches_portal_before_recalling_for_a_shop_item() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 31);
    game.time = DRAFT + 100.0;
    let roamer = game.players.iter().position(|player|
        player.team == 0 && player.position == Some(3)).unwrap();
    for player in &mut game.players { player.selected = true; }
    game.players[roamer].runner = Runner::at(-20.0, 0.0);
    game.players[roamer].gold = 1000;
    let input = game.bot_input(game.players[roamer].seat, 1.0 / 60.0);
    assert!(input.stick.x > 0.5, "roamer should move toward the portal: {input:?}");
    assert_eq!(input.pitch, 0.0);
}
#[test]
fn opening_roamers_enter_portal_before_joining_a_lane() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 31);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    for player in &mut game.players { player.selected = true; }
    let roamers = game.players.iter().filter(|player| player.position == Some(3))
        .map(|player| player.seat).collect::<Vec<_>>();
    for &seat in &roamers {
        let player = game.players.iter().find(|player| player.seat == seat).unwrap();
        let pad = PORTALS[player.team as usize];
        let from = (player.runner.x,player.runner.z);
        let input = game.bot_input(seat, 1.0/60.0);
        assert_eq!(input.arena_target, None);
        let toward_pad = input.stick.x * (pad.0-from.0)
            + input.stick.z * (pad.1-from.1);
        assert!(toward_pad > 0.0, "opening roamer should head to portal: {input:?}");
    }
    let mut events = Vec::new();
    for _ in 0..1200 {
        let inputs = contestants.iter().map(|c|
            (c.seat,game.bot_input(c.seat,1.0/60.0))).collect::<Vec<_>>();
        game.step(&inputs,1.0/60.0,&mut events);
        if events.iter().any(|event| event["kind"] == "crownfall_portal_queued") { break; }
    }
    assert!(events.iter().any(|event| event["kind"] == "crownfall_portal_queued"),
        "roamers should start their portal activity during the opening");
}
#[test]
fn roamer_escapes_a_jungle_wall_and_reaches_the_portal() {
    let contestants = (0..8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 31);
    game.time = DRAFT + 170.0;
    let roamer = game.players.iter().position(|player|
        player.team == 0 && player.position == Some(3)).unwrap();
    for player in &mut game.players { player.selected = true; }
    game.players[roamer].runner = Runner::at(-27.0, -23.0);
    assert!(inside_jungle_wall(-27.0, -23.0, 0.45));
    let mut events = Vec::new();
    for _ in 0..600 {
        let input = game.bot_input(game.players[roamer].seat, 1.0 / 60.0);
        game.step(&[(game.players[roamer].seat, input)], 1.0 / 60.0, &mut events);
        if game.portal_queue.is_some() || game.side_bout.is_some() { break; }
    }
    assert!(!inside_jungle_wall(game.players[roamer].runner.x,
        game.players[roamer].runner.z, 0.45));
    let runner = game.players[roamer].runner;
    let waypoint = bot_path(false, &game.players[roamer], PORTALS[0]);
    let input = game.bot_input(game.players[roamer].seat, 1.0 / 60.0);
    assert!(game.portal_queue.is_some() || game.side_bout.is_some(),
        "roamer stalled at {runner:?}, waypoint {waypoint:?}, input {input:?}");
}
#[test]
fn eighteen_levels_offer_a_spendable_upgrade_each_time() {
    let contestants = [Contestant::bot(0, 0.7).on_team(0),
        Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 86);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.players[0].selected = true;
    let needed = (1..MAX_LEVEL).map(xp_to_next_level).sum::<u16>();
    game.gain_xp(0, needed, &mut Vec::new());
    assert_eq!(game.players[0].level, 18);
    assert_eq!(game.players[0].points, 18);
    assert_eq!(game.snapshot_for(Some(0)).unwrap()["players"][0]["xp_next"], 0);
    for _ in 0..18 {
        game.step(&[(0, Input::default())], 1.0 / 60.0, &mut Vec::new());
    }
    assert_eq!(game.players[0].ranks, MAX_ABILITY_RANK);
    assert_eq!(game.players[0].points, 0);
    game.gain_xp(0, needed, &mut Vec::new());
    assert_eq!(game.players[0].level, 18);
    assert_eq!(game.players[0].xp, 0);
}
#[test]
fn main_match_results_replace_an_unfinished_side_contest_for_every_player() {
    let contestants = (0..4)
        .map(|seat| Contestant::person(seat).on_team(seat % 2))
        .collect::<Vec<_>>();
    {
        let mut game = arena(1, &contestants, 25);
        for player in &mut game.players { player.selected = true; }
        game.start_side_bout([0, 1], &mut Vec::new());
        assert!(game.players[0].busy);
        assert_ne!(game.snapshot_for(Some(0)).unwrap()["game"], "pet_teamfight");
        game.crown_hp[1] = 0.0;
        for _ in 0..((CROWN_FALL_SECONDS * 60.0) as usize + 5) {
            game.step(&[], 1.0 / 60.0, &mut Vec::new());
        }
        assert!(game.placements().is_some());
        assert!(game.side_bout.is_none());
        assert!(game.players.iter().all(|player| !player.busy));
        for seat in 0..4 {
            assert_eq!(game.snapshot_for(Some(seat)).unwrap()["game"], "pet_teamfight");
        }
    }
}
#[test]
fn both_arena_modes_finish_with_active_bots() {
    for kind in 0..2 {
        let contestants = (0..4)
            .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
            .collect::<Vec<_>>();
        let mut game = PetArena::new(kind, &contestants, 11);
        let mut events = Vec::new();
        for _ in 0..(game.limit() as usize * 60 + 2) {
            let inputs = contestants
                .iter()
                .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
                .collect::<Vec<_>>();
            game.step(&inputs, 1.0 / 60.0, &mut events);
        }
        assert_eq!(game.placements().unwrap().iter().flatten().count(), 4);
        assert!(
            events.iter().any(|event| event["kind"]
                == if kind == 0 {
                    "pet_ring_hit"
                } else {
                    "pet_minion_wave"
                }),
            "{}",
            game.key()
        );
        println!(
            "{} scores {:?}",
            game.key(),
            game.players.iter().map(|p| p.score).collect::<Vec<_>>()
        );
    }
}
#[test]
fn pet_arena_balance_audit() {
    for kind in 0..2 {
        for count in [2, 4, 8] {
            let mut duel_winners = [false; 2];
            for seed in 0..4 {
                let contestants = (0..count)
                    .map(|seat| {
                        let mut c = Contestant::bot(seat, 0.7).on_team(seat % 2);
                        c.body_width = [0.7, 0.9, 1.2, 1.4][seat as usize % 4];
                        c
                    })
                    .collect::<Vec<_>>();
                let mut game = PetArena::new(kind, &contestants, seed);
                let mut events = Vec::new();
                for _ in 0..(game.limit() as usize * 60 + 1200) {
                    let inputs = contestants
                        .iter()
                        .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
                        .collect::<Vec<_>>();
                    game.step(&inputs, 1.0 / 60.0, &mut events);
                    if game.placements().is_some() {
                        break;
                    }
                }
                println!(
                    "{} count={count} seed={seed} time={:.1} score={:?} personal={:?} stocks={:?} crown={:?} ring_hits={} ring_kos={} hits={} placements={:?}",
                    game.key(),
                    game.time,
                    game.team_score,
                    game.players.iter().map(|p| p.score).collect::<Vec<_>>(),
                    game.players.iter().map(|p| p.stocks).collect::<Vec<_>>(),
                    game.crown_hp,
                    events
                        .iter()
                        .filter(|e| e["kind"] == "pet_ring_hit")
                        .count(),
                    events.iter().filter(|e| e["kind"] == "pet_ring_ko").count(),
                    events
                        .iter()
                        .filter(|e| e["kind"] == "pet_dragon_hit")
                        .count(),
                    game.placements()
                );
                let placements = game.placements().unwrap();
                assert_eq!(placements.iter().flatten().count(), count as usize);
                if kind == 0 {
                    assert!(events.iter().any(|e| e["kind"] == "pet_ring_hit"));
                    assert!(events.iter().any(|e| e["kind"] == "pet_ring_ko"));
                } else {
                    assert!(events.iter().any(|e| e["kind"] == "pet_minion_wave"));
                    assert!(
                        events
                            .iter()
                            .any(|e| e["kind"] == "crownfall_tower_hit"
                                || e["kind"] == "pet_minion_farm")
                    );
                }
                if count == 2 {
                    duel_winners[placements[0][0] as usize] = true;
                }
            }
            if kind == 0 && count == 2 {
                assert_eq!(duel_winners, [true, true]);
            }
        }
    }
}
#[test]
fn duel_with_late_crown_exposure_can_finish_before_timeout() {
    let contestants = (0..2)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 1243045329627533100);
    PetArena::set_champion(&mut game.players[0], HOOKBILL);
    PetArena::set_champion(&mut game.players[1], HOOKBILL);
    game.time = 660.0;
    game.rift = Rift::new(false);
    game.portal_cd = 999.0;
    for tower in &mut game.towers {
        if tower.team == 1 { tower.hp = if tower.tier == 2 { 1.0 } else { 0.0 }; }
    }
    game.crown_hp[1] = 120.0;
    game.players[0].runner = Runner::at(30.0, 0.0);
    assert!(!game.crown_open(0));
    let mut events = Vec::new();
    while game.placements().is_none() {
        let inputs = contestants.iter()
            .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut events);
    }
    assert!(game.time > 660.0, "regression match ended at {:.1}s", game.time);
    // Alone at the Crown, with no pet beside it, each hit lands for a fifth,
    // so the end waits on a wave; waves come every 25 s.
    assert!(game.time < 660.0 + 200.0, "ended at {:.1}s", game.time);
    assert_eq!(game.crown_hp[1], 0.0);
    assert!(events.iter().any(|event| event["kind"] == "crownfall_tower_down"
        && event["team"] == 1 && event["tier"] == 2));
}
#[test]
#[ignore]
fn quick_match_pacing_report() {
    let match_seed = |sample: u64| {
        if std::env::var_os("CROWNFALL_PACING_SPREAD_SEEDS").is_none() {
            return sample + 100;
        }
        // Consecutive seeds repeat some champion matchups and opening paths.
        let mut value = sample.wrapping_add(100).wrapping_add(0x9E3779B97F4A7C15);
        value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
        value ^ value >> 31
    };
    let only = std::env::var("CROWNFALL_PACING_ONLY")
        .ok()
        .and_then(|value| value.parse::<u8>().ok());
    let samples = std::env::var("CROWNFALL_PACING_SAMPLES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(128)
        .max(2);
    for count in [2, 4, 6, 8]
        .into_iter()
        .filter(|&count| only.is_none_or(|wanted| wanted == count))
    {
        let mut times = Vec::new();
        let mut first_ko_times = Vec::new();
        let mut first_ko_causes = [0u32; 3];
        let mut exposure_times = Vec::new();
        let mut endings = [0u32; 2];
        let mut first = [0u32; 2];
        let mut tied = 0u32;
        let mut direct_crown_hits = 0u32;
        let mut matches_with_ganks = 0u32;
        let mut total_gank_seconds = 0.0f32;
        let mut matches_with_gank_contact = 0u32;
        let mut total_gank_contact_seconds = 0.0f32;
        let mut roamer_kos = 0u32;
        let mut portal_results = [0u32; 3];
        let mut rift_wins_by_team = [0u32; 2];
        let mut tower_deaths = 0u32;
        let mut uncovered_dives = 0u32;
        let mut uncovered_seconds = 0.0f32;
        let mut level_six_times = Vec::new();
        let mut ultimate_waits = Vec::new();
        let mut level_six_before_rift = 0u32;
        let mut rift_outcomes = [0u32; 3];
        for seed in 0..samples as u64 {
            let mut contestants = (0..count)
                .map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
                .collect::<Vec<_>>();
            if std::env::var_os("CROWNFALL_PACING_REVERSE_SEATS").is_some() {
                contestants.reverse();
            }
            let game_seed = match_seed(seed);
            let mut game = PetArena::new(1, &contestants, game_seed);
            game.bot_tower_guard_on = std::env::var_os("CROWNFALL_NO_TOWER_GUARD").is_none();
            let mut events = Vec::new();
            let mut level_six = None;
            let mut rift_started = None;
            let mut crown_exposed = None;
            let mut first_ko = None;
            let mut gank_frames = 0u32;
            let mut gank_contact_frames = 0u32;
            while game.placements().is_none() {
                let inputs = contestants
                    .iter()
                    .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
                    .collect::<Vec<_>>();
                if count == 8 {
                    let active = game.players.iter().filter(|player|
                        player.position == Some(3) && player.gank_target.is_some()
                            && player.gank_until > game.time && !player.busy)
                        .collect::<Vec<_>>();
                    gank_frames += active.len() as u32;
                    gank_contact_frames += active.iter().filter(|roamer|
                        game.players.iter().any(|target|
                            Some(target.seat) == roamer.gank_target
                                && target.respawn <= 0.0 && distance(roamer, target) < 8.0))
                        .count() as u32;
                }
                let previous_events = events.len();
                game.step(&inputs, 1.0 / 60.0, &mut events);
                if first_ko.is_none() {
                    if let Some(event) = events[previous_events..].iter()
                        .find(|event| event["kind"] == "pet_arena_ko") {
                        first_ko = Some(game.time - DRAFT);
                        let cause = if event["tower"] == true { 1 }
                            else if event["minion"] == true { 2 } else { 0 };
                        first_ko_causes[cause] += 1;
                    }
                }
                if crown_exposed.is_none() && (game.crown_open(0) || game.crown_open(1)) { crown_exposed = Some(game.time); }
                if level_six.is_none() && game.players.iter().any(|player| player.level >= 6) {
                    level_six = Some(game.time - DRAFT);
                }
                if rift_started.is_none() && game.rift.captures > 0 { rift_started = Some(game.time - DRAFT); }
            }
            tower_deaths += game.tower_deaths;
            uncovered_dives += game.uncovered_dives;
            uncovered_seconds += game.uncovered_seconds;
            if let Some(at) = level_six {
                level_six_times.push(at);
                let rift = rift_started.unwrap_or(game.time - DRAFT);
                if at < rift { level_six_before_rift += 1; }
                ultimate_waits.push((rift - at).max(0.0));
            }
            if seed == 0 { println!("Crownfall {count} crown exposed {:?}; tower HP {:?}; tower hits {}", crown_exposed, game.towers.iter().map(|t| t.hp.round() as i32).collect::<Vec<_>>(), events.iter().filter(|e| e["kind"] == "crownfall_tower_hit").count()); }
            if let Some(exposed) = crown_exposed { exposure_times.push(exposed); }
            if gank_frames > 0 { matches_with_ganks += 1; }
            total_gank_seconds += gank_frames as f32 / 60.0;
            if gank_contact_frames > 0 { matches_with_gank_contact += 1; }
            total_gank_contact_seconds += gank_contact_frames as f32 / 60.0;
            roamer_kos += game.players.iter().filter(|player|
                player.position == Some(3)).map(|player| player.score as u32).sum::<u32>();
            for event in &events {
                if event["kind"] == "crownfall_portal_result"
                    && event["seats"].as_array().is_some_and(|seats|
                        seats.iter().all(|seat| seat.as_u64().is_some_and(|seat| seat < 8))) {
                    if let Some(winners) = event["winners"].as_array() {
                        if winners.len() > 1 { portal_results[2] += 1; }
                        else if let Some(winner) = winners.first().and_then(Value::as_u64) {
                            portal_results[winner as usize % 2] += 1;
                        }
                    }
                }
                if event["kind"] == "crownfall_rift_result" {
                    if let Some(team) = event["team"].as_u64() {
                        rift_wins_by_team[team as usize] += 1;
                    }
                    rift_outcomes[if event["uncontested"] == true { 1 } else { 0 }] += 1;
                }
                if event["kind"] == "crownfall_rift_cancelled" { rift_outcomes[2] += 1; }
            }
            times.push(game.time);
            if let Some(first_ko) = first_ko { first_ko_times.push(first_ko); }
            direct_crown_hits += events
                .iter()
                .filter(|e| e["kind"] == "pet_crown_hit" && e["seat"].is_number())
                .count() as u32;
            let ending = if game.crown_hp.iter().any(|&hp| hp <= 0.0) {
                0
            } else {
                1
            };
            endings[ending] += 1;
            if ending == 1 {
                println!("Crownfall {count} timeout sample={seed} seed={game_seed} crowns={:?} towers={:?} positions={:?} rift={:?} side={}",
                    game.crown_hp,
                    game.towers.iter().map(|t| t.hp.round() as i32).collect::<Vec<_>>(),
                    game.players.iter().map(|p| (p.seat,p.runner.x.round() as i32,p.runner.z.round() as i32,p.respawn.round() as i32,p.busy)).collect::<Vec<_>>(),game.rift.marker,game.side_bout.is_some());
            }
            let first_group = &game.placements().unwrap()[0];
            if first_group.len() == contestants.len() {
                tied += 1;
            } else {
                let winner = game.players.iter()
                    .find(|p| p.seat == first_group[0]).unwrap().team as usize;
                first[winner] += 1;
            }
            if std::env::var_os("CROWNFALL_PACING_DETAIL").is_some() {
                println!("Crownfall {count} sample={seed} seed={game_seed} time={:.1} winner={:?} crowns={:?} rift={:?} rift_entrants={:?} portal={:?} levels={:?} last_hits={:?}", game.time,
                    (game.placements().unwrap()[0].len() < contestants.len())
                        .then_some(game.placements().unwrap()[0][0]),
                    game.crown_hp,
                    events.iter().filter(|e| e["kind"] == "crownfall_rift_result")
                        .map(|e| (e["team"].clone(), e["uncontested"].clone())).collect::<Vec<_>>(),
                    events.iter().filter(|e| e["kind"] == "crownfall_rift_match")
                        .map(|e| e["seats"].clone()).collect::<Vec<_>>(),
                    events.iter().filter(|e| e["kind"] == "crownfall_portal_result")
                        .map(|e| e["winners"].clone()).collect::<Vec<_>>(),
                    game.players.iter().map(|p| (p.seat,p.level)).collect::<Vec<_>>(),
                    game.players.iter().map(|p| (p.seat,p.last_hits)).collect::<Vec<_>>());
            }
        }
        let mean = times.iter().sum::<f32>() / times.len() as f32;
        times.sort_by(|a, b| a.total_cmp(b));
        first_ko_times.sort_by(|a, b| a.total_cmp(b));
        exposure_times.sort_by(|a, b| a.total_cmp(b));
        println!(
            "Crownfall {count} players: mean={mean:.1}s median={:.1}s p90={:.1}s first_ko_median={:?} first_ko_causes={first_ko_causes:?} crown_exposed={}/{} exposure_median={:?} endings(crown,timeout)={endings:?} wins={first:?} ties={tied} portal_results={portal_results:?} rift_wins_by_team={rift_wins_by_team:?} direct_crown_hits={direct_crown_hits} gank_matches={matches_with_ganks}/{samples} gank_seconds={total_gank_seconds:.1} gank_contact_matches={matches_with_gank_contact}/{samples} gank_contact_seconds={total_gank_contact_seconds:.1} roamer_kos={roamer_kos}",
            times[samples / 2],
            times[(samples * 9 / 10).min(samples - 1)],
            first_ko_times.get(first_ko_times.len() / 2),
            exposure_times.len(), samples,
            exposure_times.get(exposure_times.len() / 2)
        );
        level_six_times.sort_by(|a, b| a.total_cmp(b));
        ultimate_waits.sort_by(|a, b| a.total_cmp(b));
        println!("Crownfall {count} players: tower_deaths_per_match={:.2} uncovered_dives_per_match={:.2} uncovered_seconds_per_match={:.1} first_level_six_median={:?} level_six_before_rift_started={level_six_before_rift}/{samples} ultimate_wait_for_rift_median={:?} rift(contested,one_sided,nobody)={rift_outcomes:?}",
            tower_deaths as f32 / samples as f32, uncovered_dives as f32 / samples as f32,
            uncovered_seconds / samples as f32,
            level_six_times.get(level_six_times.len() / 2),
            ultimate_waits.get(ultimate_waits.len() / 2));
    }
    for count in [4, 6, 8]
        .into_iter()
        .filter(|&count| only.is_none_or(|wanted| wanted == count))
    {
        for flipped in [false, true] {
            let mut side = [0u32; 2];
            let mut seat_parity = [0u32; 2];
            let mut ties = 0u32;
            for seed in 0..(samples / 2) as u64 {
                let mut contestants = (0..count)
                    .map(|seat| {
                        Contestant::bot(seat, 0.7).on_team((seat % 2) ^ u8::from(flipped))
                    })
                    .collect::<Vec<_>>();
                if std::env::var_os("CROWNFALL_PACING_REVERSE_SEATS").is_some() {
                    contestants.reverse();
                }
                let mut game = PetArena::new(1, &contestants, match_seed(seed));
                let mut events = Vec::new();
                while game.placements().is_none() {
                    let inputs = contestants
                        .iter()
                        .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
                        .collect::<Vec<_>>();
                    game.step(&inputs, 1.0 / 60.0, &mut events);
                }
                if game.placements().unwrap()[0].len() == contestants.len() {
                    ties += 1;
                } else {
                    let winner = game.placements().unwrap()[0][0];
                    side[(winner % 2 ^ u8::from(flipped)) as usize] += 1;
                    seat_parity[(winner % 2) as usize] += 1;
                }
            }
            println!(
                "Crownfall {count}p flipped={flipped}: side={side:?} seat_parity={seat_parity:?} ties={ties}"
            );
        }
    }
}
#[test]
fn bots_choose_different_champions_within_their_combat_role() {
    for role in 0..4 {
        let choices = (0..10)
            .map(|seed| bot_champion(role, seed))
            .collect::<Vec<_>>();
        assert!(choices.iter().all(|&champ| CHAMPION_ROLE[champ] == role));
        assert!(choices.iter().any(|&champ| champ != choices[0]));
    }
}
#[test]
fn full_team_bots_have_distinct_valid_champions_in_matching_positions() {
    let contestants = (0..8).map(|seat|
        Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    let mut seen = [[false; CHAMPIONS.len()]; 4];
    for seed in 0..64 {
        let game = arena(1, &contestants, seed);
        for team in 0..2 {
            let mut team_picks = Vec::new();
            for position in 0..4 {
                let champ = game.players.iter()
                    .find(|player| player.team == team && player.position == Some(position))
                    .map(|player| player.champ).unwrap();
                assert!(champion_allowed(position, champ), "seed {seed}, position {position}");
                seen[position][champ] = true;
                team_picks.push(champ);
            }
            let mut distinct = team_picks.clone();
            distinct.sort_unstable();
            distinct.dedup();
            assert_eq!(distinct.len(), 4, "seed {seed}, team {team}: {team_picks:?}");
        }
    }
    // The two sides may now meet in a mirror; every allowed pick turns up in each seat.
    for position in 0..4 {
        for champ in 0..CHAMPIONS.len() {
            if (0..=32).any(|matchup| bot_champion_for_position(position, matchup) == champ) {
                assert!(seen[position][champ], "position {position}: {}", CHAMPIONS[champ]);
            }
        }
    }
    for seed in (0..16).step_by(2) {
        for position in 0..4 {
            assert_eq!(bot_champion_for_team_position(position, seed, 0),
                bot_champion_for_team_position(position, seed + 1, 1));
            assert_eq!(bot_champion_for_team_position(position, seed, 1),
                bot_champion_for_team_position(position, seed + 1, 0));
        }
    }
}
#[test]
fn timeout_uses_tower_progress_when_crowns_are_tied() {
    let contestants = [Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1), Contestant::person(2).on_team(0),
        Contestant::person(3).on_team(1)];
    let mut game = arena(1, &contestants, 13);
    let enemy_outer = game.towers.iter().position(|tower| tower.team == 1
        && tower.tier == 0).unwrap();
    game.towers[enemy_outer].hp = 0.0;
    game.finish();
    assert_eq!(game.placements(), Some(vec![vec![0, 2], vec![1, 3]]));
    game.result = None;
    game.crown_hp[1] = game.crown_max_hp() - 1.0;
    game.towers[enemy_outer].hp = game.towers[enemy_outer].max_hp;
    game.towers.iter_mut().filter(|tower| tower.team == 0)
        .for_each(|tower| tower.hp = 0.0);
    game.finish();
    assert_eq!(game.placements(), Some(vec![vec![0, 2], vec![1, 3]]));
}
#[test]
fn champion_preview_can_cast_before_confirmation_and_all_ready_starts_match() {
    let mut game = arena(
        1,
        &[
            Contestant::person(0).on_team(0),
            Contestant::bot(1, 0.5).on_team(1),
        ],
        13,
    );
    let mut events = Vec::new();
    game.step(
        &[(
            0,
            Input {
                yaw: 0.0,
                pitch: 1.2,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut events,
    );
    assert_eq!(game.players[0].champ, 0);
    assert!(!game.players[0].selected);
    let action = game.players[0].action_n;
    game.step(
        &[(
            0,
            Input {
                yaw: 0.0,
                pitch: 1.3,
                fire: true,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut events,
    );
    // Ember Orb's cast time runs before it is released.
    for _ in 0..15 {
        game.step(&[(0, Input { yaw: 0.0, pitch: 1.3, ..Default::default() })], 1.0 / 60.0,
            &mut events);
    }
    assert!(game.players[0].action_n > action);
    game.step(
        &[(
            0,
            Input {
                yaw: 0.0,
                pitch: 1.0,
                ..Default::default()
            },
        )],
        1.0 / 60.0,
        &mut events,
    );
    assert!(game.players[0].selected);
    game.time = 8.0;
    for _ in 0..240 { if game.time >= DRAFT { break; } game.step(&[], 1.0 / 60.0, &mut events); }
    assert_eq!(game.time, DRAFT);
    assert!(!game.snapshot()["draft"].as_bool().unwrap());
}
#[test]
fn a_last_hit_pays_the_pets_gold_and_counts_but_returns_no_mana() {
    let mut game = arena(
        1,
        &[
            Contestant::person(0).on_team(0),
            Contestant::bot(1, 0.5).on_team(1),
        ],
        14,
    );
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.minion_wave = 100.0;
    game.players[0].selected = true;
    game.players[0].champ = 3;
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[0].mana = 30.0;
    game.minions.push(Minion {
        kind: PetKind::Lantern, max_hp: LANTERN_HP,
        id: 1,
        team: 1,
        lane: 0,
        x: 2.0,
        z: 0.0,
        hp: 20.0,
        attack: 0.0,
        held: 0.0, aggro: None, chase: None, surged: false, camp: None
    });
    let lantern = PetKind::Lantern.stats();
    let gold = game.players[0].gold;
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    assert_eq!(game.players[0].last_hits, 1);
    let lantern_gold = (f32::from(lantern.gold) * CLASH_PET_GOLD).round() as u16;
    assert_eq!(game.players[0].gold, gold + lantern_gold);
    assert_eq!(game.players[0].mana, 30.0, "a last hit returns no mana");
    assert!(events.iter().any(|e| e["kind"] == "pet_minion_farm"
        && e["gold"] == lantern_gold && e["pet"] == "lantern"));
    assert_eq!(game.snapshot_for(Some(0)).unwrap()["players"][0]["last_hits"], 1);
    assert!(game.players[0].stats().attack > 20.0);
    assert!(events.iter().any(|e| e["kind"] == "pet_minion_hit"
        && e["damage"] == 20.0 && e["x"] == 2.0), "the hit reports the health it took");
    assert_eq!(game.players[0].xp, 0);
    game.step_minions(0.01, &mut events);
    let lantern_xp = (f32::from(lantern.experience) * CLASH_PET_XP).round() as u16;
    assert_eq!(game.players[0].xp, lantern_xp,
        "experience comes from standing by when the pet dies");
}

fn play_short(game: &mut PetArena, seats: &[u8]) -> f32 {
    let mut events = Vec::new();
    while game.placements().is_none() {
        let inputs = seats.iter().map(|&seat| (seat, game.bot_input(seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut events);
        events.clear();
    }
    game.time - DRAFT
}

#[test]
fn short_format_fills_three_a_side_with_its_own_bots() {
    let people = [Contestant::person(0).on_team(0), Contestant::person(3).on_team(0)];
    let game = short_arena(&people, 5);
    assert_eq!(game.key(), SHORT_KEY);
    assert_eq!(game.players.len(), 6);
    for team in 0..2 {
        assert_eq!(game.players.iter().filter(|p| p.team == team).count(), SHORT_TEAM);
    }
    assert_eq!(game.players.iter().filter(|p| p.phantom).count(), 4);
    assert!(game.players.iter().filter(|p| !p.is_bot).all(|p| p.team == 0));
    let seats = game.players.iter().map(|p| p.seat).collect::<std::collections::HashSet<_>>();
    assert_eq!(seats.len(), 6);
    assert_eq!(game.towers.len(), 4);
    assert!(game.towers.iter().all(|t| t.lane == Some(SHORT_LANE) && t.z == 0.0));
    let view = game.snapshot();
    assert_eq!(view["short"], true);
    assert_eq!(view["rift"]["live"], true);
}

#[test]
fn short_format_splits_six_people_and_moves_an_overfull_side() {
    let people = (0..6).map(|seat| Contestant::person(seat).on_team(0)).collect::<Vec<_>>();
    let game = short_arena(&people, 1);
    assert_eq!(game.players.len(), 6);
    assert!(game.players.iter().all(|p| !p.phantom));
    assert_eq!(game.players.iter().filter(|p| p.team == 0).count(), 3);
}

#[test]
fn short_format_bot_match_ends_inside_its_clock_and_ranks_only_real_seats() {
    for seed in [11, 12] {
        let people = [Contestant::bot(0, 0.7).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
        let mut game = PetArena::new_short(&people, seed);
        let length = play_short(&mut game, &[0, 1]);
        assert!((90.0..=SHORT_LIMIT - DRAFT + 0.1).contains(&length), "length {length}");
        let placements = game.placements().unwrap();
        let ranked = placements.iter().flatten().copied().collect::<Vec<_>>();
        assert_eq!(ranked.len(), 2);
        assert!(ranked.contains(&0) && ranked.contains(&1));
        assert!(game.minions.iter().all(|m| m.lane == SHORT_LANE));
        assert!(game.players.iter().all(|p| p.runner.z.abs() <= SHORT_HALF_WIDTH + 0.01));
    }
}

#[test]
fn rush_towers_stand_until_the_clock_runs_out_when_nothing_hits_them() {
    // Six seated champions and no arena bots: with no input nobody moves.
    let people = (0..6).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_short(&people, 11);
    let mut events = Vec::new();
    while game.time < DRAFT { game.step(&[], 1.0 / 60.0, &mut events); }
    game.minion_wave = f32::MAX;
    while game.placements().is_none() {
        game.step(&[], 1.0 / 60.0, &mut events);
        assert!(game.towers.iter().all(|t| t.hp == t.max_hp), "at {}", game.time - DRAFT);
    }
    assert!(game.time >= SHORT_LIMIT);
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_tower_down"));
}

#[test]
fn a_solo_rush_keeps_its_towers_whole_to_the_end_when_nothing_hits_them() {
    let mut game = PetArena::new_short(&[Contestant::person(0).on_team(0)], 11);
    game.configure(&json!({"lesson":false,"bot_skill":0.7}));
    let mut events = Vec::new();
    while game.time < DRAFT { game.step(&[], 1.0 / 60.0, &mut events); }
    assert!(game.lesson.is_none());
    game.minion_wave = f32::MAX;
    while game.placements().is_none() {
        for p in &mut game.players { p.respawn = 10_000.0; }
        game.step(&[], 1.0 / 60.0, &mut events);
        assert!(game.towers.iter().all(|t| t.hp == t.max_hp), "at {}", game.time - DRAFT);
        assert!(game.crown_hp.iter().all(|hp| *hp == game.crown_max_hp()));
    }
    assert!(game.time >= SHORT_LIMIT);
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_tower_down"));
}

#[test]
fn rush_towers_lose_health_only_to_hits_in_a_whole_bot_match() {
    let people = (0..6).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_short(&people, 12);
    let mut events = Vec::new();
    let (mut hits, mut fallen) = (0, 0);
    while game.placements().is_none() {
        let before = game.towers.iter().map(|t| t.hp).collect::<Vec<_>>();
        let inputs = (0..6).map(|seat| (seat, game.bot_input(seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut events);
        for (tower, was) in game.towers.iter().zip(before) {
            if tower.hp == was { continue; }
            let lost = events.iter().filter(|e| e["kind"] == "crownfall_tower_hit"
                && e["team"] == tower.team && e["tier"] == tower.tier)
                .map(|e| num(&e["damage"])).sum::<f32>();
            assert!(close(was - tower.hp, lost), "{} lost with hits for {lost} at {}",
                was - tower.hp, game.time - DRAFT);
            hits += 1;
        }
        fallen += events.iter().filter(|e| e["kind"] == "crownfall_tower_down").count();
        assert!(!events.iter().any(|e| e["crumbled"] == true));
        events.clear();
    }
    assert!(hits > 0, "the bots hit a tower");
    assert_eq!(fallen, game.towers.iter().filter(|t| t.hp <= 0.0).count());
}

#[test]
fn rush_knock_outs_grow_toward_overtime_and_overtime_weakens_structures() {
    let people = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let struck = |seconds: f32| {
        let mut game = short_arena(&people, 4);
        game.time = DRAFT + seconds;
        game.minion_wave = f32::MAX;
        for player in &mut game.players { player.selected = true; }
        let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
        let mut events = Vec::new();
        game.damage_tower(tower, 100.0, &mut events);
        let level = game.players[1].level;
        game.players[1].hp = 1.0;
        hit(&mut game, 0, 1, 20.0, &mut events);
        (game.towers[tower].max_hp - game.towers[tower].hp, game.players[1].respawn, level,
            game.wave_has_plow(1), num(&game.snapshot()["overtime_in"]))
    };
    let (damage, respawn, level, plow, _) = struck(SHORT_RESPAWN_GROWS_FROM - 10.0);
    assert!(close(damage, 100.0));
    assert_eq!(respawn, respawn_seconds(level, true));
    assert!(!plow);
    let (damage, respawn, level, plow, wait) = struck(SHORT_OVERTIME - 10.0);
    assert!(close(damage, 100.0));
    assert!(respawn > respawn_seconds(level, true) && respawn < respawn_seconds(level, false),
        "{respawn}");
    assert!(!plow, "a plow every second wave");
    assert!(close(wait, 10.0));
    let (damage, respawn, level, plow, wait) = struck(SHORT_OVERTIME + 1.0);
    assert!(close(damage, 100.0 * SHORT_OVERTIME_STRUCTURE));
    assert_eq!(respawn, respawn_seconds(level, false));
    assert_eq!(plow, SHORT_OVERTIME_PLOWS);
    assert_eq!(wait, 0.0);
}

#[test]
fn rush_towers_take_hits_in_full_without_pets_and_clash_towers_do_not() {
    let people = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    for short in [true, false] {
        let mut game = if short { short_arena(&people, 4) } else { arena(1, &people, 4) };
        game.time = DRAFT + 100.0;
        game.minion_wave = f32::MAX;
        game.minions.clear();
        let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
        let mut events = Vec::new();
        game.damage_tower(tower, 40.0, &mut events);
        let share = if short { SHORT_BACKDOOR_SHARE } else { BACKDOOR_SHARE };
        assert!(close(game.towers[tower].max_hp - game.towers[tower].hp, 40.0 * share));
        let shown = game.snapshot()["towers"][tower]["shielded"].as_bool().unwrap();
        assert_eq!(shown, share < 1.0, "short {short}");
        let hit = events.iter().find(|e| e["kind"] == "crownfall_tower_hit").unwrap();
        assert_eq!(hit["shielded"].as_bool().unwrap(), share < 1.0);
    }
}

#[test]
#[ignore]
fn short_format_pacing_report() {
    let samples = std::env::var("CROWNFALL_PACING_SAMPLES").ok()
        .and_then(|value| value.parse::<u64>().ok()).unwrap_or(48);
    let mut times = Vec::new();
    let mut wins = [0u32; 2];
    let mut timeouts = 0;
    let mut levels = Vec::new();
    for seed in 0..samples {
        let flip = u8::from(std::env::var_os("CROWNFALL_PACING_REVERSE_SEATS").is_some());
        let people = (0..6).map(|seat| Contestant::bot(seat, 0.7).on_team((seat + flip) % 2))
            .collect::<Vec<_>>();
        let mut game = PetArena::new_short(&people, seed + 100);
        let length = play_short(&mut game, &[0, 1, 2, 3, 4, 5]);
        if game.time >= SHORT_LIMIT { timeouts += 1; }
        if game.time >= SHORT_LIMIT && std::env::var_os("CROWNFALL_SHORT_DETAIL").is_some() {
            println!("  seed {seed}: {length:.0}s towers={:?} crowns={:?} kos={:?}",
                game.towers.iter().map(|t| t.hp.round()).collect::<Vec<_>>(),
                game.crown_hp.map(f32::round), game.team_score);
        }
        let winner = if game.crown_hp[0] > game.crown_hp[1] { 0 } else { 1 };
        wins[winner] += 1;
        levels.push(game.players.iter().map(|p| u32::from(p.level)).sum::<u32>() as f32 / 6.0);
        times.push(length);
    }
    times.sort_by(f32::total_cmp);
    let mean = times.iter().sum::<f32>() / times.len() as f32;
    let at = |q: f32| times[((times.len() - 1) as f32 * q).round() as usize];
    println!("short format: n={} mean={mean:.0}s min={:.0} p10={:.0} median={:.0} p90={:.0} max={:.0} timeouts={timeouts} blue={} red={} mean_level={:.1}",
        times.len(), at(0.0), at(0.1), at(0.5), at(0.9), at(1.0), wins[0], wins[1],
        levels.iter().sum::<f32>() / levels.len() as f32);
}

fn draft_command(game: &mut PetArena, seat: u8, yaw: f32, pitch: f32) -> Vec<Value> {
    let mut events = Vec::new();
    game.step(&[(seat, Input { yaw, pitch, ..Default::default() })], 1.0 / 60.0, &mut events);
    events
}

#[test]
fn a_person_trades_seats_with_a_bot_on_either_side_during_the_draft() {
    let mut contestants = vec![Contestant::person(0).on_team(0), Contestant::person(1).on_team(0)];
    contestants.extend((2..4).map(|seat| Contestant::bot(seat, 0.5).on_team(0)));
    contestants.extend((4..8).map(|seat| Contestant::bot(seat, 0.5).on_team(1)));
    let mut game = arena(1, &contestants, 9);
    assert_eq!((game.players[0].team, game.players[0].slot), (0, 0));
    let events = draft_command(&mut game, 0, 6.0, -1.0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_seat_taken" && e["team"] == 1));
    assert_eq!((game.players[0].team, game.players[0].position), (1, Some(2)));
    assert_eq!(game.players[0].champ, ROLE_DEFAULT[0], "the champion comes along");
    assert!(!game.players[0].selected);
    assert!(game.players[0].runner.x > 0.0);
    let moved_bot = game.players.iter().find(|p| p.seat == 6).unwrap();
    assert_eq!((moved_bot.team, moved_bot.position), (0, Some(0)));
    assert!(champion_allowed(0, moved_bot.champ));
    for team in 0..2 {
        let mut positions = game.players.iter().filter(|p| p.team == team)
            .map(|p| p.position.unwrap()).collect::<Vec<_>>();
        positions.sort_unstable();
        assert_eq!(positions, [0, 1, 2, 3]);
    }
    // Another person's seat is not up for grabs.
    draft_command(&mut game, 0, 1.0, -1.0);
    assert_eq!((game.players[0].team, game.players[1].team), (1, 0));
    // Same side, different lane position.
    draft_command(&mut game, 1, 3.0, -1.0);
    assert_eq!((game.players[1].team, game.players[1].position), (0, Some(3)));
    game.time = DRAFT + MATCH_HOLD + 1.0;
    draft_command(&mut game, 1, 0.0, -1.0);
    assert_eq!(game.players[1].position, Some(3));
}

#[test]
fn people_choose_a_lane_then_any_champion_and_may_take_a_confirm_back() {
    let mut contestants = vec![Contestant::person(0).on_team(0), Contestant::person(1).on_team(0)];
    contestants.extend((2..4).map(|seat| Contestant::bot(seat, 0.5).on_team(0)));
    contestants.extend((4..8).map(|seat| Contestant::bot(seat, 0.5).on_team(1)));
    let mut game = PetArena::new(1, &contestants, 9);
    // Both people ask for the roamer's seat in the same tick: one gets it.
    let ask = Input { yaw: 3.0, pitch: -1.0, ..Default::default() };
    game.step(&[(0, ask), (1, ask)], 1.0 / 60.0, &mut Vec::new());
    let roamers = game.players.iter().filter(|p| p.team == 0 && p.position == Some(3))
        .collect::<Vec<_>>();
    assert_eq!(roamers.len(), 1);
    assert!(!roamers[0].is_bot);
    let winner = roamers[0].seat;
    let loser = 1 - winner;
    assert_ne!(game.players.iter().find(|p| p.seat == loser).unwrap().position, Some(3));
    for champion in 0..CHAMPIONS.len() {
        draft_command(&mut game, winner, champion as f32, 1.2);
        assert_eq!(game.players.iter().find(|p| p.seat == winner).unwrap().champ, champion,
            "{} can be previewed as a roamer", CHAMPIONS[champion]);
    }
    draft_command(&mut game, winner, 3.0, 1.0);
    let picked = |game: &PetArena| game.players.iter().find(|p| p.seat == winner)
        .map(|p| (p.selected, p.champ)).unwrap();
    assert_eq!(picked(&game), (true, 3));
    draft_command(&mut game, winner, 0.0, -1.2);
    assert_eq!(picked(&game), (false, 3), "a confirm can be taken back in the draft");
    draft_command(&mut game, winner, 7.0, 1.0);
    assert_eq!(picked(&game), (true, 7));
    for bot in game.players.iter().filter(|p| p.is_bot) {
        assert!(champion_allowed(bot.position.unwrap(), bot.champ),
            "bots still draft a champion that suits their position");
    }
    game.time = DRAFT + MATCH_HOLD + 1.0;
    draft_command(&mut game, winner, 0.0, -1.2);
    assert!(picked(&game).0, "not once the match has begun");

    let rush = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = PetArena::new_short(&rush, 4);
    for champion in 0..CHAMPIONS.len() {
        draft_command(&mut game, 0, champion as f32, 1.2);
        assert_eq!(game.players[0].champ, champion);
    }
}
#[test]
fn a_dash_stops_at_the_pointer_when_it_is_nearer_than_the_full_distance() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let dash = ability_spec(5, 2).dash;
    for (reach, expected) in [(0.0, dash), (2.0, 2.0), (40.0, dash), (0.3, 1.0)] {
        let mut game = arena(1, &contestants, 4);
        game.time = DRAFT + MATCH_HOLD + 1.0;
        game.players[0].selected = true;
        game.players[0].champ = 5;
        game.players[0].runner = Runner::at(-20.0, 34.0);
        game.players[0].aim_reach = reach;
        let mut dash_events = Vec::new();
        assert!(game.cast(0, 2, std::f32::consts::FRAC_PI_2, &mut dash_events));
        for _ in 0..25 { game.step_travel(0, 0.02, &mut dash_events); }
        assert!((game.players[0].runner.x + 20.0 - expected).abs() < 0.11,
            "reach {reach} moved {}", game.players[0].runner.x + 20.0);
    }
}
#[test]
fn bots_stay_out_of_an_enemy_tower_without_cover() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let fresh = || {
        let mut game = arena(1, &contestants, 4);
        game.time = DRAFT + 60.0;
        for player in &mut game.players { player.selected = true; }
        game.players[1].runner = Runner::at(36.0, 0.0);
        game
    };
    let tower_at = |game: &PetArena| game.towers.iter()
        .find(|tower| tower.team == 1 && tower.tier == 0).map(|tower| (tower.x, tower.z)).unwrap();
    let toward = |from: (f32, f32), to: (f32, f32)| {
        let gap = (to.0 - from.0).hypot(to.1 - from.1);
        Input { stick: Stick { x: (to.0 - from.0) / gap, z: (to.1 - from.1) / gap },
            ..Default::default() }
    };
    let mut game = fresh();
    let tower = tower_at(&game);
    let edge = (tower.0 - TOWER_RANGE - 0.3, tower.1);
    game.players[0].runner = Runner::at(edge.0, edge.1);
    let held = game.bot_tower_guard(0, toward(edge, tower));
    assert!(held.stick.x <= 0.01, "no entry without cover: {:?}", held.stick);
    game.minions.push(Minion { kind: PetKind::Guard, max_hp: GUARD_HP, id: 1, team: 0, lane: 0, x: tower.0 - 3.0,
        z: tower.1, hp: GUARD_HP, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    let entered = game.bot_tower_guard(0, toward(edge, tower));
    assert!(entered.stick.x > 0.9, "pets inside the tower's range are cover");

    let inside = (tower.0 - 4.0, tower.1);
    game.players[0].runner = Runner::at(inside.0, inside.1);
    game.minions.clear();
    let leaving = game.bot_tower_guard(0, Input { fire: true,
        arena_target: Some(ArenaTarget::Champion { seat: 1 }), ..toward(inside, tower) });
    assert!(leaving.stick.x < -0.9, "it leaves when its cover dies");
    assert!(!leaving.fire && leaving.arena_target.is_none(), "and stops attacking");
    game.players[0].runner = Runner::at(edge.0, edge.1);
    let waiting = game.bot_tower_guard(0, toward(edge, tower));
    assert!(waiting.stick.x <= 0.01, "and does not turn straight back: {:?}", waiting.stick);

    let mut game = fresh();
    game.players[0].runner = Runner::at(edge.0, edge.1);
    game.players[1].runner = Runner::at(edge.0 + 4.0, edge.1);
    game.players[1].hp = 25.0;
    let chase = game.bot_tower_guard(0, toward(edge, tower));
    assert!(chase.stick.x > 0.9, "a certain kill is taken");
    game.players[1].hp = 200.0;
    let stop = game.bot_tower_guard(0, toward(edge, tower));
    assert!(stop.stick.x <= 0.01, "a healthy enemy is not chased past the tower line: {:?}", stop.stick);
}
#[test]
fn the_match_starts_clean_when_the_draft_ends() {
    let contestants = (0..8).map(|seat| if seat == 0 { Contestant::person(seat) }
        else { Contestant::bot(seat, 0.7) }.on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 7);
    let mut events = Vec::new();
    let preview = Input { yaw: 6.0, pitch: 1.2, ..Default::default() };
    while game.time < DRAFT - 0.1 {
        let mut inputs = vec![(0, preview)];
        inputs.extend((1..8).map(|seat| (seat, game.bot_input(seat, 1.0 / 60.0))));
        game.step(&inputs, 1.0 / 60.0, &mut events);
        assert!(game.minions.is_empty(), "no pets during the draft");
        assert!(game.tower_projectiles.is_empty());
        for bot in game.players.iter().filter(|p| p.is_bot) {
            assert!((bot.runner.x.abs() - 36.0).abs() < 10.0, "bots wait at their base");
        }
    }
    assert!(!game.players[0].selected, "the person never confirmed");
    game.players[0].runner = Runner::at(-30.0, 5.0);
    game.players[0].hp = 40.0;
    game.players[0].cooldown = [5.0; 4];
    for _ in 0..30 {
        if game.time >= DRAFT { break; }
        game.step(&[(0, preview)], 1.0 / 60.0, &mut events);
    }
    assert!(game.time >= DRAFT, "the draft ends on time without the person");
    let me = &game.players[0];
    assert!(me.selected && me.champ == 6, "time ran out: the previewed champion is locked in");
    assert!(events.iter().any(|event| event["kind"] == "crownfall_auto_pick"
        && event["seat"] == 0 && event["champ"] == 6));
    assert_eq!((me.hp, me.cooldown, me.ranks), (full_hp(&game, 0), [0.0; 4], [0; 4]));
    for player in &game.players {
        let home = CROWN_POS[player.team as usize];
        assert!((player.runner.x - home.0).abs() < 8.0, "everyone starts on their own side");
        assert_eq!(player.respawn, 0.0);
    }
    assert!((game.time - DRAFT).abs() < 0.05, "the match clock starts at zero");
    let mut clash = None;
    while clash.is_none() && game.time < DRAFT + 30.0 {
        let inputs = (0..8).map(|seat| (seat, game.bot_input(seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut events);
        if game.time < DRAFT + MATCH_HOLD - 0.1 {
            assert!(game.minions.is_empty(), "no pets while the gates are shut");
            for player in &game.players {
                let home = CROWN_POS[player.team as usize];
                assert!((player.runner.x - home.0).abs() < 8.0 && player.action_n == 0,
                    "nobody moves or casts before the gates open");
            }
        }
        if game.minions.iter().any(|a| game.minions.iter().any(|b| a.team != b.team
            && a.lane == b.lane && (a.x - b.x).hypot(a.z - b.z) < 2.5)) {
            clash = Some(game.time - DRAFT);
        }
    }
    let clash = clash.expect("the first waves meet");
    assert!((clash - FIRST_CLASH).abs() < 1.5, "first waves met at {clash}");
}
#[test]
fn top_is_toward_the_top_of_the_screen_for_both_teams() {
    // The Crownfall camera sits at +z looking toward -z, so smaller z is
    // higher on screen and on the minimap.
    for x in [-30.0, 0.0, 30.0] {
        assert!(lane_path_z(position_lane(0).unwrap(), x) < 0.0, "Top is up the screen");
        for position in [1, 2] {
            assert!(lane_path_z(position_lane(position).unwrap(), x) > 0.0,
                "Carry and Support play the bottom lane");
        }
    }
    assert_eq!(position_lane(3), None, "the roamer has no lane");
    assert_eq!(lane_path_z(SHORT_LANE, 10.0), 0.0);
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 5);
    game.time = DRAFT - 0.01;
    game.step(&[], 0.05, &mut Vec::new());
    for player in &game.players {
        let z = player.runner.z;
        match player.position {
            Some(0) => assert!(z < -20.0, "team {} top starts at z {z}", player.team),
            Some(1 | 2) => assert!(z > 20.0, "team {} bottom starts at z {z}", player.team),
            _ => assert!(z.abs() < 5.0, "team {} roamer starts at z {z}", player.team),
        }
    }
    for _ in 0..600 {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0)))
            .collect::<Vec<_>>();
        game.step(&inputs, 1.0 / 60.0, &mut Vec::new());
    }
    for player in game.players.iter().filter(|player| !player.busy) {
        match player.position {
            Some(0) => assert!(player.runner.z < 0.0, "a top bot walks the top lane"),
            Some(1 | 2) => assert!(player.runner.z > 0.0, "bottom bots walk the bottom lane"),
            _ => {}
        }
    }
    let outer = |team: u8, lane: usize| game.towers.iter()
        .find(|tower| tower.team == team && tower.lane == Some(lane) && tower.tier == 0)
        .map(|tower| tower.z).unwrap();
    for team in 0..2 {
        assert!(outer(team, 0) < 0.0 && outer(team, 1) > 0.0);
    }
}
#[test]
fn a_side_concedes_only_when_every_person_on_it_votes() {
    let people = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(0)];
    let mut game = short_arena(&people, 4);
    for p in &mut game.players { p.selected = true; }
    game.time = DRAFT + 10.0;
    let vote = Input { pitch: -1.0, ..Default::default() };
    let mut events = Vec::new();
    game.step(&[(0, vote), (1, vote)], 1.0 / 60.0, &mut events);
    assert!(game.placements().is_none(), "conceding is closed for the first minute");
    game.time = game.concede_opens() + 1.0;
    game.step(&[(0, Input::default()), (1, Input::default())], 1.0 / 60.0, &mut events);
    game.step(&[(0, vote)], 1.0 / 60.0, &mut events);
    assert!(game.placements().is_none());
    assert_eq!(game.snapshot()["players"][0]["concede"], true);
    game.time += CONCEDE_VOTE + 1.0;
    game.step(&[(1, vote)], 1.0 / 60.0, &mut events);
    assert!(game.placements().is_none(), "the first vote has lapsed");
    game.step(&[(0, Input::default()), (1, Input::default())], 1.0 / 60.0, &mut events);
    game.step(&[(0, vote)], 1.0 / 60.0, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_conceded" && e["team"] == 0));
    assert_eq!(game.crown_hp[0], 0.0);
    assert!(game.placements().is_none() && game.snapshot()["ending"]["team"] == 0,
        "the Crown shatters first");
    for _ in 0..(CROWN_FALL_SECONDS * 60.0) as usize + 2 {
        game.step(&[], 1.0 / 60.0, &mut events);
    }
    assert!(game.placements().is_some());
}

#[test]
fn a_late_person_takes_a_bot_seat_beside_the_other_people() {
    let mut contestants = vec![Contestant::person(0).on_team(1)];
    contestants.extend((1..4).map(|seat| Contestant::bot(seat, 0.5).on_team(1)));
    contestants.extend((4..8).map(|seat| Contestant::bot(seat, 0.5).on_team(0)));
    let mut game = arena(1, &contestants, 9);
    game.time = DRAFT + 30.0;
    let seat = game.seat_person(None).unwrap();
    let taken = game.players.iter().find(|p| p.seat == seat).unwrap();
    assert!(!taken.is_bot && taken.team == 1 && taken.selected);

    let mut short = short_arena(&[Contestant::person(0).on_team(0)], 2);
    assert_eq!(short.seat_person(None), None, "arena bots have no room seat to give up");
    assert_eq!(short.seat_person(Some(5)), Some(5));
    let joined = short.players.iter().find(|p| p.seat == 5).unwrap();
    assert!(!joined.is_bot && !joined.phantom && joined.team == 0);
    assert_eq!(short.players.iter().map(|p| p.seat).collect::<std::collections::HashSet<_>>().len(), 6);
}

const ORDER_TICK: f32 = 1.0 / 60.0;
/// Two people on opposite sides, the match running, no waves on the way.
fn order_duel(champion: usize) -> PetArena {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = arena(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = 10_000.0;
    for player in &mut game.players { player.selected = true; }
    game.players[0].champ = champion;
    game.players[0].hp = full_hp(&game, 0);
    game.players[0].runner = Runner::at(-30.0, 0.0);
    game.players[1].runner = Runner::at(30.0, -31.0);
    game
}
fn give_order(game: &mut PetArena, seq: u32, order: ArenaOrder) {
    game.arena_action(0, ArenaAction::Order { seq, order });
}
fn give_command(game: &mut PetArena, command: ArenaCommand) {
    game.arena_action(0, ArenaAction::Command(command));
}
fn order_ticks(game: &mut PetArena, ticks: usize) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        game.step(&[(0, Input::default()), (1, Input::default())], ORDER_TICK, &mut events);
    }
    events
}
fn at(game: &PetArena, index: usize) -> (f32, f32) {
    (game.players[index].runner.x, game.players[index].runner.z)
}
fn gap(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn own_view(game: &PetArena) -> Value {
    game.snapshot_for(Some(0)).unwrap()
}
fn enemy_pet(id: u32, x: f32, z: f32, hp: f32) -> Minion {
    Minion { kind: PetKind::Guard, max_hp: GUARD_HP, id, team: 1, lane: 1, x, z, hp, attack: 100.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None }
}

#[test]
fn a_move_order_walks_to_the_point_and_stops_on_it() {
    let mut game = order_duel(3);
    let goal = (-24.0, 3.0);
    give_order(&mut game, 7, ArenaOrder::Move { x: goal.0, z: goal.1 });
    order_ticks(&mut game, 1);
    let view = own_view(&game);
    assert_eq!(view["order_seq"], 7);
    assert_eq!(view["order"]["kind"], "move");
    assert_eq!(view["order"]["x"], -24.0);
    assert!(view["speed"].as_f64().unwrap() > 4.0);
    assert!(game.snapshot()["order_seq"].is_null(), "orders are in the seat's own view only");
    assert_eq!(game.snapshot_for(Some(1)).unwrap()["order_seq"], 0);
    let mut left = gap(at(&game, 0), goal);
    let mut ticks = 0;
    while game.players[0].orders.current.is_some() {
        order_ticks(&mut game, 1);
        let now = gap(at(&game, 0), goal);
        assert!(now < left, "every step closes on the point: {now} after {left}");
        left = now;
        ticks += 1;
        assert!(ticks < 200, "never arrived, {left} away");
    }
    assert!(left < 0.05, "stopped {left} from the point");
    let stopped = at(&game, 0);
    order_ticks(&mut game, 30);
    assert_eq!(at(&game, 0), stopped, "no sliding or jitter after arriving");
    assert_eq!(game.players[0].runner.speed(), 0.0);
    assert!(own_view(&game)["order"].is_null());
}

#[test]
fn a_held_move_button_stream_walks_as_far_as_one_order() {
    let walked = |every: usize| {
        let mut game = order_duel(3);
        let start = at(&game, 0);
        let mut seq = 0;
        for tick in 0..120 {
            if tick % every == 0 {
                seq += 1;
                let wobble = 0.2 * (seq % 2) as f32;
                give_order(&mut game, seq, ArenaOrder::Move { x: start.0 + 20.0, z: start.1 + wobble });
            }
            order_ticks(&mut game, 1);
        }
        assert_eq!(own_view(&game)["order_seq"], seq);
        gap(at(&game, 0), start)
    };
    let once = walked(usize::MAX);
    let held = walked(7);
    assert!(once > 5.0, "walked {once}");
    assert!(held > once * 0.98, "a fresh order every 7 ticks walked {held}, one order {once}");
}

#[test]
fn a_move_order_finds_its_way_around_a_jungle_wall() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(9.0, 20.5);
    let goal = (9.0, 26.5);
    assert!(!crownfall_line_clear((9.0, 20.5), goal));
    give_order(&mut game, 1, ArenaOrder::Move { x: goal.0, z: goal.1 });
    for _ in 0..600 {
        order_ticks(&mut game, 1);
        let (x, z) = at(&game, 0);
        assert!(!inside_jungle_wall(x, z, 0.45));
        if game.players[0].orders.current.is_none() { break; }
    }
    assert!(gap(at(&game, 0), goal) < 0.05, "ended at {:?}", at(&game, 0));
}

#[test]
fn a_move_order_into_a_wall_ends_beside_it() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(9.0, 19.0);
    give_order(&mut game, 1, ArenaOrder::Move { x: 9.0, z: 23.0 });
    order_ticks(&mut game, 200);
    assert!(game.players[0].orders.current.is_none());
    assert!(gap(at(&game, 0), crownfall_walk_target((9.0, 23.0))) < 0.05);
}

#[test]
fn an_attack_order_closes_in_attacks_follows_and_ends_with_the_target() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-20.0, 0.0);
    game.players[1].runner = Runner::at(-12.0, 0.0);
    let range = CHAMPION_STATS[3].range * BodyProfile::new(game.players[0].width).reach;
    give_order(&mut game, 2, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
    let events = order_ticks(&mut game, 150);
    assert!(gap(at(&game, 0), at(&game, 1)) < range, "walked into basic attack range");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_auto" && e["seat"] == 0
        && e["target"] == "champion"));
    let view = own_view(&game);
    assert_eq!(view["order"]["kind"], "attack");
    assert_eq!(view["commanded_target"]["seat"], 1);
    let planted = at(&game, 0);
    order_ticks(&mut game, 30);
    assert_eq!(at(&game, 0), planted, "stands still while the target is in range");

    game.players[1].runner = Runner::at(-12.0, 6.0);
    game.players[1].hp = full_hp(&game, 1);
    order_ticks(&mut game, 150);
    assert!(gap(at(&game, 0), planted) > 2.0, "followed the target");
    assert!(gap(at(&game, 0), at(&game, 1)) < range);

    game.players[1].hp = 1.0;
    for _ in 0..200 {
        order_ticks(&mut game, 1);
        if game.players[1].respawn > 0.0 { break; }
    }
    assert!(game.players[1].respawn > 0.0);
    order_ticks(&mut game, 1);
    assert!(game.players[0].orders.current.is_none(), "the order ends when the target dies");
    assert!(own_view(&game)["commanded_target"].is_null());
}

#[test]
fn an_attack_order_gives_up_on_a_target_lost_in_fog() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-30.0, 0.0);
    game.players[1].runner = Runner::at(-8.0, 0.0);
    assert!(game.hidden_from(0, 1));
    give_order(&mut game, 1, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
    order_ticks(&mut game, (1.5 / ORDER_TICK) as usize);
    assert!(game.players[0].orders.current.is_some());
    order_ticks(&mut game, (1.0 / ORDER_TICK) as usize);
    assert!(game.players[0].orders.current.is_none());
    give_order(&mut game, 2, ArenaOrder::Attack { target: ArenaTarget::Minion { id: 99 } });
    order_ticks(&mut game, 1);
    assert!(game.players[0].orders.current.is_none(), "a target that does not exist ends the order");
    assert_eq!(own_view(&game)["order_seq"], 2);
}

#[test]
fn an_attack_move_takes_the_nearest_enemy_then_walks_on() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-28.0, 0.0);
    game.minions.push(enemy_pet(7, -21.0, 0.0, 20.0));
    game.minions.push(enemy_pet(8, -19.5, 0.5, 20.0));
    let goal = (-10.0, 0.0);
    give_order(&mut game, 3, ArenaOrder::AttackMove { x: goal.0, z: goal.1 });
    let mut first = None;
    let mut farmed = 0;
    for _ in 0..900 {
        let events = order_ticks(&mut game, 1);
        farmed += events.iter().filter(|e| e["kind"] == "pet_minion_farm" && e["seat"] == 0).count();
        let engaged = game.players[0].orders.engaged;
        if first.is_none() { first = engaged; }
        if game.players[0].orders.current.is_none() { break; }
    }
    let nearest = first.expect("turned on an enemy on the way");
    assert!(matches!(nearest, ArenaTarget::Minion { .. }));
    assert_eq!(farmed, 2, "both pets on the way were taken");
    assert!(game.players[0].orders.current.is_none());
    assert!(gap(at(&game, 0), goal) < 0.05, "then walked on to the point");

    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-28.0, 0.0);
    game.players[1].runner = Runner::at(-24.0, 0.0);
    game.minions.push(enemy_pet(7, -26.5, 0.0, 100.0));
    assert_eq!(game.acquire(0), Some(ArenaTarget::Minion { id: 7 }),
        "the nearest enemy is taken, pet or champion");
    game.minions[0].x = -24.3;
    assert_eq!(game.acquire(0), Some(ArenaTarget::Champion { seat: 1 }),
        "a champion about as near as the nearest pet comes first");
    game.minions[0].x = -26.5;
    game.players[1].runner = Runner::at(0.0, 0.0);
    assert_eq!(game.acquire(0), Some(ArenaTarget::Minion { id: 7 }));
    game.minions.clear();
    assert_eq!(game.acquire(0), None);
}

#[test]
fn hold_never_moves_and_stop_clears_the_order() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-20.0, 0.0);
    game.players[1].runner = Runner::at(-14.0, 0.0);
    give_order(&mut game, 1, ArenaOrder::Hold);
    let events = order_ticks(&mut game, 120);
    assert_eq!(at(&game, 0), (-20.0, 0.0));
    assert!(!events.iter().any(|e| e["kind"] == "pet_arena_auto" && e["seat"] == 0));
    assert_eq!(own_view(&game)["order"]["kind"], "hold");
    game.players[1].runner = Runner::at(-18.0, 0.0);
    let events = order_ticks(&mut game, 120);
    assert_eq!(at(&game, 0), (-20.0, 0.0), "hold attacks what comes into range without stepping");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_auto" && e["seat"] == 0));
    assert_eq!(own_view(&game)["order"]["kind"], "hold", "hold stays until another order");

    game.players[1].runner = Runner::at(30.0, -31.0);
    give_order(&mut game, 2, ArenaOrder::Move { x: -10.0, z: 0.0 });
    order_ticks(&mut game, 20);
    assert!(game.players[0].runner.x > -19.5);
    give_order(&mut game, 3, ArenaOrder::Stop);
    order_ticks(&mut game, 1);
    let stopped = at(&game, 0);
    // Standing right next to an enemy after Stop must neither walk nor auto-attack.
    game.players[1].runner = Runner::at(stopped.0 + 1.8, stopped.1);
    let events = order_ticks(&mut game, 90);
    assert_eq!(at(&game, 0), stopped);
    assert_eq!(game.players[0].runner.speed(), 0.0);
    assert!(!events.iter().any(|e| matches!(e["kind"].as_str(),
        Some("pet_arena_auto" | "pet_arena_auto_windup")) && e["seat"] == 0),
        "Stop (S) must hold fire and never auto-attack");
    let view = own_view(&game);
    assert_eq!(view["order"]["kind"], "stop");
    assert_eq!(view["order_seq"], 3);
}

#[test]
fn an_order_given_during_a_stun_waits_and_a_stun_pauses_an_order() {
    let mut game = order_duel(3);
    give(&mut game, 0, EffectKind::Stun, 0.5);
    give_order(&mut game, 4, ArenaOrder::Move { x: -24.0, z: 0.0 });
    order_ticks(&mut game, 20);
    assert_eq!(at(&game, 0), (-30.0, 0.0));
    let view = own_view(&game);
    assert_eq!(view["order_seq"], 0, "not taken up while stunned");
    assert!(view["order"].is_null());
    give_order(&mut game, 5, ArenaOrder::Move { x: -26.0, z: 0.0 });
    order_ticks(&mut game, 15);
    assert_eq!(own_view(&game)["order_seq"], 5, "the newer order replaced the waiting one");
    assert!(game.players[0].runner.x > -30.0);

    // The first stun has just ended, so the champion is Braced and this one is halved.
    give(&mut game, 0, EffectKind::Stun, 0.3);
    let stunned = game.players[0].effects.left(EffectKind::Stun);
    assert_eq!(stunned, 0.3 * BRACED_SHARE);
    let held = at(&game, 0);
    order_ticks(&mut game, (stunned / ORDER_TICK) as usize - 1);
    assert_eq!(at(&game, 0), held);
    assert_eq!(own_view(&game)["order"]["kind"], "move", "the order is kept through the stun");
    order_ticks(&mut game, 120);
    assert!(gap(at(&game, 0), (-26.0, 0.0)) < 0.05);
}

#[test]
fn a_cast_message_casts_once_at_the_point_and_the_order_carries_on() {
    let mut game = order_duel(0);
    give_order(&mut game, 1, ArenaOrder::Move { x: -15.0, z: 0.0 });
    order_ticks(&mut game, 5);
    let from = at(&game, 0);
    game.arena_action(0, ArenaAction::Cast { seq: 9,
        cast: ArenaCast { slot: 0, x: from.0 + 3.0, z: from.1 + 4.0, target: None, to_x: None, to_z: None } });
    let events = order_ticks(&mut game, 40);
    let casts = events.iter().filter(|e| e["kind"] == "pet_arena_cast" && e["seat"] == 0)
        .collect::<Vec<_>>();
    assert_eq!(casts.len(), 1, "one message is one cast");
    assert_eq!(casts[0]["slot"], 0);
    // The aim is taken at the key press; the cast time then runs while it walks on.
    let pressed = events.iter().find(|e| e["kind"] == "crownfall_cast_start" && e["seat"] == 0)
        .unwrap_or(casts[0]);
    let caster = (pressed["x"].as_f64().unwrap() as f32, pressed["z"].as_f64().unwrap() as f32);
    let aim = (from.0 + 3.0 - caster.0).atan2(from.1 + 4.0 - caster.1);
    assert!((casts[0]["yaw"].as_f64().unwrap() as f32 - aim).abs() < 0.001,
        "aimed from where the champion stood at the cast");
    assert_eq!(own_view(&game)["cast_seq"], 9);
    assert_eq!(own_view(&game)["order"]["kind"], "move");
    order_ticks(&mut game, 200);
    assert!(gap(at(&game, 0), (-15.0, 0.0)) < 0.05, "the move order carried on");

    for slot in 1..4u8 {
        let champ = if slot == 2 { 5 } else { 0 };
        let mut game = order_duel(champ);
        game.arena_action(0, ArenaAction::Cast { seq: 1,
            cast: ArenaCast { slot, x: -28.5, z: 0.0, target: None, to_x: None, to_z: None } });
        let events = order_ticks(&mut game, 20);
        assert_eq!(events.iter().filter(|e| e["kind"] == "pet_arena_cast" && e["seat"] == 0
            && e["slot"] == slot).count(), 1, "slot {slot}");
        if slot == 2 {
            assert!((game.players[0].runner.x + 28.5).abs() < 0.05,
                "a dash stops at the point: {:?}", at(&game, 0));
        }
    }

    let mut game = order_duel(0);
    give(&mut game, 0, EffectKind::Stun, 0.4);
    game.arena_action(0, ArenaAction::Cast { seq: 2,
        cast: ArenaCast { slot: 0, x: -20.0, z: 0.0, target: None, to_x: None, to_z: None } });
    let during = order_ticks(&mut game, 20);
    assert!(!during.iter().any(|e| e["kind"] == "pet_arena_cast"));
    // The stun ends, then the cast time runs before the release.
    let after = order_ticks(&mut game, 20);
    assert_eq!(after.iter().filter(|e| e["kind"] == "pet_arena_cast").count(), 1,
        "a cast asked for during a stun runs when it ends");

    let mut game = order_duel(4);
    game.players[1].runner = Runner::at(-27.0, 2.0);
    game.arena_action(0, ArenaAction::Cast { seq: 3, cast: ArenaCast { slot: 0, x: 0.0, z: 0.0,
        target: Some(ArenaTarget::Champion { seat: 1 }), to_x: None, to_z: None } });
    let events = order_ticks(&mut game, 1);
    let cast = events.iter().find(|e| e["kind"] == "crownfall_cast_start").unwrap();
    assert!((cast["yaw"].as_f64().unwrap() as f32 - 3.0f32.atan2(2.0)).abs() < 0.01,
        "a target in sight is aimed at in place of the point");
}

#[test]
fn each_command_message_lands_once() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let fresh = || {
        let mut game = PetArena::new(1, &contestants, 5);
        game.time = DRAFT + MATCH_HOLD + 5.0;
        game.minion_wave = 10_000.0;
        for player in &mut game.players { player.selected = true; }
        game.players[0].runner = Runner::at(-20.0, 0.0);
        game.players[1].runner = Runner::at(30.0, -31.0);
        game
    };
    let mut game = fresh();
    game.players[0].level = 3;
    game.players[0].points = 3;
    give_command(&mut game, ArenaCommand::RankUp { slot: 0 });
    give_command(&mut game, ArenaCommand::RankUp { slot: 0 });
    give_command(&mut game, ArenaCommand::RankUp { slot: 2 });
    let events = order_ticks(&mut game, 1);
    assert_eq!(game.players[0].ranks, [1, 0, 0, 0], "one command a tick");
    let events = [events, order_ticks(&mut game, 5)].concat();
    assert_eq!(game.players[0].ranks, [2, 0, 1, 0],
        "commands sent together land on consecutive ticks, the same one twice included");
    assert_eq!(game.players[0].points, 0);
    assert_eq!(events.iter().filter(|e| e["kind"] == "pet_arena_upgrade").count(), 3);

    let mut game = fresh();
    game.time = DRAFT + OPENING_SHOP + 1.0;
    game.players[0].gold = 500;
    give_command(&mut game, ArenaCommand::Buy { item: FLASK as u8 + 1 });
    order_ticks(&mut game, 3);
    assert_eq!((game.players[0].items, game.players[0].gold), ([0; INVENTORY_SLOTS], 500),
        "the shop is at base");
    game.players[0].runner = Runner::at(HUT_POS[0].0, HUT_POS[0].1);
    give_command(&mut game, ArenaCommand::Buy { item: FLASK as u8 + 1 });
    let events = order_ticks(&mut game, 5);
    assert_eq!((game.players[0].items[0], game.players[0].flasks), (FLASK as u8 + 1, 1));
    assert_eq!(game.players[0].gold, 500 - ITEMS[FLASK].cost);
    assert_eq!(events.iter().filter(|e| e["kind"] == "crownfall_buy").count(), 1);
    give_command(&mut game, ArenaCommand::UseFlask);
    let events = order_ticks(&mut game, 5);
    assert_eq!(events.iter().filter(|e| e["kind"] == "crownfall_item").count(), 1);
    assert_eq!(game.players[0].flasks, 0);

    let mut game = fresh();
    give_command(&mut game, ArenaCommand::Recall);
    order_ticks(&mut game, 3);
    assert!(game.players[0].recall > 0.0, "one message starts the channel");
    give_command(&mut game, ArenaCommand::Recall);
    order_ticks(&mut game, 1);
    assert_eq!(game.players[0].recall, 0.0, "a second one cancels it");
    give_command(&mut game, ArenaCommand::Recall);
    give_command(&mut game, ArenaCommand::Recall);
    order_ticks(&mut game, 2);
    assert_eq!(game.players[0].recall, 0.0, "start and cancel sent together both land");
    give_order(&mut game, 1, ArenaOrder::Move { x: -10.0, z: 0.0 });
    order_ticks(&mut game, 5);
    give_command(&mut game, ArenaCommand::Recall);
    order_ticks(&mut game, 2);
    assert!(game.players[0].recall > 0.0, "recalling ends a move order");
    assert!(game.players[0].orders.current.is_none());
    give_order(&mut game, 2, ArenaOrder::Move { x: -10.0, z: 0.0 });
    order_ticks(&mut game, 1);
    assert_eq!(game.players[0].recall, 0.0, "a move order cancels a recall");
    assert!(game.players[0].orders.current.is_some());

    let mut game = fresh();
    game.players[0].runner = Runner::at(PORTALS[0].0, PORTALS[0].1);
    give_command(&mut game, ArenaCommand::Interact);
    let events = order_ticks(&mut game, 5);
    assert_eq!(game.portal_queue.as_ref().map(|queue| queue.seat), Some(0));
    assert_eq!(events.iter().filter(|e| e["kind"] == "crownfall_portal_queued").count(), 1);

    let mut game = fresh();
    game.time = game.concede_opens() + 1.0;
    give_command(&mut game, ArenaCommand::Concede);
    let events = order_ticks(&mut game, 1);
    assert_eq!(events.iter().filter(|e| e["kind"] == "crownfall_concede_vote").count(), 1);
    assert_eq!(game.snapshot()["ending"]["team"], 0);
}

#[test]
fn draft_commands_preview_confirm_take_back_and_trade_seats() {
    let mut contestants = vec![Contestant::person(0).on_team(0)];
    contestants.extend((1..4).map(|seat| Contestant::bot(seat, 0.5).on_team(0)));
    contestants.extend((4..8).map(|seat| Contestant::bot(seat, 0.5).on_team(1)));
    let mut game = PetArena::new(1, &contestants, 9);
    let step = |game: &mut PetArena| game.step(&[(0, Input::default())], ORDER_TICK, &mut Vec::new());
    give_command(&mut game, ArenaCommand::DraftPreview { champion: 7 });
    step(&mut game);
    assert_eq!(game.players[0].champ, 7);
    assert!(!game.players[0].selected);
    give_command(&mut game, ArenaCommand::DraftConfirm { champion: 2 });
    step(&mut game);
    assert_eq!(game.players[0].champ, 2);
    assert!(game.players[0].selected);
    give_command(&mut game, ArenaCommand::DraftUnconfirm);
    step(&mut game);
    assert!(!game.players[0].selected);
    give_command(&mut game, ArenaCommand::TradeSeat { seat: 6 });
    step(&mut game);
    let me = game.players.iter().find(|p| p.seat == 0).unwrap();
    assert_eq!((me.team, me.slot), (1, 2));
}

#[test]
fn a_stick_ends_an_order_and_bots_take_none() {
    let mut game = order_duel(3);
    give_order(&mut game, 1, ArenaOrder::Move { x: -20.0, z: 0.0 });
    order_ticks(&mut game, 5);
    let before = at(&game, 0);
    let stick = Input { stick: Stick { x: 0.0, z: 1.0 }, ..Default::default() };
    game.step(&[(0, stick)], ORDER_TICK, &mut Vec::new());
    assert!(game.players[0].orders.current.is_none(), "the controller keeps its stick");
    assert_eq!(game.players[0].runner.x, before.0);
    assert!(game.players[0].runner.z > before.1);
    order_ticks(&mut game, 10);
    assert_eq!(game.players[0].runner.x, before.0, "the order does not come back");

    give_order(&mut game, 2, ArenaOrder::Move { x: -20.0, z: 0.0 });
    order_ticks(&mut game, 2);
    game.players[0].respawn = 3.0;
    order_ticks(&mut game, 1);
    assert!(game.players[0].orders.current.is_none(), "death clears the order");
    game.players[0].respawn = 0.0;

    give_order(&mut game, 3, ArenaOrder::Move { x: -20.0, z: 0.0 });
    order_ticks(&mut game, 2);
    assert!(game.players[0].orders.current.is_some());
    game.bot_input(0, ORDER_TICK);
    assert!(game.players[0].orders.current.is_none(), "a bot minding the seat drops the order");

    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.5).on_team(1)];
    let mut game = arena(1, &contestants, 5);
    game.arena_action(1, ArenaAction::Order { seq: 1, order: ArenaOrder::Hold });
    game.arena_action(1, ArenaAction::Command(ArenaCommand::Recall));
    game.step(&[], ORDER_TICK, &mut Vec::new());
    assert!(game.players[1].orders.current.is_none());
    assert_eq!(game.players[1].orders.seq, 0);
}
/// Both sides get the same champions and the portals are shut, so anything
/// that is not a mirror image is a rule or a bot treating one side differently.
#[test]
fn a_mirrored_match_stays_a_mirror_image_through_the_opening() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    for seed in [102u64, 108] {
        let mut game = PetArena::new(1, &contestants, seed);
        let pairs = (0..4).map(|pos| {
            let side = |team| game.players.iter()
                .position(|p| p.team == team && p.position == Some(pos)).unwrap();
            (side(0), side(1))
        }).collect::<Vec<_>>();
        for &(a, b) in &pairs {
            let champ = game.players[a].champ;
            PetArena::set_champion(&mut game.players[b], champ);
        }
        game.portal_cd = 1.0e9;
        let mut events = Vec::new();
        while game.time < DRAFT + 30.0 {
            let inputs = contestants.iter()
                .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0))).collect::<Vec<_>>();
            game.step(&inputs, 1.0 / 60.0, &mut events);
            if game.time < DRAFT { continue; }
            for &(a, b) in &pairs {
                let (a, b) = (&game.players[a], &game.players[b]);
                assert!((a.runner.x + b.runner.x).abs() < 0.01 && (a.runner.z - b.runner.z).abs() < 0.01
                    && (a.hp - b.hp).abs() < 0.01 && a.xp == b.xp && a.gold == b.gold,
                    "seed {seed} at {:.2}s position {:?}: blue ({:.3},{:.3}) hp {} xp {} gold {}, red ({:.3},{:.3}) hp {} xp {} gold {}",
                    game.time - DRAFT, a.position, a.runner.x, a.runner.z, a.hp, a.xp, a.gold,
                    b.runner.x, b.runner.z, b.hp, b.xp, b.gold);
            }
            assert_eq!(game.minions.iter().filter(|m| m.team == 0).count(),
                game.minions.iter().filter(|m| m.team == 1).count());
        }
    }
}

#[test]
fn a_volley_of_pet_hits_scores_every_knock_out_before_any_level_up_heals() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 7);
    game.time = DRAFT + 30.0;
    let (blue, red) = (0, game.players.iter().position(|p| p.team == 1).unwrap());
    for (index, x) in [(blue, -1.0f32), (red, 1.0)] {
        let p = &mut game.players[index];
        p.runner = Runner::at(x, 32.0).with_width(p.width);
        p.hp = 3.0;
        p.xp = xp_to_next_level(p.level) - 1;
        let other = game.players[if index == blue { red } else { blue }].seat;
        game.players[index].touched = vec![(other, game.time)];
    }
    for (team, x) in [(0u8, 0.4f32), (1, -0.4)] {
        let victim = game.players[if team == 0 { red } else { blue }].seat;
        game.minions.push(Minion { id: 900 + u32::from(team), kind: PetKind::Guard, max_hp: GUARD_HP, team, lane: 1, x, z: 32.0,
            hp: GUARD_HP, attack: 0.0, held: 0.0, aggro: Some((victim, game.time + 5.0, 5.5)), chase: None, surged: false, camp: None });
    }
    let mut events = Vec::new();
    game.step_minions(1.0 / 60.0, &mut events);
    assert!(game.players[blue].respawn > 0.0 && game.players[red].respawn > 0.0,
        "both fall to the same volley: {} {}", game.players[blue].hp, game.players[red].hp);
    assert_eq!((game.players[blue].hp, game.players[red].hp), (0.0, 0.0));
}

fn standing(game: &PetArena) -> Vec<(f32, f32, f32)> {
    PetArena::standing_structures_for(game.map, &game.towers).1
}
/// The length of the route, after checking that no leg of it crosses a wall
/// or the footprint of a structure.
fn open_route(game: &PetArena, from: (f32, f32), to: (f32, f32)) -> f32 {
    let route = game.paths.route(from, to);
    let mut at = from;
    let mut length = 0.0;
    for &point in route.points() {
        assert!(game.short || crownfall_line_clear(at, point),
            "{from:?} to {to:?}: the leg {at:?} to {point:?} crosses a wall");
        for (x, z, footprint) in standing(game) {
            // The first leg may start pressed against a structure.
            let nearest = if at == from { gap(point, (x, z)) } else {
                let (dx, dz) = (point.0 - at.0, point.1 - at.1);
                let along = (((x - at.0) * dx + (z - at.1) * dz) / (dx * dx + dz * dz).max(1.0e-6)).clamp(0.0, 1.0);
                gap((at.0 + dx * along, at.1 + dz * along), (x, z))
            };
            assert!(nearest >= footprint,
                "{from:?} to {to:?}: the leg {at:?} to {point:?} passes {nearest} from the structure at ({x}, {z})");
        }
        length += gap(at, point);
        at = point;
    }
    assert!((length - route.length).abs() < 0.01, "{length} walked, {} reported", route.length);
    assert!(gap(at, route.goal()) < 0.001);
    length
}
fn walker(game: &mut PetArena, at: (f32, f32)) {
    // Many walks share one arena; none of them should run into the Rift or the clock.
    game.time = DRAFT + MATCH_HOLD + 5.0;
    let p = &mut game.players[0];
    p.runner = Runner::at(at.0, at.1).with_width(p.width);
    p.orders.clear();
    // A walk that ended at the fountain must not lend the next one its Home Run.
    p.effects.clear();
    p.at_fountain = false;
    p.effects.apply(Effect::timed(EffectKind::Untouchable, 1.0e6));
    p.respawn = 0.0;
}
/// Walks seat 0 to `goal` and returns the seconds it took, checking on the
/// way that it never stands in a wall or a footprint.
fn walk_to(game: &mut PetArena, seq: u32, goal: (f32, f32)) -> f32 {
    let start = at(game, 0);
    let goal = game.paths.walkable(goal, start);
    let length = game.paths.route(start, goal).length;
    let speed = game.players[0].speed();
    let allowed = length / speed * 1.1 + 0.5;
    give_order(game, seq, ArenaOrder::Move { x: goal.0, z: goal.1 });
    let mut seconds = 0.0;
    loop {
        order_ticks(game, 1);
        seconds += ORDER_TICK;
        let here = at(game, 0);
        assert!(game.short || !inside_jungle_wall(here.0, here.1, 0.45),
            "{start:?} to {goal:?}: in a wall at {here:?}");
        for (x, z, footprint) in standing(game) {
            assert!(gap(here, (x, z)) >= footprint - 0.001,
                "{start:?} to {goal:?}: inside the structure at ({x}, {z}) at {here:?}");
        }
        if game.players[0].orders.current.is_none() { break; }
        assert!(seconds <= allowed,
            "{start:?} to {goal:?}: {length:.1} to walk, still at {here:?} after {seconds:.1}s");
    }
    assert!(gap(at(game, 0), goal) < 0.05,
        "{start:?} to {goal:?}: the order ended at {:?}", at(game, 0));
    seconds
}
fn path_arena() -> PetArena {
    let mut contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    contestants[0] = Contestant::person(0).on_team(0);
    contestants[1] = Contestant::person(1).on_team(1);
    let mut game = arena(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = 10_000.0;
    for (index, player) in game.players.iter_mut().enumerate() {
        player.selected = true;
        if index > 0 { player.busy = true; }
    }
    game
}

#[test]
fn routes_join_the_bases_by_each_lane_and_the_jungle_clear_of_walls_and_towers() {
    let game = path_arena();
    assert_eq!(game.towers.len(), 10);
    let bases = [(-36.0, 1.0), (36.0, -1.0)];
    let by_lane = |lane: usize| (-5..=5).map(|step| {
        let x = step as f32 * 6.6;
        (x, lane_path_z(lane, x))
    }).collect::<Vec<_>>();
    let jungle = vec![(-22.0, 6.0), (-13.0, 0.0), (0.0, 3.0), (13.0, 0.0), (22.0, -6.0)];
    for mut through in [by_lane(0), by_lane(1), jungle] {
        for _ in 0..2 {
            let mut at = bases[0];
            let mut length = 0.0;
            for &point in through.iter().chain([&bases[1]]) {
                let point = game.paths.walkable(point, at);
                length += open_route(&game, at, point);
                at = point;
            }
            assert!(length > 70.0 && length < 150.0, "{length} from base to base");
            through.reverse();
            for point in &mut through { point.0 = -point.0; }
        }
    }
    for (from, to) in [(bases[0], bases[1]), (bases[1], bases[0]),
        ((-33.0, -33.0), (33.0, 33.0)), ((0.0, 0.0), (0.0, 40.0)), ((-30.0, 12.0), (30.0, 34.0))] {
        let length = open_route(&game, from, to);
        assert!(length < gap(from, to) * 1.35 + 2.0, "{from:?} to {to:?} takes {length}");
    }
}

#[test]
fn a_route_stops_going_round_a_tower_once_it_has_fallen() {
    let mut game = path_arena();
    let tower = game.towers.iter().position(|t| t.team == 0 && t.tier == 2).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    let (from, to) = ((x - 4.0, z), (x + 4.0, z));
    assert!(!game.paths.clear(from, to));
    assert!(open_route(&game, from, to) > 8.0);
    game.towers[tower].hp = 0.0;
    game.refresh_paths();
    assert!(game.paths.clear(from, to));
    assert!(game.paths.route(from, to).is_direct());
}

#[test]
fn a_move_order_from_any_awkward_start_arrives_in_time() {
    let mut game = path_arena();
    let mut starts = Vec::new();
    for &(x0, x1, z0, z1) in &JUNGLE_WALLS {
        for (x, z) in [(x0, z0), (x0, z1), (x1, z0), (x1, z1)] {
            let (out_x, out_z) = (if x == x0 { -1.0 } else { 1.0 }, if z == z0 { -1.0 } else { 1.0 });
            // Pressed into the corner, and standing exactly on the corner the routes turn at.
            starts.push((x + out_x * 0.451, z + out_z * 0.451));
            starts.push((x + out_x * 0.9, z + out_z * 0.9));
        }
        // Flat against the long faces.
        starts.push(((x0 + x1) * 0.5, z0 - 0.451));
        starts.push(((x0 + x1) * 0.5, z1 + 0.451));
    }
    for (x, z, footprint) in standing(&game) {
        for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            starts.push((x + dx * (footprint + 0.001), z + dz * (footprint + 0.001)));
        }
    }
    for x in [-14.0, 14.0] {
        for z in [-23.25, 23.25] {
            starts.push((x, z));
            starts.push((x - 4.5, z));
            starts.push((x + 4.5, z));
        }
    }
    // Where walls meet, a spot against one of them is inside the other.
    let pressed = starts.len();
    starts.retain(|&start| !game.paths.blocked(start));
    assert!(starts.len() * 4 > pressed * 3, "{} of {pressed} starts are open", starts.len());
    let goals = [(-36.0, 3.0), (36.0, -3.0), (0.0, 0.0), (2.0, 34.0), (-2.0, -34.0)];
    let mut seq = 0;
    for (index, &start) in starts.iter().enumerate() {
        assert!(!game.paths.blocked(start), "{start:?} is not a place to stand");
        // Three of the five goals for each start, so every goal meets every kind of start.
        for goal in (0..3).map(|pick| goals[(index + pick * 2) % goals.len()]) {
            walker(&mut game, start);
            seq += 1;
            walk_to(&mut game, seq, goal);
            let stopped = at(&game, 0);
            order_ticks(&mut game, 20);
            assert_eq!(at(&game, 0), stopped, "no jitter after arriving at {goal:?}");
        }
    }
}

#[test]
fn a_goal_inside_a_wall_or_a_structure_is_moved_outside() {
    let mut game = path_arena();
    for &(x0, x1, z0, z1) in &JUNGLE_WALLS {
        for point in [((x0 + x1) * 0.5, (z0 + z1) * 0.5), (x0 + 0.1, z0 + 0.1), (x1 + 0.3, z1 - 0.2)] {
            let moved = game.paths.walkable(point, (0.0, 0.0));
            assert!(!game.paths.blocked(moved), "{point:?} moved to {moved:?}");
            assert!(gap(point, moved) < 4.0, "{point:?} moved to {moved:?}");
        }
    }
    for (x, z, footprint) in standing(&game) {
        for point in [(x, z), (x + 0.3, z - 0.2), (x - footprint + 0.05, z)] {
            let moved = game.paths.walkable(point, (0.0, 0.0));
            assert!(gap(moved, (x, z)) > footprint && gap(moved, (x, z)) < footprint + 0.3,
                "{point:?} moved to {moved:?}");
            assert_eq!(game.paths.walkable(moved, (0.0, 0.0)), moved, "a walkable point stays put");
        }
    }
    let beyond = game.paths.walkable((60.0, 60.0), (0.0, 0.0));
    assert!(beyond.0.hypot(beyond.1) <= ARENA_RADIUS + 0.001);
    let tower = game.towers.iter().find(|t| t.team == 0 && t.tier == 2).unwrap();
    let centre = (tower.x, tower.z);
    walker(&mut game, (-30.0, 4.0));
    give_order(&mut game, 1, ArenaOrder::Move { x: centre.0, z: centre.1 });
    order_ticks(&mut game, 1);
    let view = own_view(&game);
    let ordered = (view["order"]["x"].as_f64().unwrap() as f32, view["order"]["z"].as_f64().unwrap() as f32);
    assert!(gap(ordered, centre) > TOWER_FOOTPRINT, "the order reports where it will end: {ordered:?}");
    order_ticks(&mut game, 200);
    assert!(game.players[0].orders.current.is_none());
    assert!(gap(at(&game, 0), ordered) < 0.05, "ended at {:?}", at(&game, 0));
}

#[test]
fn rush_routes_and_walks_stay_inside_the_lane_walls() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = short_arena(&contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = 10_000.0;
    for (index, player) in game.players.iter_mut().enumerate() {
        player.selected = true;
        if index > 0 { player.busy = true; }
    }
    assert_eq!(game.towers.len(), 4);
    let inside = |point: (f32, f32)| point.0.abs() <= SHORT_HALF_LENGTH + 0.001 && point.1.abs() <= SHORT_HALF_WIDTH + 0.001;
    for (from, to) in [((-43.0, 0.0), (43.0, 0.0)), ((-30.0, 16.0), (30.0, -16.0)),
        ((-12.0, 0.0), (-8.0, 0.0)), ((40.0, 1.0), (-40.0, -1.0)), ((0.0, 0.0), (20.0, 40.0)),
        ((-30.0, 0.0), (60.0, 0.0))] {
        open_route(&game, from, to);
        let route = game.paths.route(from, to);
        assert!(route.points().iter().all(|&point| inside(point)), "{from:?} to {to:?}: {:?}", route.points());
    }
    let outside = game.paths.walkable((5.0, 30.0), (0.0, 0.0));
    assert!(inside(outside) && (outside.0 - 5.0).abs() < 0.001, "{outside:?}");
    let mut seq = 0;
    for (start, goal) in [((-43.0, 0.5), (43.0, 0.5)), ((43.0, -16.0), (-43.0, 16.0)),
        ((-8.7, 0.0), (-11.3, 0.0)), ((-30.0, 5.0), (30.0, 40.0))] {
        walker(&mut game, start);
        seq += 1;
        walk_to(&mut game, seq, goal);
        assert!(inside(at(&game, 0)));
    }
}

#[test]
fn two_champions_ordered_to_one_point_end_apart_and_both_stop() {
    for (first, second) in [((-30.0, 0.0), (-18.0, 3.0)), ((-26.0, 3.0), (-28.0, 3.0)), ((-24.0, 9.0), (-24.0, -3.0))] {
        let mut game = order_duel(3);
        let goal = (-24.0, 3.0);
        game.players[0].runner = Runner::at(first.0, first.1);
        game.players[1].runner = Runner::at(second.0, second.1);
        for seat in 0..2 {
            game.arena_action(seat, ArenaAction::Order { seq: 1, order: ArenaOrder::Move { x: goal.0, z: goal.1 } });
        }
        order_ticks(&mut game, 400);
        assert!(game.players.iter().all(|p| p.orders.current.is_none()), "both orders end");
        let (a, b) = (at(&game, 0), at(&game, 1));
        assert!(gap(a, b) >= 2.0 * CHAMPION_RADIUS - 0.02, "{a:?} and {b:?} still overlap");
        assert!(gap(a, goal) < 2.0 * CHAMPION_RADIUS && gap(b, goal) < 2.0 * CHAMPION_RADIUS,
            "{a:?} and {b:?} were shoved away from {goal:?}");
        order_ticks(&mut game, 120);
        assert_eq!((at(&game, 0), at(&game, 1)), (a, b), "nobody is still being shoved");
    }
}

#[test]
fn a_champion_wades_through_a_crowd_and_nobody_can_wall_off_a_wave() {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-6.0, 33.0);
    game.players[1].runner = Runner::at(0.0, 33.0);
    for (id, z) in [(1u32, 32.0f32), (2, 33.0), (3, 34.0)] {
        let mut pet = enemy_pet(id, -3.0, z, 1.0e6);
        pet.team = 0;
        game.minions.push(pet);
    }
    give_order(&mut game, 1, ArenaOrder::Move { x: 6.0, z: 33.0 });
    let speed = game.players[0].speed();
    order_ticks(&mut game, (12.0 / speed * 1.6 * 60.0) as usize);
    assert!(game.players[0].orders.current.is_none() && gap(at(&game, 0), (6.0, 33.0)) < 0.05,
        "walked through allied pets and a standing enemy: at {:?}", at(&game, 0));
    // A champion standing in the road does not hold a marching wave.
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(30.0, 0.0);
    game.players[1].runner = Runner::at(-10.0, lane_path_z(1, -10.0));
    for (id, row) in [(1u32, -1.0f32), (2, 0.0), (3, 1.0)] {
        let mut pet = enemy_pet(id, -13.0 + row.abs(), lane_path_z(1, -13.0) + row, 1.0e6);
        pet.team = 0;
        game.minions.push(pet);
    }
    game.players[1].effects.apply(Effect::timed(EffectKind::Untouchable, 1.0e6));
    game.players[1].orders.current = Some(ArenaOrder::Hold);
    order_ticks(&mut game, 300);
    assert!(game.minions.iter().all(|m| m.x > -8.0), "the wave is past the champion: {:?}",
        game.minions.iter().map(|m| (m.x, m.z)).collect::<Vec<_>>());
}

fn clash_of_waves(waves: usize) -> PetArena {
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-30.0, 0.0);
    game.players[1].runner = Runner::at(30.0, 0.0);
    let mut id = 1;
    for wave in 0..waves {
        for team in 0..2u8 {
            let side = if team == 0 { -1.0 } else { 1.0 };
            let front = side * (5.0 + wave as f32 * 4.0);
            for &(kind, back, across) in FORMATION.iter().filter(|(kind, _, _)| *kind != PetKind::Plow) {
                game.minions.push(Minion { kind, max_hp: 1.0e6, id, team, lane: 1,
                    x: front + side * back,
                    z: lane_path_z(1, front) + across,
                    hp: 1.0e6, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
                id += 1;
            }
        }
    }
    game
}
fn least_gap(game: &PetArena) -> f32 {
    let pets = &game.minions;
    (0..pets.len()).flat_map(|a| (a + 1..pets.len()).map(move |b| (a, b)))
        .map(|(a, b)| gap((pets[a].x, pets[a].z), (pets[b].x, pets[b].z)))
        .fold(f32::INFINITY, f32::min)
}
/// The closest two pets stand, as a share of the sum of their radii.
fn least_room(game: &PetArena) -> f32 {
    let pets = &game.minions;
    (0..pets.len()).flat_map(|a| (a + 1..pets.len()).map(move |b| (a, b)))
        .map(|(a, b)| gap((pets[a].x, pets[a].z), (pets[b].x, pets[b].z))
            / (pets[a].kind.stats().radius + pets[b].kind.stats().radius))
        .fold(f32::INFINITY, f32::min)
}

#[test]
fn six_pets_meeting_six_spread_out_and_all_keep_fighting() {
    for waves in [2, 3] {
        let mut game = clash_of_waves(waves);
        let mut met = None;
        let mut seconds = 0.0;
        while met.is_none_or(|met| seconds < met + 5.0) {
            order_ticks(&mut game, 1);
            seconds += ORDER_TICK;
            let fighting = game.minions.iter().filter(|m| game.minions.iter().any(|other|
                other.team != m.team
                    && gap((m.x, m.z), (other.x, other.z)) < m.kind.stats().range)).count();
            if met.is_none() && fighting == game.minions.len() { met = Some(seconds); }
            assert!(seconds < 30.0, "only {fighting} of {} pets ever reached the fight", game.minions.len());
        }
        assert!(least_room(&game) >= 0.9,
            "{waves} waves a side: two pets stand at {} of their radii", least_room(&game));
        let before = game.minions.iter().map(|m| (m.x, m.z)).collect::<Vec<_>>();
        let events = order_ticks(&mut game, 120);
        let after = game.minions.iter().map(|m| (m.x, m.z)).collect::<Vec<_>>();
        assert!(before.iter().zip(&after).all(|(a, b)| gap(*a, *b) < 0.05), "the fight has settled");
        for m in &game.minions {
            assert!(events.iter().any(|event| event["kind"] == "pet_minion_attack" && event["id"] == m.id),
                "pet {} at ({}, {}) has stopped attacking", m.id, m.x, m.z);
            // Its body still overlaps the strip a pet attacks a tower from.
            let wide = (m.z - lane_path_z(1, m.x)).abs();
            assert!(wide < 4.0 + m.kind.stats().radius, "pet {} left the road: {wide}", m.id);
        }
    }
}

#[test]
fn separation_does_not_depend_on_the_order_units_are_kept_in() {
    let mut game = clash_of_waves(3);
    for m in &mut game.minions {
        m.x *= 0.12;
        m.z = lane_path_z(1, 0.0) + (m.z - lane_path_z(1, 0.0)) * 0.3;
    }
    game.players[0].runner = Runner::at(-0.3, lane_path_z(1, 0.0) + 0.2);
    game.players[1].runner = Runner::at(0.4, lane_path_z(1, 0.0) - 0.1);
    let mut other = clash_of_waves(3);
    other.minions = game.minions.iter().rev().cloned().collect();
    other.players[0].runner = game.players[0].runner.clone();
    other.players[1].runner = game.players[1].runner.clone();
    for _ in 0..30 {
        game.separate_units(ORDER_TICK);
        other.separate_units(ORDER_TICK);
    }
    for m in &game.minions {
        let twin = other.minions.iter().find(|twin| twin.id == m.id).unwrap();
        assert_eq!((m.x, m.z), (twin.x, twin.z), "pet {}", m.id);
    }
    assert_eq!(at(&game, 0), at(&other, 0));
    assert_eq!(at(&game, 1), at(&other, 1));
    assert!(least_gap(&game) > 0.3);
}

#[test]
fn separation_never_pushes_a_unit_into_a_wall_or_a_structure() {
    let mut game = order_duel(3);
    let tower = game.towers.iter().find(|t| t.team == 0 && t.tier == 2).unwrap();
    let (tx, tz) = (tower.x, tower.z);
    // Seat 0 stands against the wall and seat 1 leans on it from the open side.
    for (pinned, shover) in [((0.0, 18.04), (0.0, 17.4)), ((8.46, 19.0), (9.3, 19.0)),
        ((-17.0, 18.0), (-17.5, 17.6)), ((tx + TOWER_FOOTPRINT + 0.01, tz), (tx + TOWER_FOOTPRINT + 0.6, tz + 0.1))] {
        game.players[0].runner = Runner::at(pinned.0, pinned.1);
        game.players[1].runner = Runner::at(shover.0, shover.1);
        game.players[1].effects.apply(Effect::timed(EffectKind::Untouchable, 1.0e6));
        game.minions.clear();
        for (id, offset) in [(1u32, -0.4f32), (2, 0.4)] {
            game.minions.push(enemy_pet(id, shover.0 + offset, shover.1, 1.0e6));
        }
        // Pets beside the wall's far face, shoved toward it by one another.
        for (id, z) in [(3u32, 21.5f32), (4, 21.9), (5, 22.3)] {
            game.minions.push(enemy_pet(id, 1.0 + id as f32 * 0.01, z, 1.0e6));
        }
        for _ in 0..90 {
            game.separate_units(ORDER_TICK);
            for index in 0..2 {
                let here = at(&game, index);
                assert!(!game.paths.blocked(here), "seat {index} was pushed to {here:?}");
            }
            for m in &game.minions {
                assert!(!inside_jungle_wall(m.x, m.z, 0.45), "pet {} was pushed to ({}, {})", m.id, m.x, m.z);
            }
        }
        assert!(gap(at(&game, 0), at(&game, 1)) > 2.0 * CHAMPION_RADIUS - 0.05,
            "the shover gave way instead: {:?} {:?}", at(&game, 0), at(&game, 1));
    }
}

#[test]
fn a_tower_is_solid_and_a_bot_walks_round_it() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = arena(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = 10_000.0;
    let tower = game.towers.iter().find(|t| t.team == 0 && t.tier == 2).unwrap();
    let (tx, tz) = (tower.x, tower.z);
    for player in game.players.iter_mut().skip(1) { player.busy = true; }
    let seat = game.players[0].seat;
    for (start_z, steered) in [(0.0, false), (0.0, true), (0.2, true), (-0.7, true)] {
        game.players[0].runner = Runner::at(tx - 3.0, tz + start_z);
        let mut events = Vec::new();
        for _ in 0..150 {
            let ahead = Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() };
            let input = if steered { game.bot_round_towers(seat, ahead) } else { ahead };
            game.step(&[(seat, input)], ORDER_TICK, &mut events);
            assert!(gap(at(&game, 0), (tx, tz)) >= TOWER_FOOTPRINT - 0.001, "inside the tower at {:?}", at(&game, 0));
        }
        if steered {
            assert!(game.players[0].runner.x > tx + 3.0, "from z {start_z} the bot is held at {:?}", at(&game, 0));
        } else {
            assert!(game.players[0].runner.x < tx, "a stick pushed straight at a tower stops against it");
        }
    }
    let fallen = game.towers.iter().position(|t| t.team == 0 && t.tier == 2).unwrap();
    game.towers[fallen].hp = 0.0;
    game.players[0].runner = Runner::at(tx - 3.0, tz);
    let mut events = Vec::new();
    for _ in 0..90 {
        game.step(&[(seat, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() })], ORDER_TICK, &mut events);
    }
    assert!(game.players[0].runner.x > tx + 2.0, "a fallen tower is open ground");
}

#[test]
#[ignore]
fn path_query_cost_report() {
    use std::time::Instant;
    let mut game = path_arena();
    let rounds = 200;
    let started = Instant::now();
    for _ in 0..rounds {
        std::hint::black_box(PetArena::build_paths(false, &game.towers));
    }
    println!("walking map rebuild (10 towers, 2 Crowns): {:.1} us",
        started.elapsed().as_secs_f64() * 1.0e6 / rounds as f64);
    let mut state = 0x2545F4914F6CDD1Du64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut pairs = Vec::new();
    while pairs.len() < 20_000 {
        let mut point = || {
            let (radius, angle) = (random().sqrt() * 46.0, random() * std::f32::consts::TAU);
            (radius * angle.cos(), radius * angle.sin())
        };
        let (from, to) = (point(), point());
        if !game.paths.blocked(from) { pairs.push((from, to)); }
    }
    let mut worst = 0.0f64;
    let mut direct = (0u32, 0.0f64);
    let mut routed = (0u32, 0.0f64);
    let mut longest = 0;
    for &(from, to) in &pairs {
        let started = Instant::now();
        let route = std::hint::black_box(game.paths.route(from, to));
        let took = started.elapsed().as_secs_f64() * 1.0e6;
        worst = worst.max(took);
        longest = longest.max(route.points().len());
        let kind = if route.is_direct() { &mut direct } else { &mut routed };
        kind.0 += 1;
        kind.1 += took;
    }
    println!("route query over {} random pairs: direct {} at {:.2} us, round something {} at {:.2} us, worst {:.1} us, longest route {} points",
        pairs.len(), direct.0, direct.1 / f64::from(direct.0.max(1)), routed.0,
        routed.1 / f64::from(routed.0.max(1)), worst, longest);
    for (index, player) in game.players.iter_mut().enumerate() {
        player.busy = false;
        player.is_bot = false;
        player.effects.apply(Effect::timed(EffectKind::Untouchable, 1.0e6));
        let side = if player.team == 0 { -1.0 } else { 1.0 };
        player.runner = Runner::at(side * 30.0, (index as f32 - 3.5) * 8.0);
    }
    for id in 0..64u32 {
        let team = (id % 2) as u8;
        let x = (id / 2 % 8) as f32 * 0.7 - 2.5;
        game.minions.push(Minion { kind: PetKind::Lantern, max_hp: LANTERN_HP, id: id + 1, team, lane: (id / 16 % 2) as usize,
            x, z: lane_path_z((id / 16 % 2) as usize, x) + (id / 32) as f32 * 0.6,
            hp: 1.0e6, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    }
    let inputs = game.players.iter().map(|p| (p.seat, Input::default())).collect::<Vec<_>>();
    let ticks = 600u32;
    let mut events = Vec::new();
    let mut ordered = 0.0f64;
    let mut pushing = 0.0f64;
    let mut whole = 0.0f64;
    for tick in 0..ticks {
        if tick % 120 == 0 {
            for (index, seat) in game.players.iter().map(|p| p.seat).collect::<Vec<_>>().into_iter().enumerate() {
                let far = if (tick as usize / 120 + index) % 2 == 0 { 1.0 } else { -1.0 };
                game.arena_action(seat, ArenaAction::Order { seq: tick + 1,
                    order: ArenaOrder::Move { x: far * 34.0, z: (3.5 - index as f32) * 9.0 } });
            }
        }
        let started = Instant::now();
        for index in 0..game.players.len() {
            let from = (game.players[index].runner.x, game.players[index].runner.z);
            if let Some(ArenaOrder::Move { x, z }) = game.players[index].orders.current {
                std::hint::black_box(game.paths.route(from, (x, z)));
            }
        }
        ordered += started.elapsed().as_secs_f64();
        let mut copy = game.minions.clone();
        let started = Instant::now();
        game.separate_units(ORDER_TICK);
        pushing += started.elapsed().as_secs_f64();
        std::mem::swap(&mut copy, &mut game.minions);
        let started = Instant::now();
        events.clear();
        game.step(&inputs, ORDER_TICK, &mut events);
        whole += started.elapsed().as_secs_f64();
    }
    println!("a tick with 8 champions on move orders and 64 pets: {:.1} us in all, of which 8 route queries {:.1} us and separation {:.1} us",
        whole * 1.0e6 / f64::from(ticks), ordered * 1.0e6 / f64::from(ticks), pushing * 1.0e6 / f64::from(ticks));
}

/// Replays one bot match and prints where it stood every 30 s, to see why a
/// seed from the pacing report stalled:
/// `CROWNFALL_REPLAY_SEED=<seed> CROWNFALL_REPLAY_COUNT=6 cargo test ... -- --ignored --nocapture replay_one_match`.
#[test]
#[ignore]
fn replay_one_match() {
    let seed = std::env::var("CROWNFALL_REPLAY_SEED").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(100);
    let count = std::env::var("CROWNFALL_REPLAY_COUNT").ok().and_then(|v| v.parse::<u8>().ok()).unwrap_or(8);
    let contestants = (0..count).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, seed);
    let mut events = Vec::new();
    let (mut next, mut kos, mut autos, mut crown_hits) = (DRAFT, [0u32; 2], 0u32, 0u32);
    while game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0))).collect::<Vec<_>>();
        let before = events.len();
        game.step(&inputs, 1.0 / 60.0, &mut events);
        for event in &events[before..] {
            match event["kind"].as_str() {
                Some("pet_arena_ko") => kos[game.players.iter().find(|p| Some(u64::from(p.seat)) == event["target"].as_u64()
                    || Some(u64::from(p.seat)) == event["victim"].as_u64()).map_or(0, |p| p.team as usize)] += 1,
                Some("pet_arena_auto") => autos += 1,
                Some(kind) if kind.contains("crown") && kind.contains("hit") => crown_hits += 1,
                _ => {}
            }
        }
        events.clear();
        if game.time >= next {
            next += 30.0;
            println!("t={:.0} crowns={:?} towers={:?} pets={} kos_by_victim_team={kos:?} autos={autos} crown_hits={crown_hits}",
                game.time - DRAFT, game.crown_hp.map(|hp| hp.round()),
                game.towers.iter().map(|t| t.hp.round() as i32).collect::<Vec<_>>(), game.minions.len());
            for p in &game.players {
                println!("   seat {} team {} champ {} lvl {} hp {:.0} respawn {:.1} at ({:.1},{:.1}) v ({:.1},{:.1}) to enemy crown {:.1}",
                    p.seat, p.team, p.champ, p.level, p.hp, p.respawn, p.runner.x, p.runner.z, p.runner.vx, p.runner.vz,
                    (p.runner.x - CROWN_POS[1 - p.team as usize].0).hypot(p.runner.z - CROWN_POS[1 - p.team as usize].1));
            }
            (kos, autos, crown_hits) = ([0; 2], 0, 0);
        }
    }
    println!("ended at {:.0}: {:?}", game.time - DRAFT, game.placements());
}

#[test]
fn two_allies_arriving_on_one_spot_step_apart_and_rest_the_same_way_on_both_sides() {
    let settle = |team: u8, x: f32| {
        let mut game = order_duel(3);
        for index in 0..2 {
            game.players[index].team = team;
            game.players[index].slot = index;
            game.players[index].runner = Runner::at(x, 4.0);
        }
        order_ticks(&mut game, 180);
        let (a, b) = (at(&game, 0), at(&game, 1));
        assert!(gap(a, b) >= 2.0 * CHAMPION_RADIUS - 0.02, "{a:?} and {b:?} still share a spot");
        assert!(gap(a, (x, 4.0)) < 2.0 * CHAMPION_RADIUS && gap(b, (x, 4.0)) < 2.0 * CHAMPION_RADIUS);
        order_ticks(&mut game, 60);
        assert_eq!((at(&game, 0), at(&game, 1)), (a, b), "they come to rest");
        (a, b)
    };
    let (blue_a, blue_b) = settle(0, -30.0);
    let (red_a, red_b) = settle(1, 30.0);
    assert_eq!(((-blue_a.0, blue_a.1), (-blue_b.0, blue_b.1)), (red_a, red_b), "the red side is the mirror image");
}

/// A champion standing beside an enemy that never dies, with no order, so
/// its basic attack runs freely. Returns the times of its releases and of
/// the hits that landed, with the damage of each.
fn free_attacks(champion: usize, start: f32, seconds: f32) -> (Vec<f32>, Vec<(f32, f32)>) {
    let mut game = order_duel(champion);
    game.time = start;
    let reach = (CHAMPION_STATS[champion].range - 0.6).min(4.0);
    game.players[0].runner = Runner::at(-20.0, 0.0);
    game.players[1].runner = Runner::at(-20.0 + reach, 0.0);
    let (mut releases, mut hits) = (Vec::new(), Vec::new());
    for _ in 0..(seconds / ORDER_TICK) as usize {
        for index in 0..game.players.len() { game.players[index].hp = full_hp(&game, index); }
        for event in order_ticks(&mut game, 1) {
            if event["seat"] != 0 { continue; }
            match event["kind"].as_str() {
                Some("pet_arena_auto" | "pet_arena_auto_launch") => releases.push(game.time),
                Some("pet_arena_hit") if event["cast"] == 4 =>
                    hits.push((game.time, event["amount"].as_f64().unwrap() as f32)),
                _ => {}
            }
        }
    }
    (releases, hits)
}

#[test]
fn every_champion_attacks_as_often_as_its_table_says() {
    // Voltkit's Static Build speeds him up as he attacks; champion_tests measures it.
    for champion in (0..CHAMPIONS.len()).filter(|&champion| champion != 5) {
        let expected = CHAMPION_STATS[champion].attack_speed;
        assert_eq!(base_stats(champion, 1).attack_speed, expected);
        // The clock no longer shortens the interval: early and late are the same.
        for start in [DRAFT + 20.0, DRAFT + 400.0] {
            let (releases, _) = free_attacks(champion, start, 10.0);
            let span = releases.last().unwrap() - releases[0];
            let measured = (releases.len() - 1) as f32 / span;
            assert!((measured / expected - 1.0).abs() < 0.015,
                "{}: {measured:.3} attacks a second against {expected:.3}", CHAMPIONS[champion]);
            assert!((releases.len() as f32 - expected * 10.0).abs() <= 1.0,
                "{}: {} attacks in ten seconds", CHAMPIONS[champion], releases.len());
        }
        let row = &CHAMPION_STATS[champion];
        assert!(close(base_stats(champion, 11).attack_speed,
            row.attack_speed * (1.0 + row.attack_speed_per_level * 10.0)),
            "{} gains attack speed with its level", CHAMPIONS[champion]);
        assert!(base_stats(champion, 18).attack_speed <= MAX_ATTACK_SPEED);
    }
    let fastest = (0..CHAMPIONS.len()).max_by(|a, b| CHAMPION_STATS[*a].attack_speed
        .total_cmp(&CHAMPION_STATS[*b].attack_speed)).unwrap();
    assert!(matches!(ROLES[fastest], "rapid-fire carry" | "brass falcon"));
}

#[test]
fn a_basic_attack_deals_the_attack_stat_at_the_table_rate_whatever_the_clock() {
    for champion in (0..CHAMPIONS.len()).filter(|&champion| !matches!(champion, 5 | GRITFANG)) {
        let attack = base_stats(champion, 1).attack;
        // The target is seat 1's Thornhide at level one.
        let landed = attack * mitigation(base_stats(3, 1).armor, 0.0);
        for start in [DRAFT + 20.0, DRAFT + 400.0] {
            let (_, hits) = free_attacks(champion, start, 20.0);
            assert!(hits.iter().all(|(_, amount)| close(*amount, landed)),
                "{}: every hit is Attack less Armor", CHAMPIONS[champion]);
            let span = hits.last().unwrap().0 - hits[0].0;
            let dealt = hits[1..].iter().map(|(_, amount)| amount).sum::<f32>() / span;
            let expected = landed * CHAMPION_STATS[champion].attack_speed;
            assert!((dealt / expected - 1.0).abs() < 0.02,
                "{}: {dealt:.2} a second against {expected:.2}", CHAMPIONS[champion]);
        }
        let mut game = order_duel(champion);
        game.players[0].runner = Runner::at(-20.0, 0.0);
        game.minions.push(Minion { attack: 1.0e6, ..enemy_pet(1, -18.0, 0.0, GUARD_HP) });
        let mut events = Vec::new();
        game.auto_attack(0, false, &mut events);
        game.step_skillshots(0.5, &mut events);
        assert!(close(GUARD_HP - game.minions[0].hp, attack + PET_LAST_HIT_BONUS),
            "{}: a pet has no Armor and takes the Attack stat plus last-hit bonus", CHAMPIONS[champion]);
    }
}

fn swing_duel(champion: usize, reach: f32) -> PetArena {
    let mut game = order_duel(champion);
    game.players[0].runner = Runner::at(-20.0, 0.0);
    game.players[1].runner = Runner::at(-20.0 + reach, 0.0);
    game
}
/// What one basic attack of seat 0 takes off seat 1.
fn swing_damage(game: &PetArena) -> f32 {
    game.players[0].stats().attack * mitigation(game.players[1].stats().armor, 0.0)
}
/// Health compared across a tick or two of regeneration.
fn about(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.1
}
fn tick_until(game: &mut PetArena, limit: usize, done: impl Fn(&PetArena) -> bool) -> usize {
    for tick in 0..limit {
        if done(game) { return tick; }
        order_ticks(game, 1);
    }
    panic!("never happened in {limit} ticks");
}

#[test]
fn moving_during_the_wind_up_cancels_the_attack_and_spends_nothing() {
    // Sunhound is the melee case: a Thornhide's Bramble Coat would answer the target's swings.
    for champion in [7, 0] {
        let mut game = swing_duel(champion, 2.0);
        give_order(&mut game, 1, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
        tick_until(&mut game, 30, |game| game.players[0].auto_windup > 0.0);
        order_ticks(&mut game, 3);
        assert!(game.players[0].auto_windup > 0.0 && game.players[0].auto_cd > 0.0);
        give_order(&mut game, 2, ArenaOrder::Move { x: -26.0, z: 0.0 });
        let events = order_ticks(&mut game, 1);
        assert!(at(&game, 0).0 < -20.0, "the champion walks on the tick of the order");
        assert_eq!(game.players[0].auto_windup, 0.0);
        assert_eq!(game.players[0].auto_cd, 0.0, "a cancelled attack costs no interval");
        let events = [events, order_ticks(&mut game, 60)].concat();
        assert_eq!(game.players[1].hp, full_hp(&game, 1));
        assert!(game.skillshots.is_empty());
        assert!(!events.iter().any(|e| matches!(e["kind"].as_str(),
            Some("pet_arena_auto" | "pet_arena_auto_launch")) && e["seat"] == 0));
    }
}

#[test]
fn moving_after_the_release_keeps_the_hit() {
    let mut game = swing_duel(0, 5.0);
    give_order(&mut game, 1, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
    tick_until(&mut game, 60, |game| !game.skillshots.is_empty());
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "a ranged attack deals nothing at its release");
    assert!(game.players[0].auto_backswing > 0.0);
    give_order(&mut game, 2, ArenaOrder::Move { x: -26.0, z: 0.0 });
    order_ticks(&mut game, 1);
    assert!(at(&game, 0).0 < -20.0, "a move order ends the backswing at once");
    assert_eq!(game.players[0].auto_backswing, 0.0);
    assert!(game.players[0].auto_cd > 0.0, "the interval of a released attack stays spent");
    tick_until(&mut game, 30, |game| game.skillshots.is_empty());
    assert!(about(game.players[1].hp, full_hp(&game, 1) - swing_damage(&game)));

    let mut game = swing_duel(7, 2.0);
    give_order(&mut game, 1, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
    tick_until(&mut game, 60, |game| game.players[0].auto_backswing > 0.0);
    assert!(about(game.players[1].hp, full_hp(&game, 1) - swing_damage(&game)),
        "a melee attack lands at its release");
}

#[test]
fn a_stun_interrupts_a_wind_up_and_the_attack_starts_again_afterwards() {
    // Not Thornhide, whose Bramble Coat would answer the target's own swings.
    let mut game = swing_duel(7, 2.0);
    give_order(&mut game, 1, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
    tick_until(&mut game, 30, |game| game.players[0].auto_windup > 0.0);
    give(&mut game, 0, EffectKind::Stun, 0.5);
    order_ticks(&mut game, 1);
    assert_eq!(game.players[0].auto_windup, 0.0);
    assert_eq!(game.players[0].auto_cd, 0.0);
    order_ticks(&mut game, 27);
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "nothing lands while stunned");
    tick_until(&mut game, 60, |game| game.players[1].hp < full_hp(game, 1));
}

#[test]
fn a_ranged_attack_flies_at_its_table_speed_and_lands_on_touching_the_target() {
    for (champion, reach) in [(6, 5.0f32), (5, 6.0), (9, 4.0)] {
        assert!(reach < CHAMPION_STATS[champion].range);
        let mut game = swing_duel(champion, reach);
        tick_until(&mut game, 60, |game| !game.skillshots.is_empty());
        let shot = &game.skillshots[0];
        let speed = CHAMPION_STATS[champion].projectile_speed.unwrap();
        assert!((shot.vx.hypot(shot.vz) - speed).abs() < 0.001);
        let flown = shot.x - (-20.0 + ATTACK_MUZZLE);
        assert!((0.0..=speed * ORDER_TICK + 0.001).contains(&flown), "it leaves from the muzzle");
        let flight = tick_until(&mut game, 60, |game| game.players[1].hp < full_hp(game, 1)) as f32
            * ORDER_TICK;
        let expected = (reach - ATTACK_MUZZLE - ATTACK_TOUCH) / speed;
        assert!((flight - expected).abs() <= ORDER_TICK * 1.5,
            "{}: {flight:.3} s in the air against {expected:.3}", CHAMPIONS[champion]);
    }
}

#[test]
fn a_ranged_attack_follows_a_walking_target_and_is_lost_when_it_cannot_land() {
    let launched = || {
        let mut game = swing_duel(9, 5.0);
        tick_until(&mut game, 60, |game| !game.skillshots.is_empty());
        game
    };
    let mut game = launched();
    for _ in 0..60 {
        game.players[1].runner.z -= 5.0 * ORDER_TICK;
        game.players[1].runner.x += 3.0 * ORDER_TICK;
        order_ticks(&mut game, 1);
        if game.players[1].hp < full_hp(&game, 1) { break; }
    }
    assert!(about(game.players[1].hp, full_hp(&game, 1) - swing_damage(&game)),
        "walking does not dodge a basic attack");

    let mut game = launched();
    game.players[1].respawn = 5.0;
    let events = order_ticks(&mut game, 30);
    assert!(game.skillshots.is_empty(), "the shot is lost with its target");
    assert!(!events.iter().any(|e| e["kind"] == "pet_arena_hit"));

    let mut game = launched();
    give(&mut game, 1, EffectKind::Untouchable, 1.0);
    game.players[0].auto_cd = 5.0;
    let events = order_ticks(&mut game, 30);
    assert!(game.skillshots.is_empty());
    assert_eq!(game.players[1].hp, full_hp(&game, 1), "an untouchable target is missed");
    assert!(!events.iter().any(|e| e["kind"] == "pet_arena_hit"));

    // Out of sight the shot flies on to where it last saw the target and
    // ends there.
    let mut game = launched();
    game.players[1].runner = Runner::at(20.0, 31.0);
    game.players[0].auto_cd = 5.0;
    order_ticks(&mut game, 40);
    assert!(game.skillshots.is_empty());
    assert_eq!(game.players[1].hp, full_hp(&game, 1));
}

#[test]
fn the_last_hit_belongs_to_the_shot_that_lands() {
    let mut game = swing_duel(5, 30.0);
    game.players[1].runner = Runner::at(30.0, -31.0);
    let hit = game.players[0].stats().attack + PET_LAST_HIT_BONUS;
    game.minions.push(Minion { attack: 1.0e6, ..enemy_pet(9, -15.0, 0.0, hit * 1.5) });
    let gold = game.players[0].gold;
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    game.step_skillshots(0.05, &mut events);
    game.players[0].auto_cd = 0.0;
    game.auto_attack(0, false, &mut events);
    assert_eq!(game.skillshots.len(), 2);
    assert_eq!((game.minions[0].hp, game.players[0].last_hits), (hit * 1.5, 0));
    game.step_skillshots(0.07, &mut events);
    assert_eq!(game.skillshots.len(), 1, "the first shot has landed");
    assert!(close(game.minions[0].hp, hit * 0.5));
    assert_eq!(game.players[0].last_hits, 0);
    assert_eq!(game.players[0].gold, gold);
    game.step_skillshots(0.2, &mut events);
    assert_eq!(game.players[0].last_hits, 1);
    let guard_gold = (f32::from(PetKind::Guard.stats().gold) * CLASH_PET_GOLD).round() as u16;
    assert_eq!(game.players[0].gold, gold + guard_gold);

    // A shot whose pet dies before it arrives is lost and earns nothing.
    let mut game = swing_duel(5, 30.0);
    game.players[1].runner = Runner::at(30.0, -31.0);
    game.minions.push(Minion { attack: 1.0e6, ..enemy_pet(9, -15.0, 0.0, 20.0) });
    game.auto_attack(0, false, &mut events);
    game.minions[0].hp = 0.0;
    game.step_skillshots(0.3, &mut events);
    assert!(game.skillshots.is_empty());
    assert_eq!(game.players[0].last_hits, 0);
}

#[test]
fn a_champion_turns_at_its_table_rate_before_it_winds_up() {
    for champion in [3, 1, 5] {
        let mut game = swing_duel(champion, -2.0);
        assert_eq!(game.players[0].facing, std::f32::consts::FRAC_PI_2, "blue starts facing red");
        let turning = tick_until(&mut game, 90, |game| game.players[0].auto_windup > 0.0) as f32
            * ORDER_TICK;
        let expected = turn_seconds(champion, std::f32::consts::PI);
        assert!((turning - expected).abs() <= ORDER_TICK * 2.0,
            "{}: {turning:.3} s to turn round against {expected:.3}", CHAMPIONS[champion]);
        assert!((game.players[0].facing.abs() - std::f32::consts::FRAC_PI_2).abs() < 1e-4
            && game.players[0].facing < 0.0, "now facing the target behind it");
        // Already facing the target, the next attack starts with no turn.
        let mut game = swing_duel(champion, 2.0);
        assert_eq!(tick_until(&mut game, 5, |game| game.players[0].auto_windup > 0.0), 1);
    }
    let mut game = order_duel(3);
    game.players[0].runner = Runner::at(-20.0, 0.0);
    give_order(&mut game, 1, ArenaOrder::Move { x: -30.0, z: 0.0 });
    order_ticks(&mut game, 2);
    let turned = (game.players[0].facing - std::f32::consts::FRAC_PI_2).abs();
    assert!((turned - 2.0 * ORDER_TICK * CHAMPION_STATS[3].turn_rate).abs() < 0.01,
        "walking the other way turns the body at the same rate");
    assert!((at(&game, 0).0 - (-20.0 - 2.0 * ORDER_TICK * game.players[0].speed()))
        .abs() < 0.01, "while the walk itself starts at full speed");
}

#[test]
fn an_order_given_while_held_waits_and_the_swing_survives_a_repeated_order() {
    let attack = ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } };
    let mut game = swing_duel(3, 6.0);
    give(&mut game, 0, EffectKind::Stun, 0.5);
    give_order(&mut game, 4, attack);
    order_ticks(&mut game, 20);
    assert_eq!(own_view(&game)["order_seq"], 0, "held: the order waits");
    assert_eq!(at(&game, 0), (-20.0, 0.0));
    order_ticks(&mut game, 15);
    assert_eq!(own_view(&game)["order_seq"], 4, "and runs when the hold ends");
    assert!(at(&game, 0).0 > -20.0);
    tick_until(&mut game, 240, |game| game.players[1].hp < full_hp(game, 1));

    // A cast and an order given together both run: casting holds nobody.
    let mut game = swing_duel(0, 6.0);
    game.arena_action(0, ArenaAction::Cast { seq: 1,
        cast: ArenaCast { slot: 0, x: -14.0, z: 0.0, target: None, to_x: None, to_z: None } });
    give_order(&mut game, 2, attack);
    let events = order_ticks(&mut game, 1);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_cast_start" && e["seat"] == 0));
    assert_eq!(own_view(&game)["order_seq"], 2);

    let mut game = swing_duel(3, 2.0);
    give_order(&mut game, 1, attack);
    tick_until(&mut game, 30, |game| game.players[0].auto_windup > 0.0);
    order_ticks(&mut game, 4);
    let left = game.players[0].auto_windup;
    give_order(&mut game, 2, attack);
    order_ticks(&mut game, 1);
    assert!(game.players[0].auto_windup > 0.0 && game.players[0].auto_windup < left,
        "ordering the same attack again does not restart the swing");
    game.minions.push(Minion { attack: 1.0e6, ..enemy_pet(7, -18.5, 0.0, 100.0) });
    give_order(&mut game, 3, ArenaOrder::Attack { target: ArenaTarget::Minion { id: 7 } });
    order_ticks(&mut game, 1);
    assert_eq!(game.players[0].auto_windup_target, Some(ShotLock::Minion(7)),
        "an attack on something else starts a new swing");
    assert_eq!(game.players[0].auto_windup, game.players[0].auto_windup_total);
}

#[test]
fn a_released_swing_is_finished_in_place_unless_a_move_order_cuts_it_short() {
    let attack = ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } };
    let mut game = swing_duel(3, 2.0);
    give_order(&mut game, 1, attack);
    tick_until(&mut game, 60, |game| game.players[0].auto_backswing > 0.0);
    let backswing = game.players[0].auto_backswing;
    assert!((backswing - attack_backswing(3, game.players[0].stats().attack_interval())).abs()
        < 0.001);
    game.players[1].runner = Runner::at(-14.0, 0.0);
    let ticks = (backswing / ORDER_TICK) as usize - 1;
    order_ticks(&mut game, ticks);
    assert_eq!(at(&game, 0), (-20.0, 0.0), "the backswing is played out before giving chase");
    order_ticks(&mut game, 4);
    assert!(at(&game, 0).0 > -20.0);
    assert!(game.players[0].auto_cd > 0.0, "and no new attack starts inside the interval");
}

#[test]
fn the_snapshot_carries_the_attack_state_facing_and_each_shot() {
    let mut game = swing_duel(0, 5.0);
    give_order(&mut game, 1, ArenaOrder::Attack { target: ArenaTarget::Champion { seat: 1 } });
    tick_until(&mut game, 30, |game| game.players[0].auto_windup > 0.0);
    order_ticks(&mut game, 6);
    let view = own_view(&game);
    let me = &view["players"][0];
    assert_eq!(me["attack"]["target"], json!({"kind":"champion","seat":1}));
    let progress = me["attack"]["windup"].as_f64().unwrap() as f32;
    let interval = game.players[0].stats().attack_interval();
    let expected = 6.0 * ORDER_TICK / attack_wind_up(0, interval);
    assert!((progress - expected).abs() < 0.02, "{progress} against {expected}");
    assert_eq!(me["attack"]["backswing"], 0.0);
    assert!((me["attack"]["interval"].as_f64().unwrap() as f32 - interval).abs() < 1e-4);
    assert_eq!(me["facing"].as_f64().unwrap() as f32, std::f32::consts::FRAC_PI_2);

    tick_until(&mut game, 60, |game| !game.skillshots.is_empty());
    let view = own_view(&game);
    let me = &view["players"][0];
    assert_eq!(me["attack"]["windup"], 0.0);
    assert!(me["attack"]["target"].is_null());
    assert!(me["attack"]["backswing"].as_f64().unwrap() > 0.0);
    let shot = &view["skillshots"][0];
    assert_eq!(shot["id"], game.skillshots[0].id);
    assert_eq!(shot["slot"], 4);
    assert_eq!(shot["target"], json!({"kind":"champion","seat":1}));
    assert_eq!(shot["speed"].as_f64().unwrap() as f32, CHAMPION_STATS[0].projectile_speed.unwrap());
    let launch = game.skillshots[0].id;
    game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut Vec::new());
    let view = own_view(&game);
    assert!(view["skillshots"][1]["target"].is_null(), "an ability's shot follows nobody");
    assert_ne!(view["skillshots"][1]["id"], launch);

    // The enemy sees none of it once the attacker is in the fog.
    game.players[0].auto_windup = 0.2;
    game.players[1].runner = Runner::at(30.0, -31.0);
    let theirs = game.snapshot_for(Some(1)).unwrap();
    assert_eq!(theirs["players"][0]["hidden"], true);
    assert!(theirs["players"][0]["attack"].is_null() && theirs["players"][0]["facing"].is_null());
}

#[test]
#[ignore]
fn expansion_balance_report() {
    #[derive(Clone, Default)]
    struct ChampStats {
        games: u32,
        wins: u32,
        takedowns: i64,
        deaths: u32,
        assists: u32,
        dealt_dmg: f64,
        taken_dmg: f64,
        struct_dmg: f64,
        earned: u64,
        finished_items: u32,
    }
    #[derive(Clone, Copy, Default)]
    struct MapStats {
        games: u32,
        blue_wins: u32,
        timeouts: u32,
        total_seconds: f64,
    }

    let mut champ_stats = vec![ChampStats::default(); CHAMPIONS.len()];
    let mut map_stats = [MapStats::default(); 2];
    let mut item_counts = [0u32; ITEMS.len()];

    // Build 25 deterministic role-matched 4v4 team compositions so every champion
    // in 0..25 appears evenly across both maps and both sides.
    let mut draft_counts = vec![0u32; CHAMPIONS.len()];
    let mut drafts = [[[0usize; 4]; 2]; CHAMPIONS.len()];
    for m in 0..CHAMPIONS.len() {
        for team in 0..2usize {
            let mut picked = [usize::MAX; 4];
            for pos in [1usize, 2, 0, 3] {
                let pick = (0..CHAMPIONS.len())
                    .filter(|&c| champion_allowed(pos, c) && !picked.contains(&c))
                    .min_by_key(|&c| {
                        (draft_counts[c], (c + m * 5 + team * 3 + pos) % CHAMPIONS.len())
                    })
                    .expect("role pool has an available champion");
                picked[pos] = pick;
                draft_counts[pick] += 1;
            }
            drafts[m][team] = picked;
        }
    }

    let dt = 1.0 / 30.0;
    let max_ticks = ((CLASH_SECONDS + 120.0) / dt) as usize;
    let contestants = (0..8u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 4))
        .collect::<Vec<_>>();

    for (m, teams) in drafts.iter().enumerate() {
        for map_idx in 0..2usize {
            let seed = (map_idx as u64 + 1) * 1000 + (m as u64) * 17 + 1;
            let mut game = if map_idx == 0 {
                PetArena::new(1, &contestants, seed)
            } else {
                PetArena::new_yule(&contestants, seed)
            };
            for p in &mut game.players {
                let team = usize::from(p.team);
                let pos = p.position.unwrap_or(p.slot);
                let pick = teams[team][pos];
                PetArena::set_champion(p, pick);
                p.hp = p.stats().health;
                p.mana = p.stats().mana;
                p.selected = true;
            }
            game.time = DRAFT - dt;

            let mut events = Vec::new();
            for _ in 0..max_ticks {
                let inputs = contestants
                    .iter()
                    .map(|c| (c.seat, game.bot_input(c.seat, dt)))
                    .collect::<Vec<_>>();
                game.step(&inputs, dt, &mut events);
                events.clear();
                if game.placements().is_some() {
                    break;
                }
            }
            assert!(
                game.placements().is_some(),
                "map={map_idx} match={m} seed={seed} did not terminate"
            );

            let report = game.report();
            let ms = &mut map_stats[map_idx];
            ms.games += 1;
            if report.winner == Some(0) {
                ms.blue_wins += 1;
            }
            if report.timed_out {
                ms.timeouts += 1;
            }
            ms.total_seconds += f64::from(report.seconds);

            for cr in &report.champions {
                let cs = &mut champ_stats[cr.champion];
                cs.games += 1;
                if report.winner == Some(cr.team) {
                    cs.wins += 1;
                }
                cs.takedowns += i64::from(cr.takedowns);
                cs.deaths += u32::from(cr.deaths);
                cs.assists += u32::from(cr.assists);
                cs.dealt_dmg += f64::from(cr.tally[0]);
                cs.taken_dmg += f64::from(cr.tally[1]);
                cs.struct_dmg += f64::from(cr.tally[2]);
                cs.earned += u64::from(cr.earned);
                let mut fin = 0u32;
                for &slot in &cr.items {
                    if slot > 0 {
                        let idx = usize::from(slot) - 1;
                        if idx < item_counts.len() {
                            item_counts[idx] += 1;
                            if ITEMS[idx].tier == ItemTier::Finished {
                                fin += 1;
                            }
                        }
                    }
                }
                cs.finished_items += fin;
            }
        }
    }

    println!("\n### Map Summary ({} matches @ dt=1/30s)", CHAMPIONS.len() * 2);
    println!("| Map | Games | Blue Wins | Blue Win% | Timeouts | Avg Seconds |");
    println!("| --- | ---: | ---: | ---: | ---: | ---: |");
    for (name, ms) in [("Clash", &map_stats[0]), ("Yuletide", &map_stats[1])] {
        let blue_pct = if ms.games > 0 { 100.0 * f64::from(ms.blue_wins) / f64::from(ms.games) } else { 0.0 };
        let avg_s = if ms.games > 0 { ms.total_seconds / f64::from(ms.games) } else { 0.0 };
        println!("| {name} | {} | {} | {blue_pct:.1}% | {} | {avg_s:.1} |", ms.games, ms.blue_wins, ms.timeouts);
    }

    let mut order = (0..CHAMPIONS.len()).collect::<Vec<_>>();
    order.sort_by(|&a, &b| {
        let wa = if champ_stats[a].games > 0 { f64::from(champ_stats[a].wins) / f64::from(champ_stats[a].games) } else { 0.0 };
        let wb = if champ_stats[b].games > 0 { f64::from(champ_stats[b].wins) / f64::from(champ_stats[b].games) } else { 0.0 };
        wb.total_cmp(&wa)
            .then_with(|| champ_stats[b].takedowns.cmp(&champ_stats[a].takedowns))
    });

    println!("\n### Champion Balance Report ({} Champions)", CHAMPIONS.len());
    println!("| # | Champion | Class | Games | Wins | Win% | K / D / A | Dealt/G | Taken/G | Struct/G | Gold/G | Fin/G |");
    println!("| ---: | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for c in order {
        let cs = &champ_stats[c];
        let g = f64::from(cs.games.max(1));
        let win_pct = 100.0 * f64::from(cs.wins) / g;
        println!(
            "| {c} | {} | {} | {} | {} | {win_pct:.1}% | {:.1}/{:.1}/{:.1} | {:.0} | {:.0} | {:.0} | {:.0} | {:.2} |",
            CHAMPIONS[c],
            class_of(c).name(),
            cs.games,
            cs.wins,
            cs.takedowns as f64 / g,
            f64::from(cs.deaths) / g,
            f64::from(cs.assists) / g,
            cs.dealt_dmg / g,
            cs.taken_dmg / g,
            cs.struct_dmg / g,
            cs.earned as f64 / g,
            f64::from(cs.finished_items) / g,
        );
    }

    let mut finished = (0..ITEMS.len())
        .filter(|&idx| ITEMS[idx].tier == ItemTier::Finished)
        .map(|idx| (idx, ITEMS[idx].name, ITEMS[idx].class, item_counts[idx]))
        .collect::<Vec<_>>();
    finished.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));

    println!("\n### Finished Items (20..52) Top 8");
    println!("| Idx | Item | Class | Count |");
    println!("| ---: | --- | --- | ---: |");
    for &(idx, name, class, count) in finished.iter().take(8) {
        println!("| {idx} | {name} | {class} | {count} |");
    }

    println!("\n### Finished Items (20..52) Bottom 8");
    println!("| Idx | Item | Class | Count |");
    println!("| ---: | --- | --- | ---: |");
    for &(idx, name, class, count) in finished.iter().rev().take(8).rev() {
        println!("| {idx} | {name} | {class} | {count} |");
    }

    let zero_finished = finished.iter().filter(|x| x.3 == 0).count();
    let total_all_items: u32 = item_counts.iter().sum();
    println!("\nTotal final inventory slots across 52 items: {total_all_items}, unbought finished items (20..52): {zero_finished}");
}
