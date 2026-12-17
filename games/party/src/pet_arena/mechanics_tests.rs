//! Adversarial combat edge-case tests ("try and break everything") and
//! end-to-end verification of the 5 signature Snowdrift MOBA mechanics:
//! 1. Fresh Snow Tracks
//! 2. Live Weather / Freeze-Thaw Cycles
//! 3. Elemental & Environmental Reactions
//! 4. Skillshot Wall-Ricochet & Projectile Deflect / Parry
//! 5. Level 6 / 11 / 16 Kit Augments
use super::*;
use crate::bout::{ArenaAction, ArenaCast, ArenaCommand};

fn staged_duel(c0: usize, at0: (f32, f32), c1: usize, at1: (f32, f32)) -> PetArena {
    let mut game = PetArena::new_stage(
        &[
            StagedFighter { champion: c0, level: 11, items: vec![], team: 0, at: at0 },
            StagedFighter { champion: c1, level: 11, items: vec![], team: 1, at: at1 },
        ],
        false,
        4242,
    );
    for p in &mut game.players {
        p.is_bot = false;
        p.ranks = [3, 3, 3, 2];
        p.mana = p.stats().mana;
        p.hp = p.stats().health;
    }
    game
}

#[test]
fn edge_case_blink_spell_blocked_when_rooted_and_cancels_dash_without_rubberband() {
    let mut game = staged_duel(SUNHOUND_ID, (0.0, 0.0), 3, (12.0, 0.0));
    game.players[0].spells = [0, 1]; // Blink + Scorch
    let mut events = Vec::new();

    // 1. Rooted player cannot cast Blink/Flash spell (and CD is not spent).
    game.apply_control(
        0,
        Some(1),
        0,
        Control { kind: EffectKind::Root, seconds: 1.5, strength: 0.0 },
        (0.0, 0.0),
        &mut events,
    );
    assert!(!game.cast_spell(0, 0, 0.0, 5.0, &mut events), "Blink must be blocked while rooted");
    assert_eq!(game.players[0].spell_cd[0], 0.0, "blocked Blink must not spend cooldown");
    game.players[0].effects.remove(EffectKind::Root);

    // 2. Start Sunhound E leap toward +X (yaw = FRAC_PI_2), then Blink toward -X mid-air!
    let east = std::f32::consts::FRAC_PI_2;
    let west = -std::f32::consts::FRAC_PI_2;
    assert!(game.cast(0, 2, east, &mut events));
    assert!(game.players[0].kit.travel.is_some(), "Sunhound E should be travelling");
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(game.cast_spell(0, 0, west, 5.0, &mut events), "Blink should fire mid-dash");
    assert!(game.players[0].kit.travel.is_none(), "Blink must cancel in-flight dash travel");
    let after_blink_x = game.players[0].runner.x;
    assert!(after_blink_x < -1.0, "should have blinked west, got x={after_blink_x}");

    // Advance several ticks: must NOT rubberband back east to the old dash destination!
    for _ in 0..10 {
        game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        (game.players[0].runner.x - after_blink_x).abs() < 0.25,
        "rubberbanded after Blink mid-dash: was {after_blink_x}, now {}",
        game.players[0].runner.x
    );
}

const SUNHOUND_ID: usize = 7;

#[test]
fn edge_case_click_cast_during_dash_buffers_and_fires_on_landing() {
    let mut game = staged_duel(7, (0.0, 0.0), 3, (5.5, 0.0));
    let mut events = Vec::new();
    let east = std::f32::consts::FRAC_PI_2;

    // Start Sunhound E leap (takes ~0.30s).
    assert!(game.cast(0, 2, east, &mut events));
    assert!(game.players[0].kit.travel.is_some());

    // Mid-dash, human player clicks W (Roar, slot 1) via ArenaAction::Cast!
    game.arena_action(
        0,
        ArenaAction::Cast {
            seq: 1,
            cast: ArenaCast { slot: 1, x: 5.5, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    // Step 1 tick while still airborne: W must stay buffered, NOT silently dropped.
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(game.players[0].kit.travel.is_some());
    assert_eq!(game.players[0].cooldown[1], 0.0, "W must not fire mid-air");

    // Step until leap finishes: buffered W must fire automatically!
    for _ in 0..12 {
        game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(game.players[0].cooldown[1] > 0.0, "buffered W must fire after dash lands");
}

#[test]
fn edge_case_stun_mid_air_interrupts_dash_cancels_landing_damage_and_ejects_from_wall() {
    // 1. Mid-air stun cancels Sunhound E landing slam damage.
    let mut game = staged_duel(7, (0.0, 0.0), 3, (5.5, 0.0));
    let mut events = Vec::new();
    let east = std::f32::consts::FRAC_PI_2;
    let target_hp_before = game.players[1].hp;
    assert!(game.cast(0, 2, east, &mut events));
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(game.players[0].kit.travel.is_some());

    // Stun Sunhound in mid-air!
    game.apply_control(
        0,
        Some(1),
        0,
        Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 },
        (0.0, 0.0),
        &mut events,
    );
    assert!(game.players[0].kit.travel.is_none(), "stun must interrupt travel mid-air");
    let stopped_x = game.players[0].runner.x;
    for _ in 0..10 {
        game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        (game.players[0].runner.x - stopped_x).abs() < 0.1,
        "stunned dasher must not keep moving"
    );
    assert!(
        (game.players[1].hp - target_hp_before).abs() < 1.0,
        "interrupted dasher must NOT deal landing damage"
    );

    // 2. Interrupted wall-crossing leap must eject cleanly OUTSIDE map wall!
    let mut wall_game = staged_duel(7, (5.0, 23.0), 3, (12.0, 23.0));
    let wall_pt = (7.0, 23.25); // Inside Clash wall (3.5..11.0, 22.0..24.5)
    assert!(wall_game.layout().in_wall(wall_pt.0, wall_pt.1, 0.45));
    wall_game.players[0].runner.x = wall_pt.0;
    wall_game.players[0].runner.z = wall_pt.1;
    wall_game.players[0].kit.travel = Some(Travel {
        slot: 2,
        from: (5.0, 20.0),
        to: (5.0, 26.0),
        left: 0.15,
        total: 0.30,
        raw: 80.0,
        target: None,
    });
    wall_game.apply_control(
        0,
        Some(1),
        0,
        Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 },
        (0.0, 0.0),
        &mut events,
    );
    let ejected = (wall_game.players[0].runner.x, wall_game.players[0].runner.z);
    assert!(
        !wall_game.layout().in_wall(ejected.0, ejected.1, 0.45),
        "interrupted wall-crossing dash stayed trapped inside wall at {ejected:?}"
    );
}

#[test]
fn edge_case_on_hit_not_on_press_snapjaws_e_duskquill_e_flickerfang_r_and_untouchable_shots() {
    let mut events = Vec::new();

    // 1. Snapjaws W must NOT detonate distant CavitationBubble on press — only when Wave hits it!
    let mut sj = staged_duel(SNAPJAWS, (0.0, 0.0), 3, (6.0, 0.0));
    sj.add_active_zone(0, ZoneKind::CavitationBubble, (6.0, 0.0), 2.2, 4.0, 80.0);
    let hp_before = sj.players[1].hp;
    assert!(sj.cast(0, 1, std::f32::consts::FRAC_PI_2, &mut events));
    assert!(
        (sj.players[1].hp - hp_before).abs() < 0.01,
        "Snapjaws W detonated CavitationBubble ON PRESS instead of ON HIT!"
    );
    assert!(!sj.players[1].effects.has(EffectKind::Stun), "must not stun on press");
    for _ in 0..15 {
        sj.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        sj.players[1].hp < hp_before - 50.0,
        "Snapjaws W wave should detonate CavitationBubble when it arrives"
    );

    // 2. Duskquill E must NOT grant empower/quick if stunned mid-air!
    let mut dq = staged_duel(DUSKQUILL, (0.0, 0.0), 3, (6.0, 0.0));
    assert!(dq.cast(0, 2, std::f32::consts::FRAC_PI_2, &mut events));
    assert_eq!(dq.players[0].kit.empower, 0.0, "Duskquill E must not empower on press");
    dq.apply_control(
        0,
        Some(1),
        0,
        Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 },
        (0.0, 0.0),
        &mut events,
    );
    for _ in 0..10 {
        dq.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert_eq!(dq.players[0].kit.empower, 0.0, "interrupted Duskquill E must not grant empower");

    // 3. Flickerfang R must be blocked while Rooted (cannot convert leap into instant ranged nuke).
    let mut ff = staged_duel(FLICKERFANG, (0.0, 0.0), 3, (5.0, 0.0));
    ff.apply_control(
        0,
        Some(1),
        0,
        Control { kind: EffectKind::Root, seconds: 2.0, strength: 0.0 },
        (0.0, 0.0),
        &mut events,
    );
    assert_eq!(ff.cast_block(0, 3), Some("rooted"));
    assert!(!ff.cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events));

    // 4. Untouchable/Stasis champion must NOT absorb a linear skillshot!
    let mut cf = PetArena::new_stage(
        &[
            StagedFighter { champion: 0, level: 11, items: vec![], team: 0, at: (0.0, 0.0) },
            StagedFighter { champion: 3, level: 11, items: vec![], team: 1, at: (3.0, 0.0) },
            StagedFighter { champion: 5, level: 11, items: vec![], team: 1, at: (6.0, 0.0) },
        ],
        false,
        555,
    );
    for p in &mut cf.players {
        p.is_bot = false;
        p.ranks = [3, 3, 3, 2];
    }
    cf.players[1].effects.apply(Effect::timed(EffectKind::Stasis, 2.0));
    let carry_hp = cf.players[2].hp;
    assert!(cf.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    for _ in 0..15 {
        cf.step(
            &[(0, Input::default()), (1, Input::default()), (2, Input::default())],
            0.05,
            &mut events,
        );
    }
    assert!(
        cf.players[2].hp < carry_hp,
        "skillshot should pass through Stasis champion and hit target behind"
    );
}

#[test]
fn mechanic_1_snow_tracks_drop_and_respect_vision_including_stealth() {
    let mut game = staged_duel(1, (0.0, 0.0), 3, (18.0, 0.0));
    let mut events = Vec::new();
    // Move Shadepaw east 4 units while Veiled (stealth)!
    game.players[0].kit.veiled = 3.0;
    for _ in 0..18 {
        game.step(
            &[(0, Input::from_stick(Stick { x: 1.0, z: 0.0 })), (1, Input::default())],
            0.05,
            &mut events,
        );
    }
    assert!(!game.tracks.is_empty(), "moving champion should drop snow tracks");
    assert!(game.tracks.iter().any(|t| t.stealth), "veiled movement should mark stealth tracks");

    // Enemy at x=18 (sight=13) cannot see tracks near x=0..4 yet.
    let far_view = game.snapshot_for(Some(1)).unwrap();
    assert_eq!(far_view["tracks"].as_array().unwrap().len(), 0);

    // Move enemy closer (x=8) so the ground is in sight -> enemy sees the tracks even if Shadepaw is veiled!
    game.players[1].runner.x = 8.0;
    let near_view = game.snapshot_for(Some(1)).unwrap();
    assert!(
        !near_view["tracks"].as_array().unwrap().is_empty(),
        "enemy with ground vision should see fresh snow tracks left by veiled foe"
    );
}

#[test]
fn mechanic_2_live_weather_cycles_and_gameplay_effects() {
    let mut game = staged_duel(0, (0.0, 0.0), 3, (12.0, 0.0));
    let mut events = Vec::new();
    assert_eq!(game.weather.kind, WeatherKind::Clear);

    // Force weather into forecast window and then transition.
    game.weather.left = WEATHER_FORECAST_SECONDS - 0.1;
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(
        events.iter().any(|e| e["kind"] == "crownfall_weather" && e["phase"] == "forecast"),
        "should emit weather forecast event"
    );

    // Force DeepFreeze -> player walls last +30% longer.
    game.weather.kind = WeatherKind::DeepFreeze;
    let wid = game.spawn_wall(0, (2.0, -2.0), (2.0, 2.0), 4.0);
    let wall = game.walls.iter().find(|w| w.id == wid).unwrap();
    assert!(
        (wall.total - 4.0 * WEATHER_FREEZE_WALL_SCALE).abs() < 0.01,
        "DeepFreeze must extend player wall duration by 30%"
    );

    // Force Whiteout -> champion sight radius narrows.
    game.weather.kind = WeatherKind::Whiteout;
    assert!(game.champion_sight_radius() < CHAMPION_SIGHT);
}

#[test]
fn mechanic_3_elemental_and_wall_shatter_reactions_trigger() {
    // 1. Frost (Frostmole) + Fire (Cinderfox) -> Thermal Melt!
    let mut game = PetArena::new_stage(
        &[
            StagedFighter { champion: 6, level: 11, items: vec![], team: 0, at: (0.0, 0.0) },
            StagedFighter { champion: 0, level: 11, items: vec![], team: 0, at: (0.0, 2.0) },
            StagedFighter { champion: 3, level: 11, items: vec![], team: 1, at: (4.0, 0.0) },
        ],
        false,
        777,
    );
    let mut events = Vec::new();
    game.ability_strike(0, 2, 0, 40.0, None, (0.0, 0.0), &mut events);
    assert_eq!(game.players[2].element_prime.map(|e| e.0), Some(Element::Frost));
    game.ability_strike(1, 2, 0, 40.0, None, (0.0, 0.0), &mut events);
    assert!(
        events.iter().any(|e| e["kind"] == "crownfall_reaction" && e["reaction"] == "melt"),
        "Frost + Fire must trigger Thermal Melt reaction"
    );
    assert!(game.players[2].effects.has(EffectKind::Shred), "Melt must shred resistances");

    // 2. Water (Tidemink) + Electric (Voltkit) -> Chain Zap!
    let mut zap = PetArena::new_stage(
        &[
            StagedFighter { champion: 8, level: 11, items: vec![], team: 0, at: (0.0, 0.0) },
            StagedFighter { champion: 5, level: 11, items: vec![], team: 0, at: (0.0, 2.0) },
            StagedFighter { champion: 3, level: 11, items: vec![], team: 1, at: (4.0, 0.0) },
            StagedFighter { champion: 4, level: 11, items: vec![], team: 1, at: (6.0, 0.0) },
        ],
        false,
        778,
    );
    events.clear();
    let ally_hp = zap.players[3].hp;
    zap.ability_strike(0, 2, 0, 40.0, None, (0.0, 0.0), &mut events);
    zap.ability_strike(1, 2, 0, 40.0, None, (0.0, 0.0), &mut events);
    assert!(
        events.iter().any(|e| e["kind"] == "crownfall_reaction" && e["reaction"] == "chain_zap"),
        "Water + Electric must trigger Chain Zap"
    );
    assert!(zap.players[3].hp < ally_hp, "Chain Zap must arc damage to nearby enemy");

    // 3. Knockback into enemy player wall -> Wall Shatter!
    let mut slam = staged_duel(CRAGBEAVER, (0.0, 0.0), 3, (3.0, 0.0));
    slam.spawn_wall(0, (4.2, -3.0), (4.2, 3.0), 4.0);
    events.clear();
    slam.apply_control(
        1,
        Some(0),
        0,
        Control { kind: EffectKind::Knock, seconds: 0.4, strength: 4.0 },
        (12.0, 0.0),
        &mut events,
    );
    for _ in 0..8 {
        slam.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        events.iter().any(|e| e["kind"] == "crownfall_reaction" && e["reaction"] == "wall_shatter"),
        "knocking an enemy into a player wall must trigger Wall Shatter"
    );
}

#[test]
fn mechanic_4_wall_ricochet_and_projectile_deflect() {
    let mut events = Vec::new();

    // 1. Wall-Ricochet: Voltkit Q fired into a player wall bounces back with +15% Trick-Shot damage!
    let mut rico = staged_duel(5, (0.0, 0.0), 3, (0.0, 8.0));
    rico.spawn_wall(1, (3.0, -4.0), (3.0, 4.0), 4.0); // Enemy wall at x = 3.0
    assert!(rico.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events)); // Fire east into wall
    assert_eq!(rico.skillshots.len(), 1);
    let base_dmg = rico.skillshots[0].damage;
    for _ in 0..8 {
        rico.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        events.iter().any(|e| e["kind"] == "crownfall_ricochet"),
        "Voltkit Q hitting wall should ricochet"
    );
    assert!(
        rico.skillshots.iter().any(|s| s.ricocheted && s.vx < 0.0 && s.damage > base_dmg * 1.1),
        "ricocheted shot should reverse vx and gain +15% damage"
    );

    // 2. Projectile Deflect: Puffguard W reflects Cinderfox Q back at Cinderfox!
    let mut par = staged_duel(0, (0.0, 0.0), PUFFGUARD, (3.8, 0.0));
    events.clear();
    let fox_hp = par.players[0].hp;
    let guard_hp = par.players[1].hp;
    assert!(par.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events)); // Cinderfox fires Q east
    assert!(par.cast(1, 1, -std::f32::consts::FRAC_PI_2, &mut events)); // Puffguard casts W (deflect!)
    assert!(par.players[1].deflect_left > 0.0);
    for _ in 0..20 {
        par.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        events.iter().any(|e| e["kind"] == "crownfall_deflect"),
        "Puffguard W should deflect Cinderfox Q"
    );
    assert_eq!(par.players[1].hp, guard_hp, "deflector must take zero damage from parried shot");
    assert!(par.players[0].hp < fox_hp, "reflected shot must fly back and hit Cinderfox");
}

#[test]
fn mechanic_5_lv6_11_16_kit_augments_pick_and_effects() {
    let mut game = staged_duel(3, (0.0, 0.0), 5, (4.0, 0.0));
    game.players[0].level = 16;
    let mut events = Vec::new();

    // Pending augment tier 0 (Lv6) shows up in observer snapshot.
    let view = game.snapshot_for(Some(0)).unwrap();
    assert_eq!(view["pending_augment"]["tier"], 0);
    assert_eq!(view["pending_augment"]["options"].as_array().unwrap().len(), 2);

    // Pick Tier 0 (Bank Shot), Tier 1 (Snowstep Mirage), Tier 2 (Apex Executioner).
    let base_range = game.players[0].stats().range;
    for (tier, choice) in [(0u8, 0u8), (1, 0), (2, 1)] {
        game.arena_action(0, ArenaAction::Command(ArenaCommand::PickAugment { tier, choice }));
        game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert_eq!(game.players[0].augments, [Some(0), Some(0), Some(1)]);
    assert!(game.snapshot_for(Some(0)).unwrap()["pending_augment"].is_null());

    // Apex Executioner grants +0.6 basic attack range and +10% damage below 45% HP.
    assert!(
        (game.players[0].stats().range - (base_range + AUGMENT_APEX_RANGE)).abs() < 0.01,
        "Apex Executioner must add +0.6 range"
    );

    // Snowstep Mirage grants Haste + Shield on dash!
    assert!(game.cast(0, 2, std::f32::consts::FRAC_PI_2, &mut events));
    assert!(game.players[0].effects.has(EffectKind::Haste), "Snowstep Mirage must grant Haste on dash");
    assert!(game.players[0].effects.shield() > 50.0, "Snowstep Mirage must grant Frost Shield on dash");
}

#[test]
fn dead_player_can_evolve_augment_and_rank_up_abilities() {
    let mut game = staged_duel(3, (0.0, 0.0), 5, (4.0, 0.0));
    game.players[0].level = 6;
    game.players[0].ranks = [1, 1, 1, 0];
    game.players[0].points = 1;
    game.players[0].respawn = 8.0;
    let mut events = Vec::new();
    game.arena_action(0, ArenaAction::Command(ArenaCommand::PickAugment { tier: 0, choice: 1 }));
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert_eq!(game.players[0].augments[0], Some(1), "can pick kit evolution while dead");

    let before_rank = game.players[0].ranks[3];
    game.arena_action(0, ArenaAction::Command(ArenaCommand::RankUp { slot: 3 }));
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert_eq!(game.players[0].ranks[3], before_rank + 1, "can rank up abilities while dead");
}

#[test]
fn input_buffer_fires_ability_on_first_legal_tick_after_cooldown_and_expires_after_180ms() {
    // 1. Pressing Q within final 180ms of cooldown fires on the very first tick cooldown hits 0.
    let mut game = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    game.players[0].cooldown[0] = 0.12;
    let mut events = Vec::new();
    game.arena_action(
        0,
        ArenaAction::Cast {
            seq: 1,
            cast: ArenaCast { slot: 0, x: 5.0, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    // Tick 1 (0.05s): cd -> 0.07s, still on cooldown, input buffered.
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(game.players[0].kit.casting.is_none());
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast"));
    // Tick 2 (0.05s): cd -> 0.02s, still buffered.
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast"));
    // Tick 3 (0.05s): cd -> 0.0s, buffered Q fires immediately on the very first legal tick!
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(
        events.iter().any(|e| (e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast")
            && e["seat"] == 0 && e["slot"] == 0),
        "buffered Q must fire on the first tick cooldown reaches zero"
    );

    // 2. Pressing Q with > 0.18s cooldown left expires cleanly and NEVER fires once cooldown finishes.
    let mut expired = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    expired.players[0].cooldown[0] = 0.30;
    events.clear();
    expired.arena_action(
        0,
        ArenaAction::Cast {
            seq: 1,
            cast: ArenaCast { slot: 0, x: 5.0, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    for _ in 0..8 {
        expired.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert_eq!(expired.players[0].cooldown[0], 0.0);
    assert!(
        !events.iter().any(|e| (e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast")
            && e["seat"] == 0 && e["slot"] == 0),
        "buffered Q must expire cleanly after {}s and not fire late",
        INPUT_BUFFER_SECONDS
    );
}

#[test]
fn input_buffer_fires_after_brief_silence_and_buffers_rift_spells() {
    // 1. Silenced for 0.10s: pressing Q buffers and fires on first tick after silence ends.
    let mut game = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    let mut events = Vec::new();
    game.players[0].effects.apply(Effect::timed(EffectKind::Silence, 0.10));
    game.arena_action(
        0,
        ArenaAction::Cast {
            seq: 1,
            cast: ArenaCast { slot: 0, x: 5.0, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast"));
    assert!(!game.players[0].effects.has(EffectKind::Silence));
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(
        events.iter().any(|e| (e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast")
            && e["seat"] == 0 && e["slot"] == 0),
        "buffered Q must fire on the very first tick after brief silence ends"
    );

    // 2. Rift Spell (Shield, spell id 3) pressed during 0.10s stun fires right after stun clears.
    let mut spell_game = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    spell_game.players[0].spells = [3, 0];
    spell_game.players[0].effects.apply(Effect::timed(EffectKind::Stun, 0.10));
    events.clear();
    spell_game.arena_action(
        0,
        ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }),
    );
    spell_game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    spell_game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert_eq!(spell_game.players[0].effects.shield(), 0.0, "must not cast while stunned");
    spell_game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    assert!(
        spell_game.players[0].effects.shield() > 0.0,
        "buffered Rift Spell must fire on first tick after stun clears"
    );

    // 3. Rift Spell pressed during 0.12s remaining spell_cd fires when spell_cd reaches 0,
    //    but expires if spell_cd is 0.35s.
    let mut cd_ok = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    cd_ok.players[0].spells = [3, 0];
    cd_ok.players[0].spell_cd[0] = 0.12;
    events.clear();
    cd_ok.arena_action(
        0,
        ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }),
    );
    for _ in 0..3 {
        cd_ok.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(cd_ok.players[0].effects.shield() > 0.0, "buffered Rift Spell fires when cd clears within 0.18s");

    let mut cd_late = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    cd_late.players[0].spells = [3, 0];
    cd_late.players[0].spell_cd[0] = 0.35;
    events.clear();
    cd_late.arena_action(
        0,
        ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }),
    );
    for _ in 0..9 {
        cd_late.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert_eq!(cd_late.players[0].effects.shield(), 0.0, "buffered Rift Spell must expire after 0.18s");
}

#[test]
fn input_buffer_cancels_on_new_ability_order_or_death() {
    // 1. Issuing a new ability order replaces the buffered ability cleanly.
    let mut game = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    game.players[0].cooldown[0] = 0.10;
    let mut events = Vec::new();
    game.arena_action(
        0,
        ArenaAction::Cast {
            seq: 1,
            cast: ArenaCast { slot: 0, x: 5.0, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    // Player changes their mind and presses W (slot 1) instead!
    game.arena_action(
        0,
        ArenaAction::Cast {
            seq: 2,
            cast: ArenaCast { slot: 1, x: 5.0, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    for _ in 0..4 {
        game.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        events.iter().any(|e| (e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast")
            && e["seat"] == 0 && e["slot"] == 1),
        "new W order must fire"
    );
    assert!(
        !events.iter().any(|e| (e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast")
            && e["seat"] == 0 && e["slot"] == 0),
        "old buffered Q must be cancelled by the new ability order"
    );

    // 2. Dying clears the buffered input so it does not fire on respawn.
    let mut dying = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    dying.players[0].cooldown[0] = 0.10;
    events.clear();
    dying.arena_action(
        0,
        ArenaAction::Cast {
            seq: 1,
            cast: ArenaCast { slot: 0, x: 5.0, z: 0.0, target: None, to_x: None, to_z: None },
        },
    );
    dying.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    dying.knock_out(0, Some(1), "champion", &mut events);
    dying.players[0].respawn = 0.05;
    dying.players[0].cooldown[0] = 0.0;
    events.clear();
    for _ in 0..4 {
        dying.step(&[(0, Input::default()), (1, Input::default())], 0.05, &mut events);
    }
    assert!(
        !events.iter().any(|e| (e["kind"] == "crownfall_cast_start" || e["kind"] == "pet_arena_cast")
            && e["seat"] == 0 && e["slot"] == 0),
        "death must clear any buffered ability cast"
    );
}

#[test]
fn snapshot_effects_include_total_duration_for_cc_bars() {
    let mut game = staged_duel(0, (0.0, 0.0), 3, (5.0, 0.0));
    game.players[0].effects.apply(Effect::timed(EffectKind::Stun, 1.5));
    let mut events = Vec::new();
    game.step(&[(0, Input::default()), (1, Input::default())], 0.5, &mut events);
    let snap = game.snapshot();
    let eff = snap["players"][0]["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "stun")
        .expect("stun effect present in snapshot");
    let left = eff["left"].as_f64().unwrap() as f32;
    let total = eff["total"].as_f64().unwrap() as f32;
    assert!((total - 1.5).abs() < 0.01, "total={total}");
    assert!(left < total && left > 0.9, "left={left}");
}
