use super::*;
use crate::bout::Bout;

fn point_to_aabb(px: f32, pz: f32, (x0, x1, z0, z1): (f32, f32, f32, f32)) -> f32 {
    let dx = (x0 - px).max(0.0).max(px - x1);
    let dz = (z0 - pz).max(0.0).max(pz - z1);
    dx.hypot(dz)
}

fn diagonal_mirrored_points(points: &[(f32, f32)]) -> bool {
    points.iter().all(|&(x, z)| {
        points
            .iter()
            .any(|&(ox, oz)| (ox + x).abs() < 1e-4 && (oz + z).abs() < 1e-4)
    })
}

fn diagonal_mirrored_aabbs(walls: &[(f32, f32, f32, f32)]) -> bool {
    walls.iter().all(|&(x0, x1, z0, z1)| {
        let match_box = |ax0: f32, ax1: f32, az0: f32, az1: f32| {
            walls.iter().any(|&(bx0, bx1, bz0, bz1)| {
                (bx0 - ax0).abs() < 1e-4
                    && (bx1 - ax1).abs() < 1e-4
                    && (bz0 - az0).abs() < 1e-4
                    && (bz1 - az1).abs() < 1e-4
            })
        };
        x0 < x1 && z0 < z1 && match_box(-x1, -x0, -z1, -z0)
    })
}

#[test]
fn yuletide_layout_is_mirrored_and_clear_of_overlaps() {
    assert_eq!(MapKind::from_code("clash"), Some(MapKind::Clash));
    assert_eq!(MapKind::from_code("rush"), Some(MapKind::Rush));
    assert_eq!(MapKind::from_code("yuletide"), Some(MapKind::Yuletide));
    assert_eq!(MapKind::from_code("unknown"), None);
    assert_eq!(MapKind::from_key(KEYS[1]), Some(MapKind::Clash));
    assert_eq!(MapKind::from_key(SHORT_KEY), Some(MapKind::Rush));
    assert_eq!(MapKind::from_key(YULE_KEY), Some(MapKind::Yuletide));
    assert!(is_crownfall(YULE_KEY));
    assert!(is_arena(YULE_KEY));
    assert!((YULE_HALF_X - 78.0).abs() < 1e-6);
    assert!((YULE_HALF_Z - 56.0).abs() < 1e-6);
    assert!((YULE_HALF_EXTENT - 78.0).abs() < 1e-6);

    let layout = MapLayout::get(MapKind::Yuletide);
    assert_eq!(layout.code, "yuletide");
    assert_eq!(layout.walls.len(), 20);
    assert_eq!(layout.brush.len(), 18);
    assert_eq!(layout.snowling_camps.len(), 8);
    assert_eq!(layout.buff_camps.len(), 4);

    assert!(
        diagonal_mirrored_aabbs(layout.walls),
        "Yuletide walls must mirror under (-x, -z) and (z, x)"
    );
    assert!(
        diagonal_mirrored_points(layout.brush),
        "Yuletide brush must mirror under (-x, -z) and (z, x)"
    );
    assert!(
        diagonal_mirrored_points(layout.snowling_camps),
        "Yuletide Snowling camps must mirror under (-x, -z) and (z, x)"
    );
    assert!(
        diagonal_mirrored_points(layout.buff_camps),
        "Yuletide buff camps must mirror under (-x, -z)"
    );
    assert!(diagonal_mirrored_points(&layout.crowns));
    assert!(diagonal_mirrored_points(&layout.huts));
    assert!(diagonal_mirrored_points(&layout.portals));
    assert!(
        (layout.spar[0].0 + layout.spar[1].0).abs() < 1e-4
            && (layout.spar[0].1 + layout.spar[1].1).abs() < 1e-4,
        "Yuletide spar bots must mirror under (-x, -z)"
    );

    let towers = layout.initial_towers(8, &Tuning::default());
    assert_eq!(towers.len(), 14);
    let tower_pts: Vec<(f32, f32)> = towers.iter().map(|t| (t.x, t.z)).collect();
    assert!(
        diagonal_mirrored_points(&tower_pts),
        "Yuletide towers must mirror under (-x, -z) and (z, x)"
    );
    // Adjacent friendly towers along every lane must overlap coverage (< 2 × TOWER_RANGE)
    // so enemies cannot camp safely between towers.
    for team in 0..2u8 {
        let base = towers.iter().find(|t| t.team == team && t.lane.is_none()).unwrap();
        for lane in 0..2usize {
            let mut chain: Vec<_> = towers
                .iter()
                .filter(|t| t.team == team && t.lane == Some(lane))
                .collect();
            chain.sort_by(|a, b| {
                let pa = layout.lane_progress(lane, (a.x, a.z));
                let pb = layout.lane_progress(lane, (b.x, b.z));
                if team == 0 { pb.total_cmp(&pa) } else { pa.total_cmp(&pb) }
            });
            chain.push(base);
            for pair in chain.windows(2) {
                let gap = (pair[0].x - pair[1].x).hypot(pair[0].z - pair[1].z);
                assert!(
                    gap < TOWER_RANGE * 2.0,
                    "team {team} lane {lane} tower gap {gap:.2} >= {:.2} allows camping",
                    TOWER_RANGE * 2.0
                );
            }
        }
    }

    // Verify parametric hexagonal rim lanes, angled bridge midpoints, and exact (-x, -z) symmetry.
    assert!((yule_lane_point(0, 0.0).0 + 61.0).abs() < 1e-4);
    assert!((yule_lane_point(0, 0.0).1 - 41.0).abs() < 1e-4);
    assert!((yule_lane_point(0, 1.0).0 - 61.0).abs() < 1e-4);
    assert!((yule_lane_point(0, 1.0).1 + 41.0).abs() < 1e-4);
    let nw_bridge = yule_lane_point(0, 0.5);
    assert!((nw_bridge.0 + 33.40).abs() < 0.25 && (nw_bridge.1 + 38.66).abs() < 0.25);
    let se_bridge = yule_lane_point(1, 0.5);
    assert!((se_bridge.0 - 33.40).abs() < 0.25 && (se_bridge.1 - 38.66).abs() < 0.25);

    for step in 0..=50 {
        let t = step as f32 / 50.0;
        let p0 = yule_lane_point(0, t);
        let p1 = yule_lane_point(1, 1.0 - t);
        assert!(
            (p0.0 + p1.0).abs() < 1e-4 && (p0.1 + p1.1).abs() < 1e-4,
            "lane symmetry mismatch at t={t}: {p0:?} vs {p1:?}"
        );
        for lane in 0..2 {
            let p = yule_lane_point(lane, t);
            assert!(
                yule_lane_distance(lane, p) < 1e-3,
                "lane {lane} point {p:?} at t={t} off centerline"
            );
            assert!(
                (yule_lane_progress(lane, p) - t).abs() < 1e-3,
                "lane {lane} progress mismatch at t={t}"
            );
        }
    }

    // Zero overlaps between any of the 28 walls and any feature or lane corridor.
    for &wall in layout.walls {
        for step in 6..=94 {
            let t = step as f32 / 100.0;
            for lane in 0..2 {
                let (lx, lz) = yule_lane_point(lane, t);
                let d = point_to_aabb(lx, lz, wall);
                assert!(
                    d >= 3.5,
                    "wall {wall:?} too close ({d:.2}) to lane {lane} at t={t} ({lx:.2}, {lz:.2})"
                );
            }
        }
        for tower in &towers {
            let d = point_to_aabb(tower.x, tower.z, wall);
            assert!(
                d >= 2.0,
                "wall {wall:?} too close ({d:.2}) to tower at ({}, {})",
                tower.x,
                tower.z
            );
        }
        for &(cx, cz) in layout
            .snowling_camps
            .iter()
            .chain(layout.buff_camps.iter())
        {
            let d = point_to_aabb(cx, cz, wall);
            assert!(d >= 2.2, "wall {wall:?} too close ({d:.2}) to camp ({cx}, {cz})");
        }
        for &(bx, bz) in layout.brush {
            let d = point_to_aabb(bx, bz, wall);
            assert!(d >= 1.5, "wall {wall:?} too close ({d:.2}) to brush ({bx}, {bz})");
        }
        for &(cx, cz) in &layout.crowns {
            let d = point_to_aabb(cx, cz, wall);
            assert!(d >= 3.5, "wall {wall:?} too close ({d:.2}) to crown ({cx}, {cz})");
        }
        for &(hx, hz) in &layout.huts {
            let d = point_to_aabb(hx, hz, wall);
            assert!(d >= 3.5, "wall {wall:?} too close ({d:.2}) to hut ({hx}, {hz})");
        }
        for &(px, pz) in &layout.portals {
            let d = point_to_aabb(px, pz, wall);
            assert!(d >= 2.2, "wall {wall:?} too close ({d:.2}) to portal ({px}, {pz})");
        }
        for &(sx, sz) in &layout.spar {
            let d = point_to_aabb(sx, sz, wall);
            assert!(d >= 1.8, "wall {wall:?} too close ({d:.2}) to spar ({sx}, {sz})");
        }
        let rift_d = point_to_aabb(0.0, 0.0, wall);
        assert!(
            rift_d >= 6.5,
            "wall {wall:?} too close to Rift center (0, 0): {rift_d:.2}"
        );
        for x in [wall.0, wall.1] {
            for z in [wall.2, wall.3] {
                assert!(
                    !yule_on_river(x, z),
                    "wall {wall:?} corner ({x}, {z}) overlaps Frozen River"
                );
            }
        }
    }

    // Verify groomed downhill ski runs start at Summit (0, -62), end at South Valley (-4.5, 54),
    // cross NW/SE snow bridges, have unit tangents, and stay clear of all 28 walls.
    for run in [0u8, 1u8] {
        let start = yule_ski_run_point(run, 0.0);
        assert!((start.0 - 0.0).abs() < 1e-3 && (start.1 + 62.0).abs() < 1e-3);
        let end = yule_ski_run_point(run, YULE_SKI_RUN_LEN);
        assert!((end.0 + 4.5).abs() < 1e-3 && (end.1 - 54.0).abs() < 1e-3);
        for step in 0..=330 {
            let s = YULE_SKI_RUN_LEN * step as f32 / 330.0;
            let (sx, sz) = yule_ski_run_point(run, s);
            assert!(
                !layout.in_wall(sx, sz, 0.4),
                "ski run {run} at s={s:.1} ({sx:.2}, {sz:.2}) clipped wall"
            );
            let (tx, tz) = yule_ski_run_tangent(run, s);
            assert!(
                (tx.hypot(tz) - 1.0).abs() < 1e-3,
                "ski run {run} tangent at s={s:.1} must be unit length"
            );
        }
    }
    assert!(yule_ski_run_distance(-15.5, -16.5) < 0.1);
    assert!(yule_ski_run_distance(15.5, 16.5) < 0.1);

    // True 6-sided hexagonal valley bounds (`±78 × ±56` beveled on NW & SE corners).
    assert!(layout.in_bounds((69.0, -48.0)));
    assert!(layout.in_bounds((-69.0, 48.0)));
    assert!(layout.in_bounds((-78.0, 56.0)));
    assert!(layout.in_bounds((78.0, -56.0)));
    // Beveled NW & SE corners are outside the hexagon.
    assert!(!layout.in_bounds((-78.0, -56.0)));
    assert!(!layout.in_bounds((78.0, 56.0)));
    assert!(!layout.in_bounds((-78.1, 0.0)));
    assert!(!layout.in_bounds((0.0, 56.1)));
    assert_eq!(layout.clamp_bounds((85.0, -65.0)), (78.0, -56.0));
    let clamped_nw = layout.clamp_bounds((-78.0, -56.0));
    assert!(layout.in_bounds(clamped_nw), "clamped NW corner must lie inside hex: {clamped_nw:?}");
    assert!(
        (clamped_nw.0 * YULE_HEX_NX + clamped_nw.1 * YULE_HEX_NZ + YULE_HEX_DIAG_LIMIT).abs() < 1e-3,
        "clamped NW corner should project onto the NW hex bevel edge: {clamped_nw:?}"
    );

    for &(bx, bz) in layout.brush {
        assert!(layout.in_bounds((bx, bz)));
        assert!(!layout.in_wall(bx, bz, 0.0));
    }

    // Portal Shrines must sit cleanly off Mid Lane (and side lanes) so Mid waves/towers never collide with them.
    let summit = MapLayout::get(MapKind::Summit);
    for &(px, pz) in &summit.portals {
        for lane in 0..3 {
            let d = summit.lane_distance(lane, (px, pz));
            assert!(
                d >= 10.0,
                "portal ({px}, {pz}) sits too close ({d:.2}m) to lane {lane}"
            );
        }
    }
    // Every Buff Camp must stay hidden from Top, Mid, and Bot lanes (either out of sight radius or blocked by walls).
    for &(bx, bz) in summit.buff_camps {
        for lane in 0..3 {
            for step in 0..=80 {
                let t = step as f32 / 80.0;
                let lp = summit.lane_point(lane, t);
                let dist = (bx - lp.0).hypot(bz - lp.1);
                assert!(
                    dist >= CHAMPION_SIGHT || !summit.sight_clear(lp, (bx, bz)),
                    "buff camp ({bx}, {bz}) is visible from lane {lane} at t={t:.2} ({:.1}, {:.1}, dist={dist:.2}m)",
                    lp.0,
                    lp.1
                );
            }
        }
    }

    let (standing, structures) = PetArena::standing_structures_for(MapKind::Yuletide, &towers);
    assert_ne!(standing, 0);
    let paths = CrownfallPaths::for_map(MapKind::Yuletide, &structures);
    assert!(
        paths.node_count() <= 512,
        "Yuletide path node count {} exceeds MAX_NODES",
        paths.node_count()
    );
    assert!(
        paths.node_count() >= 100,
        "unexpectedly few path nodes: {}",
        paths.node_count()
    );
    assert!(!paths.blocked((-69.0, 48.0)));
    assert!(!paths.blocked((69.0, -48.0)));

    let contestants = (0..8u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 4))
        .collect::<Vec<_>>();
    let sample_game = PetArena::new_yule(&contestants, 1);
    assert_eq!(sample_game.camps.len(), 12);
    assert_eq!(
        sample_game.camps.iter().filter(|c| c.kind == CampKind::Snowlings).count(),
        8
    );
    assert_eq!(
        sample_game.camps.iter().filter(|c| c.kind == CampKind::Emberhorn).count(),
        2
    );
    assert_eq!(
        sample_game.camps.iter().filter(|c| c.kind == CampKind::Tidecaller).count(),
        2
    );
    for &(cx, cz) in layout.snowling_camps.iter().chain(layout.buff_camps.iter()) {
        assert!(layout.in_bounds((cx, cz)), "camp ({cx}, {cz}) OOB");
        assert!(!layout.in_wall(cx, cz, 0.45), "camp ({cx}, {cz}) inside wall");
        assert!(!yule_on_river(cx, cz), "camp ({cx}, {cz}) on Frozen River");
        for lane in 0..2 {
            assert!(
                yule_lane_distance(lane, (cx, cz)) >= 5.0,
                "camp ({cx}, {cz}) too close to lane {lane}"
            );
        }
        for brush_idx in 0..layout.brush.len() {
            assert!(
                !point_in_brush(MapKind::Yuletide, brush_idx, cx, cz),
                "camp ({cx}, {cz}) inside brush {brush_idx}"
            );
        }
    }
    for (index, p) in sample_game.players.iter().enumerate() {
        let fpt = layout.fountain_spawn(p.team, p.slot);
        assert!(layout.in_bounds(fpt));
        assert!(layout.at_hut(p.team, fpt.0, fpt.1));
        assert!(!paths.blocked(fpt), "fountain spawn {fpt:?} blocked");

        let dpt = layout.draft_spawn(p.team, p.slot);
        assert!(layout.in_bounds(dpt));
        assert!(!paths.blocked(dpt), "draft spawn {dpt:?} blocked");

        let lpt = layout.lane_spawn(index, 8, p, 1, 1);
        assert!(layout.in_bounds(lpt));
        assert!(!layout.in_wall(lpt.0, lpt.1, 0.45), "lane spawn {lpt:?} in wall");
        assert!(!paths.blocked(lpt), "lane spawn {lpt:?} blocked");
    }
}

#[test]
fn yuletide_minions_march_curved_lanes_and_clash_at_bridges() {
    let contestants = (0..8u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 4))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_yule(&contestants, 7);
    game.time = DRAFT + MATCH_HOLD + 0.1;
    game.minion_wave = 0.0;
    // Park champions inside huts so they don't interfere with minion waves.
    let huts = game.layout().huts;
    for p in &mut game.players {
        let hut = huts[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }

    let mut events = Vec::new();
    let dt = 1.0 / 30.0;
    let mut first_attack_pos: [Option<(f32, f32)>; 2] = [None, None];
    for _ in 0..(30 * 60) {
        game.step_minions(dt, &mut events);
        for ev in &events {
            if ev["kind"] == "pet_minion_attack" && ev.get("target_id").is_some() {
                let x = ev["x"].as_f64().unwrap() as f32;
                let z = ev["z"].as_f64().unwrap() as f32;
                let lane = if x + z < 0.0 { 0 } else { 1 };
                if first_attack_pos[lane].is_none() {
                    first_attack_pos[lane] = Some((x, z));
                }
            }
        }
        events.clear();
        if first_attack_pos[0].is_some() && first_attack_pos[1].is_some() {
            break;
        }
    }

    let nw_clash = first_attack_pos[0].expect("Lane 0 waves must clash at NW Bridge");
    let se_clash = first_attack_pos[1].expect("Lane 1 waves must clash at SE Bridge");
    let nw_mid = yule_lane_point(0, 0.5);
    let se_mid = yule_lane_point(1, 0.5);
    assert!(
        (nw_clash.0 - nw_mid.0).hypot(nw_clash.1 - nw_mid.1) < 5.0,
        "Lane 0 clash {nw_clash:?} should be near NW Bridge {nw_mid:?}"
    );
    assert!(
        (se_clash.0 - se_mid.0).hypot(se_clash.1 - se_mid.1) < 5.0,
        "Lane 1 clash {se_clash:?} should be near SE Bridge {se_mid:?}"
    );

    // Every living lane minion must remain close to its curved L-lane centerline.
    let layout = game.layout();
    for m in game.minions.iter().filter(|m| m.hp > 0.0 && m.camp.is_none()) {
        let d = layout.lane_distance(m.lane, (m.x, m.z));
        assert!(
            d <= PET_ROAD_HALF_WIDTH + 1.5,
            "minion {:?} lane {} drifted {d:.2}u off road",
            (m.x, m.z),
            m.lane
        );
    }
}

#[test]
fn yuletide_hearth_wall_blocks_walk_and_sight_but_allows_leap_and_glide() {
    let layout = MapLayout::get(MapKind::Yuletide);
    let outside = (-37.5, -16.0);
    let across = (-23.5, -22.5);

    // NW fenced riverside Sledding Park (-30.5, -19.2) sits along the snowy riverbank
    // and blocks walking, shots, and sight.
    assert!(!layout.line_clear(outside, across));
    assert!(!layout.sight_clear(outside, across));
    assert!(layout.in_wall(-30.5, -19.2, 0.0));
    assert!(layout.in_wall(30.5, 19.2, 0.0));

    let towers = layout.initial_towers(8, &Tuning::default());
    let (_, structures) = PetArena::standing_structures_for(MapKind::Yuletide, &towers);
    let paths = CrownfallPaths::for_map(MapKind::Yuletide, &structures);
    assert!(!paths.clear(outside, across));
    let route = paths.route(outside, across);
    assert!(
        route.points().len() > 1,
        "route across NW riverside Sledding Park must steer around the fence: {:?}",
        route.points()
    );

    // Verify clean pathfinding between bases, lanes, camps, portals, and central river.
    let waypoints = [
        layout.huts[0],
        layout.huts[1],
        layout.lane_point(0, 0.5),
        layout.lane_point(1, 0.5),
        layout.snowling_camps[0],
        layout.buff_camps[0],
        layout.portals[0],
        layout.portals[1],
        (0.0, 0.0),
    ];
    for i in 0..waypoints.len() {
        for j in (i + 1)..waypoints.len() {
            let route = paths.route(waypoints[i], waypoints[j]);
            assert!(
                !route.points().is_empty(),
                "pathfinding failed between {:?} and {:?}",
                waypoints[i],
                waypoints[j]
            );
        }
    }

    // Verify simulation blocks sight, plain dashes, and walks across the cliff wall,
    // while Blink (Shadepaw E) crosses the thick pit cliff and Glide (Duskquill E) crosses Base Bastion.
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
        Contestant::person(2).on_team(0),
        Contestant::person(3).on_team(0),
        Contestant::bot(4, 0.5).on_team(0),
        Contestant::bot(5, 0.5).on_team(1),
        Contestant::bot(6, 0.5).on_team(1),
        Contestant::bot(7, 0.5).on_team(1),
    ];
    let mut game = PetArena::new_yule(&contestants, 42);
    game.time = DRAFT + MATCH_HOLD + 1.0;

    // Seat 0: Thornhide (Charge = plain dash that stops at wall).
    // Seat 1: Enemy in NW Emberhorn Pit (-25.0, -17.0).
    // Seat 2: Shadepaw (Blink = crosses 3m thick pit cliff).
    // Seat 3: Duskquill (Glide = crosses 2.5m thick Base Bastion wall).
    PetArena::set_champion(&mut game.players[0], 3);
    PetArena::set_champion(&mut game.players[1], 0);
    PetArena::set_champion(&mut game.players[2], 1);
    PetArena::set_champion(&mut game.players[3], DUSKQUILL);
    for p in &mut game.players {
        p.selected = true;
        p.preview = false;
        p.ranks = [1, 1, 1, 0];
    }

    for p in game.players.iter_mut().filter(|p| p.is_bot) {
        let hut = layout.huts[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }
    game.players[0].runner = Runner::at(-37.5, -16.0);
    game.players[1].runner = Runner::at(-23.5, -22.5);
    game.players[2].runner = Runner::at(-35.5, -19.2);
    game.players[3].runner = Runner::at(-6.0, 38.0);

    assert!(
        game.hidden_from(0, 1),
        "NW riverside Sledding Park fence must block champion sight across it"
    );

    let mut events = Vec::new();
    let east_yaw = std::f32::consts::FRAC_PI_2; // direction(pi/2) = (+1, 0)

    // Plain dash (Thornhide Charge) stops before the fenced Sledding Park.
    let charge_end = game.dash_end((-37.5, -19.2), east_yaw, 8.0, false);
    assert!(
        charge_end.0 < -34.0,
        "plain dash must stop before NW Sledding Park fence, got {charge_end:?}"
    );

    // Blink (Shadepaw E) crosses the South Snowling backing ridge (-11..-1, 34..37.5) cleanly.
    let north_yaw = std::f32::consts::PI; // direction(pi) = (0, -1)
    let blink_end = game.dash_end((-6.0, 38.2), north_yaw, 6.0, true);
    assert!(
        blink_end.1 < 34.0,
        "Blink must cross the 3.5m Snowling backing ridge, got {blink_end:?}"
    );

    // Cast Duskquill Glide (slot 2, range 5.0) north across South Snowling backing ridge (-11..-1, 34..37.5).
    game.players[3].aim_reach = 5.0;
    let cast_ok = game.begin_cast(3, 2, north_yaw, &mut events);
    assert!(cast_ok, "Duskquill Glide cast should succeed");
    for _ in 0..30 {
        game.step(&[], 1.0 / 60.0, &mut events);
    }
    assert!(
        game.players[3].runner.z < 34.0,
        "Duskquill Glide should land north of Snowling backing ridge, got ({}, {})",
        game.players[3].runner.x,
        game.players[3].runner.z
    );

    // Verify winding NNW-SSE Frozen River speed-ice stream.
    assert!(layout.on_stream(-41.37, -44.5));
    assert!(layout.on_stream(-24.0, -26.0));
    assert!(layout.on_stream(24.0, 26.0));
    assert!(layout.on_stream(41.37, 44.5));
    // Central Rift is now an organic sliding frozen pond.
    assert!(layout.on_stream(0.0, 0.0));
    assert!(yule_on_rift_pond(0.0, 0.0));
    assert!((yule_pond_radius(0.0) - yule_pond_radius(1.0)).abs() > 0.25,
        "Rift pond contour should be organic, not a perfect circle");
    assert!(!layout.on_stream(-55.0, 0.0));
}

#[test]
fn yuletide_full_8_bot_match_completes_without_freezes() {
    let contestants = (0..8u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 4))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_yule(&contestants, 2026);
    let snap = game.snapshot();
    assert_eq!(snap["game"], YULE_KEY);
    assert_eq!(snap["map"], "yuletide");
    assert_eq!(snap["short"], false);
    assert_eq!(snap["bounds"]["shape"], "square");
    assert!((snap["bounds"]["half"].as_f64().unwrap() - 78.0).abs() < 1e-4);
    assert!((snap["bounds"]["half_x"].as_f64().unwrap() - 78.0).abs() < 1e-4);
    assert!((snap["bounds"]["half_z"].as_f64().unwrap() - 56.0).abs() < 1e-4);

    let clash = PetArena::new(1, &contestants, 2026);
    let clash_snap = clash.snapshot();
    assert_eq!(clash_snap["bounds"]["shape"], "circle");
    assert!((clash_snap["bounds"]["radius"].as_f64().unwrap() - 53.0).abs() < 1e-4);

    let layout = game.layout();
    let mut events = Vec::new();
    let dt = 1.0 / 60.0;
    let mut saw_wave = false;
    let mut moved_by = vec![0.0_f32; 8];
    let mut prev_pos: Vec<(f32, f32)> = game
        .players
        .iter()
        .map(|p| (p.runner.x, p.runner.z))
        .collect();

    // Step full 8-bot match to completion (Crownfall ends on Crown destruction rather than
    // game.limit(); allow up to 60m of stepped ticks including 90s Party Trial clock pauses).
    let max_ticks = (game.limit() as usize).max(3_600) * 60;
    for tick in 0..max_ticks {
        let inputs: Vec<(u8, Input)> = (0..8u8)
            .map(|seat| (seat, game.bot_input(seat, dt)))
            .collect();
        game.step(&inputs, dt, &mut events);
        if events.iter().any(|e| e["kind"] == "pet_minion_wave") {
            saw_wave = true;
        }
        events.clear();
        for p in &game.players {
            assert!(
                layout.in_bounds((p.runner.x, p.runner.z)),
                "bot {} went OOB at ({}, {}) on tick {tick}",
                p.seat,
                p.runner.x,
                p.runner.z
            );
        }
        if tick > 3_000 && tick < 12_000 {
            for (i, p) in game.players.iter().enumerate() {
                let d = (p.runner.x - prev_pos[i].0).hypot(p.runner.z - prev_pos[i].1);
                moved_by[i] += d;
                prev_pos[i] = (p.runner.x, p.runner.z);
            }
        } else {
            for (i, p) in game.players.iter().enumerate() {
                prev_pos[i] = (p.runner.x, p.runner.z);
            }
        }
        if game.placements().is_some() {
            break;
        }
    }

    assert!(saw_wave, "Yuletide match must spawn pet waves");
    for (i, dist) in moved_by.iter().enumerate() {
        let p = &game.players[i];
        assert!(
            *dist > 20.0,
            "bot {i} (pos={:?}, team={}, at=({:.1},{:.1}), respawn={:.1}, busy={}) barely moved ({dist:.1}u) — possible freeze or wall trap",
            p.position,
            p.team,
            p.runner.x,
            p.runner.z,
            p.respawn,
            p.busy,
        );
    }
    let total_tower_damage: f32 = game
        .towers
        .iter()
        .map(|t| (t.max_hp - t.hp).max(0.0))
        .sum();
    assert!(
        total_tower_damage > 0.0,
        "towers must take damage during a full Yuletide bot match"
    );
    let placements = game
        .placements()
        .unwrap_or_else(|| panic!(
            "8-bot Yuletide match must complete within tick bound (time={:.1}s, crown_hp={:?}, towers_alive={:?})",
            game.time,
            game.crown_hp,
            [
                game.towers.iter().filter(|t| t.team == 0 && t.hp > 0.0).count(),
                game.towers.iter().filter(|t| t.team == 1 && t.hp > 0.0).count(),
            ]
        ));
    assert_eq!(placements.iter().flatten().count(), 8);
    assert_eq!(game.snapshot()["map"], "yuletide");
}

#[test]
fn yuletide_can_buy_boots_at_sw_and_ne_warming_lodges_after_opening_shop() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
        Contestant::bot(2, 0.5).on_team(0),
        Contestant::bot(3, 0.5).on_team(0),
        Contestant::bot(4, 0.5).on_team(0),
        Contestant::bot(5, 0.5).on_team(1),
        Contestant::bot(6, 0.5).on_team(1),
        Contestant::bot(7, 0.5).on_team(1),
    ];
    let mut game = PetArena::new_yule(&contestants, 99);
    game.time = DRAFT + OPENING_SHOP + 5.0;

    for idx in [0, 1] {
        let p = &mut game.players[idx];
        p.selected = true;
        p.preview = false;
        p.busy = false;
        p.respawn = 0.0;
        p.gold = 1000;
    }

    // Center Rift and Clash's old (±46.5, 0) fountains must not allow shopping in Yuletide.
    game.players[0].runner = Runner::at(0.0, 0.0);
    game.players[1].runner = Runner::at(0.0, 0.0);
    assert!(!game.shop_open(0));
    assert!(!game.shop_open(1));

    game.players[0].runner = Runner::at(-46.5, 0.0);
    game.players[1].runner = Runner::at(46.5, 0.0);
    assert!(!game.shop_open(0));
    assert!(!game.shop_open(1));

    // SW (-69, +48) and NE (+69, -48) Warming Lodges allow shopping and upgrading boots.
    game.players[0].runner = Runner::at(-69.0, 48.0);
    game.players[1].runner = Runner::at(69.0, -48.0);
    assert!(game.shop_open(0));
    assert!(game.shop_open(1));

    let mut events = Vec::new();
    for idx in [0, 1] {
        assert!(game.buy(idx, TRAIL_BOOTS, &mut events));
        assert_eq!(game.players[idx].gold, 700);
        assert!(holds(&game.players[idx].items, TRAIL_BOOTS));

        assert!(game.buy(idx, FLEET_SKATES, &mut events));
        assert_eq!(game.players[idx].gold, 350);
        assert!(holds(&game.players[idx].items, FLEET_SKATES));
    }
}

#[test]
fn market_pacing_profile_and_labels_are_configured() {
    assert_eq!(YULE_NAME, "Market");
    assert_eq!(MapKind::Yuletide.label(), "Market");
    assert_eq!(MapKind::from_code("yuletide"), Some(MapKind::Yuletide));

    let contestants = (0..8u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 4))
        .collect::<Vec<_>>();
    let mut market = PetArena::new_yule(&contestants, 101);
    assert!(market.is_market());
    assert_eq!(market.snapshot()["map"], "yuletide");

    let pacing = market.pacing();
    assert_eq!(pacing, MapPacing::MARKET);
    assert_eq!(pacing.match_stop, 16.0 * 60.0);
    assert_eq!(pacing.overtime, 12.0 * 60.0);
    assert_eq!(pacing.overtime_second_step, 14.0 * 60.0);
    assert_eq!(pacing.overtime_respawn, 4.0);
    assert_eq!(pacing.rift_first, 210.0);
    assert_eq!(pacing.rift_return, 150.0);
    assert_eq!(pacing.plow_every_second_from, 360.0);
    assert_eq!(pacing.respawn_cap, 28.0);
    assert!((pacing.passive_gold - 1.35).abs() < 1e-6);

    assert_eq!(market.limit(), DRAFT + 16.0 * 60.0);
    assert_eq!(market.rift.opens_at, f32::MAX, "Market Rift is shard-activated rather than timed");
    market.time = DRAFT + 12.0 * 60.0;
    assert_eq!(market.overtime_share(), 1.5);
    market.time = DRAFT + 14.0 * 60.0;
    assert_eq!(market.overtime_share(), 2.0);
    market.time = DRAFT + 360.0;
    assert!(market.wave_has_plow(1));

    // Respawn cap 28s + 4s in overtime on Market.
    market.players[1].level = 18;
    market.time = DRAFT + 100.0;
    let mut events = Vec::new();
    market.knock_out(1, Some(0), "champion", &mut events);
    assert_eq!(market.players[1].respawn, 28.0);
    market.players[1].respawn = 0.0;
    market.players[1].hp = market.players[1].stats().health;
    market.time = DRAFT + 12.0 * 60.0 + 5.0;
    market.knock_out(1, Some(0), "champion", &mut events);
    assert_eq!(market.players[1].respawn, 32.0);

    // Passive gold runs at 1.35 g/s after MATCH_HOLD.
    let before_gold = market.players[0].gold;
    market.players[0].gold_carry = 0.0;
    market.time = DRAFT + MATCH_HOLD + 10.0;
    market.step_items(10.0);
    assert_eq!(market.players[0].gold - before_gold, 13);

    // Clash pacing remains untouched.
    let clash = PetArena::new(1, &contestants, 101);
    assert!(!clash.is_market());
    assert_eq!(clash.pacing(), MapPacing::CLASH);
    assert_eq!(clash.limit(), DRAFT + CLASH_SECONDS);
    assert_eq!(clash.rift.opens_at, DRAFT + RIFT_FIRST);
}

#[test]
fn market_and_summit_spar_bots_sit_in_rift_area_and_can_be_silenced() {
    for map in [MapKind::Yuletide, MapKind::Summit] {
        let mut arena = PetArena::new_room_map(map, false, 0.5, 77);
        let layout = MapLayout::get(map);
        let mut events = Vec::new();
        for _ in 0..100 {
            arena.step_match(&[], 0.05, &mut events);
        }
        for team in 0..2 {
            let bot = &arena.spar[team];
            let (hx, hz) = layout.spar[team];
            assert!(
                (bot.x - hx).abs() < 0.25 && (bot.z - hz).abs() <= 2.6,
                "{map:?} spar[{team}] drifted to ({:.2}, {:.2}), expected near ({hx:.2}, {hz:.2})",
                bot.x,
                bot.z
            );
            assert!(
                (hx - layout.rift_pos.0).hypot(hz - layout.rift_pos.1) <= RIFT_RADIUS,
                "{map:?} spar[{team}] at ({hx:.2}, {hz:.2}) should sit in the Rift area near {:?}",
                layout.rift_pos
            );
            assert!(
                !layout.in_wall(bot.x, bot.z, 0.45),
                "{map:?} spar[{team}] clipped into wall at ({:.2}, {:.2})",
                bot.x,
                bot.z
            );
        }

        // Silencing the practice bot exposes `"silence"` in snapshot and stops it from firing.
        arena.players[0].is_bot = false;
        arena.players[0].selected = true;
        arena.players[0].runner = Runner::at(arena.spar[0].x - 2.0, arena.spar[0].z);
        arena.silence_spar(0, 1.5);
        assert!(arena.spar[0].silence >= 1.49);
        assert!(arena.snapshot()["spar"][0]["silence"].as_f64().unwrap_or(0.0) >= 1.49);
        arena.spar[0].shot = 0.0;
        let mut shot_events = Vec::new();
        arena.step_match(&[], 0.05, &mut shot_events);
        assert!(
            !shot_events.iter().any(|e| e["kind"] == "pet_arena_spar_shot"),
            "silenced sparring bot must not fire"
        );
    }
}

#[test]
fn champion_damage_mix_covers_all_thirty_champions() {
    let mut saw_physical = false;
    let mut saw_magic = false;
    let mut saw_mixed = false;
    for champ in 0..CHAMPIONS.len() {
        let mix = champion_damage_mix(champ);
        assert_eq!(mix, CHAMPION_STATS[champ].damage_mix);
        assert!(!mix.label().is_empty());
        match mix {
            DamageMix::Physical => saw_physical = true,
            DamageMix::Magic => saw_magic = true,
            DamageMix::Mixed => saw_mixed = true,
        }
    }
    assert!(saw_physical && saw_magic && saw_mixed);
    assert_eq!(champion_damage_mix(0), DamageMix::Magic);
    assert_eq!(champion_damage_mix(1), DamageMix::Physical);
    assert_eq!(champion_damage_mix(5), DamageMix::Physical);
    assert_eq!(champion_damage_mix(CINDERCLAW), DamageMix::Mixed);
    assert_eq!(champion_damage_mix(IRONPAW), DamageMix::Mixed);
    assert_eq!(champion_damage_mix(GRITFANG), DamageMix::Physical);
}

#[test]
fn combat_clarity_telegraphs_skillshot_radius_and_cc_recap() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
    ];
    let mut game = PetArena::new(1, &contestants, 7);
    game.time = DRAFT + MATCH_HOLD + 2.0;
    for p in &mut game.players {
        p.selected = true;
        p.preview = false;
        p.ranks = [1, 1, 1, 1];
    }
    PetArena::set_champion(&mut game.players[0], 0); // Cinderfox (Q line, R circle)
    PetArena::set_champion(&mut game.players[1], 2); // Runewisp
    game.players[0].runner = Runner::at(-10.0, 0.0);
    game.players[1].runner = Runner::at(0.0, 0.0);

    let mut events = Vec::new();
    // Cast R (Circle with 0.2s cast_time) to verify crownfall_cast_start telegraph fields.
    game.players[0].aim_reach = 5.0;
    assert!(game.begin_cast(0, 3, std::f32::consts::FRAC_PI_2, &mut events));
    let start_ev = events.iter().find(|e| e["kind"] == "crownfall_cast_start").unwrap();
    assert_eq!(start_ev["shape"], "circle");
    assert_eq!(start_ev["radius"], 3.0);
    assert!((start_ev["tx"].as_f64().unwrap() + 5.0).abs() < 1e-3);
    assert!(start_ev["tz"].as_f64().unwrap().abs() < 1e-3);

    // Launch a skillshot and verify snapshot skillshots includes radius.
    game.launch_skillshot(0, 0, std::f32::consts::FRAC_PI_2, 10.0, 70.0, None);
    let snap = game.snapshot_value();
    let shot = &snap["skillshots"][0];
    assert!(shot["radius"].as_f64().unwrap() > 0.0);

    // Apply hard CC from enemy (seat 1 -> seat 0), deal magic damage, knock out seat 0,
    // and check cc_seconds + advice_item in recap_view.
    events.clear();
    game.apply_control(0, Some(1), 1, Control {
        kind: EffectKind::Root,
        seconds: 1.25,
        strength: 0.0,
    }, (0.0, 0.0), &mut events);
    game.time += 1.0;
    game.apply_control(0, Some(1), 2, Control {
        kind: EffectKind::Silence,
        seconds: 1.5,
        strength: 0.0,
    }, (0.0, 0.0), &mut events);
    let lethal = game.players[0].hp + 500.0;
    game.deal_damage(0, Hit::new(lethal, DamageType::Magic, Origin::Champion(1), 0), &mut events);
    assert!(game.players[0].respawn > 0.0);
    let recap = &game.snapshot_for_seat(Some(0)).unwrap()["recap"];
    assert!((recap["cc_seconds"].as_f64().unwrap() - 2.8).abs() < 1e-4);
    assert_eq!(recap["advice_item"], SPIRIT_MANTLE);
}

#[test]
fn market_alpine_riders_carve_knock_chip_and_despawn_only_on_market() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::person(1).on_team(1),
        Contestant::bot(2, 0.5).on_team(0),
        Contestant::bot(3, 0.5).on_team(0),
        Contestant::bot(4, 0.5).on_team(0),
        Contestant::bot(5, 0.5).on_team(1),
        Contestant::bot(6, 0.5).on_team(1),
        Contestant::bot(7, 0.5).on_team(1),
    ];
    let mut market = PetArena::new_yule(&contestants, 2027);
    market.time = DRAFT + MATCH_HOLD + 0.1;
    market.rider_cd = 0.05;
    let huts = market.layout().huts;
    for p in &mut market.players {
        p.selected = true;
        p.preview = false;
        let hut = huts[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }

    let mut events = Vec::new();
    let dt = 1.0 / 30.0;
    // Step briefly to trigger the first wave telegraph.
    for _ in 0..5 {
        market.step(&[], dt, &mut events);
    }
    assert_eq!(market.riders.len(), 2, "wave must spawn 1 skier and 1 snowboarder");
    assert_ne!(market.riders[0].boarder, market.riders[1].boarder);
    assert_ne!(market.riders[0].run, market.riders[1].run);
    assert!(market.riders.iter().all(|r| r.telegraph > 0.0 && r.s == 0.0));
    assert!(market.riders.iter().all(|r| r.boarder == (r.run == 1)));
    assert!(market.riders.iter().all(|r| r.x.hypot(r.z + 62.0) < 1.5));
    let snap = market.snapshot();
    assert_eq!(snap["riders"].as_array().unwrap().len(), 2);
    assert!(snap["riders"][0]["run"].as_u64().is_some());
    assert!(snap["riders"][0]["yaw"].as_f64().is_some());
    assert!(snap["riders"][0]["carve"].as_f64().is_some());

    // Advance until rider[0] is active in the divergent woods/snow-bridge section, then place seat 0 directly in its path.
    let mut placed = false;
    let mut initial_hp = 0.0;
    let mut hit_count = 0usize;
    let mut moved_from = (0.0_f32, 0.0_f32);
    for _ in 0..(30 * 20) {
        market.step(&[], dt, &mut events);
        if !placed {
            if let Some(r0) = market.riders.iter().find(|r| r.telegraph <= 0.0 && r.s > 65.0 && r.s < 105.0) {
                placed = true;
                moved_from = (r0.x, r0.z);
                market.players[0].runner = Runner::at(r0.x, r0.z);
                market.players[0].effects.clear();
                initial_hp = market.players[0].hp;
            }
        }
        for ev in &events {
            if ev["kind"] == "alpine_rider_hit" && ev["seat"] == 0 {
                hit_count += 1;
            }
        }
        events.clear();
        if market.riders.is_empty() {
            break;
        }
    }

    assert!(placed, "rider must actively carve down the snow ski run");
    assert_eq!(hit_count, 1, "each rider may hit a given champion only once per run");
    assert!(market.players[0].hp < initial_hp, "rider hit must deal chip damage");
    assert!(market.players[0].hp > 0.0, "chip damage must never execute a full-HP champ");
    assert!(
        (market.players[0].runner.x - moved_from.0).hypot(market.players[0].runner.z - moved_from.1) > 0.5,
        "rider hit must knock champion aside"
    );
    assert!(market.riders.is_empty(), "riders must despawn cleanly once past YULE_SKI_RUN_LEN");

    // Verify Clash and Rush never spawn alpine riders.
    let mut clash = PetArena::new(1, &contestants, 2027);
    clash.time = DRAFT + MATCH_HOLD + 0.1;
    clash.rider_cd = 0.0;
    for _ in 0..30 {
        clash.step(&[], dt, &mut events);
    }
    assert!(clash.riders.is_empty());
    assert!(clash.snapshot().get("riders").is_none());

    let mut rush = PetArena::new_short(&contestants[..6], 2027);
    rush.time = DRAFT + MATCH_HOLD + 0.1;
    rush.rider_cd = 0.0;
    for _ in 0..30 {
        rush.step(&[], dt, &mut events);
    }
    assert!(rush.riders.is_empty());
    assert!(rush.snapshot().get("riders").is_none());
}

#[test]
fn summit_5v5_three_lanes_side_rift_and_full_10_bot_match() {
    assert_eq!(SUMMIT_KEY, "pet_summit");
    assert_eq!(SUMMIT_NAME, "Summit 5v5");
    assert_eq!(SUMMIT_POSITIONS, ["Top", "Bottom Carry", "Bottom Support", "Roamer", "Mid"]);
    assert_eq!(MapKind::from_code("summit"), Some(MapKind::Summit));
    assert_eq!(MapKind::from_key(SUMMIT_KEY), Some(MapKind::Summit));
    assert!(is_crownfall(SUMMIT_KEY));
    assert!(is_arena(SUMMIT_KEY));
    assert_eq!(side_size(SUMMIT_KEY), 5);
    assert_eq!(position_lane(4), Some(2));
    assert_eq!(crate::matchmaking::team_cap(SUMMIT_KEY), 5);
    assert!(crate::matchmaking::valid_format(SUMMIT_KEY));
    assert_eq!(crate::ranked::queue_key(SUMMIT_KEY), "snowdrift");

    let layout = MapLayout::get(MapKind::Summit);
    assert_eq!(layout.code, "summit");
    assert_eq!(layout.team_size, 5);
    assert_eq!(layout.lane_count, 3);
    assert_eq!(layout.rift_pos, SUMMIT_RIFT_POS);
    assert_eq!(layout.lane_spawns.len(), 5);
    assert!(!layout.in_wall(layout.rift_pos.0, layout.rift_pos.1, 0.45));
    assert!(!layout.in_wall(SUMMIT_DRAKE_POS.0, SUMMIT_DRAKE_POS.1, 0.45));
    assert!(!layout.on_stream(0.0, 0.0), "Summit center Mid bridge (0, 0) must be dry");
    assert!(layout.on_stream(layout.rift_pos.0, layout.rift_pos.1), "Summit Rift pit must be frozen river");
    assert!(layout.on_stream(SUMMIT_DRAKE_POS.0, SUMMIT_DRAKE_POS.1), "Summit Drake pit must be frozen river");
    assert!(summit_on_rift_pond(layout.rift_pos.0, layout.rift_pos.1));
    assert!(summit_on_drake_pond(SUMMIT_DRAKE_POS.0, SUMMIT_DRAKE_POS.1));
    assert!(!summit_on_rift_pond(0.0, 0.0));

    // Mid lane (lane 2) linearly interpolates through (0.0, 0.0).
    let mid0 = layout.lane_point(2, 0.0);
    let mid_half = layout.lane_point(2, 0.5);
    let mid1 = layout.lane_point(2, 1.0);
    let expected_mid0 = (-51.0 * SUMMIT_SCALE, 32.0 * SUMMIT_SCALE);
    assert!((mid0.0 - expected_mid0.0).abs() < 1e-3 && (mid0.1 - expected_mid0.1).abs() < 1e-3);
    assert!(mid_half.0.hypot(mid_half.1) < 1e-3);
    assert!((mid1.0 + expected_mid0.0).abs() < 1e-3 && (mid1.1 + expected_mid0.1).abs() < 1e-3);
    assert!((layout.lane_progress(2, (0.0, 0.0)) - 0.5).abs() < 1e-4);
    assert!(layout.lane_distance(2, (0.0, 0.0)) < 1e-4);

    let contestants = (0..10u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 5))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_summit(&contestants, 2028);
    assert!(game.is_yule_valley());
    assert_eq!(game.side_size(), 5);
    assert_eq!(game.players.len(), 10);
    assert_eq!(game.towers.len(), 20);
    assert_eq!(game.camps.len(), 13);
    assert_eq!(game.lanes(), 0..3);

    for team in 0..2u8 {
        let mut positions: Vec<Option<usize>> = game
            .players
            .iter()
            .filter(|p| p.team == team)
            .map(|p| p.position)
            .collect();
        positions.sort_unstable();
        assert_eq!(positions, vec![Some(0), Some(1), Some(2), Some(3), Some(4)]);

        let mut champs: Vec<usize> = game
            .players
            .iter()
            .filter(|p| p.team == team)
            .map(|p| p.champ)
            .collect();
        for p in game.players.iter().filter(|p| p.team == team) {
            assert!(
                champion_allowed(p.position.unwrap(), p.champ),
                "invalid champ {} for pos {:?}",
                CHAMPIONS[p.champ],
                p.position
            );
        }
        champs.sort_unstable();
        champs.dedup();
        assert_eq!(champs.len(), 5, "team {team} must draft 5 distinct champions");

        for lane in 0..3 {
            assert_eq!(
                game.towers.iter().filter(|t| t.team == team && t.lane == Some(lane)).count(),
                3
            );
        }
        assert_eq!(
            game.towers.iter().filter(|t| t.team == team && t.tier == 2).count(),
            1
        );
    }
    let tower_pts: Vec<(f32, f32)> = game.towers.iter().map(|t| (t.x, t.z)).collect();
    assert!(diagonal_mirrored_points(&tower_pts), "Summit 20 towers must mirror under (-x, -z)");

    // Snapshot & Rift coordinates at SUMMIT_RIFT_POS.
    let snap = game.snapshot();
    assert_eq!(snap["game"], SUMMIT_KEY);
    assert_eq!(snap["map"], "summit");
    assert_eq!(snap["bounds"]["shape"], "square");
    assert!((snap["rift"]["x"].as_f64().unwrap() - f64::from(SUMMIT_RIFT_POS.0)).abs() < 1e-4);
    assert!((snap["rift"]["z"].as_f64().unwrap() - f64::from(SUMMIT_RIFT_POS.1)).abs() < 1e-4);

    // Standing at (0, 0) must NOT pull Summit's Rift; standing at (-16.0, -17.5) MUST pull it.
    let mut rift_game = PetArena::new_summit(&contestants, 2028);
    rift_game.time = DRAFT + MATCH_HOLD + 10.0;
    rift_game.minion_wave = f32::MAX;
    let huts = layout.huts;
    for p in &mut rift_game.players {
        p.selected = true;
        let hut = huts[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }
    let mut events = Vec::new();
    // 3 Rift Shards awaken the Rift with a 15 s warning + small activation buff for that team.
    rift_game.award_party_shards(0, PARTY_TRIAL_SHARDS, &mut events);
    assert!(rift_game.players[0].effects.has(EffectKind::Rallied));
    assert!(rift_game.players[0].effects.has(EffectKind::Haste));
    rift_game.time = rift_game.rift.opens_at + 0.05;
    rift_game.step_rift(0.05, &mut events);
    assert!(rift_game.rift.open);

    rift_game.players[0].runner = Runner::at(0.0, 0.0);
    for _ in 0..20 {
        rift_game.time += 0.05;
        rift_game.step_rift(0.05, &mut events);
    }
    assert_eq!(rift_game.rift.inside, [0, 0]);
    assert!(rift_game.rift.marker.abs() < 1e-4, "standing at (0, 0) must not pull side-pit Rift");

    rift_game.players[0].runner = Runner::at(SUMMIT_RIFT_POS.0, SUMMIT_RIFT_POS.1);
    for _ in 0..20 {
        rift_game.time += 0.05;
        rift_game.step_rift(0.05, &mut events);
    }
    assert_eq!(rift_game.rift.inside, [1, 0]);
    assert!(rift_game.rift.marker > 4.0, "standing at SUMMIT_RIFT_POS must pull Summit Rift");

    // Verify Mid Lane (lane 2) waves march cleanly through (0, 0).
    let mut wave_game = PetArena::new_summit(&contestants, 99);
    wave_game.time = DRAFT + MATCH_HOLD + 0.1;
    wave_game.minion_wave = 0.0;
    for p in &mut wave_game.players {
        let hut = huts[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }
    let mut mid_clash = None;
    let dt = 1.0 / 30.0;
    for _ in 0..(30 * 65) {
        wave_game.step_minions(dt, &mut events);
        for ev in &events {
            if ev["kind"] == "pet_minion_attack" && ev.get("target_id").is_some() {
                let x = ev["x"].as_f64().unwrap() as f32;
                let z = ev["z"].as_f64().unwrap() as f32;
                if x.hypot(z) < 6.0 {
                    mid_clash = Some((x, z));
                    break;
                }
            }
        }
        events.clear();
        if mid_clash.is_some() {
            break;
        }
    }
    let mid_clash = mid_clash.expect("Summit Mid Lane (lane 2) waves must clash through (0, 0)");
    assert!(mid_clash.0.hypot(mid_clash.1) < 5.0, "Mid clash at {mid_clash:?}");

    // Verify room seating for 5v5 (10 seats, including Mid position 4).
    let mut room_game = PetArena::new_room_map(MapKind::Summit, false, 0.7, 17);
    assert_eq!(room_game.players.len(), 10);
    for seat in 0..5u8 {
        assert_eq!(room_game.join_seat(&Contestant::person(seat), &[], None), Ok(false));
    }
    assert_eq!(
        room_game.join_seat(&Contestant::person(5), &[], None),
        Err(SeatError::Full { together: true })
    );

    // Step a full 10-bot Summit match to completion without panics or stalls.
    let dt = 1.0 / 60.0;
    let mut saw_wave = false;
    let mut saw_rift_open = false;
    let mut saw_rift_contested = false;
    let mut moved_by = vec![0.0_f32; 10];
    let mut prev_pos: Vec<(f32, f32)> = game.players.iter().map(|p| (p.runner.x, p.runner.z)).collect();
    let max_ticks = (game.limit() as usize).max(3_600) * 60;
    for tick in 0..max_ticks {
        let inputs: Vec<(u8, Input)> = (0..10u8)
            .map(|seat| (seat, game.bot_input(seat, dt)))
            .collect();
        game.step(&inputs, dt, &mut events);
        for ev in &events {
            if ev["kind"] == "pet_minion_wave" { saw_wave = true; }
            if ev["kind"] == "crownfall_rift_open" { saw_rift_open = true; }
        }
        if game.rift.inside[0] > 0 && game.rift.inside[1] > 0 {
            saw_rift_contested = true;
        }
        events.clear();
        for p in &game.players {
            assert!(
                layout.in_bounds((p.runner.x, p.runner.z)),
                "Summit bot {} went OOB at ({}, {}) on tick {tick}",
                p.seat,
                p.runner.x,
                p.runner.z
            );
        }
        if tick > 3_000 && tick < 12_000 {
            for (i, p) in game.players.iter().enumerate() {
                moved_by[i] += (p.runner.x - prev_pos[i].0).hypot(p.runner.z - prev_pos[i].1);
                prev_pos[i] = (p.runner.x, p.runner.z);
            }
        } else {
            for (i, p) in game.players.iter().enumerate() {
                prev_pos[i] = (p.runner.x, p.runner.z);
            }
        }
        if game.placements().is_some() {
            break;
        }
    }
    assert!(saw_wave, "Summit match must spawn pet waves");
    assert!(saw_rift_open, "Summit match must open the Rift");
    assert!(
        saw_rift_contested || !game.rift.records.is_empty(),
        "Summit bots must contest the side-pit Rift"
    );
    for (i, dist) in moved_by.iter().enumerate() {
        let p = &game.players[i];
        assert!(
            *dist > 20.0,
            "Summit bot {i} (pos={:?}, team={}, at=({:.1},{:.1})) barely moved ({dist:.1}u)",
            p.position,
            p.team,
            p.runner.x,
            p.runner.z
        );
    }
    let towers_fallen = game.towers.iter().filter(|t| t.hp <= 0.0).count();
    assert!(towers_fallen > 0, "towers must fall in a full 10-bot Summit match");
    let placements = game
        .placements()
        .expect("10-bot Summit match must complete within tick bound");
    assert_eq!(placements.iter().flatten().count(), 10);
    assert_eq!(game.snapshot()["map"], "summit");
}

#[test]
fn summit_tuning_beefs_structures_rift_and_limit_over_market() {
    let yule_contestants = (0..8u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 4))
        .collect::<Vec<_>>();
    let summit_contestants = (0..10u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 5))
        .collect::<Vec<_>>();

    let yule = PetArena::new_yule(&yule_contestants, 55);
    let summit = PetArena::new_summit(&summit_contestants, 55);
    let summit_room = PetArena::new_room_map(MapKind::Summit, false, 0.7, 55);

    assert_eq!(summit.tuning, Tuning::summit());
    assert_eq!(summit_room.tuning, Tuning::summit());
    assert_eq!(summit.pacing(), MapPacing::SUMMIT);
    assert_eq!(summit_room.pacing(), MapPacing::SUMMIT);

    assert!(SUMMIT_LIMIT >= 35.0 * 60.0);
    assert_eq!(summit.limit(), DRAFT + SUMMIT_LIMIT);
    assert_eq!(summit_room.limit(), DRAFT + SUMMIT_LIMIT);
    assert_eq!(summit.rift.opens_at, f32::MAX, "Summit Rift is shard-activated rather than timed");
    assert_eq!(summit_room.rift.opens_at, f32::MAX, "Summit room Rift is shard-activated rather than timed");
    assert!(SUMMIT_RIFT_FIRST > RIFT_FIRST);
    assert!(SUMMIT_RIFT_RETURN > RIFT_RETURN);

    assert!(summit.crown_max_hp() > yule.crown_max_hp());
    assert_eq!(summit.crown_max_hp(), SUMMIT_CROWN_HP);
    assert_eq!(summit_room.crown_max_hp(), SUMMIT_CROWN_HP);

    for tier in 0..=2u8 {
        let summit_tower = summit
            .towers
            .iter()
            .find(|t| t.tier == tier)
            .expect("summit tower tier");
        let yule_tower = yule
            .towers
            .iter()
            .find(|t| t.tier == tier)
            .expect("yule tower tier");
        assert!(
            summit_tower.max_hp > yule_tower.max_hp,
            "tier {tier} Summit tower HP ({}) must exceed Market ({})",
            summit_tower.max_hp,
            yule_tower.max_hp
        );
        assert_eq!(summit_tower.max_hp, SUMMIT_TOWER_HP[usize::from(tier)]);
    }
    for game in [&summit, &summit_room] {
        for tower in &game.towers {
            assert_eq!(tower.max_hp, SUMMIT_TOWER_HP[usize::from(tower.tier)]);
        }
    }
}

#[test]
fn leanto_obb_walls_route_cleanly_without_getting_stuck() {
    let cases: &[(MapKind, &[((f32, f32), (f32, f32))])] = &[
        // Yuletide Market South Snowling lean-to `(-6.0, 29.5)`.
        (MapKind::Yuletide, &[((-8.3, 31.0), (8.0, 39.0)), ((-9.0, 27.0), (-3.0, 31.0))]),
        // Summit 256m Snowling lean-to shelter (`SUMMIT_SNOWLING_CAMPS[7]`) & Mid Raptor cabin (`SUMMIT_CORNER_WALLS[2]`).
        (MapKind::Summit, &[((15.0, 56.5), (21.5, 51.0)), ((-14.5, 27.5), (-8.0, 34.0))]),
    ];
    for &(map, pairs) in cases {
        let layout = MapLayout::get(map);
        let paths = CrownfallPaths::for_map(map, &[]);
        for &(start, goal) in pairs {
            assert!(
                !paths.clear(start, goal),
                "{map:?}: direct line {start:?} -> {goal:?} across OBB wall must be blocked"
            );
            let route = paths.route(start, goal);
            assert!(
                !route.is_direct(),
                "{map:?}: route {start:?} -> {goal:?} must steer around OBB walls, got direct"
            );
            let mut prev = start;
            for &pt in route.points() {
                assert!(
                    paths.clear(prev, pt),
                    "{map:?}: leg {prev:?} -> {pt:?} must clear both AABB walls and OBB walls"
                );
                assert!(
                    !layout.in_wall(pt.0, pt.1, 0.44),
                    "{map:?}: waypoint {pt:?} landed inside a wall"
                );
                prev = pt;
            }
            assert!(
                (prev.0 - goal.0).hypot(prev.1 - goal.1) < 0.25,
                "{map:?}: route must reach goal {goal:?}, ended at {prev:?}"
            );
        }
    }
}

#[test]
fn draft_practice_move_order_walks_to_clicked_point_near_rift() {
    use crate::bout::{ArenaAction, ArenaOrder};
    for map in [MapKind::Yuletide, MapKind::Summit] {
        let side = if map == MapKind::Summit { 5u8 } else { 4u8 };
        let players: Vec<Contestant> = (0..side * 2)
            .map(|seat| {
                if seat == 0 {
                    Contestant::person(seat).on_team(0)
                } else {
                    Contestant::bot(seat, 0.7).on_team(seat / side)
                }
            })
            .collect();
        let mut game = if map == MapKind::Summit {
            PetArena::new_summit(&players, 42)
        } else {
            PetArena::new_yule(&players, 42)
        };
        let layout = MapLayout::get(map);
        let rift = layout.rift_pos;
        let goal = (rift.0 + 3.0, rift.1 - 2.0);
        game.arena_action(
            0,
            ArenaAction::Order {
                seq: 1,
                order: ArenaOrder::Move { x: goal.0, z: goal.1 },
            },
        );
        let mut events = Vec::new();
        for _ in 0..180 {
            game.step(&[], 1.0 / 30.0, &mut events);
        }
        let p = &game.players[0];
        let dist = (p.runner.x - goal.0).hypot(p.runner.z - goal.1);
        assert!(
            dist < 0.4,
            "{map:?}: draft practice move order should reach {goal:?} near Rift {rift:?}, ended at ({:.2}, {:.2}) (dist={dist:.2})",
            p.runner.x,
            p.runner.z
        );
    }
}

#[test]
fn summit_256_wall_hops_and_symmetry() {
    let layout = MapLayout::get(MapKind::Summit);
    assert_eq!(SUMMIT_HALF, 128.0);
    assert!(layout.in_bounds((127.5, 0.0)));
    assert!(!layout.in_bounds((129.0, 0.0)));
    assert_eq!(SUMMIT_WALL_SPECS.len(), SUMMIT_EXTRA_HOUSES.len());

    // Every lane centerline must have >= 3.2m clearance from every wall (matching classic Yuletide LANE_HALF).
    for lane in 0..3 {
        for step in 0..=200 {
            let t = step as f32 / 200.0;
            let (x, z) = layout.lane_point(lane, t);
            assert!(
                !layout.in_wall(x, z, 3.2),
                "Summit lane {lane} t={t:.2} ({x:.1},{z:.1}) blocked by wall"
            );
        }
    }
    // Every camp & pit center must be clear of walls (1.2m fits cleanly inside each Snowling lean-to shelter).
    for &(x, z) in SUMMIT_BUFF_CAMPS.iter().chain(SUMMIT_SNOWLING_CAMPS.iter()) {
        assert!(!layout.in_wall(x, z, 1.2), "Summit camp ({x},{z}) overlaps wall");
    }
    assert!(!layout.in_wall(SUMMIT_RIFT_POS.0, SUMMIT_RIFT_POS.1, 10.0), "NW Rift Pit should stay open without surrounding walls");
    assert!(!layout.in_wall(SUMMIT_DRAKE_POS.0, SUMMIT_DRAKE_POS.1, 10.0), "SE Drake Pit should stay open on lower river");

    // Verify Mid Lane stays wide & uncluttered (Chebyshev wall clearance >= 6.4m => Euclidean >= 8.5m!).
    for step in 0..=100 {
        let t = step as f32 / 100.0;
        let (x, z) = layout.lane_point(2, t);
        assert!(
            !layout.in_wall(x, z, 6.4),
            "Summit Mid Lane t={t:.2} ({x:.1},{z:.1}) too close to wall!"
        );
    }
    // Verify both Summit Sledding Parks sit 100% on dry snow (never in NW Rift Pit, SE Drake Pit, or River!).
    for (idx, park) in SUMMIT_SLEDDING_PARKS.iter().enumerate() {
        for sx in [-1.0_f32, 0.0, 1.0] {
            for sz in [-1.0_f32, 0.0, 1.0] {
                let (wx, wz) = park.to_world(sx * park.hx, sz * park.hz);
                assert!(!summit_on_rift_pond(wx, wz), "Sled park {idx} corner ({wx:.1},{wz:.1}) in NW Rift water!");
                assert!(!summit_on_drake_pond(wx, wz), "Sled park {idx} corner ({wx:.1},{wz:.1}) in SE Drake water!");
                assert!(!yule_on_river(wx / SUMMIT_SCALE, wz / SUMMIT_SCALE), "Sled park {idx} corner ({wx:.1},{wz:.1}) in river!");
            }
        }
    }

    // Verify 5.4m Blink cleanly hops over our Jungle lighted cottages!
    let hops = [
        ("West Base-Flank Cottage", SUMMIT_EXTRA_HOUSES[0]),
        ("West Inner Jungle Cottage", SUMMIT_EXTRA_HOUSES[2]),
        ("SW Woods Cottage", SUMMIT_EXTRA_HOUSES[6]),
        ("Deep South Snowling Cottage", SUMMIT_EXTRA_HOUSES[8]),
    ];
    for (name, house) in hops {
        let from = house.to_world(0.0, -(house.hz + 0.55));
        let to = house.to_world(0.0, house.hz + 0.55);
        assert!(!layout.in_wall(from.0, from.1, 0.45), "{name}: start {from:?} inside wall (overlap={:.2})", layout.wall_overlap(from.0, from.1, 0.45));
        assert!(!layout.in_wall(to.0, to.1, 0.45), "{name}: goal inside wall");
        let yaw = (to.0 - from.0).atan2(to.1 - from.1);
        let landing = layout.dash_landing(from, yaw, 5.6)
            .unwrap_or_else(|| panic!("{name}: 5.6m Blink failed to hop wall"));
        let cleared_wall = (landing.0 - from.0).hypot(landing.1 - from.1) >= 4.4;
        assert!(cleared_wall, "{name}: Blink stopped short at {landing:?}");
    }
}

#[test]
fn summit_glacier_drake_boss_buffs_soul_and_elder() {
    let contestants = (0..10u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 5))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_summit(&contestants, 77);
    let drake_idx = game.camps.iter().position(|c| c.kind == CampKind::Frostwyrm)
        .expect("Summit must include Glacier Drake camp");
    assert_eq!((game.camps[drake_idx].x, game.camps[drake_idx].z), SUMMIT_DRAKE_POS);

    // Advance to first Drake spawn (DRAFT + DRAKE_FIRST).
    game.time = DRAFT + DRAKE_FIRST + 0.1;
    let mut events = Vec::new();
    game.step_camps(0.05, &mut events);
    assert_eq!(game.camp_creatures(drake_idx), 1, "Frostwyrm must spawn at DRAKE_FIRST");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_drake_up"));

    // Verify camps_view exposes Drake metadata with ZERO snapshot.rs edits.
    let snap = game.snapshot();
    let drake_row = snap["camps"].as_array().unwrap().iter()
        .find(|c| c["kind"] == "frostwyrm")
        .expect("snapshot camps must contain frostwyrm");
    assert_eq!(drake_row["alive"], 1);
    assert_eq!(drake_row["drake"]["elder"], false);

    // Slay 4 rotating Drakes for Team 0 -> verify permanent stat boosts, non-repeating elements,
    // 4-stack Summit Soul, and transition to Elder Frostwyrm!
    let base_stats = game.players[0].stats();
    let mut seen_elements = Vec::new();
    for slay in 0..4 {
        let elem = game.drake.element;
        if let Some(&prev) = seen_elements.last() {
            assert_ne!(elem, prev, "Drake element must not repeat back-to-back");
        }
        seen_elements.push(elem);
        events.clear();
        let minion_idx = game.minions.iter().position(|m| m.kind == PetKind::Frostwyrm && m.hp > 0.0)
            .expect("Frostwyrm alive before slay");
        let hp = game.minions[minion_idx].hp;
        game.damage_pet(minion_idx, hp + 100.0, Some(0), &mut events);
        assert!(events.iter().any(|e| e["kind"] == "crownfall_drake_slain"));
        assert_eq!(game.drake.total[0], (slay + 1) as u8);
        // Respawn next Drake.
        game.time += DRAKE_RETURN + 0.1;
        game.step_camps(0.05, &mut events);
    }
    assert!(game.drake.soul[0].is_some(), "Team 0 must hold 4-stack Summit Soul");
    assert!(game.drake.elder, "5th spawn after a Soul must be Elder Frostwyrm");
    let boosted = game.players[0].stats();
    assert!(
        boosted.attack > base_stats.attack
            || boosted.armor > base_stats.armor
            || boosted.move_speed > base_stats.move_speed
            || boosted.health > base_stats.health,
        "4 Drake stacks must permanently boost champion stats"
    );

    // Slay Elder Frostwyrm -> grants ELDER_SECONDS Aspect & executes enemies <= 15% HP!
    let elder_idx = game.minions.iter().position(|m| m.kind == PetKind::Frostwyrm && m.hp > 0.0)
        .expect("Elder Frostwyrm alive");
    let elder_hp = game.minions[elder_idx].hp;
    events.clear();
    game.damage_pet(elder_idx, elder_hp + 100.0, Some(0), &mut events);
    assert!(game.drake.elder_left[0] > 140.0);
    assert!(game.players[0].elder_left > 140.0);

    // Verify Elder 15% execute on enemy champion (index 5, team 1).
    game.players[5].selected = true;
    game.players[5].respawn = 0.0;
    let enemy_max = game.players[5].stats().health;
    game.players[5].hp = enemy_max * 0.12;
    let hit = Hit::new(20.0, DamageType::Physical, Origin::Champion(0), CAST_BASIC);
    game.deal_damage(5, hit, &mut events);
    game.flush_knock_outs(&mut events);
    assert!(game.players[5].respawn > 0.0, "Elder Frostwyrm Aspect must execute enemy below 15% HP");
}

#[test]
fn shadow_fang_q_hits_and_refunds_on_pets() {
    let contestants = (0..10u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 5))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_summit(&contestants, 99);
    game.time = DRAFT + 5.0;
    // Set player 0 to Nyx / Shadepaw (champ index 1) with Q unlocked.
    game.players[0].champ = 1;
    game.players[0].selected = true;
    game.players[0].ranks[0] = 1;
    game.players[0].runner.x = 0.0;
    game.players[0].runner.z = 0.0;
    game.players[0].mana = game.players[0].stats().mana;
    game.players[0].cooldown[0] = 0.0;
    game.minions.clear();

    // 1. Cast into empty air -> measure unrefunded base cooldown.
    let mut events = Vec::new();
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    let full_cd = game.players[0].cooldown[0];
    assert!(full_cd > 5.0, "expected full Q cooldown > 5s, got {full_cd:.2}");

    // 2. Reset Q cooldown & place a low-HP enemy pet directly in front (+X) -> Shadow Fang must hit & refund 40%!
    game.players[0].cooldown[0] = 0.0;
    game.players[0].mana = game.players[0].stats().mana;
    game.minions.push(Minion {
        kind: PetKind::Guard,
        id: 777,
        team: 1,
        lane: 2,
        x: 4.5,
        z: 0.0,
        hp: 40.0,
        max_hp: 200.0,
        attack: 0.0,
        held: 0.0,
        aggro: None,
        chase: None,
        surged: false,
        camp: None,
    });
    assert!(game.cast(0, 0, std::f32::consts::FRAC_PI_2, &mut events));
    assert!(
        game.minions.is_empty() || game.minions[0].hp < 40.0,
        "Shadow Fang Q must damage/slay enemy pet"
    );
    let refunded_cd = game.players[0].cooldown[0];
    assert!(
        refunded_cd < full_cd * 0.72,
        "Shadow Fang Q must refund cooldown when hitting a pet below half HP or slaying it (full={full_cd:.2}, refunded={refunded_cd:.2})"
    );
}
