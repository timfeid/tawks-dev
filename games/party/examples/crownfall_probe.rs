//! Plays Crownfall bot matches through the public bout interface and prints
//! where each one stands every minute: `crownfall_probe [seats] [first seed]
//! [matches] [rush]`. `CROWNFALL_PROBE_TRACE=<seconds>` adds everyone's
//! position every 20 s from then on, and `CROWNFALL_PROBE_SEAT=<seat>` that
//! seat's position, stick and target twice a second. `CROWNFALL_PROBE_STALLS=1`
//! reports any champion who stays within 1.5 of one spot for 12 s outside
//! its base and the Rift circle while its bot asks to walk for 10 s of
//! them, with what the bot was asking for.
use party::bout::{Bout, Contestant};
use party::pet_arena::{DRAFT, PetArena};

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let number = |at: usize, default: u64| args.get(at).and_then(|value| value.parse().ok())
        .unwrap_or(default);
    let (seats, first, matches) = (number(0, 8) as u8, number(1, 100), number(2, 1));
    let rush = args.get(3).is_some_and(|value| value == "rush");
    for seed in first..first + matches {
        let contestants = (0..seats).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
            .collect::<Vec<_>>();
        let mut game = if rush { PetArena::new_short(&contestants, seed) }
            else { PetArena::new(1, &contestants, seed) };
        let mut events = Vec::new();
        let mut tick = 0u64;
        let mut knock_outs = [0u32; 3];
        // Where each seat last stood, since which tick, whether reported, pushing ticks, and idle ticks.
        let stalls = std::env::var("CROWNFALL_PROBE_STALLS").is_ok();
        let mut stood = vec![((0.0f32, 0.0f32), 0u64, false, 0u32, 0u32); usize::from(seats)];
        while game.placements().is_none() {
            let inputs = contestants.iter()
                .map(|c| (c.seat, game.bot_input(c.seat, 1.0 / 60.0))).collect::<Vec<_>>();
            let watched = std::env::var("CROWNFALL_PROBE_SEAT").ok()
                .and_then(|value| value.parse::<u8>().ok());
            let watch_from = std::env::var("CROWNFALL_PROBE_TRACE").ok()
                .and_then(|value| value.parse::<u64>().ok()).unwrap_or(0);
            if let Some((_, input)) = inputs.iter().find(|(seat, _)| Some(*seat) == watched)
                .filter(|_| tick % 30 == 0 && tick >= watch_from * 60) {
                let view = game.snapshot();
                let me = view["players"].as_array().unwrap().iter()
                    .find(|p| p["seat"].as_u64() == watched.map(u64::from)).unwrap();
                println!("  seat t{:.1} at {:.2},{:.2} hp {:.0} stick {:.2},{:.2} target {:?} fire {} \
                    jump {} crouch {}", tick as f32 / 60.0, me["x"].as_f64().unwrap_or(0.0),
                    me["z"].as_f64().unwrap_or(0.0), me["hp"].as_f64().unwrap_or(0.0),
                    input.stick.x, input.stick.z, input.arena_target, input.fire, input.jump,
                    input.crouch);
            }
            if stalls && tick % 60 == 0 {
                let view = game.snapshot();
                let players = view["players"].as_array().unwrap();
                let minions = view["minions"].as_array().unwrap();
                let towers = view["towers"].as_array().unwrap();
                for p in players {
                    let seat = p["seat"].as_u64().unwrap_or(0) as usize;
                    let team = p["team"].as_u64().unwrap_or(0);
                    let at = (p["x"].as_f64().unwrap_or(0.0) as f32, p["z"].as_f64().unwrap_or(0.0) as f32);
                    let recall = p["recall"].as_f64().unwrap_or(0.0) > 0.0;
                    let held = p["held"].as_f64().unwrap_or(0.0) > 0.0;
                    let at_base = p["at_base"].as_bool().unwrap_or(false);
                    let attacking = p["attack"]["windup"].as_f64().unwrap_or(0.0) > 0.0
                        || p["attack"]["backswing"].as_f64().unwrap_or(0.0) > 0.0;
                    let away = p["respawn"].as_f64().unwrap_or(0.0) > 0.0
                        || at_base || at.0.abs() > 40.0 || at.0.hypot(at.1) < 11.0
                        || recall || held || attacking;
                    let input = inputs.iter().find(|(of, _)| usize::from(*of) == seat).unwrap().1;
                    let stick_len = input.stick.x.hypot(input.stick.z);
                    let near_15 = |x: f64, z: f64| (x as f32 - at.0).hypot(z as f32 - at.1) < 15.0;
                    let active_near = players.iter().any(|o| o["team"].as_u64() != Some(team)
                            && o["respawn"].as_f64().unwrap_or(0.0) <= 0.0
                            && near_15(o["x"].as_f64().unwrap_or(0.0), o["z"].as_f64().unwrap_or(0.0)))
                        || minions.iter().any(|m| m["team"].as_u64() != Some(team)
                            && near_15(m["x"].as_f64().unwrap_or(0.0), m["z"].as_f64().unwrap_or(0.0)))
                        || towers.iter().any(|t| t["team"].as_u64() != Some(team)
                            && t["open"].as_bool().unwrap_or(false)
                            && near_15(t["x"].as_f64().unwrap_or(0.0), t["z"].as_f64().unwrap_or(0.0)));
                    let (anchor, since, told, pushing, idle) = &mut stood[seat];
                    if stick_len > 0.5 { *pushing += 1; }
                    else if stick_len < 0.1 && active_near { *idle += 1; }
                    if away || (at.0 - anchor.0).hypot(at.1 - anchor.1) > 1.5 {
                        (*anchor, *since, *told, *pushing, *idle) = (at, tick, false, 0, 0);
                    } else if !*told && ((tick - *since >= 12 * 60 && *pushing >= 10)
                        || (tick - *since >= 5 * 60 && *idle >= 5)) {
                        *told = true;
                        let kind = if *idle >= 5 && *pushing < 10 { "freeze" } else { "stall" };
                        println!("  {kind} t{} seat {seat} team {} position {} at {:.2},{:.2} hp {:.0} \
                            stick {:.2},{:.2} target {:?} fire {}", tick / 60, p["team"], p["position"],
                            at.0, at.1, p["hp"].as_f64().unwrap_or(0.0), input.stick.x, input.stick.z,
                            input.arena_target, input.fire);
                    }
                }
            }
            game.step(&inputs, 1.0 / 60.0, &mut events);
            for event in events.drain(..) {
                if event["kind"] == "pet_arena_ko" {
                    knock_outs[if event["tower"] == true { 1 }
                        else if event["minion"] == true { 2 } else { 0 }] += 1;
                }
            }
            tick += 1;
            let trace = std::env::var("CROWNFALL_PROBE_TRACE").ok()
                .and_then(|value| value.parse::<u64>().ok());
            if trace.is_some_and(|from| tick % 1200 == 0 && tick >= from * 60) {
                let view = game.snapshot();
                let who = view["players"].as_array().unwrap().iter().map(|p| format!(
                    "{}{}:{:.0},{:.0} h{:.0} m{:.0}{}", p["team"], p["position"],
                    p["x"].as_f64().unwrap_or(0.0), p["z"].as_f64().unwrap_or(0.0),
                    p["hp"].as_f64().unwrap_or(0.0), p["mana"].as_f64().unwrap_or(0.0),
                    if p["respawn"].as_f64().unwrap_or(0.0) > 0.0 { " out" } else { "" }))
                    .collect::<Vec<_>>().join(" | ");
                let pets = (0..2u64).flat_map(|lane| (0..2u64).map(move |team| (lane, team)))
                    .map(|(lane, team)| {
                        let xs = view["minions"].as_array().unwrap().iter()
                            .filter(|m| m["lane"] == lane && m["team"] == team)
                            .map(|m| m["x"].as_f64().unwrap_or(0.0)).collect::<Vec<_>>();
                        let front = if team == 0 { xs.iter().cloned().fold(f64::MIN, f64::max) }
                            else { xs.iter().cloned().fold(f64::MAX, f64::min) };
                        format!("L{lane}T{team} {} front {:.0}", xs.len(), front)
                    }).collect::<Vec<_>>().join("; ");
                println!("t{} {who} || {pets}", tick / 60);
            }
            if tick % 3600 == 0 {
                let view = game.snapshot();
                let time = view["time"].as_f64().unwrap_or(0.0) as f32 - DRAFT;
                let players = view["players"].as_array().unwrap();
                let side = |team: u64, field: &str| players.iter()
                    .filter(|p| p["team"] == team).map(|p| p[field].as_f64().unwrap_or(0.0))
                    .sum::<f64>();
                let towers = view["towers"].as_array().unwrap().iter()
                    .map(|t| format!("{:.0}", t["hp"].as_f64().unwrap_or(0.0)))
                    .collect::<Vec<_>>().join(" ");
                println!("seed {seed} {:>5.0}s levels {:.1}/{:.1} gold {:.0}/{:.0} kos {:.0}/{:.0} \
                    (champion {} tower {} pets {}) crowns {} towers [{towers}]",
                    time, side(0, "level") / f64::from(seats / 2), side(1, "level") / f64::from(seats / 2),
                    side(0, "earned"), side(1, "earned"), side(0, "score"), side(1, "score"),
                    knock_outs[0], knock_outs[1], knock_outs[2], view["crown_hp"]);
            }
        }
        let view = game.snapshot();
        println!("seed {seed} ended at {:.0}s, crowns {}, placements {:?}",
            view["time"].as_f64().unwrap_or(0.0) as f32 - DRAFT, view["crown_hp"],
            game.placements());
    }
}
