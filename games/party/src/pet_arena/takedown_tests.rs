//! Rule tests for what a takedown pays in experience, multi-kills and
//! streaks.
use super::*;

/// Three champions of the first team beside two of the second, all at
/// `levels` in seat order, nobody moving.
fn huddle(levels: [u8; 5]) -> PetArena {
    let fighter = |seat: usize| StagedFighter {
        champion: seat, level: levels[seat], items: Vec::new(),
        team: if seat < 3 { 0 } else { 1 },
        at: (-4.0 + seat as f32 * 2.0, LANE_Z[1]),
    };
    PetArena::new_stage(&(0..5).map(fighter).collect::<Vec<_>>(), false, 5)
}
fn kinds<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events.iter().filter(|event| event["kind"] == kind).collect()
}
fn knock(game: &mut PetArena, victim: usize, killer: usize, events: &mut Vec<Value>) {
    game.knock_out(victim, Some(killer), "champion", events);
    game.players[victim].respawn = 0.0;
    game.players[victim].hp = game.players[victim].stats().health;
}

#[test]
fn the_killer_gains_the_whole_takedown_and_each_assist_half_of_it() {
    let mut game = huddle([6; 5]);
    let mut events = Vec::new();
    game.knock_out(3, Some(0), "champion", &mut events);
    let whole = takedown_xp(6);
    assert_eq!(whole, 190);
    assert_eq!(assist_xp(6), 95);
    assert_eq!(game.players[0].xp, whole, "not divided by the two helpers");
    assert_eq!((game.players[1].xp, game.players[2].xp), (assist_xp(6), assist_xp(6)),
        "each helper gains half, however many help");
    assert_eq!((game.players[1].assists, game.players[2].assists), (1, 1));
    assert_eq!(game.players[4].xp, 0, "the victim's ally gains nothing");

    let mut alone = huddle([6; 5]);
    for helper in [1, 2] { alone.players[helper].runner = Runner::at(40.0, 0.0); }
    alone.knock_out(3, Some(0), "champion", &mut events);
    assert_eq!(alone.players[0].xp, whole, "a solo takedown pays the same to the killer");
}

#[test]
fn a_champion_behind_the_enemy_gains_more_from_takedowns_and_assists() {
    let mut game = huddle([4, 4, 7, 7, 7]);
    let mut events = Vec::new();
    game.knock_out(3, Some(0), "champion", &mut events);
    let bonus = 1.0 + catch_up_bonus(4, 7.0);
    assert!((bonus - 1.6).abs() < 1e-6, "three levels behind is the cap");
    assert_eq!(game.players[0].level, 5);
    assert_eq!(u32::from(game.players[0].xp) + u32::from(xp_to_next_level(4)),
        (f32::from(takedown_xp(7)) * bonus).round() as u32, "the killer gains +60%");
    assert_eq!(game.players[1].xp, (f32::from(assist_xp(7)) * bonus).round() as u16,
        "an assist behind is brought up too");
    assert_eq!(game.players[2].xp, assist_xp(7), "an assist level with the enemy gains no bonus");

    let mut ahead = huddle([9, 9, 9, 5, 5]);
    ahead.knock_out(3, Some(0), "champion", &mut events);
    assert_eq!(ahead.players[0].xp, takedown_xp(5), "being ahead costs nothing");
}

#[test]
fn takedowns_within_ten_seconds_are_a_multi_kill_of_two_three_and_four() {
    let mut game = huddle([6; 5]);
    let mut events = Vec::new();
    knock(&mut game, 3, 0, &mut events);
    assert!(kinds(&events, "crownfall_multikill").is_empty(), "one takedown is not a multi-kill");
    let counts = |events: &[Value]| kinds(events, "crownfall_multikill").iter()
        .map(|event| (event["seat"].as_u64().unwrap(), event["count"].as_u64().unwrap()))
        .collect::<Vec<_>>();
    for count in 2..=4 {
        game.time += 4.0;
        events.clear();
        knock(&mut game, 3 + count % 2, 0, &mut events);
        assert_eq!(counts(&events), [(0, count as u64)]);
        let notice = kinds(&events, "crownfall_ko_notice")[0];
        assert_eq!(notice["multi"], count, "the notice carries the count");
    }
    game.time += 4.0;
    events.clear();
    knock(&mut game, 3, 0, &mut events);
    assert!(counts(&events).is_empty(), "after a quad kill the count starts over");

    game.time += MULTIKILL_WINDOW + 0.1;
    events.clear();
    knock(&mut game, 4, 0, &mut events);
    assert!(counts(&events).is_empty(), "more than ten seconds apart");
    game.time += MULTIKILL_WINDOW - 0.05;
    events.clear();
    knock(&mut game, 3, 0, &mut events);
    assert_eq!(counts(&events), [(0, 2)], "just inside ten seconds");

    game.time += 1.0;
    knock(&mut game, 0, 3, &mut events);
    game.time += 1.0;
    events.clear();
    knock(&mut game, 3, 0, &mut events);
    assert!(counts(&events).is_empty(), "going down ends the sequence");
    game.time += 1.0;
    knock(&mut game, 4, 1, &mut events);
    assert!(counts(&events).is_empty(), "the assist a second ago does not count");
    game.time += 1.0;
    events.clear();
    knock(&mut game, 3, 1, &mut events);
    assert_eq!(counts(&events), [(1, 2)], "each champion counts its own");
}

#[test]
fn a_streak_is_announced_from_three_and_its_end_is_a_shutdown() {
    let mut game = huddle([6; 5]);
    let mut events = Vec::new();
    let streaks = |events: &[Value]| kinds(events, "crownfall_streak").iter()
        .map(|event| (event["streak"].as_u64().unwrap(), event["start"] == true,
            event["bounty"].as_u64().unwrap())).collect::<Vec<_>>();
    for _ in 0..2 {
        game.time += 20.0;
        knock(&mut game, 3, 0, &mut events);
    }
    assert!(streaks(&events).is_empty(), "two is not yet a streak");
    events.clear();
    game.time += 20.0;
    knock(&mut game, 4, 0, &mut events);
    assert_eq!(streaks(&events), [(3, true, u64::from(takedown_gold(3, 0)))]);
    assert_eq!(kinds(&events, "crownfall_streak")[0]["seat"], 0);
    let notice = kinds(&events, "crownfall_ko_notice")[0];
    assert_eq!((notice["streak"].as_u64(), notice["ended"].as_u64()), (Some(3), Some(0)));
    let view = game.snapshot_value();
    assert_eq!(view["players"][0]["streak"], 3);
    assert_eq!(view["players"][0]["bounty"], u64::from(takedown_gold(3, 0)));
    events.clear();
    game.time += 20.0;
    knock(&mut game, 3, 0, &mut events);
    assert_eq!(streaks(&events), [(4, false, u64::from(takedown_gold(4, 0)))],
        "a growing streak is sent again with its larger bounty");
    assert!(kinds(&events, "crownfall_shutdown").is_empty());

    events.clear();
    game.time += 20.0;
    let before = game.players[3].gold;
    game.knock_out(0, Some(3), "champion", &mut events);
    let shutdown = kinds(&events, "crownfall_shutdown");
    assert_eq!(shutdown.len(), 1);
    assert_eq!((shutdown[0]["seat"].as_u64(), shutdown[0]["victim"].as_u64(),
        shutdown[0]["streak"].as_u64(), shutdown[0]["team"].as_u64()),
        (Some(3), Some(0), Some(4), Some(1)));
    assert_eq!(shutdown[0]["gold"], takedown_gold(4, 0));
    assert_eq!(game.players[3].gold - before, takedown_gold(4, 0),
        "the bounty is the gold paid");
    assert_eq!(kinds(&events, "crownfall_ko_notice")[0]["ended"], 4);
    assert_eq!(game.snapshot_value()["players"][0]["streak"], 0);

    let mut game = huddle([6; 5]);
    game.players[3].streak = 2;
    events.clear();
    game.knock_out(3, Some(0), "champion", &mut events);
    assert!(kinds(&events, "crownfall_shutdown").is_empty(), "two was never a streak");
    game.players[4].streak = 5;
    events.clear();
    game.knock_out(4, None, "tower", &mut events);
    let ended = kinds(&events, "crownfall_shutdown");
    assert_eq!((ended.len(), ended[0]["seat"].is_null(), ended[0]["streak"].as_u64()),
        (1, true, Some(5)), "a tower ends a streak with nobody credited");
}

#[test]
fn team_deficit_comeback_bounties_scale_shutdowns_assists_towers_and_rift() {
    let mut game = huddle([6; 5]);
    // Give team 1 a >= 2000 gold lead over team 0.
    game.players[3].earn(2600);
    game.players[3].streak = 3; // Base shutdown = 200g
    let mut events = Vec::new();
    let killer_before = game.players[0].gold;
    let helper_before = game.players[1].gold;
    game.knock_out(3, Some(0), "champion", &mut events);
    // At >= 2000 gold deficit: +25% shutdown (200 * 1.25 = 250) + first takedown (+50) = 300g,
    // plus +35g comeback assist bonus (60 + 35 = 95).
    assert_eq!(game.players[0].gold - killer_before, 250 + FIRST_TAKEDOWN_GOLD);
    assert_eq!(game.players[1].gold - helper_before, ASSIST_GOLD + COMEBACK_ASSIST_BONUS);

    // At >= 4000 gold deficit: +50% shutdown (300 * 1.50 = 450).
    let mut high = huddle([6; 5]);
    high.team_score = [1, 1]; // no FIRST_TAKEDOWN_GOLD
    high.players[3].earn(4500);
    high.players[3].streak = 5; // Base shutdown = 300g
    let before = high.players[0].gold;
    high.knock_out(3, Some(0), "champion", &mut events);
    assert_eq!(high.players[0].gold - before, 450);

    // Trailing team gets +20% gold from Rift capture (60 * 1.2 = 72) and tower destruction (100 * 1.2 = 120).
    let mut obj = huddle([6; 5]);
    obj.players[3].earn(2500);
    let before_rift = obj.players[0].gold;
    obj.capture_rift(0, &mut events);
    assert_eq!(obj.players[0].gold - before_rift, 72);

    // Give team 0 a 2-tower deficit instead of a gold deficit and destroy one enemy tower.
    let mut tower_game = huddle([6; 5]);
    let mut team0_down = 0;
    for tower in &mut tower_game.towers {
        if tower.team == 0 && team0_down < 2 {
            tower.hp = 0.0;
            team0_down += 1;
        }
    }
    let enemy_outer = tower_game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let dmg = (tower_game.towers[enemy_outer].hp + 100.0) / BACKDOOR_SHARE;
    let before_tower = tower_game.players[0].gold;
    tower_game.damage_tower(enemy_outer, dmg, &mut events);
    assert_eq!(tower_game.players[0].gold - before_tower, 120);
}
