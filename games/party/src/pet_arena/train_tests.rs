//! Comprehensive unit & simulation tests for the redesigned 5v5 Crown Train (Payload) mode.
use super::*;

fn train_contestants(bots: bool) -> Vec<Contestant> {
    (0..10u8)
        .map(|seat| {
            let team = seat / 5;
            if bots {
                Contestant::bot(seat, 0.85).on_team(team)
            } else {
                Contestant::person(seat).on_team(team)
            }
        })
        .collect()
}

fn live_train_game(seed: u64) -> PetArena {
    let mut game = PetArena::new_train(&train_contestants(true), seed);
    let mut events = Vec::new();
    let dt = 0.1;
    let steps = ((DRAFT + MATCH_HOLD + 0.5) / dt) as usize;
    for _ in 0..steps {
        game.step(&[], dt, &mut events);
    }
    assert!(game.time >= DRAFT + MATCH_HOLD);
    game
}

#[test]
fn crown_train_registration_geometry_and_lv6_boots_start() {
    assert_eq!(TRAIN_KEY, "pet_crowntrain");
    assert!(is_crownfall(TRAIN_KEY));
    assert!(is_arena(TRAIN_KEY));
    assert_eq!(side_size(TRAIN_KEY), 5);
    assert_eq!(MapKind::from_code("crown_train"), Some(MapKind::CrownTrain));
    assert_eq!(MapKind::from_code("crowntrain"), Some(MapKind::CrownTrain));
    assert_eq!(MapKind::from_key(TRAIN_KEY), Some(MapKind::CrownTrain));
    assert!(crate::matchmaking::valid_format(TRAIN_KEY));
    assert_eq!(crate::matchmaking::team_cap(TRAIN_KEY), 5);
    assert_eq!(crate::ranked::queue_key(TRAIN_KEY), "snowdrift");

    let game = PetArena::new_train(&train_contestants(false), 42);
    assert!(game.is_crown_train());
    assert!(!game.is_yule_valley());
    assert_eq!(game.key(), TRAIN_KEY);
    assert_eq!(game.towers.len(), 4, "2 Checkpoint Gates per side");
    assert_eq!(game.limit(), DRAFT + 18.0 * 60.0, "18:00 regulation clock");

    // Every player starts at Level 6 with Q/W/E/R unlocked ([1,1,1,1]), 2 bonus points, 1,600g, and free Trail Boots.
    for p in &game.players {
        assert_eq!(p.level, TRAIN_START_LEVEL);
        assert_eq!(p.ranks, [1, 1, 1, 1]);
        assert_eq!(p.points, TRAIN_START_LEVEL - 4);
        assert_eq!(p.gold, TRAIN_START_GOLD);
        assert!(p.has_boots(), "every player must start with free Payload Boots");
        assert_eq!(p.items[0], (TRAIL_BOOTS + 1) as u8);
    }

    // No portals anywhere on Crown Train.
    let snap = game.snapshot_value();
    assert_eq!(snap["portal"]["on"], false);
    assert_eq!(snap["portals"].as_array().unwrap().len(), 0);
    assert_eq!(snap["train"]["teleporters"].as_array().unwrap().len(), 0);

    // Every point along the S-curve rail & Summit Overlook Beacon must be in bounds & clear of walls.
    let layout = game.layout();
    for i in -40..=40 {
        let s = i as f32 / 40.0;
        let (x, z) = train_rail_point(s);
        assert!(
            !layout.in_wall(x, z, 0.45),
            "rail point s={s} ({x}, {z}) must not overlap any canyon wall"
        );
    }
    assert!(layout.in_bounds(TRAIN_BEACON_POS));
    assert!(!layout.in_wall(TRAIN_BEACON_POS.0, TRAIN_BEACON_POS.1, 0.45));

    // Symmetry: Blue & Red Gates mirror around origin.
    for tier in 0..2u8 {
        let b = game.towers.iter().find(|t| t.team == 0 && t.tier == tier).unwrap();
        let r = game.towers.iter().find(|t| t.team == 1 && t.tier == tier).unwrap();
        assert!((b.x + r.x).abs() < 0.01);
        assert!((b.z + r.z).abs() < 0.01);
    }
}

#[test]
fn crown_train_spawns_zero_minions() {
    let mut game = live_train_game(77);
    let mut events = Vec::new();
    // Advance 75 seconds into live play: pure 5v5 champion brawl means zero lane minions ever spawn.
    for _ in 0..750 {
        game.step(&[], 0.1, &mut events);
    }
    assert!(
        game.minions.is_empty(),
        "Crown Train Payload must not spawn lane minions or couriers, found {}",
        game.minions.len()
    );
}

#[test]
fn payload_boots_sprint_toward_train_pauses_in_combat_and_persists_on_upgrade() {
    let mut game = PetArena::new_train(&train_contestants(false), 88);
    let mut events = Vec::new();
    for p in &mut game.players {
        p.selected = true;
    }
    let steps = ((DRAFT + MATCH_HOLD + 0.5) / 0.1) as usize;
    for _ in 0..steps {
        game.step(&[], 0.1, &mut events);
    }
    // Position seat 0 in Blue base far west of the Train at (0, 0).
    game.players[0].runner.x = -70.0;
    game.players[0].runner.z = 0.0;
    game.players[0].hurt_at = -100.0;
    game.players[0].struck.clear();
    let seat0 = game.players[0].seat;

    // Move toward Train (+x) -> Payload Boots Sprint activates (+65% speed)!
    let x_before = game.players[0].runner.x;
    game.step(
        &[(seat0, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() })],
        0.1,
        &mut events,
    );
    let dist_toward = game.players[0].runner.x - x_before;
    assert!(
        game.train.payload_sprint[0],
        "out-of-combat boots runner heading toward Train must trigger Payload Sprint"
    );

    // Move AWAY from Train (-x) -> no Payload Sprint.
    let x_before_away = game.players[0].runner.x;
    game.step(
        &[(seat0, Input { stick: Stick { x: -1.0, z: 0.0 }, ..Default::default() })],
        0.1,
        &mut events,
    );
    let dist_away = x_before_away - game.players[0].runner.x;
    assert!(!game.train.payload_sprint[0], "running away from Train must not sprint");
    assert!(
        dist_toward > dist_away * 1.5,
        "Payload Sprint should boost speed ~+65% (toward={dist_toward}, away={dist_away})"
    );

    // Taking damage puts player in combat -> pauses Payload Sprint.
    game.players[0].hurt_at = game.time;
    game.step(
        &[(seat0, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() })],
        0.1,
        &mut events,
    );
    assert!(
        !game.train.payload_sprint[0],
        "Payload Sprint must pause while recently damaged in combat"
    );

    // Clear combat & upgrade to Fleet Skates -> Payload Sprint still works!
    game.players[0].hurt_at = -100.0;
    game.players[0].items = [0; INVENTORY_SLOTS];
    game.players[0].grant(&[FLEET_SKATES]);
    game.step(
        &[(seat0, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() })],
        0.1,
        &mut events,
    );
    assert!(
        game.train.payload_sprint[0],
        "Upgraded Tier-2 Skates must preserve Payload Sprint passive"
    );

    // Selling/removing boots disables Payload Sprint.
    game.players[0].items = [0; INVENTORY_SLOTS];
    game.players[0].refit();
    game.step(
        &[(seat0, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() })],
        0.1,
        &mut events,
    );
    assert!(
        !game.train.payload_sprint[0],
        "Payload Sprint requires wearing boots"
    );
}

#[test]
fn train_escort_contested_brake_downhill_and_warmth() {
    let mut game = live_train_game(101);
    let mut events = Vec::new();
    for p in &mut game.players {
        p.runner.x = if p.team == 0 { -66.0 } else { 66.0 };
        p.runner.z = 0.0;
    }
    let (tx, tz) = (game.train.x, game.train.z);
    game.players[0].runner.x = tx;
    game.players[0].runner.z = tz;
    game.players[0].hp = game.players[0].stats().health * 0.5;
    let hp_before = game.players[0].hp;
    game.step(&[], 0.1, &mut events);
    assert!(game.train.s > 0.0, "Blue escort should push Train forward (+s)");
    assert_eq!(game.train.owner, Some(0));
    assert_eq!(game.train.leader_seat, Some(game.players[0].seat));
    assert!(!game.train.contested);
    assert!(game.players[0].hp > hp_before, "Train Warmth Aura must heal escorting champion");
    let s_after_blue = game.train.s;

    // Add 1 Red champion into escort ring -> Contested brake locks movement!
    game.players[5].runner.x = game.train.x;
    game.players[5].runner.z = game.train.z;
    game.step(&[], 0.1, &mut events);
    assert!(game.train.contested, "Train must be contested when both teams stand in ring");
    assert!((game.train.s - s_after_blue).abs() < 1e-5, "Contested Train must not move");

    // Remove Blue, put Red in Blue-pushed territory (+s) -> Downhill Momentum (+35%)!
    game.players[0].runner.x = -66.0;
    game.train.s = 0.35;
    let (px, pz) = train_rail_point(0.35);
    game.train.x = px;
    game.train.z = pz;
    game.players[5].runner.x = px;
    game.players[5].runner.z = pz;
    game.step(&[], 0.1, &mut events);
    assert!(game.train.downhill, "Pushing out of enemy half back toward center triggers Downhill Momentum");
    assert!(game.train.s < 0.35, "Red escort should push Train back toward -s");
}

#[test]
fn siege_ram_checkpoint_break_burst_and_leader_bounty() {
    let mut game = live_train_game(303);
    let mut events = Vec::new();
    let red_outer_idx = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();

    // Train far away -> Gate is shielded (20% damage).
    assert!(!game.tower_takes_hits_in_full(red_outer_idx));
    let hp_before = game.towers[red_outer_idx].hp;
    game.damage_tower(red_outer_idx, 1000.0, &mut events);
    let dealt_shielded = hp_before - game.towers[red_outer_idx].hp;
    assert!((dealt_shielded - 200.0).abs() < 5.0);

    // Park Train right at Red Outer Gate -> Siege Ram unlocks 100% damage.
    let (gx, gz) = (game.towers[red_outer_idx].x, game.towers[red_outer_idx].z);
    game.train.x = gx - 3.0;
    game.train.z = gz;
    assert!(game.tower_takes_hits_in_full(red_outer_idx));

    // Break the Gate -> triggers Checkpoint Break Burst (+250g + 25% HP heal teamwide)!
    game.players[0].hp = game.players[0].stats().health * 0.5;
    let hp_pre = game.players[0].hp;
    let gold_pre = game.players[0].gold;
    let remaining = game.towers[red_outer_idx].hp;
    game.damage_tower(red_outer_idx, remaining + 50.0, &mut events);
    assert_eq!(game.towers[red_outer_idx].hp, 0.0);
    assert!(
        game.players[0].gold >= gold_pre + TOWER_GOLD + TRAIN_CHECKPOINT_GOLD,
        "Breaking Checkpoint Gate must pay tower + checkpoint burst gold"
    );
    assert!(
        game.players[0].hp > hp_pre + game.players[0].stats().health * 0.20,
        "Breaking Checkpoint Gate must heal living allies by 25% max HP"
    );
    assert!(events.iter().any(|e| e["kind"] == "crowntrain_checkpoint_break"));

    // Leader Bounty on KO.
    game.train.owner = Some(0);
    game.train.leader_seat = Some(game.players[0].seat);
    let red_gold_before = game.players[5].gold;
    game.knock_out(0, Some(5), "champion", &mut events);
    assert_eq!(game.train.leader_seat, None);
    assert!(game.players[5].gold >= red_gold_before + TRAIN_LEADER_BOUNTY_GOLD);
    assert!(events.iter().any(|e| e["kind"] == "crowntrain_leader_bounty"));
}

#[test]
fn summit_overlook_beacon_capture_interrupt_and_overdrive() {
    let mut game = live_train_game(404);
    let mut events = Vec::new();
    for p in &mut game.players {
        p.runner.x = if p.team == 0 { -66.0 } else { 66.0 };
        p.runner.z = 0.0;
    }
    assert_eq!(game.train.beacon.phase, BeaconPhase::Locked);

    // Unlock Beacon by letting its opening timer expire.
    game.train.beacon.timer = 0.05;
    game.step(&[], 0.1, &mut events);
    assert_eq!(game.train.beacon.phase, BeaconPhase::Ready);

    // Move Blue seat 0 onto the Beacon and channel halfway, then take damage -> interrupts capture!
    game.players[0].runner.x = TRAIN_BEACON_POS.0;
    game.players[0].runner.z = TRAIN_BEACON_POS.1;
    for _ in 0..15 {
        game.step(&[], 0.1, &mut events);
    }
    assert!(game.train.beacon.capture_progress > 0.5);
    game.deal_damage(
        0,
        Hit::new(25.0, DamageType::Magic, Origin::Champion(5), CAST_BASIC),
        &mut events,
    );
    assert_eq!(
        game.train.beacon.capture_progress, 0.0,
        "Taking damage must interrupt Summit Overlook Beacon capture"
    );

    // Complete 3.0s uncontested capture -> awards Steam Overdrive + team gold!
    let ally_gold_before = game.players[1].gold;
    for _ in 0..35 {
        game.step(&[], 0.1, &mut events);
    }
    assert_eq!(game.train.beacon.phase, BeaconPhase::Active);
    assert_eq!(game.train.beacon.owner, Some(0));
    assert!(game.train.overdrive[0] > 30.0, "Beacon must grant 35s Steam Overdrive");
    assert!(
        game.players[1].gold >= ally_gold_before + TRAIN_BEACON_GOLD,
        "Beacon capture must award teamwide gold"
    );
    assert!(events.iter().any(|e| e["kind"] == "crowntrain_overdrive"));

    // After Overdrive expires, Beacon enters Respawning (90s).
    game.train.beacon.timer = 0.05;
    game.step(&[], 0.1, &mut events);
    assert_eq!(game.train.beacon.phase, BeaconPhase::Respawning);
    assert!((game.train.beacon.timer - TRAIN_BEACON_RESPAWN).abs() < 0.2);
}

#[test]
fn crown_train_18min_regulation_and_overtime_last_stand() {
    let mut game = live_train_game(505);
    let mut events = Vec::new();
    for p in &mut game.players {
        p.runner.x = if p.team == 0 { -80.0 } else { 80.0 };
        p.runner.z = 0.0;
    }
    // Blue is ahead on Train distance (s = +0.20), Red is trailing.
    game.train.s = 0.20;
    let (tx, tz) = train_rail_point(0.20);
    game.train.x = tx;
    game.train.z = tz;
    game.time = game.limit() - 0.05;

    // Red stands on the Train as 18:00 expires -> enters Overtime ("Last Stand", 5.0s fuse)!
    game.players[5].runner.x = tx;
    game.players[5].runner.z = tz;
    game.step(&[], 0.1, &mut events);
    assert!(game.result.is_none(), "Trailing team on Train must trigger Overtime");
    assert!(game.train.overtime);
    assert!((game.train.overtime_left - TRAIN_OVERTIME_FUSE).abs() < 0.05);
    assert!(events.iter().any(|e| e["kind"] == "crowntrain_overtime"));

    // Red leaves the Train -> 5.0s Overtime fuse drains and ends match with Blue winning!
    game.players[5].runner.x = 80.0;
    for _ in 0..55 {
        game.step(&[], 0.1, &mut events);
    }
    assert!(game.result.is_some(), "Overtime must end once fuse runs out");
    let first_group = &game.result.as_ref().unwrap()[0];
    assert!(first_group.contains(&game.players[0].seat), "Leading team (Blue) must win tiebreak");
}

#[test]
fn crown_train_full_bot_match_runs_cleanly() {
    let mut game = live_train_game(606);
    let mut events = Vec::new();
    // Run 60 seconds of full 5v5 bot brawl around the Train & Beacon.
    for _ in 0..600 {
        let mut bot_inputs = Vec::new();
        for seat in 0..10u8 {
            bot_inputs.push((seat, game.bot_input(seat, 0.1)));
        }
        game.step(&bot_inputs, 0.1, &mut events);
    }
    assert!(game.minions.is_empty(), "zero lane minions throughout match");
    assert!(
        game.players.iter().any(|p| p.has_boots()),
        "bots keep Payload Boots / Skate upgrades"
    );
    assert!(
        game.train.owner.is_some(),
        "bots should actively reach and contest/push the Crown Train"
    );
}

#[test]
fn crown_train_bots_regroup_when_outnumbered_and_push_in_overtime() {
    let mut game = live_train_game(707);
    let (tx, tz) = (game.train.x, game.train.z);
    // Put 3 Red enemies right on the Train, 1 Blue bot approaching at -16u, and 1 Blue ally sprinting behind at -28u.
    for p in &mut game.players {
        p.runner.x = if p.team == 0 { -70.0 } else { 70.0 };
        p.runner.z = 0.0;
    }
    let blue_lead = 0;
    let blue_ally = 1;
    game.players[blue_lead].runner = Runner::at(tx - 16.0, tz);
    game.players[blue_ally].runner = Runner::at(tx - 28.0, tz);
    for red_i in 5..8 {
        game.players[red_i].runner = Runner::at(tx + (red_i as f32 - 6.0), tz);
    }

    // Outside Overtime, the lone Blue bot should stage/regroup rather than trickling 1v3 into the Train.
    game.train.overtime = false;
    assert!(
        game.bot_regroup_input(blue_lead, (tx, tz)).is_some(),
        "approaching bot should regroup when outnumbered 1v3 with an ally walking up behind"
    );

    // During Overtime Last Stand, the bot must NEVER stall — it pushes straight toward the Train!
    game.train.overtime = true;
    let ot_input = game.bot_crown_train(blue_lead).expect("bot should emit input in Overtime");
    assert!(
        ot_input.stick.x > 0.3,
        "in Overtime Last Stand, bot must push directly toward the Train, got {:?}",
        ot_input.stick
    );
}

#[test]
fn crown_train_bots_pre_rotate_to_beacon_and_form_frontline_backline() {
    let mut game = live_train_game(808);
    let (tx, tz) = (game.train.x, game.train.z);
    for p in &mut game.players {
        p.runner.x = if p.team == 0 { -80.0 } else { 80.0 };
        p.runner.z = 0.0;
    }

    // Flanker (slot 3) pre-rotates to the Summit Overlook Beacon 4s before it respawns.
    let flanker = game.players.iter().position(|p| p.team == 0 && p.slot == 3).unwrap();
    game.players[flanker].runner = Runner::at(tx, tz);
    game.train.beacon.phase = BeaconPhase::Respawning;
    game.train.beacon.timer = 4.0;
    let flank_in = game.bot_crown_train(flanker).expect("flanker should emit input");
    let to_bx = game.train.beacon.x - tx;
    let to_bz = game.train.beacon.z - tz;
    assert!(
        flank_in.stick.x * to_bx + flank_in.stick.z * to_bz > 0.0,
        "flanker should pre-rotate toward the Summit Overlook Beacon within 6s of spawn"
    );

    // With Beacon locked far away (>6s), verify Frontline escorts ahead of Train while Carry holds behind.
    game.train.beacon.timer = 45.0;
    let front_bot = game.players.iter().position(|p| p.team == 0 && p.slot == 0).unwrap();
    let carry_bot = game.players.iter().position(|p| p.team == 0 && p.slot == 1).unwrap();
    PetArena::set_champion(&mut game.players[front_bot], 3); // Thornhide (Frontline)
    PetArena::set_champion(&mut game.players[carry_bot], 5); // Voltkit (Carry)
    game.players[front_bot].hp = game.players[front_bot].stats().health;
    game.players[carry_bot].hp = game.players[carry_bot].stats().health;
    game.players[front_bot].runner = Runner::at(tx, tz);
    game.players[carry_bot].runner = Runner::at(tx, tz);

    let front_in = game.bot_crown_train(front_bot).expect("frontline should emit input");
    let carry_in = game.bot_crown_train(carry_bot).expect("carry should emit input");
    assert!(
        front_in.stick.x > 0.1,
        "Blue Frontline escort should position ahead (+x) of the Train, got {:?}",
        front_in.stick
    );
    assert!(
        carry_in.stick.x < -0.1,
        "Blue Carry escort should hold behind (-x) the Train soaking Warmth, got {:?}",
        carry_in.stick
    );
}

#[test]
#[ignore]
fn crown_train_measure_match_pacing() {
    for seed in [11u64, 42, 101, 202] {
        let mut game = PetArena::new_train(&train_contestants(true), seed);
        let mut events = Vec::new();
        let dt = 0.1;
        let max_steps = ((DRAFT + 22.0 * 60.0) / dt) as usize;
        let mut lvl_at = [0.0f32; 3];
        for _ in 0..max_steps {
            let mut bot_inputs = Vec::new();
            for seat in 0..10u8 {
                bot_inputs.push((seat, game.bot_input(seat, dt)));
            }
            game.step(&bot_inputs, dt, &mut events);
            events.clear();
            let el = game.time - DRAFT;
            for (i, mark) in [300.0, 600.0, 900.0].iter().enumerate() {
                if lvl_at[i] == 0.0 && el >= *mark {
                    lvl_at[i] = game.players.iter().map(|p| f32::from(p.level)).sum::<f32>() / 10.0;
                }
            }
            if game.result.is_some() {
                break;
            }
        }
        let elapsed = (game.time - DRAFT).max(0.0);
        let mins = (elapsed / 60.0).floor() as u32;
        let secs = (elapsed % 60.0).floor() as u32;
        let blue_kills: u16 = game.players.iter().filter(|p| p.team == 0).map(|p| p.deaths).sum();
        let red_kills: u16 = game.players.iter().filter(|p| p.team == 1).map(|p| p.deaths).sum();
        let blue_gates = game.towers.iter().filter(|t| t.team == 0 && t.hp > 0.0).count();
        let red_gates = game.towers.iter().filter(|t| t.team == 1 && t.hp > 0.0).count();
        eprintln!(
            "seed={seed}: duration={mins:02}:{secs:02} s={:.2} ot={} crowns=({:.0},{:.0}) gates=({blue_gates},{red_gates}) deaths=({blue_kills},{red_kills}) lvls@5/10/15/end=({:.1}/{:.1}/{:.1}/{:.1})",
            game.train.s,
            game.train.overtime,
            game.crown_hp[0],
            game.crown_hp[1],
            lvl_at[0],
            lvl_at[1],
            lvl_at[2],
            game.players.iter().map(|p| f32::from(p.level)).sum::<f32>() / 10.0,
        );
    }
}

#[test]
fn crown_train_practice_spar_bot_spawns_inside_draft_pen() {
    let game = live_train_game(909);
    // Blue pen is [-73, -51] x [-12, 12]; Red pen is [51, 73] x [-12, 12].
    let (bx, bz) = (game.spar[0].x, game.spar[0].z);
    let (rx, rz) = (game.spar[1].x, game.spar[1].z);
    assert!((-73.0..=-51.0).contains(&bx) && (-12.0..=12.0).contains(&bz),
        "Blue spar bot ({bx}, {bz}) must sit inside the CrownTrain draft pen");
    assert!((51.0..=73.0).contains(&rx) && (-12.0..=12.0).contains(&rz),
        "Red spar bot ({rx}, {rz}) must sit inside the CrownTrain draft pen");
}
