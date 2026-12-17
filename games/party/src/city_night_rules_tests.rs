use super::*;
const DT: f32 = 1. / 60.;

fn game_with(seats: u8, config: CityConfig) -> CityGame {
    let seats: Vec<_> = (0..seats).map(|s| (s, false)).collect();
    let mut g = CityGame::seeded(&seats, config, false, 7);
    g.briefing_left = 0.;
    g.time = 3.;
    g
}
fn game() -> CityGame {
    game_with(4, CityConfig::default())
}
fn put(g: &mut CityGame, seat: u8, at: (f32, f32)) {
    let a = g.actors.iter_mut().find(|a| a.seat == seat).unwrap();
    a.at = at;
    a.in_car = false;
    a.stun = 0.;
    a.immune = 0.;
    a.path.clear();
}
fn me(g: &CityGame, seat: u8) -> &Actor {
    g.actors.iter().find(|a| a.seat == seat).unwrap()
}
fn tick(g: &mut CityGame, seconds: f32) {
    let eligible: Vec<u8> = g.actors.iter().map(|a| a.seat).collect();
    for _ in 0..(seconds * 60.).round() as usize {
        g.tick(DT, &[], &eligible, |_, _| false);
    }
}
fn jail(g: &mut CityGame, seat: u8) {
    let a = g.actors.iter_mut().find(|a| a.seat == seat).unwrap();
    a.jailed = true;
    a.jail_left = 600.;
    a.at = JAIL_CELL;
}
fn carry(g: &mut CityGame, seat: u8) {
    g.job = Job::Carry;
    let at = me(g, seat).at;
    g.bags = vec![bags::Bag {
        at,
        carrier: Some(seat),
    }];
}
fn tips(g: &CityGame, seat: u8) -> Vec<(f32, f32)> {
    g.view_for(Some(seat))
        .targets
        .iter()
        .filter(|t| t.kind == TargetKind::Tip)
        .map(|t| (t.x, t.z))
        .collect()
}

#[test]
fn the_code_sheet_gives_six_places_a_word_each_for_the_crew_alone() {
    let mut g = game();
    let sheet = g.view_for(Some(1)).code;
    assert_eq!(sheet.len(), 6);
    let words: HashSet<_> = sheet.iter().map(|l| l.word).collect();
    let places: HashSet<_> = sheet.iter().map(|l| l.place).collect();
    assert_eq!((words.len(), places.len()), (6, 6));
    for garage in &city_buildings::GARAGES {
        assert!(places.contains(garage.id));
    }
    assert!(
        g.view_for(Some(0)).code.is_empty(),
        "the officer never sees it during the night"
    );
    assert!(g.view_for(None).code.is_empty());
    g.reset_job();
    assert_eq!(
        g.view_for(Some(1)).code,
        sheet,
        "the sheet holds all night, so it can be cracked"
    );
    g.resolve(Side::Crew, "test");
    assert_eq!(
        g.view_for(Some(0)).code,
        sheet,
        "and is shown to everyone once the night is over"
    );
    g.next_job(&[]);
    let crew = g.actors.iter().find(|a| a.side == Side::Crew).unwrap().seat;
    assert_ne!(
        g.view_for(Some(crew)).code,
        sheet,
        "a new night writes a new sheet"
    );
}

#[test]
fn a_mature_room_gets_the_ruder_words() {
    let clean = game();
    let rude = game_with(
        4,
        CityConfig {
            rude_words: true,
            ..Default::default()
        },
    );
    let words = |g: &CityGame| -> Vec<&'static str> {
        g.view_for(Some(1)).code.iter().map(|l| l.word).collect()
    };
    assert!(words(&clean).iter().all(|w| WORDS.contains(w)));
    assert!(words(&rude).iter().all(|w| RUDE_WORDS.contains(w)));
}

#[test]
fn the_deal_frees_a_prisoner_and_gives_police_a_live_fix_on_the_carrier() {
    let mut g = game();
    jail(&mut g, 1);
    put(&mut g, 0, (60., 60.));
    put(&mut g, 2, (-50., 30.));
    put(&mut g, 3, (-50., -30.));
    carry(&mut g, 2);
    assert!(g.view_for(Some(1)).deal);
    assert!(!g.view_for(Some(2)).deal, "only from the cell");
    assert!(tips(&g, 0).is_empty());
    assert!(g.deal(1));
    let out = me(&g, 1);
    assert!(!out.jailed && out.at == JAIL_EXIT && out.immune > 0.);
    assert_eq!(
        tips(&g, 0),
        vec![(-50., 30.)],
        "the carrier, though far out of sight"
    );
    assert!(tips(&g, 2).is_empty(), "the crew gets no markers");
    for seat in [0, 2] {
        assert!(
            g.view_for(Some(seat))
                .stamps
                .iter()
                .any(|s| s.key == "somebody_talked")
        );
    }
    assert!(
        !g.view_for(Some(2)).actors.iter().any(|a| a.dealt),
        "nobody is told who"
    );
    assert!(
        g.view_for(Some(1))
            .actors
            .iter()
            .any(|a| a.seat == 1 && a.dealt)
    );
    // The fix is live, then it is gone.
    put(&mut g, 2, (-50., 20.));
    assert_eq!(tips(&g, 0), vec![(-50., 20.)]);
    tick(&mut g, TIP_SECONDS + 0.1);
    assert!(tips(&g, 0).is_empty());
    jail(&mut g, 1);
    assert!(!g.view_for(Some(1)).deal && !g.deal(1), "one deal a night");
    g.resolve(Side::Police, "test");
    let view = g.view_for(Some(2));
    assert!(
        view.actors.iter().any(|a| a.seat == 1 && a.dealt),
        "the night-end screen names them"
    );
    assert!(
        view.story
            .iter()
            .any(|s| s.key == "talked" && s.seat == Some(1))
    );
    assert!(
        view.highlights
            .iter()
            .any(|h| h.key == "talked" && h.seat == 1)
    );
}

#[test]
fn with_no_bag_out_a_deal_gives_up_every_free_robber() {
    let mut g = game();
    jail(&mut g, 1);
    put(&mut g, 0, (60., 60.));
    put(&mut g, 2, (-50., 30.));
    put(&mut g, 3, (-50., -30.));
    assert!(g.deal(1));
    let mut spots = tips(&g, 0);
    spots.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(spots, vec![(-50., -30.), (-50., 30.), JAIL_EXIT]);
}

#[test]
fn a_locked_down_robber_can_still_deal_and_bots_never_sell_the_crew_out() {
    let seats = [(0, false), (1, true), (2, false), (3, false)];
    let mut g = CityGame::seeded(&seats, CityConfig::default(), false, 7);
    g.briefing_left = 0.;
    g.time = 3.;
    put(&mut g, 0, (60., 60.));
    put(&mut g, 3, (-50., 30.));
    for seat in [1, 2] {
        jail(&mut g, seat);
        let a = g.actors.iter_mut().find(|a| a.seat == seat).unwrap();
        a.locked = true;
        a.jail_left = LOCKDOWN_SECONDS;
    }
    tick(&mut g, 20.);
    assert!(
        me(&g, 1).jailed && !me(&g, 1).deal_used,
        "a bot sits it out"
    );
    assert!(g.deal(2), "a player in lockdown may talk their way out");
    assert!(!me(&g, 2).jailed && !me(&g, 2).locked);
}

#[test]
fn a_prisoner_sees_through_the_teammate_they_follow_and_no_further() {
    let mut g = game();
    jail(&mut g, 1);
    put(&mut g, 2, (-50., 52.));
    put(&mut g, 3, (50., 52.));
    put(&mut g, 0, (-44., 52.));
    assert!(g.watch(1, 2));
    let seen = |g: &CityGame| {
        g.view_for(Some(1))
            .actors
            .iter()
            .any(|a| a.seat == 0 && a.x.is_some())
    };
    assert_eq!(g.view_for(Some(1)).watching, Some(2));
    assert!(
        seen(&g),
        "the officer six metres from the followed teammate"
    );
    assert!(g.watch(1, 3));
    assert!(!seen(&g), "the other teammate is a hundred metres away");
    assert!(!g.watch(1, 0), "never an officer");
    assert!(!g.watch(1, 1));
    jail(&mut g, 3);
    assert_eq!(
        g.view_for(Some(1)).watching,
        Some(2),
        "a jailed teammate is dropped for a free one"
    );
    let a = g.actors.iter_mut().find(|a| a.seat == 1).unwrap();
    a.jailed = false;
    a.at = (0., -60.);
    assert_eq!(g.view_for(Some(1)).watching, None);
    assert!(
        !seen(&g),
        "out of the cell they see with their own eyes again"
    );
}

#[test]
fn a_blackout_cuts_police_sight_to_ten_metres_outside_their_headlights() {
    let lit = |blackout: bool, officer: (f32, f32), driving: bool, power: f32| {
        let mut g = game_with(
            4,
            CityConfig {
                blackout,
                ..Default::default()
            },
        );
        put(&mut g, 0, officer);
        put(&mut g, 1, (16., 30.));
        let a = g.actors.iter_mut().find(|a| a.seat == 0).unwrap();
        a.in_car = driving;
        a.car_at = officer;
        a.car_yaw = 0.;
        g.power = power;
        let police = g.view_for(Some(0));
        (
            police.actors.iter().any(|a| a.seat == 1 && a.x.is_some()),
            police.blackout,
        )
    };
    assert_eq!(
        lit(true, (16., 12.), false, 0.),
        (true, false),
        "lights on: seen at 18 m"
    );
    assert_eq!(
        lit(true, (16., 12.), false, 20.),
        (false, true),
        "lights out: not at 18 m"
    );
    assert_eq!(
        lit(true, (16., 21.), false, 20.),
        (true, true),
        "but at 9 m"
    );
    assert_eq!(
        lit(true, (16., 12.), true, 20.),
        (true, true),
        "and in the headlights at 18 m"
    );
    assert_eq!(
        lit(true, (28., 30.), true, 20.),
        (false, true),
        "not beside the car, out of the beam"
    );
    assert_eq!(
        lit(false, (16., 12.), false, 20.),
        (true, false),
        "the rule is off by default"
    );
    let mut g = game_with(
        4,
        CityConfig {
            blackout: true,
            ..Default::default()
        },
    );
    g.power = 20.;
    put(&mut g, 0, (16., 12.));
    put(&mut g, 1, (16., 30.));
    assert!(
        g.view_for(Some(1))
            .actors
            .iter()
            .any(|a| a.seat == 0 && a.x.is_some()),
        "the crew sees as far as ever"
    );
    assert!(
        g.view_for(Some(1)).blackout,
        "everyone is told the lights are out"
    );
}

#[test]
fn hot_loot_flashes_a_bag_held_too_long_and_lets_the_crew_pass_it() {
    let mut g = game_with(
        4,
        CityConfig {
            hot_loot: true,
            ..Default::default()
        },
    );
    put(&mut g, 0, (60., 60.));
    put(&mut g, 1, (-50., 30.));
    put(&mut g, 2, (-50., 34.));
    put(&mut g, 3, (-60., -60.));
    carry(&mut g, 1);
    tick(&mut g, HOT_SECONDS - 1.);
    assert!(tips(&g, 0).is_empty());
    assert!(g.view_for(Some(1)).hot.unwrap() > 0.8);
    tick(&mut g, 1.1);
    assert_eq!(
        tips(&g, 0).len(),
        1,
        "the police compass shows where the bag was"
    );
    tick(&mut g, HOT_FLASH_SECONDS + 0.1);
    assert!(tips(&g, 0).is_empty(), "only for a moment");
    // A throw passes it: the thrower cannot catch their own pass at once.
    assert!(g.use_item(1, ItemAct::Throw, 0.));
    assert!(!g.carrying(1) && g.loose_bags().len() == 1);
    let landed = g.loose_bags()[0];
    assert!(distance(landed, (-50., 30.)) > 3., "{landed:?}");
    put(&mut g, 1, landed);
    tick(&mut g, 0.2);
    assert!(!g.carrying(1));
    put(&mut g, 1, (-50., 30.));
    put(&mut g, 2, landed);
    tick(&mut g, 0.1);
    assert!(g.carrying(2), "a teammate walking onto it catches it");
    assert!(
        g.view_for(Some(2)).hot.unwrap() < 0.1,
        "and the tag starts again"
    );
}

#[test]
fn without_hot_loot_a_throw_never_passes_the_bag() {
    let mut g = game();
    put(&mut g, 1, (-50., 30.));
    carry(&mut g, 1);
    assert!(!g.use_item(1, ItemAct::Throw, 0.));
    assert!(g.carrying(1));
    assert_eq!(g.view_for(Some(1)).hot, None);
    tick(&mut g, HOT_SECONDS + 1.);
    put(&mut g, 0, (60., 60.));
    assert!(tips(&g, 0).is_empty());
}

#[test]
fn a_quick_heist_is_one_short_job_that_ends_on_the_first_score() {
    let config = CityConfig {
        quick: true,
        jobs: 1,
        ..Default::default()
    };
    let mut g = game_with(4, config.clone());
    assert_eq!(g.job, Job::Vault, "the power is already cut");
    assert!(g.power > QUICK_SECONDS);
    assert_eq!(g.view_for(Some(1)).remaining, QUICK_SECONDS);
    assert!(g.view_for(Some(1)).quick);
    put(&mut g, 1, (-50., 30.));
    carry(&mut g, 1);
    g.bag_scored(Some(1), (-50., 30.), Side::Crew, "test");
    assert_eq!(g.resolved, Some(Side::Crew));

    let mut seized = game_with(4, config.clone());
    put(&mut seized, 1, (-50., 30.));
    carry(&mut seized, 1);
    seized.bag_scored(Some(1), (-50., 30.), Side::Police, "test");
    assert_eq!(seized.resolved, Some(Side::Police));

    let mut wiped = game_with(4, config.clone());
    for seat in [1, 2, 3] {
        jail(&mut wiped, seat);
    }
    put(&mut wiped, 0, (60., 60.));
    tick(&mut wiped, 0.1);
    assert_eq!(wiped.resolved, Some(Side::Police));

    let mut timed = game_with(4, config);
    timed.time = QUICK_SECONDS + 2.99;
    tick(&mut timed, 0.1);
    assert_eq!(
        timed.resolved,
        Some(Side::Police),
        "the vault held for three minutes"
    );
}

#[test]
fn the_first_night_of_a_session_eases_the_checks() {
    let mut g = game_with(
        4,
        CityConfig {
            jobs: 3,
            ..Default::default()
        },
    );
    let full = g.tuning.check_difficulty;
    assert_eq!(g.dial_numbers(), 2);
    assert!((g.check_difficulty() - full * 0.8).abs() < 1e-6);
    g.resolve(Side::Crew, "test");
    g.next_job(&[]);
    assert_eq!(g.dial_numbers(), g.tuning.dial_numbers);
    assert!((g.check_difficulty() - g.tuning.check_difficulty * 0.9).abs() < 1e-6);
    g.resolve(Side::Crew, "test");
    g.next_job(&[]);
    assert_eq!(g.check_difficulty(), g.tuning.check_difficulty);
    let single = game_with(
        4,
        CityConfig {
            jobs: 1,
            ..Default::default()
        },
    );
    assert_eq!(
        single.check_difficulty(),
        single.tuning.check_difficulty,
        "a one-night game is not eased"
    );
}

#[test]
fn a_manned_lookout_shows_the_crew_every_patrol_car_in_earshot() {
    assert!(walkable(LOOKOUT));
    assert!(city_buildings::room_at(LOOKOUT).is_none());
    let mut g = game();
    let a = g.actors.iter_mut().find(|a| a.seat == 0).unwrap();
    a.in_car = true;
    a.at = (40., 16.);
    a.car_at = (40., 16.);
    put(&mut g, 1, (-50., 30.));
    put(&mut g, 2, (-50., 34.));
    put(&mut g, 3, (-50., 38.));
    let cars = |g: &CityGame, seat| -> usize {
        g.view_for(Some(seat))
            .targets
            .iter()
            .filter(|t| t.kind == TargetKind::Cruiser)
            .count()
    };
    assert_eq!(cars(&g, 2), 0);
    assert!(!g.view_for(Some(2)).lookout_manned);
    assert!(
        g.view_for(Some(2))
            .targets
            .iter()
            .any(|t| t.kind == TargetKind::Lookout)
    );
    put(&mut g, 1, LOOKOUT);
    assert_eq!(
        cars(&g, 2),
        1,
        "the whole crew gets the car, not only the lookout"
    );
    assert!(g.view_for(Some(2)).lookout_manned);
    assert_eq!(cars(&g, 0), 0);
    assert!(
        g.view_for(Some(0)).lookout.is_none(),
        "police are not shown the post"
    );
    let a = g.actors.iter_mut().find(|a| a.seat == 0).unwrap();
    a.at = (-64., -64.);
    a.car_at = (-64., -64.);
    assert_eq!(cars(&g, 2), 0, "out of earshot");
}

#[test]
fn the_night_record_names_who_did_what_only_once_it_is_over() {
    let mut g = game();
    g.deeds(0).rams = 4;
    g.deeds(1).fumbles = 5;
    g.deeds(2).slips = 2;
    g.deeds(3).rescues = 1;
    g.story("bag_delivered", Some(2));
    let live = g.view_for(Some(1));
    assert!(live.highlights.is_empty() && live.story.is_empty() && live.deeds.is_empty());
    g.resolve(Side::Crew, "test");
    let over = g.view_for(Some(1));
    let keys: Vec<_> = over
        .highlights
        .iter()
        .map(|h| (h.key, h.seat, h.count))
        .collect();
    assert_eq!(
        keys,
        vec![
            ("road_hazard", 0, 4),
            ("butterfingers", 1, 5),
            ("slippery", 2, 2)
        ]
    );
    assert_eq!(over.story.len(), 1);
    assert_eq!(over.deeds.len(), 4);
}
