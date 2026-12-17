//! The getaway driver option: who may drive the van, what a crash does,
//! when a bag goes in, and what each side is shown.
use super::*;
const DT: f32 = 1. / 60.;
/// The northbound lane of the street at x = 16, clear of any junction.
const LANE: f32 = 17.05;

fn game_with(crew: u8, bots: bool) -> CityGame {
    let seats: Vec<_> = (0..=crew).map(|s| (s, bots)).collect();
    let config = CityConfig {
        getaway: true,
        ..Default::default()
    };
    let mut g = CityGame::seeded(&seats, config, bots, 5);
    g.briefing_left = 0.;
    g.time = 3.;
    g.qa_place_on_foot(0, (-60., -60.), 0., Some((-64., -60.)));
    g
}
fn game() -> CityGame {
    let mut g = game_with(3, false);
    g.qa_getaway(Some(((LANE, 0.), 0.)));
    g
}
fn me(g: &CityGame, seat: u8) -> &Actor {
    g.actors.iter().find(|a| a.seat == seat).unwrap()
}
fn van(g: &CityGame) -> getaway::Van {
    g.getaway.unwrap()
}
fn tick(g: &mut CityGame, seconds: f32, driving: &[(u8, f32)]) {
    let eligible: Vec<u8> = g.actors.iter().map(|a| a.seat).collect();
    let movement: Vec<(u8, Stick, f32)> = driving
        .iter()
        .map(|(seat, throttle)| {
            (
                *seat,
                Stick {
                    x: 0.,
                    z: *throttle,
                },
                0.,
            )
        })
        .collect();
    for _ in 0..(seconds * 60.) as usize {
        g.tick(DT, &movement, &eligible, |_, _| false);
    }
}
fn carry(g: &mut CityGame, seat: u8) {
    g.job = Job::Carry;
    let at = me(g, seat).at;
    g.bags = vec![bags::Bag {
        at,
        carrier: Some(seat),
    }];
}

#[test]
fn the_option_is_off_by_default_and_the_van_stays_in_its_garage() {
    let seats: Vec<_> = (0..4).map(|s| (s, false)).collect();
    let mut g = CityGame::seeded(&seats, CityConfig::default(), false, 5);
    g.briefing_left = 0.;
    g.time = 3.;
    assert!(!g.getaway());
    let garage = city_buildings::GARAGES[g.van].van;
    assert_eq!(g.van(), garage);
    g.qa_place_on_foot(1, garage, 0., None);
    assert!(!g.toggle_car(1), "nobody drives a parked van");
    assert!(g.view_for(Some(1)).van.is_none());
    assert!(serde_json::to_value(Rule::GetawayDriver).unwrap() == "getaway_driver");
}

#[test]
fn the_van_starts_at_the_kerb_by_the_garage_and_stays_where_it_is_left() {
    let g = game_with(3, false);
    let parked = van(&g);
    let garage = city_buildings::GARAGES[g.van].van;
    assert!(on_road(parked.at), "{:?}", parked.at);
    assert!(distance(parked.at, garage) < 16., "{:?}", parked.at);
    let mut g = game();
    let before = g.van();
    g.reset_job();
    assert_eq!(g.van(), before, "a new job does not tow it away");
}

#[test]
fn one_robber_takes_the_wheel_and_the_van_goes_where_they_drive() {
    let mut g = game();
    g.qa_place_on_foot(1, (LANE + 10., 0.), 0., None);
    assert!(!g.toggle_car(1), "too far to get in");
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    g.qa_place_on_foot(2, (LANE - 2., 0.), 0., None);
    carry(&mut g, 2);
    assert!(
        !g.toggle_car(2),
        "a carrier loads the van, they do not drive it"
    );
    assert!(g.toggle_car(1));
    assert_eq!(van(&g).driver, Some(1));
    assert!(me(&g, 1).in_car);
    g.bags.clear();
    assert!(!g.toggle_car(2), "the seat is taken");
    assert_eq!(g.view_for(Some(1)).step, Some(hud::Step::Getaway));
    tick(&mut g, 3., &[(1, 1.)]);
    let driven = van(&g);
    assert!(driven.at.1 > 10., "{:?}", driven.at);
    assert!(driven.speed <= getaway::VAN_TOP_SPEED + 0.01);
    assert_eq!(g.van(), driven.at, "the crew's van marker follows it");
    assert!(g.toggle_car(1));
    let left = van(&g);
    assert_eq!(left.driver, None);
    assert!(!me(&g, 1).in_car);
    tick(&mut g, 1., &[]);
    assert_eq!(van(&g).at, left.at, "it stays where it was left");
    assert!(!g.toggle_car(2), "not from down the street");
    g.qa_place_on_foot(2, (left.at.0 - 2., left.at.1), 0., None);
    assert!(
        g.toggle_car(2),
        "and anyone on the crew can take it from there"
    );
}

#[test]
fn a_van_is_slower_than_a_patrol_car() {
    let mut g = game();
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    assert!(g.toggle_car(1));
    g.qa_place_car(0, (-LANE, 0.), std::f32::consts::PI);
    tick(&mut g, 4., &[(1, 1.), (0, 1.)]);
    let van_speed = me(&g, 1).drive_speed;
    let patrol_speed = me(&g, 0).drive_speed;
    assert!(
        (van_speed - getaway::VAN_TOP_SPEED).abs() < 0.2,
        "{van_speed}"
    );
    assert!(
        patrol_speed > van_speed + 1.,
        "{patrol_speed} against {van_speed}"
    );
}

#[test]
fn a_bag_only_goes_in_a_van_that_has_stopped() {
    let mut g = game();
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    g.qa_place_on_foot(2, (LANE - 2., 0.), 0., None);
    carry(&mut g, 2);
    assert_eq!(g.station_for(me(&g, 2)).map(|s| s.0), Some(Station::Van));
    assert!(g.toggle_car(1));
    tick(&mut g, 0.4, &[(1, 1.)]);
    assert!(van(&g).speed > getaway::LOAD_SPEED);
    g.qa_place_on_foot(2, (LANE - 2., van(&g).at.1), 0., None);
    assert_eq!(g.station_for(me(&g, 2)), None, "not while it is rolling");
    tick(&mut g, 2., &[(1, 0.)]);
    assert!(van(&g).speed.abs() < 0.1);
    g.qa_place_on_foot(2, (LANE - 2., van(&g).at.1), 0., None);
    assert_eq!(g.station_for(me(&g, 2)).map(|s| s.0), Some(Station::Van));
}

#[test]
fn driving_off_stops_a_load_and_the_bag_stays_with_its_carrier() {
    let mut g = game();
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    g.qa_place_on_foot(2, (LANE - 2., 0.), 0., None);
    carry(&mut g, 2);
    assert!(g.toggle_car(1));
    let at = g.van();
    assert!(g.start_check(2, Station::Van, at));
    assert!(me(&g, 2).check.is_some());
    tick(&mut g, 0.6, &[(1, 1.)]);
    assert!(me(&g, 2).check.is_none(), "the load stops");
    assert!(g.carrying(2), "the bag is still in hand");
    assert_eq!(g.night_score, [0, 0]);
    assert_eq!(me(&g, 2).notice.map(|n| n.0), Some("The van pulled away."));
}

#[test]
fn vehicles_touch_nose_to_tail_sooner_than_side_by_side() {
    use getaway::touching;
    let van = ((LANE, 0.), 0.);
    assert!(touching(((LANE, -4.), 0.), van), "nose against its tail");
    assert!(!touching(((LANE, -4.6), 0.), van));
    assert!(
        !touching(((LANE - 2.1, 0.), 0.), van),
        "passing in the next lane"
    );
    assert!(touching(((LANE - 1.9, 0.), 0.), van));
    let across = std::f32::consts::FRAC_PI_2;
    assert!(
        touching(((LANE - 2.8, 0.), across), van),
        "nose into its side"
    );
}

#[test]
fn the_faster_vehicle_wins_a_crash_and_a_slow_touch_hurts_nobody() {
    use getaway::{CRASH_SPEED, Contact, contact};
    assert_eq!(contact(CRASH_SPEED - 0.1, 0.), Contact::Bump);
    assert_eq!(contact(2., CRASH_SPEED - 0.1), Contact::Bump);
    assert_eq!(contact(12., 0.), Contact::VanLoses);
    assert_eq!(contact(12., 9.), Contact::VanLoses);
    assert_eq!(contact(0., 9.), Contact::PatrolLoses);
    assert_eq!(contact(-3., -11.), Contact::PatrolLoses, "reversing counts");
    assert_eq!(
        contact(8., 8.),
        Contact::VanLoses,
        "level goes to the patrol car"
    );
}

#[test]
fn a_patrol_car_that_rams_the_van_flattens_it_and_throws_the_driver_out_dazed() {
    let mut g = game();
    g.qa_getaway(Some(((LANE, 8.), 0.)));
    g.qa_place_on_foot(1, (LANE + 2., 8.), 0., None);
    assert!(g.toggle_car(1));
    g.qa_place_car(0, (LANE, -10.), 0.);
    let mut hit = false;
    for _ in 0..240 {
        tick(&mut g, DT, &[(0, 1.)]);
        if van(&g).tire > 0. {
            hit = true;
            break;
        }
    }
    assert!(hit, "the patrol car never reached the van");
    let after = van(&g);
    assert_eq!(after.driver, None);
    assert!(after.tire > 0., "a flat");
    let driver = me(&g, 1);
    assert!(!driver.in_car, "thrown out");
    assert!(driver.stun > 0., "and dazed");
    assert!(!driver.jailed);
    assert!(g.arrests.is_empty(), "a crash never arrests");
    assert!(me(&g, 0).in_car, "the officer keeps the wheel");
    assert!(me(&g, 0).drive_speed < 6., "but loses most of their speed");
    assert!(g.impacts.iter().any(|i| i.kind == "crash"));
    assert_eq!(g.night_score, [0, 0], "and it scores nothing by itself");
    // The flat van still drives, slowly, and mends as a patrol car does.
    tick(&mut g, 2., &[]);
    g.qa_place_car(0, (-60., -60.), 0.);
    let beside = (van(&g).at.0 + 2., van(&g).at.1);
    g.qa_place_on_foot(1, beside, 0., None);
    assert!(g.toggle_car(1));
    tick(&mut g, 3., &[(1, 1.)]);
    assert!(me(&g, 1).drive_speed <= items::FLAT_TOP_SPEED + 0.01);
    tick(&mut g, items::FLAT_SECONDS, &[(1, 0.)]);
    assert_eq!(van(&g).tire, 0.);
}

#[test]
fn a_van_that_rams_a_parked_patrol_car_gives_it_a_flat() {
    let mut g = game();
    g.qa_place_on_foot(0, (LANE + 6., 14.), 0., Some((LANE, 11.)));
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    assert!(g.toggle_car(1));
    let mut hit = false;
    for _ in 0..240 {
        tick(&mut g, DT, &[(1, 1.)]);
        if me(&g, 0).tire > 0. {
            hit = true;
            break;
        }
    }
    assert!(hit, "the van never reached the patrol car");
    assert!(me(&g, 1).in_car, "the van keeps its driver");
    assert_eq!(van(&g).tire, 0.);
    assert!(me(&g, 0).stun <= 0., "an officer on foot is not hurt by it");
}

#[test]
fn a_slow_touch_only_stops_the_van() {
    let mut g = game();
    g.qa_place_on_foot(0, (LANE + 6., 6.), 0., Some((LANE, 4.)));
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    assert!(g.toggle_car(1));
    tick(&mut g, 3., &[(1, 0.25)]);
    assert_eq!(me(&g, 0).tire, 0.);
    assert_eq!(van(&g).tire, 0.);
    let officer = me(&g, 0);
    assert!(
        !getaway::touching((officer.car_at, officer.car_yaw), (van(&g).at, van(&g).yaw)),
        "held apart"
    );
    assert!(van(&g).at.1 < 4., "it did not pass through");
}

#[test]
fn the_van_knocks_down_an_officer_on_foot_but_cannot_break_an_arrest() {
    let mut g = game();
    g.qa_place_on_foot(0, (LANE, 12.), 0., Some((-64., -60.)));
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    assert!(g.toggle_car(1));
    tick(&mut g, 2.5, &[(1, 1.)]);
    assert!(g.impacts.iter().any(|i| i.kind == "ram"));
    assert!(me(&g, 1).in_car, "the driver stays in");
    let mut g = game();
    g.qa_place_on_foot(0, (LANE, 12.), 0., Some((-64., -60.)));
    g.qa_place_on_foot(2, (LANE, 13.2), 0., None);
    g.start_arrest(0, 2);
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    assert!(g.toggle_car(1));
    tick(&mut g, 2.5, &[(1, 1.)]);
    assert!(!g.impacts.iter().any(|i| i.kind == "ram"));
    assert_eq!(g.arrests.len(), 1, "the arrest goes on");
}

#[test]
fn nobody_is_grabbed_or_run_down_while_at_the_wheel() {
    let mut g = game();
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    assert!(g.toggle_car(1));
    g.qa_place_on_foot(0, (LANE + 1.5, 0.), 0., Some((-64., -60.)));
    g.actors[0].interact = true;
    g.actors[0].until = g.time + 5.;
    g.actors[1].stun = 0.;
    tick(&mut g, 1., &[]);
    assert!(g.arrests.is_empty());
    assert!(
        g.context_for(me(&g, 0))
            .is_none_or(|c| c.verb != hud::Verb::Grab)
    );
}

#[test]
fn police_see_the_van_only_when_it_is_in_sight_and_the_crew_always() {
    let mut g = game();
    assert!(g.view_for(Some(1)).van.is_some());
    assert!(g.view_for(Some(0)).van.is_none(), "across town");
    assert!(g.view_for(Some(0)).escape.is_none());
    g.qa_place_on_foot(0, (LANE, -8.), 0., None);
    let seen = g.view_for(Some(0)).van.expect("down the street");
    assert_eq!([seen.x, seen.z], [LANE, 0.]);
    assert!(g.view_for(None).van.is_some(), "a spectator sees it");
}

#[test]
fn a_robber_by_the_van_is_offered_the_wheel() {
    let mut g = game();
    g.qa_place_on_foot(1, (LANE + 2., 0.), 0., None);
    let offer = g.context_for(me(&g, 1)).unwrap();
    assert_eq!((offer.verb, offer.button), (hud::Verb::EnterCar, "x"));
    g.qa_place_on_foot(2, (LANE - 2., 0.), 0., None);
    carry(&mut g, 2);
    let load = g.context_for(me(&g, 2)).unwrap();
    assert_eq!(
        load.verb,
        hud::Verb::Escape,
        "a carrier is offered the load"
    );
}

#[test]
fn a_bot_takes_the_wheel_meets_the_bag_and_the_bag_gets_home() {
    let mut g = game_with(4, true);
    let driver = g.bot_driver().expect("a spare robber drives");
    let start = van(&g).at;
    let mut boarded = false;
    for _ in 0..90 {
        tick(&mut g, 1., &[]);
        if van(&g).driver == Some(driver) {
            boarded = true;
            break;
        }
    }
    assert!(boarded, "the bot never reached the van");
    // Keep the officer out of it: this is about the meeting at the kerb.
    let far = (-60., -60.);
    let carrier = g
        .actors
        .iter()
        .find(|a| a.side == Side::Crew && a.seat != driver)
        .unwrap()
        .seat;
    g.qa_place_on_foot(carrier, (LANE - 2., 30.), 0., None);
    g.qa_carry(carrier);
    let mut moved = false;
    for _ in 0..120 {
        g.qa_place_on_foot(0, far, 0., Some(far));
        tick(&mut g, 1., &[]);
        moved |= distance(van(&g).at, start) > 8.;
        if g.night_score[1] > 0 {
            break;
        }
    }
    assert!(moved, "the van never left the kerb");
    assert!(g.night_score[1] > 0, "the bag never got home");
}

#[test]
fn a_seeded_night_with_the_option_on_replays_and_finishes() {
    let play = || {
        let seats: Vec<_> = (0..5).map(|s| (s, true)).collect();
        let config = CityConfig {
            getaway: true,
            skill: Some(0.4),
            ..Default::default()
        };
        let mut g = CityGame::seeded(&seats, config, true, 29);
        let eligible: Vec<u8> = (0..5).collect();
        while g.resolved.is_none() && g.time < 400. {
            g.tick(DT, &[], &eligible, |_, _| false);
        }
        (g.resolved, g.night_score, van(&g).at)
    };
    let first = play();
    assert!(first.0.is_some(), "the night ends");
    assert_eq!(first, play());
}
