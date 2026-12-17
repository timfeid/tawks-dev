//! The shape of a night: where the van is, who wears the badge, how a level
//! night is settled, the last call, and how sticky the cell is.
use super::*;
const DT: f32 = 1. / 60.;

fn game_of(seats: u8, config: CityConfig, seed: u64) -> CityGame {
    let seats: Vec<_> = (0..seats).map(|s| (s, false)).collect();
    let mut g = CityGame::seeded(&seats, config, false, seed);
    g.briefing_left = 0.;
    g.time = 3.;
    g
}
fn game() -> CityGame {
    game_of(3, CityConfig::default(), 5)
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
    for _ in 0..(seconds * 60.) as usize {
        g.tick(DT, &[], &eligible, |_, _| false);
    }
}
fn carrying(g: &mut CityGame, seat: u8) {
    g.job = Job::Carry;
    let at = me(g, seat).at;
    g.bags = vec![bags::Bag {
        at,
        carrier: Some(seat),
    }];
}

#[test]
fn the_van_moves_to_a_different_garage_every_job() {
    let mut g = game();
    let mut seen = HashSet::new();
    for _ in 0..12 {
        let before = g.van;
        g.reset_job();
        assert_ne!(g.van, before, "never the same garage twice running");
        seen.insert(g.van);
    }
    assert_eq!(
        seen.len(),
        city_buildings::GARAGES.len(),
        "every garage gets used"
    );
    let crew = g.view_for(Some(1));
    assert_eq!(crew.escape, Some([g.van().0, g.van().1]));
    assert!(
        g.view_for(Some(0)).escape.is_none(),
        "police are never sent the van"
    );
}

#[test]
fn every_garage_can_be_walked_to_and_loaded() {
    for index in 0..city_buildings::GARAGES.len() {
        let mut g = game();
        g.qa_van(index);
        let van = g.van();
        assert!(walkable(van), "garage {index}");
        assert!(
            !route(BANK, van, false).is_empty(),
            "a way from the vault to garage {index}"
        );
        put(&mut g, 1, van);
        carrying(&mut g, 1);
        assert_eq!(g.station_for(me(&g, 1)).map(|s| s.0), Some(Station::Van));
        for other in (0..city_buildings::GARAGES.len()).filter(|o| *o != index) {
            put(&mut g, 1, city_buildings::GARAGES[other].van);
            assert_eq!(
                g.station_for(me(&g, 1)),
                None,
                "an empty garage loads nothing"
            );
        }
    }
}

#[test]
fn police_bots_only_head_for_the_van_once_an_officer_saw_a_carrier_reach_it() {
    let seats: Vec<_> = (0..4).map(|s| (s, true)).collect();
    let config = CityConfig {
        police: 2,
        ..Default::default()
    };
    let mut g = CityGame::seeded(&seats, config, false, 9);
    g.briefing_left = 0.;
    g.time = 30.;
    g.qa_van(1);
    let van = g.van();
    // Seat 2 carries down an open street; officer 1 is closer than officer 0.
    put(&mut g, 2, (30., 16.));
    put(&mut g, 1, (26., 16.));
    put(&mut g, 0, (20., 16.));
    put(&mut g, 3, (-60., -60.));
    // No smoke, so the officers keep their line of sight.
    for a in &mut g.actors {
        a.tools = [0, 0];
    }
    carrying(&mut g, 2);
    assert!(
        g.cut_off(me(&g, 0), 2),
        "the farther officer would cut the carrier off"
    );
    assert_eq!(
        g.ai_goal(0).0,
        me(&g, 2).at,
        "but not knowing the garage, it can only chase"
    );
    g.set_alarm(true);
    assert_ne!(g.answer_alarm(me(&g, 0)), van);
    assert_ne!(g.answer_alarm(me(&g, 1)), van);
    // A carrier seen at the garage door gives the van away for this job.
    let door = (van.0, van.1 + 6.);
    put(&mut g, 2, door);
    carrying(&mut g, 2);
    put(&mut g, 1, (door.0 + 1., door.1 + 4.));
    put(&mut g, 0, (door.0 - 1., door.1 + 9.));
    tick(&mut g, 0.05);
    assert!(g.van_known);
    assert_eq!(g.ai_goal(0).0, van);
    g.reset_job();
    assert!(!g.van_known, "a new job hides it again");
}

#[test]
fn the_badge_moves_on_every_night_and_players_score_for_themselves() {
    let seats = [(0, false), (1, false), (2, true), (3, true)];
    let mut g = CityGame::seeded(
        &seats,
        CityConfig {
            jobs: 4,
            ..Default::default()
        },
        false,
        3,
    );
    let police = |g: &CityGame| -> Vec<u8> {
        g.actors
            .iter()
            .filter(|a| a.side == Side::Police)
            .map(|a| a.seat)
            .collect()
    };
    assert_eq!(police(&g), vec![0]);
    assert_eq!(
        g.view_for(Some(1)).next_police,
        vec![1],
        "the other player is up next"
    );
    g.resolve(Side::Police, "test");
    g.next_job(&[]);
    assert_eq!(police(&g), vec![1], "players wear the badge before bots do");
    g.resolve(Side::Crew, "test");
    g.next_job(&[]);
    assert_eq!(police(&g), vec![2]);
    g.resolve(Side::Crew, "test");
    g.next_job(&[]);
    assert_eq!(police(&g), vec![3], "everyone has had the car once");
    assert!(
        g.view_for(Some(0)).next_police.is_empty(),
        "nothing follows the last night"
    );
    g.resolve(Side::Police, "test");
    // Seat 0 won as officer, then twice with the crew; seat 3 won twice
    // with the crew, then as officer; seats 1 and 2 each lost their night
    // with the badge.
    let mut points = g.points.clone();
    points.sort();
    assert_eq!(points, vec![(0, 3), (1, 1), (2, 1), (3, 3)]);
    assert_eq!(g.standings(), vec![vec![0, 3], vec![1, 2]]);
}

#[test]
fn keep_sides_leaves_the_officers_alone_and_ranks_the_two_teams() {
    let config = CityConfig {
        keep_sides: true,
        ..Default::default()
    };
    let mut g = game_of(4, config, 3);
    g.resolve(Side::Crew, "test");
    g.next_job(&[]);
    assert_eq!(me(&g, 0).side, Side::Police);
    assert!(g.view_for(Some(0)).keep_sides);
    assert_eq!(g.view_for(Some(2)).next_police, vec![0]);
    assert_eq!(g.standings(), vec![vec![1, 2, 3], vec![0]]);
}

#[test]
fn a_level_night_goes_to_the_crew_when_the_loot_is_out_and_to_police_when_it_is_not() {
    let mut held = game();
    held.time = LIMIT + 2.99;
    tick(&mut held, 0.05);
    assert_eq!(held.resolved, Some(Side::Police));
    assert!(held.view_for(None).tiebreak);
    assert_eq!(held.points.iter().find(|p| p.0 == 0).unwrap().1, 1);

    let mut out = game();
    put(&mut out, 1, (0., 60.));
    carrying(&mut out, 1);
    out.time = LIMIT + 2.99;
    tick(&mut out, 0.05);
    assert_eq!(out.resolved, Some(Side::Crew));
    assert_eq!(out.scores, [0, 1]);
    assert!(
        out.points.iter().all(|p| (p.0 == 0) == (p.1 == 0)),
        "{:?}",
        out.points
    );
}

#[test]
fn last_call_doubles_bags_keeps_the_power_cut_and_is_stamped_for_both_sides() {
    let mut g = game();
    g.job = Job::Vault;
    g.power = 5.;
    tick(&mut g, 1.);
    assert!(g.power < 4.1, "before the last call a cut line runs down");
    assert!(!g.view_for(Some(0)).last_call);
    g.time = LIMIT + 3. - LAST_CALL_SECONDS + 0.01;
    let power = g.power;
    tick(&mut g, 0.5);
    for seat in [0, 1] {
        let view = g.view_for(Some(seat));
        assert!(view.last_call);
        assert!(
            view.stamps.iter().any(|s| s.key == "last_call"),
            "seat {seat}"
        );
    }
    tick(&mut g, 2.);
    assert_eq!(g.power, power, "in the last call it stays cut");
    put(&mut g, 1, (0., 60.));
    carrying(&mut g, 1);
    g.bag_scored(Some(1), (0., 60.), Side::Crew, "test");
    assert_eq!(g.night_score, [0, 2]);
}

#[test]
fn a_robber_fresh_out_of_the_cell_cannot_be_grabbed_or_rammed_at_once() {
    let mut g = game();
    let a = g.actors.iter_mut().find(|a| a.seat == 1).unwrap();
    a.jailed = true;
    a.jail_left = 0.05;
    a.at = JAIL_CELL;
    tick(&mut g, 0.2);
    let out = me(&g, 1);
    assert!(!out.jailed);
    assert!(out.immune > FRESH_OUT_SECONDS - 1. && out.ram_guard > FRESH_OUT_SECONDS - 1.);
    let at = out.at;
    put(&mut g, 0, (at.0 + 1., at.1));
    g.actors[1].immune = FRESH_OUT_SECONDS;
    g.actors[1].stun = 1.;
    for _ in 0..40 {
        g.control(0, true, false);
        g.tick(DT, &[], &[0, 1, 2], |_, _| false);
    }
    assert!(g.arrests.is_empty(), "no grab inside the head start");
}

#[test]
fn a_jailbreak_relocks_the_cell_and_a_new_job_empties_it() {
    let mut g = game();
    for seat in [1, 2] {
        let a = g.actors.iter_mut().find(|a| a.seat == seat).unwrap();
        a.jailed = seat == 1;
        a.jail_left = 600.;
    }
    put(&mut g, 2, JAIL);
    assert_eq!(g.station_for(me(&g, 2)).map(|s| s.0), Some(Station::Jail));
    g.jail_lock = JAIL_RELOCK_SECONDS;
    assert_eq!(g.station_for(me(&g, 2)), None, "the lock was just changed");
    tick(&mut g, JAIL_RELOCK_SECONDS + 0.1);
    assert_eq!(g.station_for(me(&g, 2)).map(|s| s.0), Some(Station::Jail));
    g.reset_job();
    let freed = me(&g, 1);
    assert!(!freed.jailed && freed.at == JAIL_EXIT && freed.immune > 0.);
}

#[test]
fn a_second_jailing_in_one_job_is_a_lockdown_no_jailbreak_opens() {
    let mut g = game();
    let jail_now = |g: &mut CityGame| {
        put(g, 0, JAIL);
        put(g, 1, (JAIL.0, JAIL.1 + 1.));
        g.start_arrest(0, 1);
        let index = g.arrests.len() - 1;
        g.jail(index);
    };
    jail_now(&mut g);
    assert!(me(&g, 1).jailed && !me(&g, 1).locked);
    assert_eq!(me(&g, 1).jail_left, g.tuning.jail_seconds);
    g.actors[1].jailed = false;
    jail_now(&mut g);
    let again = me(&g, 1);
    assert!(again.locked && again.jail_left >= LOCKDOWN_SECONDS);
    assert!(
        g.view_for(Some(2))
            .actors
            .iter()
            .any(|a| a.seat == 1 && a.locked)
    );
    put(&mut g, 0, (60., 60.));
    put(&mut g, 2, JAIL);
    assert_eq!(
        g.station_for(me(&g, 2)),
        None,
        "nothing to pick: the only prisoner is locked down"
    );
    assert!(
        g.view_for(Some(2))
            .targets
            .iter()
            .all(|t| t.kind != TargetKind::Jail)
    );
    g.reset_job();
    assert!(
        !me(&g, 1).jailed && me(&g, 1).jailings == 0,
        "a new job wipes the slate"
    );
}

#[test]
fn an_officer_can_grab_an_unstunned_robber_from_behind_but_not_head_on() {
    let grab = |robber_yaw: f32| {
        let mut g = game();
        put(&mut g, 0, (16., 4.));
        put(&mut g, 1, (16., 5.2));
        g.actors[1].yaw = robber_yaw;
        for _ in 0..30 {
            g.control(0, true, false);
            g.tick(
                DT,
                &[(1, Stick::default(), robber_yaw)],
                &[0, 1, 2],
                |_, _| false,
            );
        }
        g.arrests.len()
    };
    assert_eq!(grab(0.), 1, "facing away, the officer at their back");
    assert_eq!(
        grab(std::f32::consts::PI),
        0,
        "face to face needs a ram or a dive"
    );
    assert_eq!(
        grab(std::f32::consts::FRAC_PI_2),
        0,
        "side on is not behind"
    );
}

#[test]
fn no_message_from_the_rules_names_a_key_or_a_button() {
    let mut texts: Vec<&str> = Vec::new();
    for why in [
        Release::CuffTimeout,
        Release::EscortTimeout,
        Release::BrokeFree,
        Release::OfficerDown,
        Release::OfficerGone,
        Release::JobOver,
    ] {
        let (officer, robber) = why.messages();
        texts.extend([officer, robber]);
    }
    let mut g = game();
    put(&mut g, 0, (0., 0.));
    g.takedown(0, 0.);
    texts.extend(me(&g, 0).notice.map(|n| n.0));
    for job in [Job::Power, Job::Vault, Job::Carry] {
        g.job = job;
        texts.push(g.view_for(Some(1)).objective);
        texts.push(g.view_for(Some(0)).objective);
    }
    for text in texts {
        let lower = text.to_lowercase();
        for word in [
            "click", "press", "key", "button", "mouse", "trigger", "vacuum", " e ", "shift",
        ] {
            assert!(!lower.contains(word), "{text:?} names an input ({word})");
        }
        assert!(!text.contains('\u{2014}'), "{text:?}");
    }
}
