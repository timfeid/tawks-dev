use super::*;
use crate::room::Room;

const DT: f32 = 1. / 60.;

fn connect_room(id: &str, seed: u64) -> Room {
    let mut r = Room::new(id, seed);
    r.connect("host", "Host", "").unwrap();
    r
}

#[test]
fn procedural_room_rolls_different_bigger_maps_each_match() {
    // 4 players -> Standard (>= 200x200m).
    let mut r1 = connect_room("proc-1", 101);
    r1.choose_city("host", 1, 3, false).unwrap();
    r1.start_city("host", false).unwrap();
    let v1 = r1.view_for(Some(0)).city.unwrap();
    assert_eq!(v1.map_size, MapSize::Standard);
    assert!(v1.half_extent >= 100.0, "half_extent={}", v1.half_extent);
    assert!(v1.map_seed != 0);

    // Different room seed -> distinct map_seed and distinct layout.
    let mut r2 = connect_room("proc-2", 202);
    r2.choose_city("host", 1, 3, false).unwrap();
    r2.start_city("host", false).unwrap();
    let v2 = r2.view_for(Some(0)).city.unwrap();
    assert_eq!(v2.map_size, MapSize::Standard);
    assert!(v2.half_extent >= 100.0);
    assert_ne!(v1.map_seed, v2.map_seed);
    let g1 = r1.city.as_ref().unwrap();
    let g2 = r2.city.as_ref().unwrap();
    let same_banks = g1
        .map
        .targets
        .iter()
        .map(|t| t.vault)
        .eq(g2.map.targets.iter().map(|t| t.vault));
    let same_garages = g1
        .map
        .garages
        .iter()
        .map(|g| g.van)
        .eq(g2.map.garages.iter().map(|g| g.van));
    assert!(
        !same_banks || !same_garages,
        "different seeds must produce different bank/garage layouts"
    );

    // 6 players -> Large (>= 260x260m).
    let mut r3 = connect_room("proc-3", 303);
    for _ in 0..5 {
        r3.add_bot("host").unwrap();
    }
    r3.choose_city("host", 0, 3, false).unwrap();
    r3.start_city("host", false).unwrap();
    let v3 = r3.view_for(Some(0)).city.unwrap();
    assert_eq!(v3.map_size, MapSize::Large);
    assert!(v3.half_extent >= 120.0, "half_extent={}", v3.half_extent);

    // Host rules: LargeMap forces Large for 4 players, ClassicMap forces Classic, and they are mutually exclusive.
    let mut r4 = connect_room("proc-4", 404);
    r4.choose_city("host", 1, 3, false).unwrap();
    r4.city_rule("host", Rule::ClassicMap, true).unwrap();
    assert!(r4.city_config.classic_map && !r4.city_config.large_map);
    r4.city_rule("host", Rule::LargeMap, true).unwrap();
    assert!(r4.city_config.large_map && !r4.city_config.classic_map);
    r4.start_city("host", false).unwrap();
    assert_eq!(r4.city.as_ref().unwrap().map.size, MapSize::Large);

    // GetawayDriver bumps 4-player match to Large as well.
    let mut r5 = connect_room("proc-5", 505);
    r5.choose_city("host", 1, 3, false).unwrap();
    r5.city_rule("host", Rule::GetawayDriver, true).unwrap();
    r5.start_city("host", false).unwrap();
    assert_eq!(r5.city.as_ref().unwrap().map.size, MapSize::Large);

    // ClassicMap stays Classic (68m).
    let mut r6 = connect_room("proc-6", 606);
    r6.choose_city("host", 1, 3, false).unwrap();
    r6.city_rule("host", Rule::ClassicMap, true).unwrap();
    r6.start_city("host", false).unwrap();
    let v6 = r6.view_for(Some(0)).city.unwrap();
    assert_eq!(v6.map_size, MapSize::Classic);
    assert_eq!(v6.half_extent, 68.0);

    // next_job rolls a fresh map_seed on procedural maps.
    let mut g = g1.clone();
    let seed_before = g.map.seed;
    g.next_job(&[]);
    assert_ne!(g.map.seed, seed_before);
    assert_eq!(g.map.size, MapSize::Standard);
}

#[test]
fn multi_target_night_rotates_active_target_between_jobs() {
    let seats: Vec<_> = (0..4).map(|s| (s, true)).collect();
    let mut g = CityGame::seeded(
        &seats,
        CityConfig {
            police: 1,
            jobs: 1,
            map_size: MapSize::Standard,
            map_seed: Some(7777),
            ..Default::default()
        },
        true,
        7777,
    );
    g.briefing_left = 0.;
    assert_eq!(g.map.targets.len(), 2);

    let first = g.view_for(Some(1));
    let first_target = g.target().clone();
    assert_eq!(first.target_name, first_target.name);
    assert_eq!(first.bank, [first_target.vault.0, first_target.vault.1]);
    assert_eq!(first.power, [first_target.power.0, first_target.power.1]);
    assert_eq!(
        first.cameras,
        [first_target.cameras.0, first_target.cameras.1]
    );

    // Complete job 1 by opening the vault and delivering its bag to the van.
    g.time = 5.;
    g.qa_open_vault();
    let bag_seat = 1u8;
    g.bags = vec![bags::Bag {
        at: g.van(),
        carrier: Some(bag_seat),
    }];
    g.bag_scored(
        Some(bag_seat),
        g.van(),
        Side::Crew,
        "Crew delivered the loot · next job in 8s",
    );
    assert!(g.job_wait > 0.);

    // Advance past the 8s intermission so reset_job rotates the active target.
    for _ in 0..(60 * 9) {
        g.tick(DT, &[], &[0, 1, 2, 3], |_, _| false);
        if g.job_wait <= 0. {
            break;
        }
    }
    assert_eq!(g.job_wait, 0.);

    let second = g.view_for(Some(1));
    let second_target = g.target().clone();
    assert_ne!(second.target_index, first.target_index);
    assert_ne!(second.target_name, first.target_name);
    assert_ne!(second.bank, first.bank);
    assert_ne!(second.power, first.power);
    assert_ne!(second_target.district, first_target.district);
    assert_eq!(second.jobs, 1);
    assert_eq!(g.jobs.len(), 2);
}

#[test]
fn all_ai_completes_procedural_standard_and_large_nights() {
    for (police, players, size, map_seed) in [
        (1u8, 4u8, MapSize::Standard, 4242u64),
        (2u8, 6u8, MapSize::Large, 9091u64),
    ] {
        let seats: Vec<_> = (0..players).map(|s| (s, true)).collect();
        let eligible: Vec<_> = (0..players).collect();
        let mut g = CityGame::seeded(
            &seats,
            CityConfig {
                police,
                jobs: 1,
                map_size: size,
                map_seed: Some(map_seed),
                ..Default::default()
            },
            true,
            map_seed,
        );
        assert_eq!(g.map.size, size);
        assert_eq!(g.map.seed, map_seed);

        for _ in 0..60 * 420 {
            g.tick(DT, &[], &eligible, |_, _| false);
            for a in &g.actors {
                if !a.jailed {
                    assert!(
                        g.map.in_bounds(a.at),
                        "actor {} out of bounds {:?} on {size:?}",
                        a.seat,
                        a.at
                    );
                }
            }
            if g.resolved.is_some() {
                break;
            }
        }
        assert!(
            g.resolved.is_some(),
            "bots must finish {police}v{} on {size:?}",
            players - police
        );
        assert!(
            g.jobs.iter().any(|j| j.phase >= stats::Phase::Vault),
            "crew bots must at least cut power and reach the vault phase on {size:?}: {:?}",
            g.jobs
        );
        assert!(
            g.night_score.iter().sum::<u16>() > 0
                || g.jobs
                    .iter()
                    .any(|j| j.phase >= stats::Phase::Carry || j.arrests > 0),
            "bots must make real heist/arrest progress on {size:?}: jobs={:?}, score={:?}",
            g.jobs,
            g.night_score
        );
    }
}

fn run_living_city_balance_cases(cases: &[(u8, u8, MapSize, u64)]) {
    let mut police_wins = 0usize;
    let mut crew_wins = 0usize;
    let mut ties = 0usize;

    for &(police, players, size, map_seed) in cases {
        let seats: Vec<_> = (0..players).map(|s| (s, true)).collect();
        let eligible: Vec<_> = (0..players).collect();
        let mut g = CityGame::seeded(
            &seats,
            CityConfig {
                police,
                jobs: 1,
                map_size: size,
                map_seed: Some(map_seed),
                ..Default::default()
            },
            true,
            map_seed,
        );
        assert!(g.life.is_some());

        for _ in 0..60 * 400 {
            g.tick(DT, &[], &eligible, |_, _| false);
            if g.resolved.is_some() {
                break;
            }
        }
        assert!(
            g.resolved.is_some(),
            "match {size:?} seed={map_seed} did not resolve"
        );
        match g.resolved {
            Some(Side::Police) => police_wins += 1,
            Some(Side::Crew) => crew_wins += 1,
            None => {}
        }
        if g.tiebreak {
            ties += 1;
        }
    }

    assert_eq!(
        police_wins + crew_wins,
        cases.len(),
        "all {} procedural smoke matches must resolve: police={police_wins} crew={crew_wins} ties={ties}",
        cases.len()
    );
    assert!(
        police_wins > 0 || crew_wins > 0,
        "smoke matches completed: police={police_wins} crew={crew_wins}"
    );
}

#[test]
fn procedural_living_city_balance_smoke() {
    let cases = [
        (1u8, 4u8, MapSize::Standard, 10_000u64),
        (1u8, 4u8, MapSize::Standard, 10_137u64),
        (1u8, 4u8, MapSize::Standard, 10_274u64),
        (2u8, 6u8, MapSize::Large, 20_000u64),
    ];
    run_living_city_balance_cases(&cases);
}

#[test]
#[ignore]
fn procedural_living_city_balance_sweep_12() {
    let cases: Vec<(u8, u8, MapSize, u64)> = (0..8u64)
        .map(|i| (1u8, 4u8, MapSize::Standard, 10_000 + i * 137))
        .chain((0..4u64).map(|i| (2u8, 6u8, MapSize::Large, 20_000 + i * 251)))
        .collect();
    run_living_city_balance_cases(&cases);
}
